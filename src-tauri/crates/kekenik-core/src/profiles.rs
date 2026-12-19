//! Shell profile detection (PowerShell 7, Windows PowerShell, cmd, Git Bash, WSL distros).
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};

/// Mirrors `ProfileDef` of `src/backend/types.ts` (UI-owned extras such as `accent` are ignored on input).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDef {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub detected: bool,
    /// Set by the UI after PowerShell crashed with the WinGet module signature; forces the compatibility guard for this profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_override: Option<bool>,
}

fn def(id: &str, name: &str, kind: &str, command: &Path, args: &[&str], icon: &str, color: &str) -> ProfileDef {
    ProfileDef {
        id: id.to_string(),
        name: name.to_string(),
        kind: kind.to_string(),
        command: command.to_string_lossy().into_owned(),
        args: args.iter().map(|s| s.to_string()).collect(),
        cwd: None,
        env: None,
        icon: Some(icon.to_string()),
        color: Some(color.to_string()),
        detected: true,
        guard_override: None,
    }
}

/// `exists()` also follows reparse points; Store app-execution aliases (WindowsApps\pwsh.exe) only answer to `symlink_metadata`.
fn present(p: &Path) -> bool {
    p.exists() || p.symlink_metadata().is_ok()
}

fn env_dir(name: &str) -> Option<PathBuf> {
    env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn find_in_path(file: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path).map(|d| d.join(file)).find(|c| present(c))
}

fn find_pwsh() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(pf) = env_dir("ProgramFiles") {
        candidates.push(pf.join(r"PowerShell\7\pwsh.exe"));
    }
    if let Some(p) = find_in_path("pwsh.exe") {
        candidates.push(p);
    }
    if let Some(local) = env_dir("LOCALAPPDATA") {
        candidates.push(local.join(r"Microsoft\WindowsApps\pwsh.exe"));
    }
    candidates.into_iter().find(|c| present(c))
}

#[cfg(windows)]
fn git_install_dir_from_registry() -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].iter().find_map(|root| {
        RegKey::predef(*root)
            .open_subkey(r"SOFTWARE\GitForWindows")
            .ok()
            .and_then(|k| k.get_value::<String, _>("InstallPath").ok())
            .map(PathBuf::from)
    })
}

#[cfg(not(windows))]
fn git_install_dir_from_registry() -> Option<PathBuf> {
    None
}

fn find_git_bash() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = git_install_dir_from_registry() {
        candidates.push(dir.join(r"bin\bash.exe"));
    }
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(pf) = env_dir(var) {
            candidates.push(pf.join(r"Git\bin\bash.exe"));
        }
    }
    if let Some(local) = env_dir("LOCALAPPDATA") {
        candidates.push(local.join(r"Programs\Git\bin\bash.exe"));
    }
    // `where git` equivalent: <root>\cmd\git.exe → <root>\bin\bash.exe
    if let Some(git) = find_in_path("git.exe") {
        if let Some(root) = git.parent().and_then(|p| p.parent()) {
            candidates.push(root.join(r"bin\bash.exe"));
        }
    }
    candidates.into_iter().find(|c| c.is_file())
}

/// `wsl.exe -l -q` prints UTF-16LE (BOM, NULs, blank lines). Plain UTF-8 (WSL_UTF8=1) is accepted too.
/// Names containing whitespace are help/error text, not distributions; Docker's internal distros are skipped.
pub fn decode_wsl_list(bytes: &[u8]) -> Vec<String> {
    let text = if bytes.starts_with(&[0xFF, 0xFE]) || bytes.iter().take(64).any(|&b| b == 0) {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.lines()
        .map(|l| l.replace('\0', "").trim_matches(|c: char| c == '\u{feff}' || c.is_whitespace()).to_string())
        .filter(|l| !l.is_empty() && l.len() <= 64 && !l.chars().any(char::is_whitespace) && !l.starts_with("docker-desktop"))
        .collect()
}

pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(windows)]
fn wsl_distros(system_root: &Path) -> Vec<String> {
    use std::process::{Command, Stdio};
    let wsl = system_root.join(r"System32\wsl.exe");
    if !wsl.is_file() {
        return Vec::new();
    }
    let mut cmd = Command::new(&wsl);
    cmd.args(["-l", "-q"]).stdin(Stdio::null()).stderr(Stdio::null());
    crate::winproc::no_window(&mut cmd);
    match cmd.output() {
        Ok(o) if o.status.success() => decode_wsl_list(&o.stdout),
        _ => Vec::new(),
    }
}

