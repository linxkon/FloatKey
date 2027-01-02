use crate::keyboard::layout::{self, Layout};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, String>;
pub const MAX: usize = 2 * 1024 * 1024;
fn error(e: std::io::Error) -> String {
    e.to_string()
}

pub fn document(id: &str, raw: &str) -> Result<Layout> {
    if raw.len() > MAX {
        return Err("布局文件不能超过 2 MiB".into());
    }
    layout::parse(id, raw)
}
pub fn json(raw: &str) -> Result<Value> {
    serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}
fn new_id(id: &str) -> bool {
    let reserved = matches!(id, "con" | "prn" | "aux" | "nul")
        || (id.starts_with("com") || id.starts_with("lpt"))
            && id.len() == 4
            && id.as_bytes()[3].is_ascii_digit();
    !reserved
        && !id.is_empty()
        && id.encode_utf16().count() <= 64
        && id.to_lowercase() == id
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '\u{4e00}'..='\u{9fff}'))
}
struct File {
    path: PathBuf,
    id: String,
    raw: String,
}
fn files(dir: &Path) -> Result<Vec<File>> {
    let mut files = vec![];
    for ent in fs::read_dir(dir).map_err(error)? {
        let ent = ent.map_err(error)?;
        let path = ent.path();
        if !path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("json"))
        {
            continue;
        }
        if !ent.file_type().map_err(error)?.is_file() {
            return Err("布局目录仅支持普通 JSON 文件".into());
        }
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("无法识别文件名")?
            .to_lowercase();
        if ent.metadata().map_err(error)?.len() > MAX as u64 {
            return Err(format!("{id}.json 超过 2 MiB"));
        }
        let raw = fs::read_to_string(&path).map_err(error)?;
        files.push(File { path, id, raw });
    }
    files.sort_by_key(|f| {
        (
            layout::DEFAULTS
                .iter()
                .position(|(id, _)| *id == f.id)
                .unwrap_or(layout::DEFAULTS.len()),
            f.id.clone(),
        )
    });
    Ok(files)
}
pub fn catalog(dir: &Path) -> Result<Value> {
    let mut items = vec![];
    let mut errors = vec![];
    for file in files(dir)? {
        let File { id, raw, .. } = file;
        match document(&id, &raw) {
            Ok(_) => items.push(json!({"id":id,"doc":json(&raw)?,"base":raw})),
            Err(e) => errors.push(format!("{id}.json · {e}")),
        }
    }
    Ok(json!({"items":items,"errors":errors}))
}
fn validate_set(files: &[File], id: &str, raw: &str) -> Result<()> {
    let mut layouts = vec![document(id, raw)?];
    for f in files.iter().filter(|f| f.id != id) {
        layouts.push(document(&f.id, &f.raw).map_err(|e| format!("请先修复 {}.json · {e}", f.id))?);
    }
    layout::validate(&mut layouts)
}
pub fn save(dir: &Path, id: &str, base: Option<&str>, raw: &str) -> Result<()> {
    let all = files(dir)?;
    let existing = all.iter().find(|f| f.id == id);
    if existing.map(|f| f.raw.as_str()) != base {
        return Err("该文件已被修改、删除或重名。请另存副本，或刷新后重新编辑。".into());
    }
    let path = if let Some(file) = existing {
        file.path.clone()
    } else {
        if !new_id(id) {
            return Err(
                "文件名限 1–64 个中文、小写字母、数字、短横线或下划线，不能使用系统保留名".into(),
            );
        }
        dir.join(format!("{id}.json"))
    };
    validate_set(&all, id, raw)?;
    if let Some(before) = base {
        let backup = dir.with_file_name("layout-backups");
        fs::create_dir_all(&backup).map_err(error)?;
        fs::write(backup.join(path.file_name().unwrap()), before).map_err(error)?;
    }
    atomic_write(&path, raw, base)
}
// Resolve the actual path from the catalog, never from an IPC-supplied filename.
// Both the preview and the final operation check the current files on disk.
pub fn check_removal(dir: &Path, id: &str, base: &str) -> Result<PathBuf> {
    let all = files(dir)?;
    let target = all
        .iter()
        .find(|f| f.id == id)
        .ok_or("该布局已不存在，请刷新列表")?;
    if target.raw != base {
        return Err("布局已被外部修改，请刷新后再删除".into());
    }
    let mut remaining = Vec::new();
    let mut references = Vec::new();
    for file in &all {
        if file.path == target.path {
            continue;
        }
        let layout = document(&file.id, &file.raw)
            .map_err(|e| format!("请先修复 {}.json · {e}", file.id))?;
        if layout
            .rows
            .iter()
            .flatten()
            .any(|button| matches!(&button.action, layout::Action::Layout(link) if link == id))
        {
            references.push(format!("{}（{}.json）", layout.name, file.id));
        }
        remaining.push(layout);
    }
    if !references.is_empty() {
        return Err(format!(
            "无法删除，请先修改并保存以下布局中跳转到此布局的按键：{}",
            references.join("、")
        ));
    }
    layout::validate(&mut remaining)?;
    Ok(target.path.clone())
}

