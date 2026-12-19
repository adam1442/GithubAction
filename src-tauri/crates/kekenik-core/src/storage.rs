//! Portable storage: `<exe folder>/KekenikData/<key>.json`, atomic writes, fallback to `%LOCALAPPDATA%\KekenikTerminal`.
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DataDir {
    pub path: PathBuf,
    /// True when the exe folder was not writable and the LocalAppData fallback is used.
    pub fallback: bool,
}

fn is_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".write-test");
    let ok = fs::File::create(&probe).and_then(|mut f| f.write_all(b"ok")).is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// Picks the data directory. `exe_dir` first, then `<local_app_data>/KekenikTerminal`.
pub fn resolve(exe_dir: &Path, local_app_data: Option<PathBuf>) -> io::Result<DataDir> {
    let primary = exe_dir.join("KekenikData");
    if is_writable(&primary) {
        return Ok(DataDir { path: primary, fallback: false });
    }
    if let Some(base) = local_app_data {
        let alt = base.join("KekenikTerminal");
        if is_writable(&alt) {
            return Ok(DataDir { path: alt, fallback: true });
        }
    }
    Err(io::Error::new(io::ErrorKind::PermissionDenied, "No writable data directory (portable folder and LocalAppData are both read-only)"))
}

/// Keys become file names: only `[A-Za-z0-9._-]`, no leading dot, no `..`.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 96
        && !key.starts_with('.')
        && !key.contains("..")
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

pub fn file_for(dir: &Path, key: &str) -> Result<PathBuf, String> {
    if !valid_key(key) {
        return Err(format!("Invalid storage key: {key}"));
    }
    Ok(dir.join(format!("{key}.json")))
}

pub fn load(dir: &Path, key: &str) -> Result<Option<String>, String> {
    let file = file_for(dir, key)?;
    match fs::read(&file) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read {key}: {e}")),
    }
}

/// Atomic: write `<file>.tmp`, flush to disk, rename over the target.
pub fn save(dir: &Path, key: &str, value: &str) -> Result<(), String> {
    let file = file_for(dir, key)?;
    let tmp = dir.join(format!("{key}.json.tmp"));
    let write = || -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(value.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &file)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Could not save {key}: {e}")
    })
}

/// Reads one top-level value of `settings.json` (the frontend owns the file; Rust only peeks).
pub fn setting(dir: &Path, name: &str) -> Option<serde_json::Value> {
    let text = load(dir, "settings").ok().flatten()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get(name).cloned()
}

pub fn setting_bool(dir: &Path, name: &str, default: bool) -> bool {
    setting(dir, name).and_then(|v| v.as_bool()).unwrap_or(default)
}

pub fn setting_string(dir: &Path, name: &str) -> String {
    setting(dir, name).and_then(|v| v.as_str().map(|s| s.trim().to_string())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("kekenik-test-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn key_validation() {
        assert!(valid_key("settings") && valid_key("palette.recent") && valid_key("workspace.corrupt"));
        assert!(!valid_key("") && !valid_key("../x") && !valid_key("a/b") && !valid_key(".hidden") && !valid_key("a\\b"));
    }

    #[test]
    fn atomic_roundtrip_and_overwrite() {
        let dir = temp("rt");
        assert_eq!(load(&dir, "settings").unwrap(), None);
        save(&dir, "settings", "{\"a\":1}").unwrap();
        save(&dir, "settings", "{\"a\":2,\"gitPath\":\" C:\\\\g.exe \"}").unwrap();
        assert_eq!(load(&dir, "settings").unwrap().as_deref(), Some("{\"a\":2,\"gitPath\":\" C:\\\\g.exe \"}"));
        assert_eq!(setting_string(&dir, "gitPath"), "C:\\g.exe");
        assert!(setting_bool(&dir, "missing", true));
        assert!(!dir.join("settings.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_portable_dir() {
        let exe_dir = temp("exe");
        fs::create_dir_all(&exe_dir).unwrap();
        let d = resolve(&exe_dir, None).unwrap();
        assert!(!d.fallback && d.path.ends_with("KekenikData"));
        let _ = fs::remove_dir_all(&exe_dir);
    }
}