#[cfg(not(windows))]
fn wsl_distros(_system_root: &Path) -> Vec<String> {
    Vec::new()
}

/// Detects installed shells. Order = display order; the first one is the default. Never fails: missing shells are skipped.
pub fn detect() -> Vec<ProfileDef> {
    let mut out = Vec::new();
    let system_root = env_dir("SystemRoot").or_else(|| env_dir("windir")).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));

    if let Some(p) = find_pwsh() {
        out.push(def("pwsh", "PowerShell 7", "pwsh", &p, &["-NoLogo"], "terminal", "#6ea8ff"));
    }
    let ps5 = system_root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    if ps5.is_file() {
        out.push(def("powershell", "Windows PowerShell", "powershell", &ps5, &["-NoLogo"], "terminal", "#5ce1e6"));
    }
    let cmd = env_dir("ComSpec").filter(|p| p.is_file()).unwrap_or_else(|| system_root.join(r"System32\cmd.exe"));
    if cmd.is_file() {
        out.push(def("cmd", "Command Prompt", "cmd", &cmd, &[], "terminalSquare", "#c9d1ef"));
    }
    if let Some(bash) = find_git_bash() {
        out.push(def("gitbash", "Git Bash", "gitbash", &bash, &["--login", "-i"], "gitBranch", "#ff9a62"));
    }
    let wsl = system_root.join(r"System32\wsl.exe");
    for distro in wsl_distros(&system_root) {
        let id = format!("wsl-{}", slug(&distro));
        out.push(def(&id, &format!("{distro} (WSL)"), "wsl", &wsl, &["-d", &distro], "server", "#ff7ac6"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str, bom: bool) -> Vec<u8> {
        let mut v = Vec::new();
        if bom {
            v.extend_from_slice(&[0xFF, 0xFE]);
        }
        for u in s.encode_utf16() {
            v.extend_from_slice(&u.to_le_bytes());
        }
        v
    }

    #[test]
    fn decodes_utf16_wsl_list() {
        let bytes = utf16("Ubuntu-22.04\r\n\r\nDebian\r\ndocker-desktop\r\ndocker-desktop-data\r\n", true);
        assert_eq!(decode_wsl_list(&bytes), vec!["Ubuntu-22.04", "Debian"]);
    }

    #[test]
    fn decodes_utf8_and_rejects_help_text() {
        assert_eq!(decode_wsl_list(b"Ubuntu\nkali-linux\n"), vec!["Ubuntu", "kali-linux"]);
        let help = utf16("Windows Subsystem for Linux has no installed distributions.\r\n", false);
        assert!(decode_wsl_list(&help).is_empty());
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Ubuntu-22.04"), "ubuntu-22-04");
        assert_eq!(slug("Debian"), "debian");
    }

    #[test]
    fn profile_json_roundtrip_ignores_ui_fields() {
        let json = r##"{"id":"pwsh","name":"PowerShell 7","kind":"pwsh","command":"pwsh.exe","args":["-NoLogo"],"detected":true,"accent":"#fff","themeId":"x","fontSize":14}"##;
        let p: ProfileDef = serde_json::from_str(json).unwrap();
        assert_eq!(p.args, vec!["-NoLogo"]);
        let back = serde_json::to_string(&p).unwrap();
        assert!(!back.contains("accent") && !back.contains("\"cwd\""));
    }
}
