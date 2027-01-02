use crate::keyboard::layout::{self, Layout};

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Profile {
    pub layout: String,
    pub scale: f32,
    pub pos: [f32; 2],
    pub ball: [f32; 2],
    pub small: bool,
    // Older profiles saved small=false even when the user never touched the switch.
    pub skip_auto_small: bool,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            layout: "codex".into(),
            scale: 1.,
            pos: [0.5, 0.97],
            ball: [1., 0.73],
            small: false,
            skip_auto_small: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Shortcut {
    pub mask: u32,
    pub key: u16,
}
impl Default for Shortcut {
    fn default() -> Self {
        Self { mask: 3, key: 75 }
    }
}
impl Shortcut {
    pub fn label(self) -> String {
        let mut s = String::new();
        for (bit, name) in [(2, "Ctrl"), (1, "Alt"), (4, "Shift"), (8, "Win")] {
            if self.mask & bit != 0 {
                s.push_str(name);
                s.push_str(" + ")
            }
        }
        s.push_str(&match self.key {
            112..=122 => format!("F{}", self.key - 111),
            _ => char::from_u32(self.key.into()).unwrap_or('?').to_string(),
        });
        s
    }
    pub fn valid(self) -> bool {
        self.mask < 16 && self.mask & 11 != 0 && matches!(self.key,48..=57|65..=90|112..=122)
    }
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub enum Binding {
    #[default]
    Off,
    Next,
    Previous,
    Codex,
    Mini,
    Classic,
    Settings,
    Reset,
    Hide,
    Open,
}
impl Binding {
    pub const ALL: [Self; 10] = [
        Self::Off,
        Self::Next,
        Self::Previous,
        Self::Codex,
        Self::Mini,
        Self::Classic,
        Self::Settings,
        Self::Reset,
        Self::Hide,
        Self::Open,
    ];
    pub fn label(&self) -> &'static str {
        match self {
            Self::Off => "关闭",
            Self::Next => "下一布局",
            Self::Previous => "上一布局",
            Self::Codex => "Codex",
            Self::Mini => "Mini",
            Self::Classic => "Classic",
            Self::Settings => "设置",
            Self::Reset => "复位",
            Self::Hide => "收起",
            Self::Open => "展开",
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub profiles: BTreeMap<String, Profile>,
    pub opacity: Option<f32>,
    pub background: Option<f32>,
    pub text: Option<f32>,
    pub fade: bool,
    pub pass_gaps: bool,
    pub light: bool,
    pub accent: usize,
    pub radius: i32,
    pub collapsed: bool,
    pub initial: Option<String>,
    pub delay: u64,
    pub interval: u64,
    pub lock: bool,
    pub repeat: bool,
    pub threshold: i32,
    pub space: bool,
    pub erase: bool,
    pub bindings: [Binding; 7],
    pub hotkey: Shortcut,
    pub low: bool,
    pub auto_small: bool,
    pub font_percent: i32,
    pub toolbar_height: i32,
    pub monitors: BTreeMap<String, String>,
}
impl Default for Config {
    fn default() -> Self {
        use Binding::*;
        Self {
            profiles: BTreeMap::new(),
            opacity: None,
            background: None,
            text: None,
            fade: false,
            pass_gaps: false,
            light: false,
            accent: 0,
            radius: 10,
            collapsed: false,
            initial: None,
            delay: 430,
            interval: 75,
            lock: true,
            repeat: true,
            threshold: 36,
            space: true,
            erase: true,
            bindings: [Classic, Codex, Next, Next, Previous, Hide, Reset],
            hotkey: Shortcut::default(),
            low: false,
            auto_small: true,
            font_percent: 130,
            toolbar_height: 56,
            monitors: BTreeMap::new(),
        }
    }
}
pub fn root() -> PathBuf {
    std::env::var_os("FLOATKEY_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
                .join("FloatKey")
        })
}
impl Config {
    pub fn parse(data: &[u8]) -> io::Result<Self> {
        let mut v: Self =
            serde_json::from_slice(data.strip_prefix(&[239, 187, 191]).unwrap_or(data))?;
        if !v.hotkey.valid() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "快捷键无效"));
        }
        v.delay = v.delay.clamp(200, 1000);
        v.interval = v.interval.clamp(35, 250);
        v.threshold = v.threshold.clamp(16, 80);
        v.accent %= 4;
        v.radius = v.radius.clamp(0, 18);
        v.font_percent = v.font_percent.clamp(80, 200);
        v.toolbar_height = v.toolbar_height.clamp(32, 120);
        for p in v.profiles.values_mut() {
            p.scale = p.scale.clamp(0.5, 1.8);
        }
        Ok(v)
    }
    pub fn read(name: &str) -> io::Result<Self> {
        Self::parse(&fs::read(root().join(name))?)
    }
    pub fn save(&self, name: &str) -> io::Result<()> {
        let dir = root();
        let tmp = dir.join(format!("{name}.tmp"));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, dir.join(name))
    }
    pub fn profile(&self, device: &str, screen: &str, legacy: &str) -> Profile {
        self.profiles
            .get(&format!("{device}/{screen}"))
            .or_else(|| self.profiles.get(legacy))
            .cloned()
            .unwrap_or_default()
    }
}
pub fn load() -> Result<Vec<Layout>, String> {
    let dir = root().join("layouts");
    if !dir.exists() {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for (name, data) in layout::DEFAULTS {
            fs::write(dir.join(format!("{name}.json")), data).map_err(|e| e.to_string())?;
        }
    }
    layout::load(&dir)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration() {
        let mut c =
            Config::parse(br#"{"profiles":{"old":{"layout":"mini"}},"fade":true}"#).unwrap();
        assert_eq!(c.profile("phone", "A", "old").layout, "mini");
        c.profiles.insert("phone/A".into(), Profile::default());
        assert_eq!(c.profile("tablet", "A", "old").layout, "mini");
        assert_eq!(c.profile("phone", "A", "old").layout, "codex");
        assert!(c.hotkey.valid() && c.fade);
    }
    #[test]
    fn invalid() {
        assert!(Config::parse(br#"{"hotkey":{"mask":0,"key":66}}"#).is_err())
    }
}
