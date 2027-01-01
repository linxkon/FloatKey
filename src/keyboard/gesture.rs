use crate::{
    keyboard::{engine, layout::Action},
    platform::{display::Bounds, window::Point},
    ui::Hit,
};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
#[derive(Default)]
pub struct Modifiers {
    pub active: Vec<u16>,
    pub locked: Vec<u16>,
    last: Option<(u16, Instant)>,
}
impl Modifiers {
    pub fn tap(&mut self, key: u16, lock: bool, now: Instant) {
        if self.active.contains(&key) {
            if lock
                && !self.locked.contains(&key)
                && self.last.is_some_and(|(k, t)| {
                    k == key && now.duration_since(t) < Duration::from_millis(360)
                })
            {
                self.locked.push(key);
            } else {
                self.active.retain(|&k| k != key);
                self.locked.retain(|&k| k != key);
            }
            self.last = None;
        } else {
            // Generic and explicit versions of the same key should not both light up.
            let conflicts = |k: &u16| {
                engine::family(*k) == engine::family(key)
                    && (engine::family(key) == key || engine::family(*k) == *k)
            };
            self.active.retain(|k| !conflicts(k));
            self.locked.retain(|k| !conflicts(k));
            self.active.push(key);
            self.last = Some((key, now));
        }
    }
    pub fn consume(&mut self) {
        self.active.clone_from(&self.locked);
        self.last = None;
    }
    pub fn caption(&self) -> String {
        self.active
            .iter()
            .map(|k| {
                let s = match *k {
                    VK_SHIFT => "Shift",
                    VK_CONTROL => "Ctrl",
                    VK_MENU => "Alt",
                    _ => engine::side(*k).map_or("Win", |v| v.0),
                };
                if self.locked.contains(k) {
                    format!("{s} •")
                } else {
                    s.into()
                }
            })
            .collect::<Vec<_>>()
            .join(" + ")
    }
}
pub struct Press {
    pub index: usize,
    pub hit: Hit,
    pub id: u32,
    pub origin: Point,
    pub pos: Point,
    pub bounds: Bounds,
    pub start: Instant,
    pub held: Option<crate::platform::input::HeldKey>,
    pub repeat: Option<Instant>,
    pub repeated: bool,
    pub cancel: bool,
    pub steps: i32,
    pub target: usize,
    pub monitor_mouse: bool,
    pub dragging: bool,
}
pub fn single(hit: &Hit) -> Option<u16> {
    match hit {
        Hit::Key(Action::Keys(v)) if v.len() == 1 => Some(v[0]),
        _ => None,
    }
}
pub fn repeats(hit: &Hit) -> bool {
    matches!(
        single(hit),
        Some(VK_BACK | VK_DELETE | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN)
    )
}
pub fn swipe(dx: i32, dy: i32, limit: i32, ball: bool) -> Option<usize> {
    if dy.abs() >= limit && dy.abs() > dx.abs() {
        if ball {
            Some(if dy < 0 { 0 } else { 1 })
        } else if dy > 0 {
            Some(5)
        } else {
            None
        }
    } else if !ball && dx.abs() >= limit {
        Some(if dx < 0 { 3 } else { 4 })
    } else {
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locks() {
        let mut m = Modifiers::default();
        let t = Instant::now();
        m.tap(VK_CONTROL, true, t);
        m.tap(VK_CONTROL, true, t + Duration::from_millis(120));
        m.tap(VK_SHIFT, true, t + Duration::from_millis(200));
        m.consume();
        assert_eq!(m.active, [VK_CONTROL]);
        m.tap(VK_CONTROL, true, t + Duration::from_secs(1));
        assert!(m.active.is_empty());
    }
    #[test]
    fn sided_lock() {
        let mut m = Modifiers::default();
        let t = Instant::now();
        for key in [VK_RCONTROL, VK_RCONTROL, VK_LCONTROL] {
            m.tap(key, true, t)
        }
        assert_eq!(m.caption(), "RCtrl • + LCtrl");
        m.consume();
        assert_eq!(m.active, [VK_RCONTROL]);
        m.tap(VK_CONTROL, true, t);
        assert_eq!(m.active, [VK_CONTROL]);
        assert!(m.locked.is_empty());
    }
    #[test]
    fn gestures() {
        assert_eq!(swipe(0, -36, 36, true), Some(0));
        assert_eq!(swipe(-50, 20, 36, false), Some(3));
        assert_eq!(swipe(15, 15, 36, false), None);
        assert!(!repeats(&Hit::Key(Action::Keys(vec![VK_CONTROL, VK_BACK]))));
    }
}
