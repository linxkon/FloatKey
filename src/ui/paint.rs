//! Top-down, premultiplied BGRA for UpdateLayeredWindow. One surface per size.
use super::*;
use std::{collections::HashMap, ptr::null_mut};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
fn bgr(rgb: u32) -> u32 {
    (rgb >> 16) | (rgb & 0x00ff00) | ((rgb & 255) << 16)
}
fn premultiply(rgb: u32, a: u32) -> u32 {
    (a << 24)
        | ((((rgb & 0xff00ff) * a + 0x800080) >> 8) & 0xff00ff)
        | ((((rgb & 0xff00) * a + 0x8000) >> 8) & 0xff00)
}
fn mix(a: u32, b: u32, f: f32) -> u32 {
    let t = (f.clamp(0., 1.) * 256.) as u32;
    let channels = |m| (((a & m) * t + (b & m) * (256 - t)) >> 8) & m;
    channels(0xff00ff) | channels(0xff00)
}

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
    fonts: HashMap<(i32, bool), HFONT>,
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
    fn fill(&self, r: Area, color: u32, radius: i32) {
        unsafe {
            SetDCBrushColor(self.dc, bgr(color));
            if radius == 0 {
                Rectangle(self.dc, r.x, r.y, r.x + r.w + 1, r.y + r.h + 1);
            } else {
                RoundRect(
                    self.dc,
                    r.x,
                    r.y,
                    r.x + r.w + 1,
                    r.y + r.h + 1,
                    radius * 2,
                    radius * 2,
                );
            }
        }
    }
    fn text(&mut self, item: &Item, fg: u32) {
        let r = item.area;
        let s: Vec<_> = item.text.encode_utf16().collect();
        if s.is_empty() {
            return;
        }
        let size = item.font.min(r.h * 7 / 10).max(6);
        self.font(size, item.bold);
        unsafe {
            let mut extent = SIZE::default();
            GetTextExtentPoint32W(self.dc, s.as_ptr(), s.len() as i32, &mut extent);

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
        let radius = (c.radius as f32 * d).round() as i32;
        let r = Area {
            x: 0,
            y: 0,
            w: b.w,
            h: b.h,
        };
        let bg = if ball { p.accent } else { p.bg };
        // Black is reserved for the transparent outside of the rounded panel.
        unsafe {
            PatBlt(self.dc, 0, 0, b.w, b.h, BLACKNESS);
        }
        self.fill(r, bg, if ball { r.w / 2 } else { radius * 3 / 2 });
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
                    // Keep the panel color key and transparent black out of custom fills.
                    let fill = if rgb == bg || rgb == 0 { rgb ^ 1 } else { rgb };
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
                self.fill(item.area, base, if ball { item.area.w / 2 } else { radius });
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
            for (y, row) in pixels.chunks_exact_mut(b.w as usize).enumerate() {
                let back = if pass && y >= head as usize {
                    0
                } else {
                    blended
                };
                for pixel in row {
                    let rgb = *pixel & 0xffffff;
                    *pixel = if rgb == 0 {
                        0
                    } else if rgb == bg {
                        back
                    } else {
                        rgb | 0xff000000
                    };
                }
            }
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
