use super::engine::{modifier, vk};
use serde::Deserialize;
use std::{fs, path::Path};

pub const DEFAULTS: [(&str, &str); 4] = [
    ("mini", include_str!("../../layouts/mini.json")),
    ("codex", include_str!("../../layouts/codex.json")),
    ("classic", include_str!("../../layouts/classic.json")),
    ("custom", include_str!("../../layouts/custom.json")),
];

#[derive(Clone, Debug)]
pub enum Action {
    Keys(Vec<u16>),
    Text(String),
    Modifier(u16),
    Layout(String),
    Next,
    Hide,
    Settings,
}

#[derive(Deserialize)]
#[serde(try_from = "RawButton")]
pub struct Button {
    pub label: String,
    pub width: f32,
    pub action: Action,
    pub color: Option<u32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawButton {
    label: String,
    width: Option<f32>,
    color: Option<String>,
    text: Option<String>,
    key: Option<String>,
    combo: Option<Vec<String>>,
    action: Option<String>,
}
impl TryFrom<RawButton> for Button {
    type Error = String;
    fn try_from(raw: RawButton) -> Result<Self, String> {
        let width = raw.width.unwrap_or(1.);
        if !(0.1..=20.).contains(&width) || raw.label.trim().is_empty() {
            return Err("无效按键宽度或标签".into());
        }
        let color = raw
            .color
            .as_deref()
            .map(|hex| {
                hex.strip_prefix('#')
                    .filter(|v| v.len() == 6 && v.bytes().all(|c| c.is_ascii_hexdigit()))
                    .and_then(|v| u32::from_str_radix(v, 16).ok())
                    .ok_or("颜色格式应为 #RRGGBB")
            })
            .transpose()?;
        let parse = |s: &str| vk(s).ok_or_else(|| format!("未知按键 {s}"));
        let action = if let Some(text) = raw.text {
            if raw.key.is_some()
                || raw.combo.is_some()
                || raw.action.is_some()
                || text.is_empty()
                || text.encode_utf16().count() > 1024
                || text.chars().any(char::is_control)
            {
                return Err(
                    "文本键仅支持 1–1024 个 UTF-16 单元的单行文本，且只能指定一个操作".into(),
                );
            }
            Action::Text(text)
        } else {
            match (raw.key, raw.combo, raw.action.as_deref()) {
                (Some(key), None, None) => Action::Keys(vec![parse(&key)?]),
                (None, Some(keys), None) if (1..=8).contains(&keys.len()) => {
                    Action::Keys(keys.iter().map(|s| parse(s)).collect::<Result<_, _>>()?)
                }
                (None, None, Some("hide")) => Action::Hide,
                (None, None, Some("settings")) => Action::Settings,
                (None, None, Some("next")) => Action::Next,
                (None, None, Some(s)) if s.starts_with("layout:") && s.len() > 7 => {
                    Action::Layout(s[7..].to_lowercase())
                }
                (None, None, Some(s)) if s.starts_with("mod:") => {
                    Action::Modifier(vk(&s[4..]).filter(|v| modifier(*v)).ok_or("未知修饰键")?)
                }
                _ => return Err(format!("按键 {} 需要一个有效操作", raw.label)),
            }
        };
        Ok(Self {
            color,
            label: raw.label,
            width,
            action,
        })
    }
}

fn default_height() -> f32 {
    0.28
}
#[derive(Deserialize)]
pub struct Layout {
    #[serde(skip)]
    pub id: String,
    pub name: String,
    pub opacity: f32,
    pub width: f32,
    #[serde(default = "default_height")]
    pub height: f32,
    pub rows: Vec<Vec<Button>>,
}
pub fn parse(id: &str, data: &str) -> Result<Layout, String> {
    let mut l: Layout =
        serde_json::from_str(data.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if l.name.trim().is_empty()
        || !(0.2..=1.).contains(&l.opacity)
        || !(0.2..=1.).contains(&l.width)
        || !(0.08..=1.).contains(&l.height)
        || !(1..=12).contains(&l.rows.len())
        || l.rows.iter().any(|r| !(1..=24).contains(&r.len()))
    {
        return Err("布局尺寸、名称或行列数无效".into());
    }
    l.id = id.to_owned();
    Ok(l)
}
pub fn builtins() -> Vec<Layout> {
    DEFAULTS
        .iter()
        .map(|(id, data)| parse(id, data).unwrap())
        .collect()
}

pub fn load(dir: &Path) -> Result<Vec<Layout>, String> {
    let mut layouts = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("json"))
        {
            continue;
        }
        let id = path.file_stem().unwrap().to_string_lossy().to_lowercase();
        let data = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        layouts.push(parse(&id, &data).map_err(|e| format!("{id}.json  {e}"))?);
    }
    validate(&mut layouts)?;
    Ok(layouts)
}
pub fn validate(layouts: &mut [Layout]) -> Result<(), String> {
    if layouts.is_empty() {
        return Err("至少需要一个布局".into());
    }
    layouts.sort_by_key(|l| {
        (
            DEFAULTS
                .iter()
                .position(|(id, _)| *id == l.id)
                .unwrap_or(DEFAULTS.len()),
            l.id.clone(),
        )
    });

    for l in layouts.iter() {
        for b in l.rows.iter().flatten() {
            if let Action::Layout(id) = &b.action
                && !layouts.iter().any(|other| other.id == *id)
            {
                return Err(format!("{} 引用了不存在的布局 {id}", l.id));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled() {
        assert_eq!(builtins().len(), 4);
        assert_eq!(load(Path::new("layouts")).unwrap()[1].id, "codex");
    }
    #[test]
    fn invalid() {
        let s = DEFAULTS[0].1;
        for bad in [
            s.replace("Escape", "BadKey"),
            s.replace("0.62", "-1"),
            s.replace("\"key\": \"Up\"", "\"combo\": []"),
        ] {
            assert!(parse("x", &bad).is_err())
        }
    }
}
