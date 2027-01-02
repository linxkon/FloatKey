use crate::{config::Profile, keyboard::layout::Layout};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, System::RemoteDesktop::*, UI::HiDpi::*};

pub fn client() -> String {
    unsafe {
        let mut data = std::ptr::null_mut();
        let mut len = 0;
        if WTSQuerySessionInformationW(
            std::ptr::null_mut(),
            WTS_CURRENT_SESSION,
            WTSClientName,
            &mut data,
            &mut len,
        ) != 0
            && !data.is_null()
        {
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(data, len as usize / 2))
                .trim_end_matches(char::from(0))
                .to_owned();
            WTSFreeMemory(data.cast());
            if !name.is_empty() {
                return name;
            }
        }
        if windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows_sys::Win32::UI::WindowsAndMessaging::SM_REMOTESESSION,
        ) != 0
        {
            "remote"
        } else {
            "local"
        }
        .to_owned()
    }
}
pub fn monitors() -> Vec<(String, Screen)> {
    unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, l: isize) -> i32 {
        unsafe {
            let list = &mut *(l as *mut Vec<(String, Screen)>);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(h, &mut info.monitorInfo) != 0 {
                let mut dpi = 96;
                let mut y = 96;
                GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
                let r = info.monitorInfo.rcWork;
                let monitor = info.monitorInfo.rcMonitor;
                let item = (
                    String::from_utf16_lossy(&info.szDevice)
                        .trim_end_matches(char::from(0))
                        .to_owned(),
                    Screen {
                        x: r.left,
                        y: r.top,
                        w: (r.right - r.left).max(1),
                        h: (r.bottom - r.top).max(1),
                        dpi: dpi.clamp(96, 768),
                        portrait: monitor.bottom - monitor.top > monitor.right - monitor.left,
                    },
                );
                if info.monitorInfo.dwFlags & 1 != 0 {
                    list.insert(0, item)
                } else {
                    list.push(item)
                }
            }
            1
        }
    }
    let mut list = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            (&mut list as *mut Vec<(String, Screen)>) as isize,
        );
    }
    list
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub dpi: u32,
    pub portrait: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bounds {
    pub toolbar_h: i32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Screen {
    pub fn id(self) -> String {
        format!("{}x{}@{}", self.w, self.h, self.dpi)
    }
    pub fn factor(self) -> f32 {
        self.dpi as f32 / 96.
    }
    pub fn bounds(
        self,
        p: &Profile,
        l: &Layout,
        small: bool,
        ball: bool,
        settings: bool,
        toolbar_height: i32,
    ) -> Bounds {
        let d = self.factor();
        let scale = p.scale.clamp(0.5, 1.8);
        let (width, height, pos) = if settings {
            (540. * d, 540. * d, [0.5, 0.5])
        } else if ball {
            (62. * d, 62. * d, p.ball)
        } else {
            let n = l.rows.len() as f32;
            let cols = l.rows.iter().map(Vec::len).max().unwrap() as f32;
            let w = (self.w as f32 * l.width)
                .clamp((cols * 32.).max(310.) * d, (cols * 126.).max(780.) * d);
            let h = (self.h as f32 * l.height).clamp((44. + n * 42.) * d, (48. + n * 88.) * d);
            if small {
                (self.w as f32, h * scale * 1.3, p.pos)
            } else {
                (w * scale, h * scale, p.pos)
            }
        };
        let w = (width.round() as i32)
            .clamp(if ball { 1 } else { (260. * d) as i32 }.min(self.w), self.w);
        let mut h = (height.round() as i32)
            .clamp(if ball { 1 } else { (80. * d) as i32 }.min(self.h), self.h);
        let mut toolbar_h = 0;
        if !ball && !settings {
            // Layout heights include the original toolbar. Keep the key grid independent.
            let grid_h = h - ((42. * d).round() as i32).min(h / 3);
            toolbar_h = ((toolbar_height as f32 * d).round() as i32).min(self.h / 2);
            h = (grid_h + toolbar_h).min(self.h);
        }
        Bounds {
            toolbar_h,
            x: self.x + ((self.w - w) as f32 * pos[0].clamp(0., 1.)).round() as i32,
            y: self.y + ((self.h - h) as f32 * pos[1].clamp(0., 1.)).round() as i32,
            w,
            h,
        }
    }
    pub fn moved(self, b: Bounds, dx: f32, dy: f32) -> [f32; 2] {
        let axis = |v: f32, range: i32| {
            if range <= 0 {
                0.5
            } else {
                (v / range as f32).clamp(0., 1.)
            }
        };
        [
            axis((b.x - self.x) as f32 + dx * self.factor(), self.w - b.w),
            axis((b.y - self.y) as f32 + dy * self.factor(), self.h - b.h),
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fits() {
        for (w, h, dpi) in [
            (320, 560, 144),
            (1920, 1040, 96),
            (4000, 2050, 192),
            (500, 240, 120),
        ] {
            let s = Screen {
                x: 0,
                y: 30,
                w,
                h,
                dpi,
                portrait: h > w,
            };
            for l in crate::keyboard::layout::builtins() {
                let p = Profile {
                    pos: [-1., 3.],
                    scale: 1.8,
                    ..Default::default()
                };
                let b = s.bounds(&p, &l, s.portrait, false, false, 120);
                assert!(b.x >= 0 && b.x + b.w <= w && b.y >= 30 && b.y + b.h <= h + 30);
            }
        }
    }
}
