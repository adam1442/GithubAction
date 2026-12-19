use crate::types::{ProfileDef, SpawnOptions};
use std::collections::HashMap;
use std::path::PathBuf;
#[cfg(windows)]
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Default)]
pub struct ProfileManager { cache: Mutex<Option<Vec<ProfileDef>>> }

impl ProfileManager {
    pub fn new() -> Self { Self::default() }
    pub fn list(&self) -> Result<Vec<ProfileDef>, String> {
        let mut cache = self.cache.lock().map_err(|_| "Profile cache lock failed")?;
        if cache.is_none() { *cache = Some(detect_profiles()); }
        Ok(cache.clone().unwrap_or_default())
    }
    pub fn refresh(&self) -> Result<Vec<ProfileDef>, String> {
        let profiles = detect_profiles();
        *self.cache.lock().map_err(|_| "Profile cache lock failed")? = Some(profiles.clone());
        Ok(profiles)
    }
    pub fn resolve(&self, opts: &SpawnOptions) -> Result<ProfileDef, String> {
        if let Some(profile) = &opts.profile { return Ok(profile.clone()); }
        self.list()?.into_iter().find(|p| p.id == opts.profile_id)
            .ok_or_else(|| format!("Unknown profile: {}", opts.profile_id))
    }
}

fn profile(id: &str, name: &str, kind: &str, command: PathBuf, args: Vec<String>) -> ProfileDef {
    ProfileDef {
        id: id.into(), name: name.into(), kind: kind.into(), command: command.to_string_lossy().into_owned(),
        args, cwd: None, env: Some(HashMap::new()), icon: Some("terminal".into()), color: None,
        detected: true, accent: None, theme_id: None, font_size: None, hidden: Some(false),
    }
}

#[cfg(windows)]
fn env_path(name: &str) -> Option<PathBuf> { std::env::var_os(name).map(PathBuf::from) }
#[cfg(windows)]
fn file(path: PathBuf) -> Option<PathBuf> { if path.is_file() { Some(path) } else { None } }

#[cfg(windows)]
fn on_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        for suffix in [".exe", ".cmd", ".bat", ""] {
            if let Some(path) = file(dir.join(format!("{name}{suffix}"))) { return Some(path); }
        }
    }
    None
}

#[cfg(windows)]
fn no_window_command(command: &str, args: &[&str]) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(command);
    c.args(args);
    c.creation_flags(0x08000000);
    c
}

#[cfg(windows)]
fn git_install_path() -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        if let Ok(key) = RegKey::predef(root).open_subkey(r"SOFTWARE\GitForWindows") {
            if let Ok(path) = key.get_value::<String, _>("InstallPath") {
                let bash = PathBuf::from(path).join("bin").join("bash.exe");
                if bash.is_file() { return Some(bash); }
            }
        }
    }
    None
}

#[cfg(windows)]
fn git_bash() -> Option<PathBuf> {
    if let Some(path) = git_install_path() { return Some(path); }
    if let Ok(output) = no_window_command("where", &["git"]).output() {
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(git) = text.lines().next().map(str::trim).filter(|s| !s.is_empty()) {
            let git = PathBuf::from(git);
            if let Some(bin) = git.parent().and_then(Path::parent) {
                let bash = bin.join("bin").join("bash.exe");
                if bash.is_file() { return Some(bash); }
            }
        }
    }
    for root in [env_path("ProgramFiles"), env_path("ProgramFiles(x86)")].into_iter().flatten() {
        if let Some(path) = file(root.join("Git").join("bin").join("bash.exe")) { return Some(path); }
    }
    on_path("bash")
}

#[cfg(windows)]
fn decode_wsl_output(bytes: &[u8]) -> String {
    let text = if bytes.contains(&0) {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        String::from_utf16_lossy(&units)
    } else { String::from_utf8_lossy(bytes).into_owned() };
    text.trim_start_matches('\u{feff}').lines().map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('(')).map(str::to_string).collect::<Vec<_>>().join("\n")
}

#[cfg(windows)]
fn wsl_distros() -> Vec<String> {
    let Some(wsl) = on_path("wsl.exe").or_else(|| env_path("SystemRoot").map(|p| p.join("System32").join("wsl.exe"))) else { return vec![]; };
    let Ok(output) = no_window_command(&wsl.to_string_lossy(), &["-l", "-q"]).output() else { return vec![]; };
    decode_wsl_output(&output.stdout).lines().map(str::to_string).collect()
}

#[cfg(windows)]
fn detect_windows() -> Vec<ProfileDef> {
    let mut out = Vec::new();
    let pwsh7 = env_path("ProgramFiles").map(|p| p.join("PowerShell").join("7").join("pwsh.exe"))
        .filter(|p| p.is_file()).or_else(|| on_path("pwsh")).or_else(|| {
            env_path("LocalAppData").map(|p| p.join("Microsoft").join("WindowsApps").join("pwsh.exe")).filter(|p| p.is_file())
        });
    if let Some(path) = pwsh7 { out.push(profile("pwsh", "PowerShell 7", "pwsh", path, vec!["-NoLogo".into()])); }
    if let Some(path) = env_path("SystemRoot").map(|p| p.join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe")).filter(|p| p.is_file()) {
        out.push(profile("powershell", "Windows PowerShell", "powershell", path, vec!["-NoLogo".into()]));
    }
    if let Some(path) = env_path("ComSpec").or_else(|| on_path("cmd")) {
        out.push(profile("cmd", "Command Prompt", "cmd", path, vec![]));
    }
    if let Some(path) = git_bash() {
        let mut p = profile("gitbash", "Git Bash", "gitbash", path, vec!["--login".into(), "-i".into()]);
        p.env = Some(HashMap::from([("CHERE_INVOKING".into(), "1".into())]));
        out.push(p);
    }
    if on_path("wsl.exe").is_some() || env_path("SystemRoot").is_some() {
        for distro in wsl_distros() {
            let id = format!("wsl-{}", distro.to_lowercase().replace(' ', "-"));
            out.push(profile(&id, &format!("WSL: {distro}"), "wsl", PathBuf::from("wsl.exe"), vec!["-d".into(), distro]));
        }
    }
    out
}

#[cfg(not(windows))]
fn detect_windows() -> Vec<ProfileDef> {
    vec![profile("bash", "Bash", "gitbash", PathBuf::from("/bin/bash"), vec!["--login".into(), "-i".into()])]
}

pub fn detect_profiles() -> Vec<ProfileDef> { detect_windows() }

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test] fn wsl_output_is_utf16le() {
        let text = "Windows Boot Manager\r\nUbuntu\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        assert_eq!(decode_wsl_output(&text), "Ubuntu");
    }
    #[test] fn detected_profiles_have_ids() { assert!(!detect_profiles().is_empty()); }
}