pub fn archive(dir: &Path, id: &str, base: &str) -> Result<()> {
    let path = check_removal(dir, id, base)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    let backups = dir.with_file_name("layout-backups");
    fs::create_dir_all(&backups).map_err(error)?;
    // A fresh directory preserves the original file name for re-import and
    // never overwrites a previous deletion or the editor's normal save backup.
    let folder = backups.join(format!("deleted-{stamp}"));
    fs::create_dir(&folder).map_err(error)?;
    if fs::read_to_string(&path).map_err(error)? != base {
        return Err("布局已被外部修改，请刷新后再删除".into());
    }
    fs::rename(&path, folder.join(path.file_name().unwrap())).map_err(error)
}

fn atomic_write(path: &Path, raw: &str, base: Option<&str>) -> Result<()> {
    let tmp = path.with_file_name(format!(".floatkey-{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp).map_err(error)?;
    let result = (|| {
        file.write_all(raw.as_bytes()).map_err(error)?;
        file.sync_all().map_err(error)?;
        drop(file);
        if let Some(original) = base {
            if fs::read_to_string(path).map_err(error)? != original {
                return Err("保存时文件已被外部修改，请刷新".into());
            }
            fs::rename(&tmp, path).map_err(error)
        } else {
            use std::os::windows::ffi::OsStrExt;
            let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
            if unsafe {
                windows_sys::Win32::Storage::FileSystem::MoveFileW(
                    wide(&tmp).as_ptr(),
                    wide(path).as_ptr(),
                )
            } == 0
            {
                return Err(error(std::io::Error::last_os_error()));
            }
            Ok(())
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        for bad in [
            "",
            "..",
            "con",
            "a/b",
            "file:stream",
            "A",
            "lpt1",
            "a\\b",
            "foo.json",
        ] {
            assert!(!new_id(bad))
        }
        assert!(new_id("我的键盘-1"));
    }
    const LINKED: &str = r#"{"name":"Linked","width":0.6,"opacity":1,"rows":[[{"label":"Go","action":"layout:classic"}]]}"#;

    #[test]
    fn removal_checks_references_and_preserves_original() {
        let home = std::env::temp_dir().join(format!(
            "floatkey-archive-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = home.join("layouts");
        fs::create_dir_all(&dir).unwrap();
        let standalone = layout::DEFAULTS[0].1;
        let linked = LINKED;
        save(&dir, "classic", None, standalone).unwrap();
        assert!(
            archive(&dir, "classic", standalone)
                .unwrap_err()
                .contains("至少")
        );
        save(&dir, "codex", None, standalone).unwrap();
        assert!(archive(&dir, "../classic", standalone).is_err());
        assert!(archive(&dir, "classic", "stale").is_err());
        assert!(check_removal(&dir, "classic", standalone).is_ok());
        // A reference inserted while the confirmation is open must block deletion.
        save(&dir, "codex", Some(standalone), linked).unwrap();
        assert!(
            archive(&dir, "classic", standalone)
                .unwrap_err()
                .contains("codex.json")
        );
        assert_eq!(
            fs::read_to_string(dir.join("classic.json")).unwrap(),
            standalone
        );
        archive(&dir, "codex", linked).unwrap();
        assert_eq!(layout::load(&dir).unwrap().len(), 1);
        let backups = home.join("layout-backups");
        assert_eq!(
            fs::read_to_string(backups.join("codex.json")).unwrap(),
            standalone
        );
        let folder = fs::read_dir(backups)
            .unwrap()
            .flatten()
            .find(|f| f.path().is_dir())
            .unwrap();
        assert_eq!(
            fs::read_to_string(folder.path().join("codex.json")).unwrap(),
            linked
        );
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn saves_are_checked() {
        let home = std::env::temp_dir().join(format!(
            "floatkey-layout-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        let dir = home.join("layouts");
        fs::create_dir_all(&dir).unwrap();
        let old = r#"{"name":"Sample","width":0.6,"opacity":1,"rows":[[{"label":"Esc","key": "Escape"}]]}"#;
        save(&dir, "sample", None, old).unwrap();
        assert!(save(&dir, "sample", None, old).is_err());
        assert!(save(&dir, "sample", Some("stale"), old).is_err());
        assert!(save(&dir, "sample", Some(old), LINKED).is_err());
        let updated = old.replace(
            "\"key\": \"Escape\"",
            "\"text\":\"你好\", \"color\":\"#102030\"",
        );
        save(&dir, "sample", Some(old), &updated).unwrap();
        let button = &layout::load(&dir).unwrap()[0].rows[0][0];
        assert_eq!(button.color, Some(0x102030));
        assert!(matches!(&button.action,layout::Action::Text(s) if s=="你好"));
        assert_eq!(
            fs::read_to_string(home.join("layout-backups/sample.json")).unwrap(),
            old
        );
        assert!(document("bad", &updated.replace("#102030", "red")).is_err());
        assert!(document("bad", &updated.replace("你好", "a\\nb")).is_err());
        assert!(
            document(
                "bad",
                &updated.replace("\"text\":", "\"key\":\"X\",\"text\":")
            )
            .is_err()
        );
        fs::remove_dir_all(home).unwrap();
    }
}
