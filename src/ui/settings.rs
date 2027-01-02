use super::*;
use crate::{
    config::{Binding, Profile, Shortcut},
    platform::system,
};
use std::process::Command;
#[derive(Clone, Copy, Debug)]
pub enum Setting {
    Tab,
    Done,
    Exit,
    Startup,
    Initial,
    Collapsed,
    Monitor,
    Small,
    AutoSmall,
    Low,
    Reset,
    Light,
    Accent,
    Radius,
    Opacity,
    Background,
    Text,
    Fade,
    Pass,
    Scale,
    FontSize,
    ToolbarHeight,
    Repeat,
    Delay,
    Interval,
    Lock,
    Space,
    Erase,
    Threshold,
    Bind(usize),
    Mask(u32),
    Key,
    Apply,
    DefaultKey,
    Editor,
    Layouts,
    Log,
    Export,
    Import,
    Defaults,
    Next,
    Back,
}
use Setting::*;
pub fn items(a: &App, r: Area, d: f32) -> Vec<Item> {
    let c = &a.cfg;
    let mut items = Vec::new();
    let px = |v: f32| (v * d) as i32;
    let body = r.inset(px(10.).min(r.w / 40));
    let lines = if a.tab == 0 { 15 } else { 12 };
    let line = |i: i32| Area {
        x: body.x,
        y: body.y + body.h * i / lines,
        w: body.w,
        h: body.h * (i + 1) / lines - body.h * i / lines,
    };
    let gap = px(3.).min(body.h / 80);
    let mut add = |b: Area, s: &str, tone: Tone, op: Setting, k| {
        items.push(Item::new(
            b.inset(gap),
            s,
            tone,
            px(15.),
            if matches!(tone, Tone::Flat | Tone::Title) {
                Hit::None
            } else {
                Hit::Option(op, k)
            },
        ))
    };
    add(
        line(0).cut(0., 0.47),
        concat!("FloatKey   /   设置     v", env!("CARGO_PKG_VERSION")),
        Tone::Title,
        Done,
        0,
    );
    add(line(0).cut(0.47, 0.76), "布局编辑器", Tone::Tint, Editor, 0);
    add(line(0).cut(0.76, 1.), "完成", Tone::Accent, Done, 0);
    for (i, s) in ["常规", "外观", "按键", "手势", "快捷键", "高级"]
        .iter()
        .enumerate()
    {
        add(
            line(1).cut(i as f32 / 6., (i + 1) as f32 / 6.),
            s,
            if i == a.tab {
                Tone::Accent
            } else {
                Tone::Panel
            },
            Tab,
            i as i32,
        );
    }
    let mut n = 2;
    let mut row = |name: &str, value: String, op: Setting, step: bool, on: bool| {
        let b = line(n);
        n += 1;
        add(b.cut(0., 0.46), name, Tone::Flat, op, 1);
        if step {
            add(b.cut(0.46, 0.58), "−", Tone::Panel, op, -1);
            add(b.cut(0.58, 0.88), &value, Tone::Tint, op, 1);
            add(b.cut(0.88, 1.), "+", Tone::Panel, op, 1);
        } else {
            add(
                b.cut(0.46, 1.),
                &value,
                if on { Tone::Accent } else { Tone::Panel },
                op,
                1,
            );
        }
    };
    macro_rules! toggle {
        ($s:expr,$v:expr,$k:expr) => {{
            let b = $v;
            row($s, if b { "已开启" } else { "已关闭" }.into(), $k, false, b)
        }};
    }
    macro_rules! adjust {
        ($s:expr,$v:expr,$k:expr) => {
            row($s, $v.to_string(), $k, true, false)
        };
    }
    let pct = |v: f32| format!("{:.0}%", v * 100.);
    match a.tab {
        0 => {
            toggle!("登录时启动", a.startup, Startup);
            toggle!("启动时收起", c.collapsed, Collapsed);
            adjust!(
                "启动布局",
                c.initial.as_deref().unwrap_or("上次使用"),
                Initial
            );
            adjust!(
                "显示器",
                format!("{} / {}", a.monitor + 1, a.screens.len()),
                Monitor
            );
            toggle!("小屏模式", a.small_mode(), Small);
            toggle!("竖屏时自动开启小屏模式", c.auto_small, AutoSmall);
            toggle!("低带宽模式", c.low, Low);
            adjust!("键盘大小", pct(a.profile.scale), Scale);
            adjust!("菜单栏高度", c.toolbar_height, ToolbarHeight);
            adjust!("文字大小", format!("{}%", c.font_percent), FontSize);
            row("位置与大小", "一键复位".into(), Reset, false, false);
        }
        1 => {
            row(
                "主题",
                if c.light { "浅色" } else { "深色" }.into(),
                Light,
                false,
                false,
            );
            adjust!("主题色", ["薄荷", "蓝色", "紫色", "琥珀"][c.accent], Accent);
            adjust!("圆角", c.radius, Radius);
            adjust!(
                "整体不透明度",
                pct(c.opacity.unwrap_or(a.layout().opacity)),
                Opacity
            );
            adjust!("背景不透明度", pct(c.background.unwrap_or(1.)), Background);
            adjust!("文字强度", pct(c.text.unwrap_or(1.)), Text);
            toggle!("空闲淡化", c.fade, Fade);
            toggle!("间隙穿透", c.pass_gaps, Pass);
        }
        2 => {
            toggle!("长按连续输入", c.repeat, Repeat);
            adjust!("长按延迟", format!("{} ms", c.delay), Delay);
            adjust!("重复间隔", format!("{} ms", c.interval), Interval);
            toggle!("双击锁定修饰键", c.lock, Lock);
            toggle!("空格滑动移光标", c.space, Space);
            toggle!("退格左滑删词", c.erase, Erase);
        }
        3 => {
            adjust!("滑动距离", format!("{} px", c.threshold), Threshold);
            for (i, s) in [
                "悬浮球上滑",
                "悬浮球下滑",
                "悬浮球双击",
                "标题左滑",
                "标题右滑",
                "标题下滑",
                "标题双击",
            ]
            .iter()
            .enumerate()
            {
                adjust!(s, c.bindings[i].label(), Bind(i));
            }
        }
        4 => {
            for (bit, label) in [(2, "Ctrl"), (1, "Alt"), (4, "Shift"), (8, "Win")] {
                toggle!(label, a.draft.mask & bit != 0, Mask(bit));
            }
            adjust!("主键", a.draft.label().split(" + ").last().unwrap(), Key);
            row("应用快捷键", a.draft.label(), Apply, false, true);
            row(
                "恢复默认快捷键",
                Shortcut::default().label(),
                DefaultKey,
                false,
                false,
            );
        }
        _ => {
            for (name, value, op) in [
                ("布局编辑器", "打开编辑器", Editor),
                ("JSON 布局", "打开目录", Layouts),
                ("诊断日志", "打开日志", Log),
                ("设置备份", "导出到配置目录", Export),
                ("读取设置备份", "导入设置", Import),
                ("还原程序设置", "恢复默认", Defaults),
            ] {
                row(name, value.into(), op, false, false);
            }
        }
    }
    let status = if let Some((msg, _)) = &a.notice {
        msg.clone()
    } else if a.tab == 4 {
        if a.bound {
            format!("当前快捷键   {}", a.cfg.hotkey.label())
        } else {
            "快捷键被占用，请修改".into()
        }
    } else {
        match a.tab {
            0 => format!(
                "{}   ·   {} × {}   ·   {}%",
                a.client,
                a.screen.w,
                a.screen.h,
                a.screen.dpi * 100 / 96
            ),
            1 => "主题和透明度将在返回键盘后生效".into(),
            2 => "锁定后单击修饰键解锁，滑出按键可取消".into(),
            3 => "快速竖滑触发动作，慢拖移动悬浮球".into(),
            _ => "备份文件为配置目录中的 backup.json".into(),
        }
    };
    items.push(Item::new(
        line(lines - 2),
        status,
        Tone::Hint,
        px(13.),
        Hit::None,
    ));
    for (i, (name, op)) in [("切换布局", Next), ("返回键盘", Back), ("退出程序", Exit)]
        .into_iter()
        .enumerate()
    {
        items.push(Item::new(
            line(lines - 1)
                .cut(i as f32 / 3., (i + 1) as f32 / 3.)
                .inset(gap),
            name,
            if i == 2 { Tone::Alert } else { Tone::Tint },
            px(14.),
            Hit::Option(op, 1),
        ));
    }
    items
}
fn rotate(i: usize, k: i32, n: usize) -> usize {
    (i as i32 + k).rem_euclid(n as i32) as usize
}
fn alpha(v: Option<f32>, k: i32, min: f32) -> Option<f32> {
    Some((v.unwrap_or(1.) + k as f32 * 0.05).clamp(min, 1.))
}
pub fn apply(a: &mut App, op: Setting, k: i32) -> Result<(), String> {
    let initial_opacity = a.layout().opacity;
    let c = &mut a.cfg;
    match op {
        Done | Back => a.mode(Mode::Keys),
        Exit => a.exit = true,
        Tab => a.tab = k as usize,
        Startup => {
            system::set_startup(!a.startup).map_err(|e| e.to_string())?;
            a.startup = !a.startup;
        }
        Initial => {
            let i = a
                .layouts
                .iter()
                .position(|l| Some(&l.id) == c.initial.as_ref())
                .map_or(0, |v| v + 1);
            let j = rotate(i, k, a.layouts.len() + 1);
            c.initial = j.checked_sub(1).map(|n| a.layouts[n].id.clone());
        }
        Collapsed => c.collapsed ^= true,
        Monitor => a.switch_monitor(rotate(a.monitor, k, a.screens.len())),
        Small => {
            a.profile.small = !a.small_mode();
            a.profile.skip_auto_small = a.screen.portrait && !a.profile.small;
        }
        AutoSmall => c.auto_small ^= true,
        Low => c.low ^= true,
        Reset => {
            a.profile = Profile {
                layout: a.profile.layout.clone(),
                ..Profile::default()
            };
            a.mode(Mode::Keys);
        }
        Light => c.light ^= true,
        Accent => c.accent = rotate(c.accent, k, 4),
        Radius => c.radius = (c.radius + k * 2).clamp(0, 18),
        Opacity => c.opacity = alpha(c.opacity.or(Some(initial_opacity)), k, 0.3),
        Background => c.background = alpha(c.background, k, 0.1),
        Text => c.text = alpha(c.text, k, 0.35),
        Fade => c.fade ^= true,
        Pass => c.pass_gaps ^= true,
        Scale => a.profile.scale = (a.profile.scale + k as f32 * 0.1).clamp(0.5, 1.8),
        FontSize => c.font_percent = (c.font_percent + k * 10).clamp(80, 200),
        ToolbarHeight => c.toolbar_height = (c.toolbar_height + k * 4).clamp(32, 120),
        Repeat => c.repeat ^= true,
        Delay => c.delay = (c.delay as i32 + 50 * k).clamp(200, 1000) as u64,
        Interval => c.interval = (c.interval as i32 + 10 * k).clamp(35, 250) as u64,
        Lock => c.lock ^= true,
        Space => c.space ^= true,
        Erase => c.erase ^= true,
        Threshold => c.threshold = (c.threshold + 4 * k).clamp(16, 80),
        Bind(n) => {
            let list = Binding::ALL;
            let idx = list.iter().position(|v| v == &c.bindings[n]).unwrap();
            c.bindings[n] = list[rotate(idx, k, list.len())].clone();
        }
        Mask(bit) => a.draft.mask ^= bit,
        Key => {
            let list: Vec<u16> = (65..=90).chain(48..=57).chain(112..=122).collect();
            let idx = list.iter().position(|&v| v == a.draft.key).unwrap();
            a.draft.key = list[rotate(idx, k, list.len())];
        }
        Apply | DefaultKey => {
            let key = if matches!(op, DefaultKey) {
                Shortcut::default()
            } else {
                a.draft
            };
            a.bind(key)?;
            a.message("快捷键已更新");
        }
        Editor => {
            Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
                .arg("--editor")
                .arg(&a.profile.layout)
                .spawn()
                .map_err(|e| e.to_string())?;
            a.mode(Mode::Ball);
        }
        Layouts => {
            Command::new("explorer.exe")
                .arg(crate::config::root().join("layouts"))
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        Log => {
            Command::new("notepad.exe")
                .arg(crate::config::root().join("floatkey.log"))
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        Export => {
            a.remember();
            a.cfg.save("backup.json").map_err(|e| e.to_string())?;
            a.message("已导出 backup.json");
        }
        Import | Defaults => {
            let cfg = if matches!(op, Defaults) {
                Config::default()
            } else {
                Config::read("backup.json").map_err(|e| e.to_string())?
            };
            // Keep a rollback copy when replacing the complete settings map.
            a.remember();
            a.cfg
                .save("before-import.json")
                .map_err(|e| e.to_string())?;
            a.bind(cfg.hotkey)?;
            a.cfg = cfg;
            a.refresh();
            a.message("设置已更新");
        }
        Next => {
            a.cycle(true);
            a.mode(Mode::Keys);
        }
    }
    a.changed();
    Ok(())
}
