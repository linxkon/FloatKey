//! GPUI scenes on the existing non-activating HWND. All coordinates are already
//! in device pixels. The Win32 message loop remains the only source of frames.
use super::{App, Area, Bounds, Hit, Item, paint::Frame, text::Labels};
use gpui::{
    AtlasKey, ContentMask, Corners, DevicePixels, Hsla, MonochromeSprite, Quad, RenderSvgParams,
    ScaledPixels, Scene, SpriteAnimationId, TransformationMatrix, WindowBackgroundAppearance,
    point, rgb, size,
};
use gpui_renderer_d3d11::{D3D11Renderer, D3D11Session, FontRenderingParams};
use std::{borrow::Cow, collections::HashSet, io};
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

pub struct Surface {
    renderer: D3D11Renderer,
    scene: Scene,
    labels: Labels,
    shape: Option<Shape>,
    position: Option<Bounds>,
}

fn bounds(r: Area) -> gpui::Bounds<ScaledPixels> {
    let px = |n| ScaledPixels(n as f32);
    gpui::Bounds::new(point(px(r.x), px(r.y)), size(px(r.w), px(r.h)))
}

fn color(value: u32, alpha: f32) -> Hsla {
    Hsla {
        a: alpha,
        ..rgb(value).into()
    }
}

fn quad(r: Area, clip: Area, radius: f32, fill: Hsla) -> Quad {
    Quad {
        bounds: bounds(r),
        background: fill.into(),
        content_mask: ContentMask {
            bounds: bounds(clip),
        },
        corner_radii: Corners::all(ScaledPixels(radius.min(r.w.min(r.h) as f32 * 0.5))),
        ..Default::default()
    }
}

fn failure(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("{e:#}"))
}

impl Surface {
    #[cfg(all(test, feature = "gpu-test"))]
    pub fn readback(&mut self, name: &str) -> Vec<u8> {
        let image = self
            .renderer
            .render_to_image(&self.scene, WindowBackgroundAppearance::Transparent)
            .unwrap();
        if let Some(dir) = std::env::var_os("FLOATKEY_TEST_FRAMES") {
            image
                .save(std::path::PathBuf::from(dir).join(format!("{name}.png")))
                .unwrap();
        }
        image.into_raw()
    }
    pub fn new(hwnd: HWND) -> io::Result<Self> {
        let session = D3D11Session::new(false).map_err(failure)?;
        // Masks are already antialiased by Windows. Apply no second gamma curve.
        let params = FontRenderingParams {
            gamma_ratios: [0.; 4],
            grayscale_enhanced_contrast: 0.,
            subpixel_enhanced_contrast: 0.,
            is_bgr: false,
        };
        let renderer = session
            .create_renderer(windows::Win32::Foundation::HWND(hwnd), params)
            .map_err(failure)?;
        Ok(Self {
            renderer,
            scene: Scene::default(),
            labels: Labels::new().map_err(failure)?,
            shape: None,
            position: None,
        })
    }

