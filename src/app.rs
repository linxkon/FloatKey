use crate::{
    config::{self, Binding, Config, Profile, Shortcut},
    keyboard::{
        engine,
        gesture::{self, Modifiers, Press},
        layout::{self, Action, Layout, Step},
    },
    platform::{
        display::{self, Bounds, Screen},
        input, system,
        window::{self, Event, Point, Window},
    },
    ui::{self, Hit, Item},
};
use std::{
    collections::BTreeMap,
    io,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Ball,
    Keys,
    Settings,
}
struct Sequence {
    target: usize,
    due: Instant,
    steps: std::vec::IntoIter<Step>,
}

pub struct App {
    // Drop DirectComposition before destroying its HWND.
    gpu: Option<Box<ui::gpu::Surface>>,
    pub win: Window,
    pub cfg: Config,
    pub profile: Profile,
    pub layouts: Vec<Layout>,
    pub screen: Screen,
    pub screens: Vec<(String, Screen)>,
    pub monitor: usize,
    pub client: String,
    pub mode: Mode,
    pub tab: usize,
    pub mods: Modifiers,
    pub caps: bool,
    pub startup: bool,
    pub bound: bool,
    pub draft: Shortcut,
    pub press: Option<Press>,
    pub notice: Option<(String, Instant)>,
    pub faded: bool,
    pub exit: bool,
    idle: Instant,
    dirty: Option<Instant>,
    reload: Option<Instant>,
    restore: Option<Instant>,
    caps_due: Option<Instant>,
    tap: Option<(Mode, Instant)>,
    points: BTreeMap<u32, Point>,
    pinch: Option<(f32, f32)>,
    items: Vec<Item>,
    redraw: bool,
    paused: bool,
    sequence: Option<Sequence>,
    #[cfg(test)]
    test_target: usize,
    #[cfg(test)]
    sent_text: Vec<String>,
    #[cfg(test)]
    sent: Vec<Vec<u16>>,
}
fn primary_down() -> bool {
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        GetAsyncKeyState(button as i32) < 0
    }
}
fn caps() -> bool {
    unsafe { GetKeyState(VK_CAPITAL as i32) & 1 != 0 }
}
impl App {
    fn state(win: Window, cfg: Config, screen: Screen, screens: Vec<(String, Screen)>) -> Self {
        Self {
            gpu: None,
            win,
            profile: Profile::default(),
            layouts: layout::builtins(),
            screen,
            screens,
            monitor: 0,
            client: String::new(),
            mode: if cfg.collapsed {
                Mode::Ball
            } else {
                Mode::Keys
            },
            tab: 0,
            mods: Modifiers::default(),
            caps: caps(),
            startup: system::startup(),
            bound: false,
            draft: cfg.hotkey,
            cfg,
            press: None,
            notice: None,
            faded: false,
            exit: false,
            idle: Instant::now(),
            dirty: None,
            reload: None,
            restore: None,
            caps_due: None,
            tap: None,
            points: BTreeMap::new(),
            pinch: None,
            items: vec![],
            redraw: true,
            paused: false,
            sequence: None,
            #[cfg(test)]
            test_target: 1,
            #[cfg(test)]
            sent_text: vec![],
            #[cfg(test)]
            sent: vec![],
        }
    }
    fn new() -> io::Result<Self> {
        let win = Window::new()?;
        let cfg = match Config::read("settings.json") {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Config::default(),
            Err(e) => {
                tracing::warn!("Invalid settings: {e}");
                std::fs::copy(
                    config::root().join("settings.json"),
                    config::root().join("settings.invalid.json"),
                )?;
                Config::default()
            }
        };
        let screens = display::monitors();
        let screen = screens
            .first()
            .ok_or_else(|| io::Error::other("无法获取屏幕"))?
            .1;
        let result = config::load();
        let mut a = Self::state(win, cfg, screen, screens);
        a.install(result);
        a.refresh();
        if let Some(id) = a.cfg.initial.clone() {
            a.select(id);
        }
        if let Err(e) = a.bind(a.cfg.hotkey) {
            a.message(&e)
        }
        system::watch(a.win.hwnd);
        Ok(a)
    }
    pub fn bind(&mut self, key: Shortcut) -> Result<(), String> {
        if !key.valid() {
            return Err("请选 Ctrl、Alt 或 Win 作为修饰键".into());
        }
        if (!self.bound || self.cfg.hotkey != key) && !self.win.bind(key) {
            return Err(format!("{} 已被占用", key.label()));
        }
        self.bound = true;
        self.cfg.hotkey = key;
        self.draft = key;
        Ok(())
    }
    pub fn message(&mut self, s: &str) {
        self.notice = Some((s.into(), Instant::now() + ms(3200)));
        self.redraw = true;
    }
    pub fn changed(&mut self) {
        self.dirty = Some(Instant::now() + ms(350));
        self.redraw = true;
    }
    pub fn layout(&self) -> &Layout {
        &self.layouts[self.index()]
    }
    pub fn index(&self) -> usize {
        self.layouts
            .iter()
            .position(|l| l.id == self.profile.layout)
            .unwrap_or(0)
    }
    fn install(&mut self, result: Result<Vec<Layout>, String>) {
        match result {
            Ok(v) => {
                self.layouts = v;
                self.profile.layout = self.layout().id.clone();
                self.cancel();
                self.redraw = true;
            }
            Err(e) => {
                tracing::warn!("{e}");
                self.message(&e);
            }
        }
    }
    fn screen_id(&self) -> String {
        format!("{}/{}", self.screens[self.monitor].0, self.screen.id())
    }
    pub fn remember(&mut self) {
        self.cfg.profiles.insert(
            format!("{}/{}", self.client, self.screen_id()),
            self.profile.clone(),
        );
    }
    fn save(&mut self) {
        self.dirty = None;
        self.remember();
        if let Err(e) = self.cfg.save("settings.json") {
            self.message(&e.to_string());
        }
    }
    fn choose(&mut self, i: usize) {
        self.cancel();
        self.monitor = i;
        self.screen = self.screens[i].1;
        self.profile = self
            .cfg
            .profile(&self.client, &self.screen_id(), &self.screen.id());
        self.profile.layout = self.layout().id.clone();
        self.redraw = true;
    }
    pub fn switch_monitor(&mut self, i: usize) {
        self.remember();
        self.cfg
            .monitors
            .insert(self.client.clone(), self.screens[i].0.clone());
        self.choose(i);
        self.changed();
    }
    pub fn refresh(&mut self) {
        let screens = display::monitors();
        if screens.is_empty() {
            return;
        }
        self.client = display::client();
        self.screens = screens;
        let i = self
            .screens
            .iter()
            .position(|(name, _)| Some(name) == self.cfg.monitors.get(&self.client))
            .unwrap_or(0);
        self.choose(i);
    }
    fn cancel(&mut self) {
        self.sequence = None;
        self.press = None;
        self.points.clear();
        self.pinch = None;
        self.tap = None;
        self.mods = Modifiers::default();
        self.redraw = true;
    }
    pub fn mode(&mut self, m: Mode) {
        self.cancel();
        self.mode = m;
        self.idle = Instant::now();
        self.faded = false;
        if m == Mode::Settings {
            self.tab = 0;
            self.draft = self.cfg.hotkey;
        }
    }
    fn select(&mut self, id: String) {
        self.sequence = None;
        if self.layouts.iter().any(|l| l.id == id) {
            self.profile.layout = id;
            self.mods = Modifiers::default();
            self.changed();
        } else {
            self.message(&format!("找不到布局 {id}"))
        }
    }
    pub fn cycle(&mut self, forward: bool) {
        let n = self.layouts.len();
        let i = (self.index() + if forward { 1 } else { n - 1 }) % n;
        self.select(self.layouts[i].id.clone());
    }
    fn gesture(&mut self, i: usize) {
        use Binding::*;
        match self.cfg.bindings[i] {
            Off => return,
            Settings => return self.mode(Mode::Settings),
            Hide => return self.mode(Mode::Ball),
            Reset => {
                self.profile = Profile {
                    layout: self.profile.layout.clone(),
                    ..Default::default()
                };
                self.changed();
            }
            Next => self.cycle(true),
            Previous => self.cycle(false),
            Codex => self.select("codex".into()),
            Mini => self.select("mini".into()),
            Classic => self.select("classic".into()),
            Open => {}
        }
        self.mode(Mode::Keys);
    }
    fn foreground(&self) -> usize {
        #[cfg(test)]
        if self.win.hwnd.is_null() {
            return self.test_target;
        }
        unsafe { GetForegroundWindow() as usize }
    }
    fn send(&mut self, target: usize, keys: &[u16]) -> bool {
        #[cfg(test)]
        if self.win.hwnd.is_null() {
            self.sent.push(engine::chord(&self.mods.active, keys));
            self.mods.consume();
            return true;
        }
        if target == 0 || self.foreground() != target {
            self.message("输入目标已改变，已停止发送");
            return false;
        }
        let combo = engine::chord(&self.mods.active, keys);
        self.mods.consume();
        if let Err(e) = input::send(self.win.hwnd, target, &combo) {
            self.message(e);
            return false;
        }
        if keys == [VK_CAPITAL] {
            self.caps_due = Some(Instant::now() + ms(70));
        }
        true
    }
    fn send_text(&mut self, target: usize, text: &str) -> bool {
        self.mods.consume();
        #[cfg(test)]
        if self.win.hwnd.is_null() {
            self.sent_text.push(text.into());
            return true;
        }
        if let Err(e) = input::send_text(self.win.hwnd, target, text) {
            self.message(e);
            return false;
        }
        true
    }
    // Dispatch at most one input per turn. While waiting, the normal message
    // loop can still cancel playback or detect a change of foreground window.
    fn advance_sequence(&mut self, now: Instant) {
        let Some(mut run) = self.sequence.take() else {
            return;
        };
        if run.target == 0 || self.foreground() != run.target {
            self.message("输入目标已改变，序列已停止");
            return;
        }
        if now < run.due {
            self.sequence = Some(run);
            return;
        }
        run.due = now;
        match run.steps.next() {
            Some(Step::Keys(keys)) => {
                if !self.send(run.target, &keys) {
                    return;
                }
            }
            Some(Step::Text(text)) => {
                if !self.send_text(run.target, &text) {
                    return;
                }
            }
            Some(Step::Delay(n)) => run.due += ms(n),
            None => return,
        }
        while let Some(&Step::Delay(n)) = run.steps.as_slice().first() {
            run.steps.next();
            run.due += ms(n);
        }
        if run.steps.len() > 0 {
            self.sequence = Some(run);
        }
    }
    fn action(&mut self, hit: Hit, target: usize, now: Instant) {
        match hit {
            Hit::Key(a) => match a {
                Action::Keys(v) => {
                    self.send(target, &v);
                }
                Action::Text(text) => {
                    self.send_text(target, &text);
                }
                Action::Sequence(steps) => {
                    self.mods = Modifiers::default();
                    self.sequence = Some(Sequence {
                        target,
                        due: now,
                        steps: steps.into_iter(),
                    });
                }
                Action::Modifier(key) => self.mods.tap(key, self.cfg.lock, now),
                Action::Settings => self.mode(Mode::Settings),
                Action::Hide => self.mode(Mode::Ball),
                Action::Next => self.cycle(true),
                Action::Layout(id) => self.select(id),
            },
            Hit::Ball | Hit::Title => {
                if self
                    .tap
                    .take()
                    .is_some_and(|(m, until)| m == self.mode && now <= until)
                {
                    self.gesture(if self.mode == Mode::Ball { 2 } else { 6 })
                } else {
                    self.tap = Some((self.mode, now + ms(270)))
                }
            }
            Hit::Option(op, k) => {
                if let Err(e) = ui::settings::apply(self, op, k) {
                    self.message(&e)
                }
            }
            _ => {}
        }
    }
    pub fn small_mode(&self) -> bool {
        self.profile.small
            || (self.screen.portrait && self.cfg.auto_small && !self.profile.skip_auto_small)
    }
    fn bounds(&self) -> Bounds {
        self.screen.bounds(
            &self.profile,
            self.layout(),
            self.small_mode(),
            self.mode == Mode::Ball,
            self.mode == Mode::Settings,
            self.cfg.toolbar_height,
        )
    }
    fn paint(&mut self) -> io::Result<()> {
        if !self.redraw || self.paused {
            return Ok(());
        }
        self.redraw = false;
        let b = self.bounds();
        self.items = ui::items(self, b);
        let mut surface = match self.gpu.take() {
            Some(surface) => surface,
            None => Box::new(ui::gpu::Surface::new(self.win.hwnd)?),
        };
        surface.render(self, &self.items, b)?;
        self.gpu = Some(surface);
        Ok(())
    }
    fn down(&mut self, id: u32, p: Point, now: Instant) {
        self.sequence = None;
        if self.points.contains_key(&id) {
            self.cancel();
        }
        self.points.insert(id, p);
        if self.points.len() > 1 {
            self.press = None;
            self.tap = None;
            self.redraw = true;
            if self.mode == Mode::Keys && self.points.len() == 2 {
                self.pinch = Some((self.distance().max(1.), self.profile.scale));
            }
            return;
        }
        let b = self.bounds();
        let Some(index) = self
            .items
            .iter()
            .position(|i| i.area.contains(p.x - b.x, p.y - b.y))
            .or_else(|| (self.mode == Mode::Ball).then_some(0))
        else {
            return;
        };
        let hit = self.items[index].hit.clone();
        if !matches!(hit, Hit::Title | Hit::Ball) {
            self.tap = None;
        }
        let repeat = if gesture::repeats(&hit) && self.cfg.repeat {
            Some(now + ms(self.cfg.delay))
        } else {
            None
        };
        let target = self.foreground();
        // Plain sided Ctrl keys follow the pointer. Sticky modifiers and
        // chords keep their existing tap/lock and atomic send semantics.
        let held = if let Some(code @ (VK_LCONTROL | VK_RCONTROL)) = gesture::single(&hit)
            && self.mods.active.is_empty()
        {
            match input::hold(self.win.hwnd, target, code) {
                Ok(key) => Some(key),
                Err(e) => {
                    self.points.remove(&id);
                    self.message(e);
                    return;
                }
            }
        } else {
            None
        };
        self.redraw |= !self.cfg.low || held.is_some();
        self.press = Some(Press {
            held,
            index,
            hit,
            id,
            origin: p,
            pos: p,
            bounds: b,
            start: now,
            repeat,
            repeated: false,
            cancel: false,
            steps: 0,
            target,
            monitor_mouse: id == 0 && primary_down(),
            dragging: false,
        });
    }
    fn distance(&self) -> f32 {
        let mut iter = self.points.values();
        iter.next().unwrap().distance(*iter.next().unwrap())
    }
    fn limit(&self) -> i32 {
        (self.cfg.threshold as f32 * self.screen.factor()) as i32
    }
    fn drag(&mut self, v: &Press, snap: bool) {
        let d = self.screen.factor();
        let mut pos = self.screen.moved(
            v.bounds,
            (v.pos.x - v.origin.x) as f32 / d,
            (v.pos.y - v.origin.y) as f32 / d,
        );
        if snap {
            for x in &mut pos {
                if *x < 0.05 {
                    *x = 0.
                } else if *x > 0.95 {
                    *x = 1.
                }
            }
        }
        if self.mode == Mode::Ball {
            self.profile.ball = pos
        } else {
            self.profile.pos = pos
        }
        let b = self.bounds();
        self.win.slide(b.x, b.y);
        self.dirty = Some(Instant::now() + ms(350));
    }
    fn motion(&mut self, id: u32, p: Point, now: Instant) {
        let Some(point) = self.points.get_mut(&id) else {
            return;
        };
        *point = p;
        if let Some((initial, scale)) = self.pinch {
            if self.points.len() == 2 {
                self.profile.scale = (scale * self.distance() / initial).clamp(0.5, 1.8);
                self.changed();
            }
            return;
        }
        let Some(mut v) = self.press.take() else {
            return;
        };
        if id == v.id && !v.cancel {
            v.pos = p;
            let dx = p.x - v.origin.x;
            let dy = p.y - v.origin.y;
            let limit = self.limit();
            let moved = p.distance(v.origin) > 6. * self.screen.factor();
            let inside = self.items[v.index]
                .area
                .contains(p.x - v.bounds.x, p.y - v.bounds.y);
            match &v.hit {
                Hit::Grip | Hit::Ball => {
                    if moved
                        && (matches!(v.hit, Hit::Grip)
                            || v.dragging
                            || dx.abs() >= dy.abs()
                            || now - v.start > ms(310))
                    {
                        self.tap = None;
                        v.dragging = true;
                        self.drag(&v, false);
                    }
                }
                Hit::Title => {}
                _ if gesture::single(&v.hit) == Some(VK_SPACE)
                    && self.cfg.space
                    && dy.abs() < self.items[v.index].area.h / 2 =>
                {
                    let steps = dx / (limit / 2).max(1);
                    if steps != v.steps {
                        let key = if steps > v.steps { VK_RIGHT } else { VK_LEFT };
                        for _ in 0..(steps - v.steps).abs().min(16) {
                            if !self.send(v.target, &[key]) {
                                v.cancel = true;
                                break;
                            }
                        }
                        v.steps = steps;
                        v.repeated = true;
                    } else if !inside && !v.repeated {
                        v.cancel = true;
                    }
                }
                _ if gesture::single(&v.hit) == Some(VK_BACK)
                    && self.cfg.erase
                    && dx < 0
                    && dy.abs() < limit
                    && !v.repeated =>
                {
                    if dx <= -limit {
                        self.send(v.target, &[VK_CONTROL, VK_BACK]);
                        v.cancel = true;
                    } else if !inside {
                        v.repeat = None;
                    }
                }
                _ if !inside => {
                    v.cancel = true;
                }
                _ => {}
            }
            if v.cancel {
                v.held = None;
                v.repeat = None;
                self.redraw = true;
            }
        }
        self.press = Some(v);
    }
    fn up(&mut self, id: u32, p: Point, now: Instant) {
        if !self.points.contains_key(&id) {
            return;
        }
        self.motion(id, p, now);
        self.points.remove(&id);
        if self.points.is_empty() {
            self.pinch = None;
        }
        let Some(v) = self.press.take() else { return };
        if v.held.is_some() {
            self.redraw = true;
            return;
        }
        self.redraw |= !self.cfg.low
            || !matches!(v.hit, Hit::Key(Action::Keys(_)))
            || !self.mods.active.is_empty();
        if v.cancel || v.repeated || v.id != id {
            return;
        }
        if !matches!(v.hit, Hit::Grip | Hit::Ball | Hit::Title)
            && !self.items[v.index]
                .area
                .contains(p.x - v.bounds.x, p.y - v.bounds.y)
        {
            return;
        }
        if v.dragging {
            self.drag(&v, true);
            return;
        }
        if matches!(v.hit, Hit::Ball | Hit::Title) {
            let dx = p.x - v.origin.x;
            let dy = p.y - v.origin.y;
            if let Some(i) = gesture::swipe(dx, dy, self.limit(), matches!(v.hit, Hit::Ball)) {
                self.tap = None;
                self.gesture(i);
                return;
            }
            if p.distance(v.origin) > 8. * self.screen.factor() {
                return;
            }
        }
        self.action(v.hit, v.target, now);
    }
    fn tick(&mut self, now: Instant) {
        if self.dirty.is_some_and(|t| t <= now) {
            self.save()
        }
        if self.reload.is_some_and(|t| t <= now) {
            self.reload = None;
            self.install(config::load());
        }
        if self.restore.is_some_and(|t| t <= now) {
            self.restore = None;
            self.remember();
            self.refresh();
            self.win.show();
        }
        if self.notice.as_ref().is_some_and(|(_, t)| *t <= now) {
            self.notice = None;
            self.redraw = true;
        }
        if self.caps_due.is_some_and(|t| t <= now) {
            self.caps_due = None;
            let c = caps();
            self.redraw |= self.caps != c;
            self.caps = c;
        }
        if self.paused {
            return;
        }
        self.advance_sequence(now);
        if let Some(mut v) = self.press.take() {
            if matches!(v.hit, Hit::Ball)
                && !v.dragging
                && v.origin.distance(v.pos) < 6. * self.screen.factor()
                && now >= v.start + ms(550)
            {
                self.mode(Mode::Settings);
            } else {
                if v.repeat.is_some_and(|t| now >= t)
                    && let Some(key) = gesture::single(&v.hit)
                {
                    self.redraw |= !self.mods.active.is_empty();
                    if self.send(v.target, &[key]) {
                        v.repeat = Some(now + ms(self.cfg.interval));
                        v.repeated = true;
                    } else {
                        v.repeat = None;
                        v.cancel = true;
                    }
                }
                self.press = Some(v);
            }
        }
        if let Some((m, t)) = self.tap
            && now >= t
            && self.press.is_none()
        {
            self.tap = None;
            if m == Mode::Ball {
                self.mode(Mode::Keys)
            } else {
                self.cycle(true)
            }
        }
        if self.cfg.fade
            && !self.faded
            && self.mode != Mode::Settings
            && self.points.is_empty()
            && now >= self.idle + ms(8000)
        {
            self.faded = true;
            self.redraw = true;
        }
    }
    fn schedule(&mut self) {
        let now = Instant::now();
        if self.mode == Mode::Keys
            && !self.paused
            && self
                .layout()
                .rows
                .iter()
                .flatten()
                .any(|k| matches!(&k.action,Action::Keys(v) if v==&[VK_CAPITAL]))
        {
            self.caps_due.get_or_insert(now + ms(800));
        }
        let mut next = [
            self.dirty,
            self.reload,
            self.restore,
            self.caps_due,
            self.notice.as_ref().map(|(_, t)| *t),
        ]
        .into_iter()
        .flatten()
        .min();
        let mut plan = |t| next = Some(next.map_or(t, |x| x.min(t)));
        if let Some(run) = &self.sequence {
            plan(run.due.min(now + ms(40)));
        }
        if let Some(v) = &self.press {
            // A non-activating window may lose mouse input outside its bounds.
            if v.monitor_mouse {
                plan(now + ms(35));
            }
            if matches!(v.hit, Hit::Ball)
                && !v.dragging
                && v.origin.distance(v.pos) < 6. * self.screen.factor()
            {
                plan(v.start + ms(550))
            }
            if let Some(t) = v.repeat {
                plan(t)
            }
        } else if let Some((_, t)) = self.tap {
            plan(t)
        }
        if !self.paused
            && self.cfg.fade
            && !self.faded
            && self.mode != Mode::Settings
            && self.points.is_empty()
        {
            plan(self.idle + ms(8000));
        }
        self.win
            .timer(next.map(|t| t.saturating_duration_since(now)));
    }
    fn handle(&mut self, e: Event) {
        let now = Instant::now();
        if matches!(e, Event::Down(..) | Event::Up(..) | Event::Move(..)) {
            if self.paused {
                return;
            }
            self.idle = now;
            self.redraw |= self.faded;
            self.faded = false;
        }
        match e {
            Event::Exit => {
                self.cancel();
                self.exit = true;
            }
            Event::Show => self.mode(Mode::Keys),
            Event::UseLayout(id) => {
                self.install(config::load());
                self.select(id);
                self.mode(Mode::Keys);
            }
            Event::Toggle => self.mode(if self.mode == Mode::Ball {
                Mode::Keys
            } else {
                Mode::Ball
            }),
            Event::Settings => self.mode(Mode::Settings),
            Event::Cancel => self.cancel(),
            Event::RestoreTray => self.win.tray(windows_sys::Win32::UI::Shell::NIM_ADD),
            Event::Pause => {
                self.cancel();
                self.paused = true;
                self.restore = None;
                self.gpu = None;
            }
            Event::Lost(id) => {
                if self.points.contains_key(&id) {
                    self.cancel()
                }
            }
            Event::Resume => {
                self.paused = false;
                self.restore = Some(now + ms(250));
            }
            Event::Display => {
                if self.paused {
                    return;
                }
                self.cancel();
                self.restore = Some(now + ms(250));
            }
            Event::Reload => {
                self.sequence = None;
                self.reload = Some(now + ms(125));
            }
            Event::Tick => {
                if self.press.as_ref().is_some_and(|v| v.monitor_mouse) {
                    let mut pt = windows_sys::Win32::Foundation::POINT::default();
                    unsafe {
                        if !primary_down() || GetCursorPos(&mut pt) == 0 {
                            self.cancel();
                        } else {
                            self.motion(0, Point { x: pt.x, y: pt.y }, now);
                        }
                    }
                }
            }
            Event::Down(id, p) => self.down(id, p, now),
            Event::Up(id, p) => self.up(id, p, now),
            Event::Move(id, p) => self.motion(id, p, now),
        }
        self.tick(now);
    }
}
fn render_error(e: io::Error) -> io::Error {
    io::Error::other(format!(
        "GPUI 绘制失败，请检查 Direct3D 11、DirectComposition 和 DirectWrite 是否可用。\n{e}"
    ))
}
pub fn run() -> io::Result<()> {
    let mut a = App::new()?;
    a.paint().map_err(render_error)?;
    a.win.show();
    a.schedule();
    let mut retrying = false;
    let mut msg = MSG::default();
    while !a.exit {
        unsafe {
            let result = GetMessageW(&mut msg, null_mut(), 0, 0);
            if result < 0 {
                return Err(io::Error::last_os_error());
            }
            if result == 0 {
                break;
            }
            DispatchMessageW(&msg);
        }
        for e in window::drain() {
            a.handle(e);
        }
        if let Err(e) = a.paint() {
            tracing::warn!("绘制失败 {e}");
            // A failed paint drops the old device. Give the display time to
            // recover once, then report the error instead of looping forever.
            if retrying {
                a.cancel();
                a.save();
                return Err(render_error(e));
            }
            retrying = true;
            a.restore = Some(Instant::now() + ms(1500));
        } else if a.gpu.is_some() {
            retrying = false;
        }
        a.schedule();
    }
    a.cancel();
    a.save();
    Ok(())
}

#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod tests;
