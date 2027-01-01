//! The editor runs on demand in a separate process. No web server or network assets.
mod store;
use crate::{
    config,
    platform::{display, window},
};
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    fs,
    num::NonZeroIsize,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
    },
    w,
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

const CLASS: *const u16 = w!("FloatKey.LayoutStudio");
const TITLE: *const u16 = w!("FloatKey · 布局编辑器");
const REQUEST: u32 = WM_APP + 814;
thread_local! {static DIRTY:Cell<bool>=const{Cell::new(false)};}

struct Host(HWND);
impl HasWindowHandle for Host {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = Win32WindowHandle::new(
            NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?,
        );
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(raw)) })
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_CLOSE => {
                if !DIRTY.get()
                    || MessageBoxW(
                        hwnd,
                        w!("当前布局尚未保存。放弃更改并关闭编辑器？"),
                        TITLE,
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    ) == IDYES
                {
                    PostQuitMessage(0);
                }
                0
            }
            WM_DPICHANGED if lp != 0 => {
                let r = &*(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
fn save_dialog(hwnd: HWND, dir: &Path, raw: &str) -> Result<bool, String> {
    let mut buf = vec![0u16; 32768];
    let filter: Vec<u16> = "FloatKey JSON (*.json)\0*.json\0\0"
        .encode_utf16()
        .collect();
    let mut dlg = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: w!("导出布局"),
        lpstrDefExt: w!("json"),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    if unsafe { GetSaveFileNameW(&mut dlg) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        if code == 0 {
            return Ok(false);
        }
        return Err(format!("无法打开保存对话框 ({code})"));
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(
        &buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())],
    ));
    if !path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("json"))
    {
        return Err("请使用 .json 扩展名".into());
    }
    if path.parent().and_then(|p| p.canonicalize().ok()) == dir.canonicalize().ok() {
        return Err("请导出到布局目录之外，修改当前布局请点击保存".into());
    }
    fs::write(path, raw).map_err(|e| e.to_string())?;
    Ok(true)
}
fn request(hwnd: HWND, initial: &str, r: &Value) -> Result<Value, String> {
    let dir = config::root().join("layouts");
    let id = r["id"].as_str().unwrap_or("");
    let op = r["op"].as_str().unwrap_or("");
    match op {
        "catalog" => {
            let mut list = store::catalog(&dir)?;
            list["initial"] = json!(initial);
            Ok(list)
        }
        "checkDelete" | "delete" => {
            let base = r["base"].as_str().ok_or("缺少已保存的布局版本")?;
            if op == "checkDelete" {
                store::check_removal(&dir, id, base)?;
            } else {
                store::archive(&dir, id, base)?;
            }
            Ok(Value::Null)
        }
        "import" => {
            let text = r["raw"].as_str().ok_or("未读取到文件")?;
            store::document(id, text)?;
            store::json(text)
        }
        "save" | "export" => {
            let raw = serde_json::to_string_pretty(&r["doc"]).map_err(|e| e.to_string())? + "\n";
            store::document(id, &raw)?;
            if op == "export" {
                return Ok(json!({"exported":save_dialog(hwnd,&dir,&raw)?}));
            }
            store::save(&dir, id, r["base"].as_str(), &raw)?;
            let active = r["apply"] == true && window::activate(id);
            Ok(json!({"base":raw,"active":active}))
        }
        _ => Err("未知请求".into()),
    }
}
fn html() -> String {
    include_str!("index.html")
        .replace("/*STYLES*/", include_str!("editor.css"))
        .replace("/*SCRIPT*/", include_str!("editor.js"))
}
pub fn run(initial: String) -> Result<(), String> {
    let class = if window::testing() {
        w!("FloatKey.LayoutStudio.Test")
    } else {
        CLASS
    };
    let host = unsafe {
        let existing = FindWindowW(class, null());
        if !existing.is_null() {
            if IsIconic(existing) != 0 {
                ShowWindow(existing, SW_RESTORE);
            }
            SetForegroundWindow(existing);
            return Ok(());
        }
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let s = display::monitors().first().ok_or("无法读取显示器")?.1;
        let width = ((1240. * s.factor()) as i32).min(s.w);
        let height = ((824. * s.factor()) as i32).min(s.h);
        let hwnd = CreateWindowExW(
            0,
            class,
            TITLE,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            s.x + (s.w - width) / 2,
            s.y + (s.h - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Host(hwnd)
    };
    // Bootstrap the same embedded defaults when launched directly with --editor.
    if !config::root().join("layouts").exists() {
        config::load()?;
    }
    let mut context = WebContext::new(Some(config::root().join("EditorWebView")));
    let inbox = Rc::new(RefCell::new(Vec::new()));
    let queue = inbox.clone();
    let hwnd = host.0;
    // WebView2 reports NavigateToString with a synthetic URI. Only allow this first navigation.
    let first_navigation = Cell::new(true);
    let web = WebViewBuilder::new_with_web_context(&mut context)
        .with_navigation_handler(move |_| first_navigation.replace(false))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_devtools(false)
        .with_ipc_handler(move |req| {
            let Ok(r) = serde_json::from_str::<Value>(req.body()) else {
                return;
            };
            if r["op"] == "dirty" {
                DIRTY.set(r["value"] == true);
                return;
            }
            queue.borrow_mut().push(r);
            unsafe {
                PostMessageW(hwnd, REQUEST, 0, 0);
            }
        })
        .with_html(html())
        .build(&host)
        .map_err(|e| format!("无法打开编辑器，请检查 Microsoft Edge WebView2 Runtime。\n{e}"))?;
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
    }
    let _ = web.focus();
    let mut msg = MSG::default();
    loop {
        let code = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if code < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if code == 0 {
            break;
        }
        if msg.message == REQUEST && msg.hwnd == hwnd {
            let messages = std::mem::take(&mut *inbox.borrow_mut());
            for r in messages {
                let result = match request(hwnd, &initial, &r) {
                    Ok(data) => json!({"data":data}),
                    Err(e) => json!({"error":e}),
                };
                let seq = r["seq"].as_u64().unwrap_or_default();
                web.evaluate_script(&format!("window.reply({seq},{result})"))
                    .map_err(|e| e.to_string())?;
            }
        } else {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}
