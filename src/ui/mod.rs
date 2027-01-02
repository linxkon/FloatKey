pub mod gpu;
mod paint;
pub mod settings;
mod text;
use crate::{
    app::{App, Mode},
    config::Config,
    keyboard::layout::Action,
    platform::display::Bounds,
};
use settings::Setting;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
#[derive(Clone, Debug)]
pub enum Hit {
    Grip,
    Title,
    Ball,
    Key(Action),
    Option(Setting, i32),
    None,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(self, n: i32) -> Self {
        Self {
            x: self.x + n,
            y: self.y + n,
            w: (self.w - 2 * n).max(1),
            h: (self.h - 2 * n).max(1),
        }
    }
    pub fn cut(self, left: f32, right: f32) -> Self {
        let x = (self.w as f32 * left).round() as i32;
        Self {
            x: self.x + x,
            w: ((self.w as f32 * right).round() as i32 - x).max(1),
            ..self
        }
    }
}
struct Palette {
    bg: u32,
    panel: u32,
    text: u32,
    hint: u32,
    accent: u32,
    on_accent: u32,
    tint: u32,
    alert: u32,
}
impl Palette {
    fn new(c: &Config) -> Self {
        if c.light {
            Self {
                bg: 0xeff3fa,
                panel: 0xffffff,
                text: 0x182638,
                hint: 0x52647c,
                accent: [0x007763, 0x235ac3, 0x7545ba, 0xaa4a18][c.accent],
                on_accent: 0xffffff,
                tint: 0xe1e8f2,
                alert: 0xb6353b,
            }
        } else {
            Self {
                bg: 0x101826,
                panel: 0x29374d,
                text: 0xeff4ff,
                hint: 0xa8bad5,
                accent: [0x62e6bf, 0x83bbff, 0xc1a4ff, 0xffb974][c.accent],
                on_accent: 0x101827,
                tint: 0x1b2a3b,
                alert: 0xff9494,
            }
        }
    }
}
#[derive(Clone, Copy)]
pub enum Tone {
    Flat,
    Hint,
    Panel,
    Tint,
    Accent,
    Alert,
    Title,
    Ball,
    Custom(u32),
}
pub struct Item {
    pub area: Area,
    pub text: String,
    pub tone: Tone,
    pub font: i32,
    pub bold: bool,
    pub hit: Hit,
}
impl Item {
    pub(super) fn is_toolbar_button(&self) -> bool {
        matches!(self.tone, Tone::Flat) && matches!(self.hit, Hit::Key(_) | Hit::Option(..))
    }

    pub fn new(area: Area, text: impl Into<String>, tone: Tone, font: i32, hit: Hit) -> Self {
        Self {
            area,
            text: text.into(),
            tone,
            font,
            bold: matches!(tone, Tone::Accent | Tone::Title | Tone::Ball),
            hit,
        }
    }
}
pub fn items(app: &App, b: Bounds) -> Vec<Item> {
    let mut items = layout_items(app, b);
    for item in &mut items {
        item.font = (item.font * app.cfg.font_percent + 50) / 100;
    }
    items
}
fn layout_items(app: &App, b: Bounds) -> Vec<Item> {
    let d = app.screen.factor();
    let px = |v: f32| (v * d).round() as i32;
    let r = Area {
        x: 0,
        y: 0,
        w: b.w,
        h: b.h,
    };
    if app.mode == Mode::Settings {
        return settings::items(app, r, d);
    }
    let l = app.layout();
    if app.mode == Mode::Ball {
        return vec![Item::new(
            r.inset(px(2.)),
            &l.name,
            Tone::Ball,
            px(14.),
            Hit::Ball,
        )];
    }
    let mut v = Vec::new();
    let bar = Area {
        h: b.toolbar_h,
        ..r
    };
    let side = (px(80.).min(b.w / 5)) as f32 / b.w as f32;
    v.push(Item::new(
        bar.cut(0., side),
        "⋮⋮",
        Tone::Hint,
        px(24.),
        Hit::Grip,
    ));
    let (title, tone) = if let Some((msg, _)) = &app.notice {
        (msg.clone(), Tone::Alert)
    } else {
        let mods = app.mods.caption();
        let name = if mods.is_empty() {
            format!(
                "{}   ·   {} / {}",
                l.name,
                app.index() + 1,
                app.layouts.len()
            )
        } else {
            mods
        };
        (
            if b.w > px(520.) {
                format!("FloatKey    /    {name}")
            } else {
                name
            },
            Tone::Title,
        )
    };
    let buttons = [
        ("布局", Hit::Option(Setting::Editor, 0)),
        ("设置", Hit::Key(Action::Settings)),
        ("收起", Hit::Key(Action::Hide)),
    ];
    let start = 1. - buttons.len() as f32 * side;
    v.push(Item::new(
        bar.cut(side, start),
        title,
        tone,
        px(15.),
        Hit::Title,
    ));
    for (i, (s, hit)) in buttons.into_iter().enumerate() {
        let left = start + i as f32 * side;
        v.push(Item::new(
            bar.cut(left, left + side),
            s,
            Tone::Flat,
            px(14.),
            hit,
        ));
    }
    let n = l.rows.len() as i32;
    let margin = px(6.).min((b.h - bar.h) / 14);
    let row_h = (b.h - bar.h - margin) as f32 / n as f32;
    let gap = px(3.).min(row_h as i32 / 10).min(b.w / 110);
    for (i, row) in l.rows.iter().enumerate() {
        let y = bar.h + (i as f32 * row_h) as i32;
        let area = Area {
            x: margin,
            y,
            w: b.w - margin * 2,
            h: bar.h + ((i + 1) as f32 * row_h) as i32 - y,
        };
        let total = row.iter().map(|k| k.width).sum::<f32>();
        let mut left = 0.;
        for k in row {
            let right = left + k.width / total;
            let cell = area.cut(left, right).inset(gap);
            left = right;
            let mut label = k.label.clone();
            let tone = match &k.action {
                Action::Modifier(key) if app.mods.active.contains(key) => {
                    if app.mods.locked.contains(key) {
                        label.push_str(" •");
                    }
                    Tone::Accent
                }
                Action::Keys(keys) if keys == &[VK_RETURN] || keys == &[VK_CAPITAL] && app.caps => {
                    Tone::Accent
                }
                Action::Keys(keys) => {
                    if keys.len() == 1 && (VK_A..=VK_Z).contains(&keys[0]) && label.len() == 1 {
                        label = if app.caps
                            ^ app
                                .mods
                                .active
                                .iter()
                                .any(|&k| crate::keyboard::engine::family(k) == VK_SHIFT)
                        {
                            label.to_uppercase()
                        } else {
                            label.to_lowercase()
                        };
                    }
                    Tone::Panel
                }
                _ => Tone::Tint,
            };
            let tone = if matches!(k.action, Action::Modifier(_)) && matches!(tone, Tone::Accent)
                || matches!(&k.action,Action::Keys(v) if v==&[VK_CAPITAL]&&app.caps)
            {
                tone
            } else {
                k.color.map(Tone::Custom).unwrap_or(tone)
            };
            v.push(Item::new(
                cell,
                label,
                tone,
                (cell.h * 43 / 100).clamp(px(11.), px(if n > 4 { 19. } else { 24. })),
                Hit::Key(k.action.clone()),
            ));
        }
    }
    v
}
