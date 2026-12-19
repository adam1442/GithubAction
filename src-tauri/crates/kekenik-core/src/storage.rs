use std::fs;
use std::path::{Path, PathBuf};

pub fn key_path(dir: &Path, key: &str) -> Result<PathBuf, String> {
    if key.is_empty() || key.contains("..") || key.contains('/') || key.contains('\\') ||
       !key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return Err("Invalid storage key".into());
    }
    Ok(dir.join(format!("{key}.json")))
}

pub fn load(dir: &Path, key: &str) -> Result<Option<String>, String> {
    let path = key_path(dir, key)?;
    match fs::read_to_string(path) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read {key}: {e}")),
    }
}

/// Temp + rename keeps readers from seeing partially written JSON.
pub fn save(dir: &Path, key: &str, value: &str) -> Result<(), String> {
    let path = key_path(dir, key)?;
    fs::create_dir_all(dir).map_err(|e| format!("Could not create data directory: {e}"))?;
    let tmp = dir.join(format!(".{key}.{}.tmp", std::process::id()));
    fs::write(&tmp, value).map_err(|e| format!("Could not write {key}: {e}"))?;
    if fs::rename(&tmp, &path).is_err() {
        // Windows rename does not replace an existing destination on all Rust versions.
        let _ = fs::remove_file(&path);
        fs::rename(&tmp, &path).map_err(|e| format!("Could not replace {key}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_traversal() { assert!(key_path(Path::new("x"), "../secret").is_err()); }
    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("kek-storage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        save(&dir, "settings", "{\"version\":2}").unwrap();
        assert_eq!(load(&dir, "settings").unwrap().as_deref(), Some("{\"version\":2}"));
        let _ = fs::remove_dir_all(dir);
    }
}
