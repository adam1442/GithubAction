//! "Open Kekenik Terminal here" Explorer entries. HKCU only (no admin). String builders are pure and tested;
//! the registry code is `cfg(windows)`.

pub const MENU_LABEL: &str = "Open Kekenik Terminal here";
pub const KEY_NAME: &str = "KekenikTerminal";
/// Parents under `HKCU`: folder background, folder, drive root.
pub const SHELL_PARENTS: [&str; 3] = [
    r"Software\Classes\Directory\Background\shell",
    r"Software\Classes\Directory\shell",
    r"Software\Classes\Drive\shell",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Key path below HKCU.
    pub key: String,
    pub label: String,
    pub icon: String,
    pub command: String,
}

/// `"<exe>" --cwd "%V"`
pub fn command_line(exe: &str) -> String {
    format!("\"{}\" --cwd \"%V\"", exe)
}

/// `"<exe>",0`
pub fn icon_value(exe: &str) -> String {
    format!("\"{}\",0", exe)
}

/// Strips the `\\?\` verbatim prefix `current_exe()` can return.
pub fn normalize_exe(exe: &str) -> String {
    exe.strip_prefix(r"\\?\").unwrap_or(exe).to_string()
}

pub fn entries(exe: &str) -> Vec<Entry> {
    let exe = normalize_exe(exe);
    SHELL_PARENTS
        .iter()
        .map(|parent| Entry {
            key: format!(r"{}\{}", parent, KEY_NAME),
            label: MENU_LABEL.to_string(),
            icon: icon_value(&exe),
            command: command_line(&exe),
        })
        .collect()
}

/// Extracts the executable from a registered command (`"C:\x\k.exe" --cwd "%V"` → `C:\x\k.exe`).
pub fn exe_from_command(command: &str) -> Option<String> {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('"') {
        return rest.find('"').map(|i| rest[..i].to_string());
    }
    c.split_whitespace().next().map(|s| s.to_string())
}

/// True when the registered command does not point at `exe` (the portable folder was moved).
pub fn needs_repair(current_command: &str, exe: &str) -> bool {
    match exe_from_command(current_command) {
        Some(_) => !current_command.trim().eq_ignore_ascii_case(&command_line(&normalize_exe(exe))),
        None => true,
    }
}

#[cfg(windows)]
pub mod registry {
    use super::*;
    use std::io;
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    fn command_key(key: &str) -> String {
        format!(r"{}\command", key)
    }

    /// Registered command of the first entry, if any.
    pub fn registered_command() -> Option<String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        SHELL_PARENTS.iter().find_map(|parent| {
            let key = format!(r"{}\{}", parent, KEY_NAME);
            hkcu.open_subkey(command_key(&key)).ok().and_then(|k| k.get_value::<String, _>("").ok())
        })
    }

    pub fn is_enabled() -> bool {
        registered_command().is_some()
    }

    pub fn enable(exe: &str) -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for e in entries(exe) {
            let (key, _) = hkcu.create_subkey(&e.key)?;
            key.set_value("", &e.label)?;
            key.set_value("Icon", &e.icon)?;
            let (cmd, _) = hkcu.create_subkey(command_key(&e.key))?;
            cmd.set_value("", &e.command)?;
        }
        Ok(())
    }

    pub fn disable() -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for parent in SHELL_PARENTS.iter() {
            match hkcu.delete_subkey_all(format!(r"{}\{}", parent, KEY_NAME)) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Rewrites the entries when integration is enabled but any command points to a different exe. Returns true when it changed something.
    pub fn repair_if_moved(exe: &str) -> io::Result<bool> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let mut enabled = false;
        let mut stale = false;
        for e in entries(exe) {
            match hkcu.open_subkey(command_key(&e.key)).and_then(|k| k.get_value::<String, _>("")) {
                Ok(current) => {
                    enabled = true;
                    if needs_repair(&current, exe) {
                        stale = true;
                    }
                }
                Err(_) => stale = true,
            }
        }
        if enabled && stale {
            enable(exe)?;
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_commands() {
        let exe = r"C:\Apps\Kekenik Terminal\Kekenik Terminal.exe";
        assert_eq!(command_line(exe), r#""C:\Apps\Kekenik Terminal\Kekenik Terminal.exe" --cwd "%V""#);
        assert_eq!(icon_value(exe), r#""C:\Apps\Kekenik Terminal\Kekenik Terminal.exe",0"#);
    }

    #[test]
    fn three_keys_under_hkcu_classes() {
        let e = entries(r"\\?\D:\k\Kekenik Terminal.exe");
        assert_eq!(e.len(), 3);
        assert_eq!(e[0].key, r"Software\Classes\Directory\Background\shell\KekenikTerminal");
        assert_eq!(e[1].key, r"Software\Classes\Directory\shell\KekenikTerminal");
        assert_eq!(e[2].key, r"Software\Classes\Drive\shell\KekenikTerminal");
        assert!(e.iter().all(|x| x.label == MENU_LABEL && !x.command.contains(r"\\?\")));
    }

    #[test]
    fn extracts_exe_and_detects_moves() {
        let old = command_line(r"C:\old\k.exe");
        assert_eq!(exe_from_command(&old).as_deref(), Some(r"C:\old\k.exe"));
        assert!(needs_repair(&old, r"D:\new\k.exe"));
        assert!(!needs_repair(&old, r"c:\OLD\k.exe"));
        assert!(!needs_repair(&command_line(r"C:\x\k.exe"), r"C:\x\k.exe"));
        assert!(needs_repair("garbage", r"C:\x\k.exe"));
        assert!(needs_repair("", r"C:\x\k.exe"));
    }
}