    pub fn render(&mut self, app: &App, items: &[Item], b: Bounds) -> io::Result<()> {
        let hwnd = app.win.hwnd;
        let f = Frame::new(app, items, b);
        let shape = Shape::new(&f, items);
        if self.position != Some(b) {
            if unsafe { SetWindowPos(hwnd, HWND_TOPMOST, b.x, b.y, b.w, b.h, SWP_NOACTIVATE) } == 0
            {
                return Err(io::Error::last_os_error());
            }
            self.renderer
                .resize(size(DevicePixels(b.w), DevicePixels(b.h)));
            self.position = Some(b);
        }
        if self.shape.as_ref() != Some(&shape) {
            shape
                .apply(hwnd)
                .map_err(|e| failure(format!("region: {e}")))?;
            self.shape = Some(shape);
        }

        let scene = &mut self.scene;
        scene.clear();
        let clip = if f.pass {
            Area {
                h: f.head,
                ..f.rect
            }
        } else {
            f.rect
        };
        scene.insert_primitive(quad(
            f.rect,
            clip,
            f.outer_radius,
            color(f.bg, f.alpha * f.panel),
        ));
        let atlas = self.renderer.sprite_atlas();
        let mut used = HashSet::with_capacity(items.len());
        for (i, item) in items.iter().enumerate() {
            let (base, ink) = f.colors(app, i, item);
            let mut r = item.area;
            let mut label = r;
            if base != f.bg || matches!(item.tone, super::Tone::Custom(_)) {
                // Keep the physical hit region fixed while the key face moves.
                let key = matches!(item.hit, Hit::Key(_)) && r.y >= f.head;
                let depth = app.screen.factor().round().clamp(1., 3.) as i32;
                if key && f.pressed == Some(i) && r.h > 4 * depth {
                    r.y += depth;
                    r.h -= depth;
                    label.y += depth;
                }
                let mut face = quad(r, f.rect, f.radius, color(base, f.alpha));
                if key && f.pressed != Some(i) {
                    face.border_widths.bottom = ScaledPixels(depth as f32);
                    face.border_color = color(0, 0.18 * f.alpha);
                }
                scene.insert_primitive(face);
            }
            if item.text.is_empty() {
                continue;
            }
            let key = label_key(item);
            let tile = atlas
                .get_or_insert_with(key.clone(), &mut || {
                    Ok(Some((
                        size(DevicePixels(label.w), DevicePixels(label.h)),
                        Cow::Owned(self.labels.mask(item)?),
                    )))
                })
                .map_err(failure)?
                .ok_or_else(|| failure("GPUI label atlas exhausted"))?;
            used.insert(key);
            scene.insert_primitive(MonochromeSprite {
                order: Default::default(),
                animation: SpriteAnimationId::NONE,
                tile,
                bounds: bounds(label),
                content_mask: ContentMask {
                    bounds: bounds(item.area),
                },
                color: color(ink, f.alpha),
                transformation: TransformationMatrix::unit(),
            });
        }
        // Layout reloads, settings values and continuous pinch resizing must not
        // accumulate old labels. This renderer owns a private atlas.
        atlas.remove_where(&mut |key| !used.contains(key));
        scene.finish();
        self.renderer
            .draw(scene, WindowBackgroundAppearance::Transparent)
            .map_err(failure)
    }
}

// GPUI's SVG key identifies an arbitrary single-channel mask by name and size.
// Color and position are applied by the sprite shader, so don't invalidate on press.
fn label_key(item: &Item) -> AtlasKey {
    let r = item.area;
    RenderSvgParams {
        path: format!(
            "label/{}/{}/{}/{}/{}",
            item.font,
            item.bold,
            item.is_toolbar_button(),
            matches!(item.hit, Hit::Key(_)),
            item.text
        )
        .into(),
        size: size(DevicePixels(r.w), DevicePixels(r.h)),
    }
    .into()
}

// DirectComposition doesn't infer hit testing from per-pixel alpha. Use a real
// window region so gaps pass through even to windows owned by other processes.
#[derive(PartialEq)]
struct Shape {
    rect: Area,
    diameter: i32,
    gaps: Option<(i32, i32, Vec<Area>)>,
}
impl Shape {
    fn new(f: &Frame, items: &[Item]) -> Self {
        Self {
            rect: f.rect,
            diameter: (2. * f.outer_radius).round() as i32,
            gaps: f.pass.then(|| {
                (
                    f.head,
                    (2. * f.radius).round() as i32,
                    items
                        .iter()
                        .map(|i| i.area)
                        .filter(|r| r.y >= f.head)
                        .collect(),
                )
            }),
        }
    }
    fn apply(&self, hwnd: HWND) -> io::Result<()> {
        let outer = Region::rounded(self.rect, self.diameter)?;
        if let Some((head, d, keys)) = &self.gaps {
            let visible = Region::rounded(
                Area {
                    h: *head,
                    ..self.rect
                },
                0,
            )?;
            for &key in keys {
                visible.combine(&Region::rounded(key, *d)?, RGN_OR)?;
            }
            outer.combine(&visible, RGN_AND)?;
        }
        if unsafe { SetWindowRgn(hwnd, outer.0, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        std::mem::forget(outer); // Windows owns the region after success.
        Ok(())
    }
}
struct Region(HRGN);
impl Region {
    fn rounded(r: Area, d: i32) -> io::Result<Self> {
        let d = d.min(r.w).min(r.h);
        let handle = unsafe {
            if d <= 1 {
                CreateRectRgn(r.x, r.y, r.x + r.w, r.y + r.h)
            } else {
                CreateRoundRectRgn(r.x, r.y, r.x + r.w + 1, r.y + r.h + 1, d, d)
            }
        };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
    fn combine(&self, other: &Self, mode: RGN_COMBINE_MODE) -> io::Result<()> {
        if unsafe { CombineRgn(self.0, self.0, other.0, mode) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
impl Drop for Region {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}
