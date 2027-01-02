use super::*;

#[test]
fn old_renderer_preference_is_ignored() {
    let cfg = Config::parse(br#"{"renderer":"gdi","low":true}"#).unwrap();
    assert!(cfg.low);
    assert!(serde_json::to_value(cfg).unwrap().get("renderer").is_none());
}

#[cfg(feature = "gpu-test")]
#[test]
#[ignore = "requires D3D11 and FLOATKEY_TEST=1"]
fn gpu_frames() {
    use windows_sys::Win32::Graphics::Gdi::*;
    assert!(window::testing());
    let screen = Screen {
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
        dpi: 96,
        portrait: false,
    };
    let cfg = Config {
        opacity: Some(1.),
        ..Config::default()
    };
    let mut a = App::state(
        Window::new().unwrap(),
        cfg,
        screen,
        vec![("test".into(), screen)],
    );
    a.profile.layout = "classic".into();
    for (mode, name) in [
        (Mode::Keys, "keyboard"),
        (Mode::Ball, "ball"),
        (Mode::Settings, "settings"),
        (Mode::Keys, "gaps"),
    ] {
        a.mode(mode);
        a.cfg.pass_gaps = name == "gaps";
        a.paint().unwrap();
        let b = a.bounds();
        let pixels = a.gpu.as_mut().expect("missing GPUI surface").readback(name);
        assert_eq!(pixels.len(), (b.w * b.h * 4) as usize);
        assert_eq!(pixels[3], 0);
        if name == "keyboard" {
            let key = a.items.iter().find(|i| i.area.y > 0).unwrap().area;
            let p = Point {
                x: b.x + key.x + key.w / 2,
                y: b.y + key.y + key.h / 2,
            };
            a.down(1, p, Instant::now());
            a.paint().unwrap();
            let pressed = a.gpu.as_mut().unwrap().readback("pressed");
            assert!(pixels != pressed, "press did not change the keyboard");
            a.cancel();
            a.paint().unwrap();
            assert!(pixels == a.gpu.as_mut().unwrap().readback("released"));
        }
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] == 255 && p[1] > 170)
        );
        if a.cfg.pass_gaps {
            let r = a.items.iter().find(|i| i.area.y > 0).unwrap().area;
            let y = r.y + r.h / 2;
            let x = r.x + r.w / 2;
            let alpha = |x: i32| pixels[((y * b.w + x) * 4 + 3) as usize];
            assert_eq!(alpha(1), 0);
            assert_eq!(alpha(x), 255);
            unsafe {
                let region = CreateRectRgn(0, 0, 0, 0);
                assert_ne!(GetWindowRgn(a.win.hwnd, region), 0);
                assert_eq!(PtInRegion(region, 1, y), 0);
                assert_ne!(PtInRegion(region, x, y), 0);
                DeleteObject(region);
            }
        }
    }
    a.cfg.pass_gaps = false;
    a.select("codex".into());
    let mut previous = None;
    for percent in [100, 130, 200] {
        a.cfg.font_percent = percent;
        a.changed();
        a.paint().unwrap();
        let pixels = a
            .gpu
            .as_mut()
            .unwrap()
            .readback(&format!("codex-{percent}"));
        assert!(previous.as_ref() != Some(&pixels));
        previous = Some(pixels);
    }
    a.cfg.font_percent = 130;
    a.mode(Mode::Settings);
    a.tab = 5;
    a.paint().unwrap();
    a.gpu.as_mut().unwrap().readback("advanced");
    let hwnd = a.win.hwnd;
    a.handle(Event::Pause);
    assert!(a.gpu.is_none());
    a.handle(Event::Resume);
    a.mode(Mode::Keys);
    a.paint().unwrap();
    assert_eq!(a.win.hwnd, hwnd);
    assert!(a.gpu.is_some());
}
