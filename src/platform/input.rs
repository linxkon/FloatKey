use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::GetForegroundWindow},
};

fn event(code: u16, up: bool) -> INPUT {
    let (vk, scan, extended) = match crate::keyboard::engine::side(code) {
        Some((_, scan, extended)) => (0, scan, extended),
        None => (
            code,
            0,
            matches!(code, VK_PRIOR..=VK_DOWN | VK_INSERT | VK_DELETE),
        ),
    };
    let flags =
        if extended { KEYEVENTF_EXTENDEDKEY } else { 0 } | if up { KEYEVENTF_KEYUP } else { 0 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags | if scan != 0 { KEYEVENTF_SCANCODE } else { 0 },
                ..Default::default()
            },
        },
    }
}

const SEND_FAILED: &str = "发送失败，请检查目标窗口与 FloatKey 的权限级别";

fn transition(code: u16, up: bool) -> bool {
    unsafe { SendInput(1, &event(code, up), size_of::<INPUT>() as i32) == 1 }
}

// Only a successful key-down owns a matching key-up. Keep ownership with the
// press so every cancellation path (including window teardown) releases it.
#[must_use]
pub struct HeldKey {
    code: u16,
    emit: fn(u16, bool) -> bool,
}
impl HeldKey {
    fn start(code: u16, emit: fn(u16, bool) -> bool) -> Result<Self, &'static str> {
        if !emit(code, false) {
            return Err(SEND_FAILED);
        }
        Ok(Self { code, emit })
    }
}

impl Drop for HeldKey {
    fn drop(&mut self) {
        // A voice recorder may have opened its own foreground window by now.
        if !(self.emit)(self.code, true) && !(self.emit)(self.code, true) {
            tracing::error!("释放按键失败，请检查窗口权限，键码 {}", self.code);
        }
    }
}

#[cfg(test)]
thread_local! {
    pub static TRANSITIONS: std::cell::RefCell<Vec<(u16, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn hold(hwnd: HWND, expected: usize, code: u16) -> Result<HeldKey, &'static str> {
    #[cfg(test)]
    if hwnd.is_null() {
        return HeldKey::start(code, |k, up| {
            TRANSITIONS.with_borrow_mut(|events| events.push((k, up)));
            true
        });
    }
    if expected == 0 || expected == hwnd as usize {
        return Err("请先选中输入窗口");
    }
    if unsafe { GetAsyncKeyState(code.into()) } < 0 {
        return Err("该按键已按下，请先松开");
    }
    if unsafe { GetForegroundWindow() } as usize != expected {
        return Err("输入目标已改变");
    }
    HeldKey::start(code, transition)
}

pub fn send(hwnd: HWND, expected: usize, keys: &[u16]) -> Result<(), &'static str> {
    // Never release a modifier the user is physically holding.
    unsafe {
        let target = GetForegroundWindow();
        if target.is_null() || target == hwnd {
            return Err("请先选中输入窗口");
        }
        let keys: Vec<_> = keys
            .iter()
            .copied()
            .filter(|&k| GetAsyncKeyState(k.into()) >= 0)
            .collect();
        if keys.is_empty() {
            return Ok(());
        }
        let batch: Vec<_> = keys
            .iter()
            .map(|&k| event(k, false))
            .chain(keys.iter().rev().map(|&k| event(k, true)))
            .collect();
        let size = size_of::<INPUT>() as i32;
        if GetForegroundWindow() as usize != expected {
            return Err("输入目标已改变");
        }
        let sent = SendInput(batch.len() as u32, batch.as_ptr(), size) as usize;
        if sent != batch.len() {
            let held = sent.min(batch.len() - sent);
            if held > 0 {
                SendInput(held as u32, batch[batch.len() - held..].as_ptr(), size);
            }
            return Err(SEND_FAILED);
        }
        Ok(())
    }
}
fn unicode_events(text: &str) -> Vec<INPUT> {
    text.encode_utf16()
        .flat_map(|unit| {
            [0, KEYEVENTF_KEYUP].map(|flag| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | flag,
                        ..Default::default()
                    },
                },
            })
        })
        .collect()
}
pub fn send_text(hwnd: HWND, expected: usize, text: &str) -> Result<(), &'static str> {
    let events = unicode_events(text);
    unsafe {
        let target = GetForegroundWindow();
        if expected == 0 || target == hwnd || target as usize != expected {
            return Err("请先选中输入窗口");
        }
        let n = SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        ) as usize;
        if n != events.len() {
            if n % 2 == 1 {
                SendInput(1, &events[n], size_of::<INPUT>() as i32);
            }
            return Err("文本发送不完整，请检查输入窗口");
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_down_never_releases() {
        assert!(
            HeldKey::start(VK_RCONTROL, |_, up| {
                assert!(!up);
                false
            })
            .is_err()
        );
    }
    #[test]
    fn unicode_pairs() {
        let events = unicode_events("中🦀");
        assert_eq!(events.len(), 6);
        for (pair, u) in events.as_chunks::<2>().0.iter().zip("中🦀".encode_utf16()) {
            unsafe {
                assert_eq!(pair[0].Anonymous.ki.wScan, u);
                assert_eq!(pair[1].Anonymous.ki.wScan, u);
                assert_eq!(
                    pair[1].Anonymous.ki.dwFlags,
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                );
            }
        }
    }
    #[test]
    fn sided_events() {
        for (code, scan, extended) in [
            (VK_LCONTROL, 29, false),
            (VK_RCONTROL, 29, true),
            (VK_LMENU, 56, false),
            (VK_RMENU, 56, true),
            (VK_LSHIFT, 42, false),
            (VK_RSHIFT, 54, false),
            (VK_LWIN, 91, true),
            (VK_RWIN, 92, true),
        ] {
            for up in [false, true] {
                let ki = unsafe { event(code, up).Anonymous.ki };
                assert_eq!((ki.wVk, ki.wScan), (0, scan));
                assert_ne!(ki.dwFlags & KEYEVENTF_SCANCODE, 0);
                assert_eq!(ki.dwFlags & KEYEVENTF_EXTENDEDKEY != 0, extended);
                assert_eq!(ki.dwFlags & KEYEVENTF_KEYUP != 0, up);
            }
        }
    }
    #[test]
    fn flags() {
        unsafe {
            assert_eq!(
                event(VK_UP, true).Anonymous.ki.dwFlags,
                KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
            );
            assert_eq!(event(VK_A, false).Anonymous.ki.dwFlags, 0)
        }
    }
}
