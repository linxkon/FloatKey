use super::*;
fn mix(a: u32, b: u32, f: f32) -> u32 {
    let t = (f.clamp(0., 1.) * 256.).round() as u32;
    let mask = 0xff00ff;
    let pair = |x: u32, y: u32| (((x & mask) * t + (y & mask) * (256 - t) + 0x800080) >> 8) & mask;
    pair(a, b) | (pair(a >> 8, b >> 8) << 8)
}

pub(super) struct Frame {
    pub pressed: Option<usize>,
    pub rect: Area,
    pub radius: f32,
    pub outer_radius: f32,
    pub bg: u32,
    pub head: i32,
    pub pass: bool,
    pub panel: f32,
    pub alpha: f32,
    palette: Palette,
}
impl Frame {
    pub fn new(app: &App, items: &[Item], b: Bounds) -> Self {
        let c = &app.cfg;
        let p = Palette::new(c);
        let ball = app.mode == Mode::Ball;
        let keyboard = app.mode == Mode::Keys;
        let d = app.screen.factor();
        let radius = if ball {
            b.w as f32 * 0.5
        } else {
            c.radius as f32 * d
        };
        let r = Area {
            x: 0,
            y: 0,
            w: b.w,
            h: b.h,
        };
        let bg = if ball { p.accent } else { p.bg };
        let head = items.first().map_or(0, |i| i.area.h);
        let pass = keyboard && c.pass_gaps;
        let panel = if keyboard {
            c.background.unwrap_or(1.).clamp(0.1, 1.)
        } else {
            1.
        };
        let alpha = if app.mode == Mode::Settings {
            1.
        } else {
            c.opacity.unwrap_or(app.layout().opacity).clamp(0.3, 1.)
                * if app.faded { 0.48 } else { 1. }
        };

        Self {
            pressed: app
                .press
                .as_ref()
                .filter(|v| !v.cancel && (!c.low || v.held.is_some()))
                .map(|v| v.index),
            rect: r,
            radius,
            outer_radius: if ball { radius } else { radius * 1.5 },
            bg,
            head,
            pass,
            panel,
            alpha,
            palette: p,
        }
    }
    pub fn colors(&self, app: &App, i: usize, item: &Item) -> (u32, u32) {
        let p = &self.palette;
        let bg = self.bg;
        let c = &app.cfg;
        let (mut base, mut ink) = match item.tone {
            Tone::Flat => (bg, p.text),
            Tone::Hint => (bg, p.hint),
            Tone::Panel => (p.panel, p.text),
            Tone::Tint => (p.tint, p.accent),
            Tone::Accent => (p.accent, p.on_accent),
            Tone::Alert => (p.panel, p.alert),
            Tone::Title => (bg, p.accent),
            Tone::Ball => (p.bg, p.accent),
            Tone::Custom(rgb) => {
                let y = 299 * (rgb >> 16) + 587 * ((rgb >> 8) & 255) + 114 * (rgb & 255);
                (rgb, if y >= 150000 { 0x101827 } else { 0xffffff })
            }
        };
        if self.pressed == Some(i) {
            base = mix(p.accent, p.panel, 0.75);
            ink = p.on_accent;
        }
        if app.mode == Mode::Keys {
            ink = mix(ink, base, c.text.unwrap_or(1.).clamp(0.35, 1.));
        }

        (base, ink)
    }
}
