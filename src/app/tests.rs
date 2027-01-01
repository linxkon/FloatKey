use super::*;
fn fixture() -> App {
    let s = Screen {
        x: -1280,
        y: 0,
        w: 1280,
        h: 800,
        dpi: 96,
        portrait: false,
    };
    let mut a = App::state(
        Window::stub(),
        Config::default(),
        s,
        vec![("test".into(), s)],
    );
    a.profile.layout = "classic".into();
    a.items = ui::items(&a, a.bounds());
    a
}
#[test]
fn codex_model_sequence_runs_once_after_release() {
    let mut a = fixture();
    a.select("codex".into());
    let b = a.bounds();
    a.items = ui::items(&a, b);
    let key = a.items.iter().find(|i| i.text == "模型").unwrap().area;
    let p = Point {
        x: b.x + key.x + key.w / 2,
        y: b.y + key.y + key.h / 2,
    };
    let t = Instant::now();
    a.mods.tap(VK_CONTROL, true, t);
    a.mods.tap(VK_CONTROL, true, t);
    a.down(1, p, t);
    a.tick(t + ms(600));
    assert!(a.sent_text.is_empty());
    let up = t + ms(700);
    a.up(1, p, up);
    a.tick(up);
    assert_eq!(a.sent_text, ["/model"]);
    a.tick(up + ms(199));
    assert!(a.sent.is_empty());
    a.tick(up + ms(200));
    a.tick(up + ms(500));
    assert_eq!(a.sent, [vec![VK_RETURN]]);
    assert!(a.sequence.is_none());
}

#[test]
fn sequence_cancels_before_enter() {
    for event in [
        Event::Pause,
        Event::Cancel,
        Event::Toggle,
        Event::Reload,
        Event::Exit,
        Event::Down(1, Point::default()),
        Event::Tick,
    ] {
        let mut a = fixture();
        let t = Instant::now();
        let steps = vec![
            Step::Text("/model".into()),
            Step::Delay(200),
            Step::Keys(vec![VK_RETURN]),
        ];
        a.action(Hit::Key(Action::Sequence(steps)), 1, t);
        a.tick(t);
        assert_eq!(a.sent_text, ["/model"]);
        if matches!(event, Event::Tick) {
            a.test_target = 2;
        }
        a.handle(event);
        a.test_target = 1;
        assert!(a.sequence.is_none());
        assert!(a.sent.is_empty());
    }
}

