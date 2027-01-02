use super::engine::{modifier, vk};
use serde::Deserialize;
use std::{fs, path::Path};

pub const DEFAULTS: [(&str, &str); 2] = [
    ("codex", include_str!("../../layouts/codex.json")),
    ("classic", include_str!("../../layouts/classic.json")),
];

#[derive(Clone, Debug)]
pub enum Action {
    Keys(Vec<u16>),
    Text(String),
    Sequence(Vec<Step>),
    Modifier(u16),
    Layout(String),
    Next,
    Hide,
    Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Keys(Vec<u16>),
    Text(String),
    Delay(u64),
}

// Externally tagged steps accept exactly one field, with no nested sequences.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum RawStep {
    Key(String),
    Combo(Vec<String>),
    Text(String),
    Delay(u64),
}

fn parse_key(name: &str) -> Result<u16, String> {
    vk(name).ok_or_else(|| format!("未知按键 {name}"))
}
fn parse_combo(keys: Vec<String>) -> Result<Vec<u16>, String> {
    if !(1..=8).contains(&keys.len()) {
        return Err("组合键需要 1–8 个按键".into());
    }
    keys.iter().map(|key| parse_key(key)).collect()
}
fn parse_text(text: String) -> Result<String, String> {
    if text.is_empty() || text.encode_utf16().count() > 1024 || text.chars().any(char::is_control) {
        return Err("文本仅支持 1–1024 个 UTF-16 单元的单行文本".into());
    }
    Ok(text)
}

fn parse_sequence(raw: Vec<RawStep>) -> Result<Vec<Step>, String> {
    if !(1..=32).contains(&raw.len()) {
        return Err("按键序列需要 1–32 步".into());
    }
    let mut steps = Vec::with_capacity(raw.len());
    for (index, step) in raw.into_iter().enumerate() {
        let parsed = match step {
            RawStep::Key(name) => parse_key(&name).map(|k| Step::Keys(vec![k])),
            RawStep::Combo(keys) => parse_combo(keys).map(Step::Keys),
            RawStep::Text(text) => parse_text(text).map(Step::Text),
            RawStep::Delay(n @ 1..=10000) => Ok(Step::Delay(n)),
            RawStep::Delay(_) => Err("延时范围为 1–10000 毫秒".into()),
        };
        steps.push(parsed.map_err(|e| format!("序列第 {} 步：{e}", index + 1))?);
    }
    if steps.iter().all(|s| matches!(s, Step::Delay(_))) {
        return Err("按键序列不能只有延时".into());
    }
    Ok(steps)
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
    sequence: Option<Vec<RawStep>>,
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
        let action = match (
            raw.key,
            raw.combo,
            raw.text,
            raw.sequence,
            raw.action.as_deref(),
        ) {
            (Some(key), None, None, None, None) => Action::Keys(vec![parse_key(&key)?]),
            (None, Some(keys), None, None, None) => Action::Keys(parse_combo(keys)?),
            (None, None, Some(text), None, None) => Action::Text(parse_text(text)?),
            (None, None, None, Some(steps), None) => Action::Sequence(parse_sequence(steps)?),
            (None, None, None, None, Some(s)) => match s {
                "hide" => Action::Hide,
                "settings" => Action::Settings,
                "next" => Action::Next,
                _ if s.starts_with("layout:") && s.len() > 7 => {
                    Action::Layout(s[7..].to_lowercase())
                }
                _ if s.starts_with("mod:") => {
                    Action::Modifier(vk(&s[4..]).filter(|v| modifier(*v)).ok_or("未知修饰键")?)
                }
                _ => return Err(format!("未知动作 {s}")),
            },
            _ => return Err(format!("按键 {} 需要一个有效操作", raw.label)),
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
        for layouts in [builtins(), load(Path::new("layouts")).unwrap()] {
            assert_eq!(
                layouts.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
                ["codex", "classic"]
            );
            assert_eq!(
                layouts[0].rows.iter().map(Vec::len).collect::<Vec<_>>(),
                [8, 9]
            );
            assert_eq!(layouts[1].rows.len(), 6);
        }
    }
    #[test]
    fn sequence_steps_are_strict() {
        let parse = |s: &str| {
            serde_json::from_str::<Button>(&format!(r#"{{"label":"测试","sequence":{s}}}"#))
        };
        assert!(parse(r#"[{"combo":["Ctrl","S"]},{"delay":10000},{"text":"🦀"}]"#).is_ok());
        for bad in [
            "[]",
            r#"[{"delay":1}]"#,
            r#"[{"key":"F25"}]"#,
            r#"[{"combo":[]}]"#,
            r#"[{"key":"Enter","text":"test"}]"#,
            r#"[{"text":"x\n"}]"#,
            r#"[{"text":"x"},{"delay":0}]"#,
            r#"[{"delay":10001},{"text":"x"}]"#,
            r#"[{"sequence":[{"key":"A"}]}]"#,
            r#"[{"action":"hide"}]"#,
            r#"[{"key":"A"}],"text":"x""#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&format!("[{}]", [r#"{"key":"A"}"#; 33].join(","))).is_err());
    }
    #[test]
    fn invalid() {
        let s = DEFAULTS[0].1;
        for bad in [
            s.replace("Escape", "BadKey"),
            s.replace("0.38", "-1"),
            s.replace("\"key\": \"Up\"", "\"combo\": []"),
        ] {
            assert!(parse("x", &bad).is_err())
        }
    }
}
