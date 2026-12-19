use std::path::{Path, PathBuf};

pub const MENU_NAME: &str = "Open Kekenik Terminal here";
pub const KEY_NAME: &str = "KekenikTerminal";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerEntry { pub key: String, pub command: String, pub icon: String }

pub fn quote_exe(exe: &Path) -> String { format!("\"{}\"", exe.to_string_lossy()) }
pub fn command(exe: &Path) -> String { format!("{} --cwd \"%V\"", quote_exe(exe)) }

/// `%V` is supplied by Explorer; this helper also handles the Win10 drive-root quirk.
pub fn normalize_v_path(value: &str) -> String {
    let mut v = value.trim().trim_matches('"').to_string();
    if v.ends_with('\\') && v.len() > 3 && v.as_bytes()[v.len() - 2] != b':' { v.pop(); }
    v
}

pub fn entries(exe: &Path) -> Vec<ExplorerEntry> {
    [
        r"Software\Classes\Directory\Background\shell\KekenikTerminal",
        r"Software\Classes\Directory\shell\KekenikTerminal",
        r"Software\Classes\Drive\shell\KekenikTerminal",
    ].into_iter().map(|key| ExplorerEntry { key: key.into(), command: command(exe), icon: format!("{},0", quote_exe(exe)) }).collect()
}

#[cfg(windows)]
pub fn set_enabled(exe: &Path, enabled: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for entry in entries(exe) {
        if enabled {
            let (key, _) = hkcu.create_subkey(&entry.key).map_err(|e| e.to_string())?;
            key.set_value("", &MENU_NAME).map_err(|e| e.to_string())?;
            key.set_value("Icon", &entry.icon).map_err(|e| e.to_string())?;
            let (command_key, _) = key.create_subkey("command").map_err(|e| e.to_string())?;
            command_key.set_value("", &entry.command).map_err(|e| e.to_string())?;
        } else {
            match hkcu.delete_key(&entry.key) { Ok(()) => {}, Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}, Err(e) => return Err(e.to_string()) }
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn status() -> Result<bool, String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for entry in entries(Path::new("Kekenik Terminal.exe")) {
        if let Ok(key) = hkcu.open_subkey(format!("{}\\command", entry.key)) {
            let _: String = key.get_value("").map_err(|e| e.to_string())?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(windows)]
pub fn repair(exe: &Path) -> Result<(), String> {
    if !status()? { return Ok(()); }
    let expected = command(exe);
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for entry in entries(exe) {
        if let Ok(key) = hkcu.open_subkey(format!("{}\\command", entry.key)) {
            let current: String = key.get_value("").unwrap_or_default();
            if current != expected { set_enabled(exe, true)?; return Ok(()); }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_enabled(_exe: &Path, _enabled: bool) -> Result<(), String> { Err("Explorer integration is Windows only".into()) }
#[cfg(not(windows))]
pub fn status() -> Result<bool, String> { Ok(false) }
#[cfg(not(windows))]
pub fn repair(_exe: &Path) -> Result<(), String> { Ok(()) }

pub fn current_exe() -> PathBuf { std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Kekenik Terminal.exe")) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_commands_are_quoted() {
        let e = entries(Path::new("C:\\Portable Apps\\Kekenik Terminal.exe"));
        assert_eq!(e[0].command, "\"C:\\Portable Apps\\Kekenik Terminal.exe\" --cwd \"%V\"");
        assert_eq!(normalize_v_path("\"C:\\\\\""), "C:\\");
    }
}