#[test]
fn sequence_handles_leading_and_consecutive_delays() {
    let mut a = fixture();
    let t = Instant::now();
    let steps = vec![
        Step::Delay(30),
        Step::Delay(20),
        Step::Keys(vec![VK_CONTROL, VK_S]),
        Step::Keys(vec![VK_TAB]),
    ];
    a.action(Hit::Key(Action::Sequence(steps)), 1, t);
    a.tick(t);
    a.tick(t + ms(49));
    assert!(a.sent.is_empty());
    a.tick(t + ms(50));
    a.tick(t + ms(60));
    assert_eq!(a.sent, [vec![VK_CONTROL, VK_S], vec![VK_TAB]]);
    assert!(a.sequence.is_none());
}
fn point(a: &App, key: u16) -> Point {
    let b = a.bounds();
    let r = a
        .items
        .iter()
        .find(|i| gesture::single(&i.hit) == Some(key))
        .unwrap()
        .area;
    Point {
        x: b.x + r.x + r.w / 2,
        y: b.y + r.y + r.h / 2,
    }
}
#[test]
fn hold_and_cancel() {
    let mut a = fixture();
    let t = Instant::now();
    let p = point(&a, VK_RIGHT);
    a.down(1, p, t);
    a.tick(t + ms(420));
    assert!(a.sent.is_empty());
    a.tick(t + ms(435));
    a.tick(t + ms(515));
    a.up(1, p, t + ms(540));
    a.tick(t + ms(900));
    assert_eq!(a.sent, [vec![VK_RIGHT], vec![VK_RIGHT]]);
    a.down(1, p, t);
    a.motion(1, point(&a, VK_LEFT), t + ms(25));
    a.up(1, p, t + ms(50));
    assert_eq!(a.sent.len(), 2);
    a.down(1, p, t);
    a.handle(Event::Pause);
    a.tick(t + ms(790));
    assert!(a.press.is_none());
    assert_eq!(a.sent.len(), 2);
    a.handle(Event::Resume);
    assert!(!a.paused);
    assert!(a.restore.is_some());
}
#[test]
fn swipe_edits_only_once() {
    let mut a = fixture();
    let t = Instant::now();
    let mut p = point(&a, VK_BACK);
    a.down(1, p, t);
    for _ in 0..5 {
        p.x -= 12;
        a.motion(1, p, t);
    }
    a.up(1, p, t);
    assert_eq!(a.sent, [vec![VK_CONTROL, VK_BACK]]);
    let mut p = point(&a, VK_SPACE);
    a.down(1, p, t);
    p.x += 40;
    a.motion(1, p, t);
    a.up(1, p, t);
    assert_eq!(a.sent[1..], [vec![VK_RIGHT], vec![VK_RIGHT]]);
}
#[test]
fn pinch_cancels_press() {
    let mut a = fixture();
    let t = Instant::now();
    let p = point(&a, VK_DELETE);
    let mut q = p;
    q.x -= 100;
    a.down(1, p, t);
    a.down(2, q, t);
    q.x -= 50;
    a.motion(2, q, t);
    a.up(2, q, t);
    a.up(1, p, t);
    assert_eq!(a.profile.scale, 1.5);
    assert!(a.sent.is_empty());
}
#[test]
fn ball_flick_and_title_reset() {
    let mut a = fixture();
    let t = Instant::now();
    a.mode(Mode::Ball);
    a.items = ui::items(&a, a.bounds());
    let b = a.bounds();
    let p = Point {
        x: b.x + 30,
        y: b.y + 30,
    };
    a.down(1, p, t);
    a.up(
        1,
        Point {
            x: p.x,
            y: p.y + 65,
        },
        t + ms(120),
    );
    assert!(a.mode == Mode::Keys);
    assert_eq!(a.profile.layout, "mini");
    a.profile.scale = 1.6;
    a.action(Hit::Title, 0, t);
    a.action(Hit::Title, 0, t + ms(100));
    assert_eq!(a.profile.scale, 1.);
}

fn voice_fixture() -> App {
    let mut a = fixture();
    a.layouts = vec![
        layout::parse(
            "voice",
            r#"{"name":"Mini","opacity":0.9,"width":0.6,"rows":[[
        {"label":"TTS","key":"RCtrl"},{"label":"Left","key":"LCtrl"},
        {"label":"Sticky","action":"mod:RCtrl"},{"label":"Chord","combo":["RCtrl","A"]}
    ]]}"#,
        )
        .unwrap(),
    ];
    a.profile.layout = "voice".into();
    a.items = ui::items(&a, a.bounds());
    a
}

fn transitions() -> Vec<(u16, bool)> {
    input::TRANSITIONS.with_borrow_mut(std::mem::take)
}

#[test]
fn voice_key_follows_mouse_and_touch_without_repeat_or_extra_tap() {
    for (id, code) in [(0, VK_RCONTROL), (7, VK_RCONTROL), (8, VK_LCONTROL)] {
        let mut a = voice_fixture();
        a.cfg.low = true;
        let t = Instant::now();
        let p = point(&a, code);
        a.down(id, p, t);
        assert_eq!(transitions(), [(code, false)]);
        a.up(99, p, t + ms(10));
        a.tick(t + ms(500));
        a.tick(t + ms(3000));
        assert!(a.press.as_ref().unwrap().held.is_some());
        assert!(transitions().is_empty());
        a.up(id, p, t + ms(3500));
        assert_eq!(transitions(), [(code, true)]);
        assert!(a.sent.is_empty());
        a.down(id, p, t + ms(4000));
        a.up(id, p, t + ms(4030));
        assert_eq!(transitions(), [(code, false), (code, true)]);
        assert!(a.sent.is_empty());
    }
}

