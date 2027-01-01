//! Top-down, premultiplied BGRA for UpdateLayeredWindow. One surface per size.
use super::*;
use std::{collections::HashMap, ptr::null_mut};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
fn bgr(rgb: u32) -> u32 {
    (rgb >> 16) | (rgb & 0x00ff00) | ((rgb & 255) << 16)
}
fn premultiply(rgb: u32, a: u32) -> u32 {
    let scale = |v| (v * a + 127) / 255;
    (a << 24) | (scale(rgb >> 16) << 16) | (scale((rgb >> 8) & 255) << 8) | scale(rgb & 255)
}
// Interpolate both color and alpha, keeping premultiplied edges valid over any desktop.
fn mix(a: u32, b: u32, f: f32) -> u32 {
    let t = (f.clamp(0., 1.) * 256.).round() as u32;
    let mask = 0xff00ff;
    let pair = |x: u32, y: u32| (((x & mask) * t + (y & mask) * (256 - t) + 0x800080) >> 8) & mask;
    pair(a, b) | (pair(a >> 8, b >> 8) << 8)
}

// Mirror one corner's pixel coverage into all four corners. Only the one-pixel
// band along the arc needs blending; the flat interior is left untouched.
fn round_corners(pixels: &mut [u32], stride: usize, r: Area, radius: f32, behind: u32) {
    let radius = radius.min(r.w.min(r.h) as f32 * 0.5);
    let corner = (radius.ceil() as i32).min(r.w.min(r.h) / 2);
    for y in 0..corner {
        let dy = radius - y as f32 - 0.5;
        for x in 0..corner {
            let dx = radius - x as f32 - 0.5;
            let coverage = radius + 0.5 - (dx * dx + dy * dy).sqrt();
            if coverage >= 1.0 {
                break;
            }
            for row in [r.y + y, r.y + r.h - 1 - y] {
                for col in [r.x + x, r.x + r.w - 1 - x] {
                    let pixel = &mut pixels[row as usize * stride + col as usize];
                    *pixel = if coverage <= 0.0 {
                        behind
                    } else {
                        mix(*pixel, behind, coverage)
                    };
                }
            }
        }
    }
}

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
    fonts: HashMap<(i32, bool), HFONT>,
    buttons: Vec<Area>,
}
impl Canvas {
    pub fn new(w: i32, h: i32) -> std::io::Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut ptr = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return Err(std::io::Error::last_os_error());
            }
            SelectObject(dc, bitmap);
            SelectObject(dc, GetStockObject(NULL_PEN));
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SetBkMode(dc, TRANSPARENT as i32);
            Ok(Self {
                dc,
                bitmap,
                bits: ptr.cast(),
                w,
                h,
                fonts: HashMap::new(),
                buttons: Vec::new(),
            })
        }
    }
    fn font(&mut self, size: i32, bold: bool) {
        unsafe {
            let f = self.fonts.entry((size, bold)).or_insert_with(|| {
                CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    if bold { 600 } else { 400 },
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    ANTIALIASED_QUALITY as u32,
                    0,
                    windows_sys::w!("Microsoft YaHei UI"),
                )
            });
            SelectObject(self.dc, *f);
        }
    }
    fn fill(&self, r: Area, color: u32) {
        unsafe {
            SetDCBrushColor(self.dc, bgr(color));
            Rectangle(self.dc, r.x, r.y, r.x + r.w + 1, r.y + r.h + 1);
        }
    }
    fn text(&mut self, item: &Item, fg: u32) {
        let r = item.area;
        let s: Vec<_> = item.text.encode_utf16().collect();
        if s.is_empty() {
            return;
        }
        let size = item.font.min(r.h * 7 / 10).max(6);
        let key = matches!(item.hit, Hit::Key(_));
        self.font(size, item.bold || key);
        unsafe {
            let mut extent = SIZE::default();
            GetTextExtentPoint32W(self.dc, s.as_ptr(), s.len() as i32, &mut extent);
            // On narrow keys try regular weight before reducing the font size.
            if key && !item.bold && extent.cx > r.w - 6 {
                self.font(size, false);
                GetTextExtentPoint32W(self.dc, s.as_ptr(), s.len() as i32, &mut extent);
            }

            let mut current = ((r.w - 7) * size / extent.cx.max(1)).clamp(7, size.max(7));
            if extent.cx > r.w - 6 {
                self.font(current, item.bold);
                while current > 7 {
                    GetTextExtentPoint32W(self.dc, s.as_ptr(), s.len() as i32, &mut extent);
                    if extent.cx <= r.w - 4 {
                        break;
                    }
                    current -= 1;
                    self.font(current, item.bold);
                }
            }
            let mut rect = RECT {
                left: r.x + 2,
                top: r.y,
                right: r.x + r.w - 2,
                bottom: r.y + r.h,
            };
            SetTextColor(self.dc, bgr(fg));
            DrawTextW(
                self.dc,
                s.as_ptr(),
                s.len() as i32,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
        }
    }
    pub fn render(&mut self, app: &App, items: &[Item], b: Bounds) -> std::io::Result<()> {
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
        self.buttons.clear();
        self.fill(r, bg);
        for (i, item) in items.iter().enumerate() {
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
                    // Keep the panel color key out of custom fills.
                    let fill = if rgb == bg { rgb ^ 1 } else { rgb };
                    let y = 299 * (rgb >> 16) + 587 * ((rgb >> 8) & 255) + 114 * (rgb & 255);
                    (fill, if y >= 150000 { 0x101827 } else { 0xffffff })
                }
            };
            let pressed = app
                .press
                .as_ref()
                .is_some_and(|v| v.index == i && !v.cancel && (!c.low || v.held.is_some()));
            if pressed {
                base = mix(p.accent, p.panel, 0.75);
                ink = p.on_accent;
            }
            if base != bg {
                self.fill(item.area, base);
                self.buttons.push(item.area);
            }
            if keyboard {
                ink = mix(ink, base, c.text.unwrap_or(1.).clamp(0.35, 1.));
            }
            self.text(item, ink);
        }
        unsafe {
            GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(self.bits, b.w as usize * b.h as usize);
            let head = items.first().map_or(0, |i| i.area.h);
            let pass = keyboard && c.pass_gaps;
            let panel = if keyboard {
                (c.background.unwrap_or(1.).clamp(0.1, 1.) * 255.) as u32
            } else {
                255
            };
            let blended = premultiply(bg, panel);
            let background = |y| if pass && y >= head { 0 } else { blended };
            for (y, row) in pixels.chunks_exact_mut(b.w as usize).enumerate() {
                let back = background(y as i32);
                for pixel in row {
                    let rgb = *pixel & 0xffffff;
                    *pixel = if rgb == bg { back } else { rgb | 0xff000000 };
                }
            }
            for &area in &self.buttons {
                round_corners(pixels, b.w as usize, area, radius, background(area.y));
            }
            let outer_radius = if ball { radius } else { radius * 1.5 };
            round_corners(pixels, b.w as usize, r, outer_radius, 0);
            let alpha = if app.mode == Mode::Settings {
                1.
            } else {
                c.opacity.unwrap_or(app.layout().opacity).clamp(0.3, 1.)
                    * if app.faded { 0.48 } else { 1. }
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (alpha * 255.) as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if UpdateLayeredWindow(
                app.win.hwnd,
                null_mut(),
                &POINT { x: b.x, y: b.y },
                &SIZE { cx: b.w, cy: b.h },
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
            for f in self.fonts.values() {
                DeleteObject(*f);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ball_has_symmetric_smooth_inner_and_outer_edges() {
        for w in [62, 78, 93, 124] {
            let ball = Area {
                x: 0,
                y: 0,
                w,
                h: w,
            };
            let radius = w as f32 / 2.;
            let ring = 0xff62e6bf;
            let side = w as usize;
            let mut pixels = vec![ring; side * side];
            for row in pixels.chunks_exact_mut(side).skip(2).take(side - 4) {
                row[2..side - 2].fill(0xff101826);
            }
            round_corners(&mut pixels, w as usize, ball.inset(2), radius, ring);
            round_corners(&mut pixels, w as usize, ball, radius, 0);
            assert_eq!(pixels[0], 0);
            assert_eq!(pixels[side + side / 2], ring);
            assert_eq!(pixels[(side / 2) * side + side / 2], 0xff101826);
            assert!(pixels.iter().any(|p| (1..255).contains(&(p >> 24))));
            assert!(
                pixels
                    .iter()
                    .any(|&p| p >> 24 == 255 && p != ring && p != 0xff101826)
            );
            for row in pixels.chunks_exact(w as usize) {
                assert!(row.iter().eq(row.iter().rev()));
            }
            assert!(pixels.iter().eq(pixels.iter().rev()));
        }
    }

    #[test]
    fn rounded_key_blends_with_translucent_panel_or_click_through_gap() {
        let key = Area {
            x: 1,
            y: 1,
            w: 16,
            h: 10,
        };
        for background in [0, premultiply(0xeff3fa, 128)] {
            let mut pixels = [0xffffffff; 18 * 12];
            round_corners(&mut pixels, 18, key, 0., background);
            assert!(pixels.iter().all(|&p| p == 0xffffffff));
            round_corners(&mut pixels, 18, key, 18., background);
            assert_eq!(pixels[19], background);
            assert_eq!(pixels[26], 0xffffffff);
            assert_eq!(pixels[18], 0xffffffff);
            let edge = pixels[22];
            assert!((background >> 24) < (edge >> 24) && (edge >> 24) < 255);
            for shift in [0, 8, 16] {
                assert!(((edge >> shift) & 255) <= (edge >> 24));
            }
        }
    }
}
