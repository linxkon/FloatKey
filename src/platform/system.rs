use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{Registry::*, Threading::*},
    UI::WindowsAndMessaging::*,
};
const RUN: *const u16 = windows_sys::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: *const u16 = windows_sys::w!("FloatKey");
pub fn startup() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    }
}
pub fn set_startup(on: bool) -> std::io::Result<()> {
    let path = std::env::current_exe()?;
    let cmd: Vec<u16> = std::iter::once(34)
        .chain(path.as_os_str().encode_wide())
        .chain([34, 0])
        .collect();
    let result = unsafe {
        if on {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(result as i32))
    }
}
pub const RELOAD: u32 = WM_APP + 183;
pub fn watch(hwnd: HWND) {
    let dir: Vec<u16> = crate::config::root()
        .join("layouts")
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let window = hwnd as usize;
    std::thread::spawn(move || unsafe {
        let mut initial = true;
        loop {
            let handle = FindFirstChangeNotificationW(
                dir.as_ptr(),
                0,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_SIZE,
            );
            if handle == INVALID_HANDLE_VALUE {
                initial = false;
                std::thread::sleep(std::time::Duration::from_secs(2));
                continue;
            }
            if !initial {
                PostMessageW(window as HWND, RELOAD, 0, 0);
            }
            initial = false;
            while WaitForSingleObject(handle, INFINITE) == WAIT_OBJECT_0 {
                if FindNextChangeNotification(handle) == 0 {
                    break;
                }
                if PostMessageW(window as HWND, RELOAD, 0, 0) == 0 {
                    break;
                }
            }
            FindCloseChangeNotification(handle);
        }
    });
}
