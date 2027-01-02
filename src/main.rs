#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod config;
mod editor;
mod keyboard;
mod platform;
mod ui;

fn main() {
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let home = config::root();
    let _ = std::fs::create_dir_all(&home);
    if let Ok(log) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(home.join("floatkey.log"))
    {
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .with_writer(std::sync::Mutex::new(log))
            .init();
    }
    let result = if std::env::args().nth(1).as_deref() == Some("--editor") {
        editor::run(std::env::args().nth(2).unwrap_or_else(|| "codex".into()))
    } else {
        let Some(_instance) = platform::window::Instance::acquire() else {
            return;
        };
        app::run().map_err(|e| e.to_string())
    };
    if let Err(e) = result {
        tracing::error!("{e}");
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let message: Vec<u16> = format!("FloatKey 遇到错误\n{e}\0").encode_utf16().collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                windows_sys::w!("FloatKey"),
                MB_ICONERROR | MB_OK,
            );
        }
    }
}
