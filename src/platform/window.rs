use super::system;
use crate::config::Shortcut;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::*},
    UI::{
        Input::{KeyboardAndMouse::*, Pointer::*},
        Shell::*,
        WindowsAndMessaging::*,
    },
};
pub fn testing() -> bool {
    std::env::var_os("FLOATKEY_TEST").is_some()
}
pub fn title() -> *const u16 {
    if testing() {
        windows_sys::w!("FloatKey.Test")
    } else {
        windows_sys::w!("FloatKey")
    }
}
const CLASS: *const u16 = windows_sys::w!("FloatKey.P0");
const SHOW: u32 = WM_APP + 178;
pub struct Instance(HANDLE);
impl Instance {
    pub fn acquire() -> Option<Self> {
        unsafe {
            let handle = windows_sys::Win32::System::Threading::CreateMutexW(
                std::ptr::null(),
                0,
                if testing() {
                    windows_sys::w!("Local\\FloatKey.Test")
                } else {
                    windows_sys::w!("Local\\FloatKey.Desktop.1")
                },
            );
            if !handle.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                let hwnd = FindWindowW(CLASS, title());
                if !hwnd.is_null() {
                    PostMessageW(hwnd, SHOW, 0, 0);
                } else if !testing() {
                    MessageBoxW(
                        null_mut(),
                        windows_sys::w!("请先从托盘退出已运行的旧版 FloatKey，再打开新版。"),
                        title(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                return None;
            }
            Some(Self(handle))
        }
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

const TRAY: u32 = WM_APP + 177;

#[derive(Clone, Copy, Debug, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
impl Point {
    pub fn distance(self, b: Self) -> f32 {
        ((self.x - b.x) as f32).hypot((self.y - b.y) as f32)
    }
}
pub enum Event {
    Show,
    UseLayout(String),
    Toggle,
    Settings,
    Display,
    RestoreTray,
    Reload,
    Exit,
    Tick,
    Cancel,
    Pause,
    Resume,
    Lost(u32),
    Down(u32, Point),
    Up(u32, Point),
    Move(u32, Point),
}
thread_local! {
 static LAST_DIRECT:std::cell::Cell<Option<i32>>=const{std::cell::Cell::new(None)};
 static QUEUE:RefCell<Vec<Event>>=const{RefCell::new(Vec::new())};
 static TASKBAR:u32=unsafe{RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"))};
}
pub fn drain() -> Vec<Event> {
    QUEUE.with_borrow_mut(std::mem::take)
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        let event = match msg {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
            WM_POINTERACTIVATE => return PA_NOACTIVATE as isize,
            WM_CLOSE => Event::Exit,
            WM_QUERYENDSESSION => return 1,
            WM_ENDSESSION if w != 0 => Event::Exit,
            WM_TIMER => Event::Tick,
            WM_WTSSESSION_CHANGE => match w as u32 {
                WTS_REMOTE_DISCONNECT | WTS_CONSOLE_DISCONNECT | WTS_SESSION_LOCK => Event::Pause,
                WTS_REMOTE_CONNECT | WTS_CONSOLE_CONNECT | WTS_SESSION_UNLOCK => Event::Resume,
                _ => return 0,
            },
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => Event::Display,
            WM_COPYDATA if l != 0 => {
                let data = &*(l as *const windows_sys::Win32::System::DataExchange::COPYDATASTRUCT);
                if data.dwData != 0x464b04
                    || data.lpData.is_null()
                    || !(1..=1024).contains(&data.cbData)
                {
                    return 0;
                }
                let Ok(id) = std::str::from_utf8(std::slice::from_raw_parts(
                    data.lpData.cast(),
                    data.cbData as usize,
                )) else {
                    return 0;
                };
                QUEUE.with_borrow_mut(|q| q.push(Event::UseLayout(id.to_owned())));
                PostMessageW(hwnd, WM_NULL, 0, 0);
                return 1;
            }
            SHOW => Event::Show,
            WM_HOTKEY if w == 1 || w == 2 => Event::Toggle,
            TRAY if l as u32 == WM_LBUTTONUP => Event::Toggle,
            TRAY if l as u32 == WM_RBUTTONUP => Event::Settings,
            system::RELOAD => Event::Reload,
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
                let id = w as u32 & 0xffff;
                let mut info = POINTER_INFO::default();
                if GetPointerInfo(id, &mut info) == 0 {
                    if msg == WM_POINTERUP {
                        QUEUE.with_borrow_mut(|q| q.push(Event::Lost(id)));
                    }
                    return DefWindowProcW(hwnd, msg, w, l);
                }
                if info.pointerType == PT_MOUSE {
                    return DefWindowProcW(hwnd, msg, w, l);
                }
                LAST_DIRECT.set(Some(GetMessageTime()));
                let p = Point {
                    x: info.ptPixelLocation.x,
                    y: info.ptPixelLocation.y,
                };
                if info.pointerFlags & POINTER_FLAG_CANCELED != 0 {
                    Event::Cancel
                } else {
                    match msg {
                        WM_POINTERDOWN => Event::Down(id, p),
                        WM_POINTERUP => Event::Up(id, p),
                        _ => Event::Move(id, p),
                    }
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_RBUTTONUP => {
                // Skip mouse events promoted from direct touch or pen input.
                // Some RDP clients deliver only promoted mouse events. Keep those.
                if GetMessageExtraInfo() as u32 & 0xffffff00 == 0xff515700
                    && LAST_DIRECT
                        .get()
                        .is_some_and(|t| (0..80).contains(&GetMessageTime().wrapping_sub(t)))
                {
                    return 0;
                }
                let mut r = RECT::default();
                GetWindowRect(hwnd, &mut r);
                let p = Point {
                    x: r.left + l as i16 as i32,
                    y: r.top + (l >> 16) as i16 as i32,
                };
                match msg {
                    WM_LBUTTONDOWN => {
                        SetCapture(hwnd);
                        Event::Down(0, p)
                    }
                    WM_LBUTTONUP => Event::Up(0, p),
                    WM_RBUTTONUP => Event::Settings,
                    _ => Event::Move(0, p),
                }
            }
            WM_CANCELMODE => Event::Cancel,
            WM_CAPTURECHANGED => Event::Lost(0),
            WM_POINTERCAPTURECHANGED => Event::Lost(w as u32 & 0xffff),
            _ if msg >= 0xc000 && TASKBAR.with(|id| *id == msg) => Event::RestoreTray,
            _ => return DefWindowProcW(hwnd, msg, w, l),
        };
        QUEUE.with_borrow_mut(|q| q.push(event));
        // ReleaseCapture can synchronously dispatch WM_CAPTURECHANGED.
        // Handle the normal up first, and cancel any other capture loss.
        if msg == WM_LBUTTONUP {
            ReleaseCapture();
        }
        if InSendMessage() != 0 {
            PostMessageW(hwnd, WM_NULL, 0, 0);
        }
        0
    }
}
pub struct Window {
    pub hwnd: HWND,
    hotkey: usize,
    icon: HICON,
}
impl Window {
    #[cfg(test)]
    pub fn stub() -> Self {
        Self {
            hwnd: null_mut(),
            hotkey: 0,
            icon: null_mut(),
        }
    }

    pub fn new() -> std::io::Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                title(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
                tracing::warn!("WTS notification unavailable");
            }
            TASKBAR.with(|_| ());
            let hotkey = 0;
            let mut pixels = [0u32; 32 * 32];
            for (i, pixel) in pixels.iter_mut().enumerate() {
                let (x, y) = (i % 32, i / 32);
                *pixel = if (7..25).contains(&y)
                    && (7..25).contains(&x)
                    && ((y < 17 && y % 6 != 0 && x % 6 != 0) || (20..24).contains(&y))
                {
                    0xff12212b
                } else {
                    0xff62e4bf
                };
            }
            let icon = CreateIcon(
                null_mut(),
                32,
                32,
                1,
                32,
                [0u8; 128].as_ptr(),
                pixels.as_ptr().cast(),
            );
            let this = Self { hwnd, hotkey, icon };
            if !testing() {
                this.tray(NIM_ADD);
            }
            Ok(this)
        }
    }
    pub fn tray(&self, op: u32) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        for (dst, c) in data
            .szTip
            .iter_mut()
            .zip("FloatKey · 左键切换 / 右键设置".encode_utf16())
        {
            *dst = c;
        }
        unsafe {
            Shell_NotifyIconW(op, &data);
        }
    }

    pub fn bind(&mut self, key: Shortcut) -> bool {
        unsafe {
            let id = if self.hotkey == 1 { 2 } else { 1 };
            if RegisterHotKey(
                self.hwnd,
                id as i32,
                key.mask | MOD_NOREPEAT,
                key.key as u32,
            ) == 0
            {
                return false;
            }
            if self.hotkey != 0 {
                UnregisterHotKey(self.hwnd, self.hotkey as i32);
            }
            self.hotkey = id;
            true
        }
    }
    pub fn timer(&self, delay: Option<std::time::Duration>) {
        unsafe {
            KillTimer(self.hwnd, 1);
            if let Some(d) = delay {
                SetTimer(self.hwnd, 1, d.as_millis().clamp(10, 60000) as u32, None);
            }
        }
    }
    pub fn show(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    pub fn slide(&self, x: i32, y: i32) {
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        self.tray(NIM_DELETE);
        unsafe {
            if self.hotkey != 0 {
                UnregisterHotKey(self.hwnd, self.hotkey as i32);
            }
            WTSUnRegisterSessionNotification(self.hwnd);
            DestroyIcon(self.icon);
            DestroyWindow(self.hwnd);
        }
    }
}

pub fn activate(id: &str) -> bool {
    unsafe {
        use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
        let hwnd = FindWindowW(CLASS, title());
        if hwnd.is_null() {
            return false;
        }
        let data = COPYDATASTRUCT {
            dwData: 0x464b04,
            cbData: id.len() as u32,
            lpData: id.as_ptr().cast_mut().cast(),
        };
        let mut result = 0;
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            0,
            (&data as *const COPYDATASTRUCT) as isize,
            SMTO_ABORTIFHUNG,
            800,
            &mut result,
        ) != 0
            && result == 1
    }
}
