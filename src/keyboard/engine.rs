use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

// Set 1 make codes. The right Ctrl/Alt and both Windows keys have an E0 prefix.
pub const SIDES: [(&str, u16, u16, bool); 8] = [
    ("LCtrl", VK_LCONTROL, 0x1d, false),
    ("RCtrl", VK_RCONTROL, 0x1d, true),
    ("LAlt", VK_LMENU, 0x38, false),
    ("RAlt", VK_RMENU, 0x38, true),
    ("LShift", VK_LSHIFT, 0x2a, false),
    ("RShift", VK_RSHIFT, 0x36, false),
    ("LWin", VK_LWIN, 0x5b, true),
    ("RWin", VK_RWIN, 0x5c, true),
];
pub fn side(code: u16) -> Option<(&'static str, u16, bool)> {
    SIDES.iter().find(|v| v.1 == code).map(|v| (v.0, v.2, v.3))
}
pub fn family(code: u16) -> u16 {
    match code {
        VK_LCONTROL | VK_RCONTROL => VK_CONTROL,
        VK_LMENU | VK_RMENU => VK_MENU,
        VK_LSHIFT | VK_RSHIFT => VK_SHIFT,
        _ => code,
    }
}
pub fn vk(name: &str) -> Option<u16> {
    if let Some(item) = SIDES.iter().find(|v| v.0.eq_ignore_ascii_case(name)) {
        return Some(item.1);
    }
    let s = name.to_ascii_uppercase();
    Some(match s.as_str() {
        "CTRL" => VK_CONTROL,
        "ALT" => VK_MENU,
        "SHIFT" => VK_SHIFT,
        "WIN" => VK_LWIN,
        "ESC" | "ESCAPE" => VK_ESCAPE,
        "TAB" => VK_TAB,
        "SPACE" => VK_SPACE,
        "ENTER" => VK_RETURN,
        "BACKSPACE" => VK_BACK,
        "DELETE" => VK_DELETE,
        "INSERT" => VK_INSERT,
        "CAPSLOCK" => VK_CAPITAL,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "PAGEUP" => VK_PRIOR,
        "PAGEDOWN" => VK_NEXT,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "-" => VK_OEM_MINUS,
        "=" => VK_OEM_PLUS,
        "," => VK_OEM_COMMA,
        "." => VK_OEM_PERIOD,
        ";" => VK_OEM_1,
        "/" => VK_OEM_2,
        "`" => VK_OEM_3,
        "[" => VK_OEM_4,
        "\\" => VK_OEM_5,
        "]" => VK_OEM_6,
        "'" => VK_OEM_7,
        _ if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.as_bytes()[0] as u16,
        _ => {
            VK_F1
                + s.strip_prefix('F')?
                    .parse::<u16>()
                    .ok()
                    .filter(|v| (1..=24).contains(v))?
                - 1
        }
    })
}

pub fn modifier(code: u16) -> bool {
    matches!(code, VK_CONTROL | VK_MENU | VK_SHIFT) || side(code).is_some()
}

pub fn chord(mods: &[u16], keys: &[u16]) -> Vec<u16> {
    let mut unique = Vec::new();
    for &key in mods.iter().chain(keys) {
        // An explicit side takes precedence over a generic modifier already in the chord.
        let group = family(key);
        if group != key {
            if let Some(slot) = unique.iter_mut().find(|v| **v == group) {
                *slot = key;
                continue;
            }
        } else if unique.iter().any(|&v| family(v) == key) {
            continue;
        }
        if !unique.contains(&key) {
            unique.push(key);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sides() {
        for (name, code, _, _) in SIDES {
            assert_eq!(vk(&name.to_lowercase()), Some(code));
            assert!(modifier(code));
        }
        assert_eq!(
            chord(&[VK_CONTROL], &[VK_RCONTROL, VK_K]),
            [VK_RCONTROL, VK_K]
        );
        assert_eq!(
            chord(&[VK_RCONTROL], &[VK_CONTROL, VK_K]),
            [VK_RCONTROL, VK_K]
        );
        assert_eq!(chord(&[VK_LMENU], &[VK_RMENU]), [VK_LMENU, VK_RMENU]);
    }
    #[test]
    fn mappings() {
        assert_eq!(vk("f12"), Some(VK_F12));
        assert_eq!(vk("F25"), None);
        assert_eq!(
            chord(&[VK_CONTROL], &[VK_CONTROL, VK_C]),
            [VK_CONTROL, VK_C]
        );
    }
}
