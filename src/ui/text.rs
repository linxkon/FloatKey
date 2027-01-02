//! DirectWrite lays out each label once. Direct2D draws it into a transparent
//! WIC bitmap on cache misses; GPUI keeps the alpha mask in its sprite atlas.
use super::{Hit, Item};
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::*,
    },
    core::{Result, w},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub(super) struct Labels {
    factory: IDWriteFactory,
    d2d: ID2D1Factory,
    imaging: IWICImagingFactory,
    scratch: Option<Bitmap>,
    // Drop the COM objects before balancing this thread's CoInitializeEx.
    _apartment: Apartment,
}

struct Bitmap {
    width: u32,
    height: u32,
    image: IWICBitmap,
    target: ID2D1RenderTarget,
    white: ID2D1SolidColorBrush,
}

impl Labels {
    pub fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let apartment = Apartment;
            Ok(Self {
                factory: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                imaging: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                scratch: None,
                _apartment: apartment,
            })
        }
    }

    fn layout(&self, item: &Item) -> Result<IDWriteTextLayout> {
        let text: Vec<_> = item.text.encode_utf16().collect();
        let layout_width = (item.area.w - 4).max(1) as f32;
        // Keep adjacent toolbar labels separated without reducing their hit areas.
        let width = if item.is_toolbar_button() {
            layout_width.min(item.area.w as f32 * 0.8)
        } else {
            layout_width
        };
        let height = item.area.h as f32;
        let mut size = (item.font as f32).min(height * 0.7).max(6.);
        let key = matches!(item.hit, Hit::Key(_)) || item.is_toolbar_button();
        let mut bold = key || item.bold;
        loop {
            unsafe {
                let format = self.factory.CreateTextFormat(
                    w!("Microsoft YaHei UI"),
                    None,
                    if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("zh-CN"),
                )?;
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let layout = self
                    .factory
                    .CreateTextLayout(&text, &format, layout_width, height)?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                if metrics.width <= width && metrics.height <= height {
                    return Ok(layout);
                }
                if bold && !item.bold {
                    bold = false;
                    continue;
                }
                if size <= 7. {
                    let sign = self.factory.CreateEllipsisTrimmingSign(&format)?;
                    layout.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &sign,
                    )?;
                    return Ok(layout);
                }
                let ratio = (width / metrics.width).min(height / metrics.height);
                size = (size * ratio).floor().min(size - 1.).max(7.);
            }
        }
    }

    fn bitmap(&self, width: u32, height: u32) -> Result<Bitmap> {
        unsafe {
            let image = self.imaging.CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let target = self.d2d.CreateWicBitmapRenderTarget(
                &image,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                    ..Default::default()
                },
            )?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let white = target.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 1.,
                },
                None,
            )?;
            Ok(Bitmap {
                width,
                height,
                image,
                target,
                white,
            })
        }
    }

    pub fn mask(&mut self, item: &Item) -> Result<Vec<u8>> {
        let layout = self.layout(item)?;
        let (w, h) = (item.area.w as u32, item.area.h as u32);
        let (old_w, old_h) = self
            .scratch
            .as_ref()
            .map_or((0, 0), |b| (b.width, b.height));
        if w > old_w || h > old_h {
            self.scratch = Some(self.bitmap(w.max(old_w), h.max(old_h))?);
        }
        let bitmap = self.scratch.as_ref().unwrap();
        let mut bgra = vec![0; w as usize * h as usize * 4];
        unsafe {
            bitmap.target.BeginDraw();
            bitmap.target.Clear(None);
            bitmap.target.DrawTextLayout(
                windows_numerics::Vector2 { X: 2., Y: 0. },
                &layout,
                &bitmap.white,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
            bitmap.target.EndDraw(None, None)?;
            bitmap.image.CopyPixels(
                &WICRect {
                    X: 0,
                    Y: 0,
                    Width: item.area.w,
                    Height: item.area.h,
                },
                4 * w,
                &mut bgra,
            )?;
        }
        Ok(bgra.as_chunks::<4>().0.iter().map(|px| px[3]).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Area, Tone};

    #[test]
    fn masks_fit_narrow_and_scaled_labels_and_clear_between_draws() {
        let mut labels = Labels::new().unwrap();
        for (w, h, font, text) in [
            (160, 48, 19, "Enter"),
            (48, 32, 16, "退格 Backspace"),
            (320, 96, 38, "中英 ABC"),
        ] {
            let mut item = Item::new(
                Area { x: 0, y: 0, w, h },
                text,
                Tone::Panel,
                font,
                Hit::None,
            );
            let mask = labels.mask(&item).unwrap();
            assert_eq!(mask.len(), (w * h) as usize);
            assert!(mask.iter().any(|&alpha| alpha > 0));
            assert!(
                mask.chunks_exact(w as usize)
                    .all(|row| row[0] == 0 && row[w as usize - 1] == 0)
            );
            item.text = " ".into();
            assert!(labels.mask(&item).unwrap().iter().all(|&alpha| alpha == 0));
        }
    }
}
