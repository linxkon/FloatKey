//! Requires an unlocked interactive Windows desktop. Uses only a temporary EDIT control as the input target.
use std::{
    fs,
    path::PathBuf,
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        UI::{HiDpi::*, Input::KeyboardAndMouse::VK_F6, WindowsAndMessaging::*},
    },
    w,
};

struct Session {
    child: Child,
    dir: PathBuf,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}
#[track_caller]
fn wait_until(mut predicate: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !predicate() {
        assert!(
            Instant::now() < until,
            "FloatKey did not reach expected state"
        );
        sleep(Duration::from_millis(20));
    }
}
fn dimensions(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    (r.right, r.bottom)
}
fn click(hwnd: HWND) {
    let (w, h) = dimensions(hwnd);
    let point = (((h * 3 / 4) << 16) | (w / 2)) as isize;
    // Deliver cursor and button messages together without moving the physical mouse.
    unsafe {
        for (msg, down) in [(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
            PostMessageW(hwnd, WM_MOUSEMOVE, 0, point + down as isize);
            PostMessageW(hwnd, msg, down, point);
        }
    }
}
#[test]
#[ignore = "requires an interactive Windows desktop with the test instance closed"]
fn desktop_input() {
    exercise(true)
}
#[test]
#[ignore = "opens a temporary floating window"]
fn desktop_window() {
    exercise(false)
}
fn exercise(with_input: bool) {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let find = || FindWindowW(std::ptr::null(), w!("FloatKey.Test"));
        assert!(find().is_null(), "Another desktop test is running");
        let dir = std::env::temp_dir().join(format!(
            "floatkey-smoke-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        fs::create_dir(&dir).unwrap();
        let layouts = dir.join("layouts");
        fs::create_dir(&layouts).unwrap();
        let file = layouts.join("test.json");
        // On tall portrait screens even the minimum height ratio can hit the
        // one-row height cap. Vary the row count to make reloads observable.
        let row = r#"[{"label":"Hide","action":"hide"}]"#;
        let compact =
            format!(r#"{{"name":"Test","width":0.6,"height":0.08,"opacity":1,"rows":[{row}]}}"#);
        let layout = format!(
            r#"{{"name":"Test","width":0.6,"height":0.4,"opacity":1,"rows":[{row},{row}]}}"#
        );
        fs::write(&file, &layout).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_floatkey"))
            .env("FLOATKEY_HOME", &dir)
            .env("FLOATKEY_TEST", "1")
            .spawn()
            .unwrap();
        let mut session = Session { child, dir };
        let before = GetForegroundWindow();
        wait_until(|| !find().is_null() && IsWindowVisible(find()) != 0);
        let hwnd = find();
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        assert_eq!(pid, session.child.id());
        sleep(Duration::from_millis(300));
        assert_eq!(GetForegroundWindow(), before);
        let expected = WS_EX_NOREDIRECTIONBITMAP;
        let mask = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        assert_eq!(
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & expected,
            expected
        );
        assert_eq!(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & mask, mask);
        assert_eq!(
            SendMessageW(hwnd, WM_MOUSEACTIVATE, 0, 0),
            MA_NOACTIVATE as isize
        );
        let initial = dimensions(hwnd);
        if GetSystemMetrics(SM_CYSCREEN) > GetSystemMetrics(SM_CXSCREEN) {
            let mut work = RECT::default();
            assert_ne!(
                SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0),
                0
            );
            assert_eq!(initial.0, work.right - work.left);
        }
        click(hwnd);
        wait_until(|| dimensions(hwnd).0 < initial.0);
        let ball = dimensions(hwnd);
        // Long press on the ball opens settings. Right-click is also supported.
        let center = (((ball.1 / 2) << 16) | (ball.0 / 2)) as isize;
        PostMessageW(hwnd, WM_LBUTTONDOWN, 1, center);
        wait_until(|| dimensions(hwnd).1 > ball.1);
        PostMessageW(hwnd, WM_LBUTTONUP, 0, center);
        PostMessageW(hwnd, WM_HOTKEY, 1, 0);
        wait_until(|| dimensions(hwnd) == ball);
        PostMessageW(hwnd, WM_HOTKEY, 1, 0);
        wait_until(|| dimensions(hwnd) == initial);
        fs::write(
            &file,
            compact.replace(r#""action":"hide""#, r#""key":"F6""#),
        )
        .unwrap();
        wait_until(|| dimensions(hwnd).1 < initial.1);
        sleep(Duration::from_millis(200));
        if !with_input {
            // Use a local hide action. This branch never injects input into Windows.
            fs::write(&file, &layout).unwrap();
            wait_until(|| dimensions(hwnd) == initial);
            PostMessageW(
                hwnd,
                WM_WTSSESSION_CHANGE,
                WTS_REMOTE_DISCONNECT as usize,
                0,
            );
            PostMessageW(hwnd, WM_DISPLAYCHANGE, 0, 0);
            click(hwnd);
            sleep(Duration::from_millis(300));
            assert_eq!(dimensions(hwnd), initial);
            PostMessageW(hwnd, WM_WTSSESSION_CHANGE, WTS_REMOTE_CONNECT as usize, 0);
            sleep(Duration::from_millis(400));
            assert_eq!(
                dimensions(hwnd),
                initial,
                "keyboard size after RDP reconnect"
            );
            click(hwnd);
            wait_until(|| dimensions(hwnd) == ball);
            assert_eq!(
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & expected,
                expected
            );
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            wait_until(|| session.child.try_wait().unwrap().is_some());
            let saved = fs::read(session.dir.join("settings.json")).unwrap();
            let settings: serde_json::Value = serde_json::from_slice(&saved).unwrap();
            assert!(settings.get("renderer").is_none());
            assert!(!settings["profiles"].as_object().unwrap().is_empty());
            return;
        }
        let null = std::ptr::null_mut();
        let edit = CreateWindowExW(
            0,
            w!("EDIT"),
            w!(""),
            WS_VISIBLE | WS_OVERLAPPEDWINDOW,
            30,
            30,
            240,
            100,
            null,
            null,
            null,
            null,
        );
        assert!(!edit.is_null());
        SetForegroundWindow(edit);
        sleep(Duration::from_millis(100));
        assert_eq!(
            GetForegroundWindow(),
            edit,
            "Test control could not obtain focus, no keys sent"
        );
        click(hwnd);
        let mut down = false;
        let mut up = false;
        wait_until(|| {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null, 0, 0, PM_REMOVE) != 0 {
                if msg.hwnd == edit && msg.wParam == VK_F6 as usize {
                    down |= msg.message == WM_KEYDOWN;
                    up |= msg.message == WM_KEYUP;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            down && up
        });
        assert_eq!(GetForegroundWindow(), edit);
        // Use a navigation key in the temporary edit to exercise repeat and cancellation.
        let arrows = layout.replace(r#""action":"hide""#, r#""key":"Right""#);
        fs::write(&file, &arrows).unwrap();
        wait_until(|| dimensions(hwnd) == initial);
        let key = (((initial.1 * 3 / 4) << 16) | (initial.0 / 2)) as isize;
        let messages = || {
            let mut n = 0;
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null, 0, 0, PM_REMOVE) != 0 {
                if msg.hwnd == edit && msg.message == WM_KEYDOWN && msg.wParam == 0x27 {
                    n += 1;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            n
        };
        assert_eq!(GetForegroundWindow(), edit);
        PostMessageW(hwnd, WM_LBUTTONDOWN, 1, key);
        PostMessageW(hwnd, WM_MOUSEMOVE, 1, 1);
        PostMessageW(hwnd, WM_LBUTTONUP, 0, key);
        sleep(Duration::from_millis(90));
        assert_eq!(messages(), 0, "sliding out must cancel even after re-entry");
        assert_eq!(GetForegroundWindow(), edit);
        PostMessageW(hwnd, WM_LBUTTONDOWN, 1, key);
        sleep(Duration::from_millis(680));
        PostMessageW(hwnd, WM_LBUTTONUP, 0, key);
        sleep(Duration::from_millis(70));
        assert!(
            messages() >= 2,
            "repeat must deliver multiple navigation events"
        );
        sleep(Duration::from_millis(150));
        assert_eq!(messages(), 0, "release stops repeat");
        PostMessageW(
            hwnd,
            WM_WTSSESSION_CHANGE,
            WTS_REMOTE_DISCONNECT as usize,
            0,
        );
        click(hwnd);
        sleep(Duration::from_millis(120));
        assert_eq!(messages(), 0, "ignore input while disconnected");
        PostMessageW(hwnd, WM_WTSSESSION_CHANGE, WTS_REMOTE_CONNECT as usize, 0);
        sleep(Duration::from_millis(400));
        assert_eq!(GetForegroundWindow(), edit);
        click(hwnd);
        sleep(Duration::from_millis(100));
        assert_eq!(messages(), 1, "resume after reconnect notification");
        // Verify a text key without putting test data on the clipboard.
        let text = compact.replace(
            r#""action":"hide""#,
            r##""text":"你好🦀","color":"#77cc99""##,
        );
        fs::write(&file, text).unwrap();
        wait_until(|| dimensions(hwnd).1 < initial.1);
        assert_eq!(GetForegroundWindow(), edit);
        click(hwnd);
        wait_until(|| {
            messages();
            let mut buf = [0u16; 16];
            let len = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..len as usize]) == "你好🦀"
        });
        assert_eq!(GetForegroundWindow(), edit);
        // WM_KEY* uses a shared virtual key for each pair. The scan code
        // and extended bit in lParam must distinguish both make and break.
        for (i, (name, vk, scan)) in [
            ("LCtrl", 0x11, 0x01d),
            ("RCtrl", 0x11, 0x11d),
            ("LAlt", 0x12, 0x038),
            ("RAlt", 0x12, 0x138),
            ("LShift", 0x10, 0x02a),
            ("RShift", 0x10, 0x036),
        ]
        .into_iter()
        .enumerate()
        {
            let base = if i % 2 == 0 { &layout } else { &compact };
            let sided = base.replace(r#""action":"hide""#, &format!(r#""key":"{name}""#));
            fs::write(&file, sided).unwrap();
            wait_until(|| (dimensions(hwnd).1 == initial.1) == (i % 2 == 0));
            assert_eq!(GetForegroundWindow(), edit);
            click(hwnd);
            let mut received = vec![];
            wait_until(|| {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null, 0, 0, PM_REMOVE) != 0 {
                    if msg.hwnd == edit
                        && msg.wParam == vk
                        && matches!(
                            msg.message,
                            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP
                        )
                    {
                        received.push((
                            (msg.lParam >> 16) & 0x1ff,
                            matches!(msg.message, WM_KEYUP | WM_SYSKEYUP),
                        ));
                    } else {
                        DispatchMessageW(&msg);
                    }
                }
                received.len() >= 2
            });
            assert_eq!(received, [(scan, false), (scan, true)], "{name}");
        }
        // Verify text followed by a separate Enter in the temporary EDIT control.
        let sequence = layout.replace(
            r#""action":"hide""#,
            r#""sequence":[{"text":"/model"},{"delay":200},{"key":"Enter"}]"#,
        );
        fs::write(&file, sequence).unwrap();
        wait_until(|| dimensions(hwnd) == initial);
        SetWindowTextW(edit, w!(""));
        assert_eq!(GetForegroundWindow(), edit);
        let start = Instant::now();
        click(hwnd);
        let mut confirmed = false;
        wait_until(|| {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null, 0, 0, PM_REMOVE) != 0 {
                if msg.hwnd == edit && msg.message == WM_KEYDOWN && msg.wParam == 13 {
                    let mut buf = [0u16; 16];
                    let len = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
                    assert_eq!(String::from_utf16_lossy(&buf[..len as usize]), "/model");
                    assert!(start.elapsed() >= Duration::from_millis(190));
                    confirmed = true;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            confirmed
        });
        DestroyWindow(edit);
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
        wait_until(|| session.child.try_wait().unwrap().is_some());
    }
}