#[test]
fn voice_key_releases_once_on_cancel_or_teardown() {
    let mut a = voice_fixture();
    let p = point(&a, VK_RCONTROL);
    let q = point(&a, VK_LCONTROL);
    for event in [
        Event::Move(1, q),
        Event::Down(2, q),
        Event::Lost(1),
        Event::Cancel,
        Event::Pause,
        Event::Display,
        Event::Toggle,
        Event::Exit,
    ] {
        let mut a = voice_fixture();
        a.handle(Event::Down(1, p));
        assert_eq!(transitions(), [(VK_RCONTROL, false)]);
        a.handle(event);
        assert_eq!(transitions(), [(VK_RCONTROL, true)]);
        a.handle(Event::Up(1, p));
        assert!(a.sent.is_empty());
        assert!(transitions().is_empty());
    }
    a.handle(Event::Down(1, p));
    drop(a);
    assert_eq!(transitions(), [(VK_RCONTROL, false), (VK_RCONTROL, true)]);
}

#[test]
fn sticky_right_ctrl_and_chords_keep_tap_behavior() {
    let mut a = voice_fixture();
    let b = a.bounds();
    for sticky in [true, false] {
        let r = a
            .items
            .iter()
            .find(|item| match &item.hit {
                Hit::Key(Action::Modifier(VK_RCONTROL)) => sticky,
                Hit::Key(Action::Keys(keys)) => !sticky && keys == &[VK_RCONTROL, VK_A],
                _ => false,
            })
            .unwrap()
            .area;
        let p = Point {
            x: b.x + r.x + r.w / 2,
            y: b.y + r.y + r.h / 2,
        };
        a.handle(Event::Down(1, p));
        assert!(a.sent.is_empty());
        a.handle(Event::Up(1, p));
        if sticky {
            assert_eq!(a.mods.active, [VK_RCONTROL]);
        }
    }
    assert_eq!(a.sent, [vec![VK_RCONTROL, VK_A]]);
    assert!(transitions().is_empty());
}

#[test]
fn portrait_small_mode_follows_rotation_and_remembers_manual_choice() {
    use ui::settings::{Setting, apply};
    let mut a = fixture();
    let landscape = a.screen;
    let portrait = Screen {
        w: 800,
        h: 1280,
        portrait: true,
        ..landscape
    };
    a.cfg = Config::parse(br#"{"profiles":{"800x1280@96":{"small":false}}}"#).unwrap();
    a.screens[0].1 = portrait;
    a.choose(0);
    let full = a.bounds();
    assert_eq!(full.w, portrait.w);
    assert!(!a.profile.small);
    apply(&mut a, Setting::AutoSmall, 1).unwrap();
    assert!(a.bounds().w < full.w && a.bounds().h < full.h);
    apply(&mut a, Setting::AutoSmall, 1).unwrap();
    assert_eq!(a.bounds(), full);

    a.remember();
    a.screens[0].1 = landscape;
    a.choose(0);
    assert!(!a.small_mode());
    apply(&mut a, Setting::Small, 1).unwrap();
    a.remember();
    a.screens[0].1 = portrait;
    a.choose(0);
    assert_eq!(a.bounds(), full);
    apply(&mut a, Setting::Small, 1).unwrap();
    a.remember();
    a.cfg = Config::parse(&serde_json::to_vec(&a.cfg).unwrap()).unwrap();
    a.screens[0].1 = landscape;
    a.choose(0);
    assert!(a.small_mode());
    a.screens[0].1 = portrait;
    a.choose(0);
    assert!(!a.small_mode());
    apply(&mut a, Setting::Small, 1).unwrap();
    assert_eq!(a.bounds(), full);
}
