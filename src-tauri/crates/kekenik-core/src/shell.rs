//! Turns a profile into the exact process to start: arguments, environment and shell-integration injection.
use crate::integration::{IntegrationPaths, CMD_PROMPT};
use crate::profiles::ProfileDef;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Powershell,
    Cmd,
    GitBash,
    Bash,
    Wsl,
    Other,
}

pub fn classify(p: &ProfileDef) -> ShellKind {
    match p.kind.as_str() {
        "pwsh" | "powershell" => return ShellKind::Powershell,
        "cmd" => return ShellKind::Cmd,
        "gitbash" => return ShellKind::GitBash,
        "wsl" => return ShellKind::Wsl,
        _ => {}
    }
    let normalized = p.command.replace('\\', "/");
    let stem = Path::new(&normalized).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    match stem.as_str() {
        "pwsh" | "powershell" => ShellKind::Powershell,
        "cmd" => ShellKind::Cmd,
        "bash" | "sh" => ShellKind::Bash,
        "wsl" => ShellKind::Wsl,
        _ => ShellKind::Other,
    }
}

pub struct LaunchInput<'a> {
    pub profile: &'a ProfileDef,
    /// `SpawnOptions.cwd` (wins over the profile's own cwd).
    pub cwd: Option<&'a str>,
    /// `SpawnOptions.env` (wins over the profile env).
    pub env: &'a HashMap<String, String>,
    /// `None` = shell integration disabled.
    pub integration: Option<&'a IntegrationPaths>,
    pub app_version: &'a str,
    pub home: Option<String>,
    /// Current value of `WSLENV` of this process (WSL profiles extend it).
    pub parent_wslenv: Option<String>,
    /// Stable per-pane UUID exported as `WT_SESSION` (PowerShell modules and many CLIs use it to detect a modern terminal).
    pub session_id: Option<&'a str>,
    /// `Some` = PowerShell Compatibility Guard active: the script loads the user's profiles itself (AST-sanitized copy when they import the WinGet module).
    pub guard: Option<&'a IntegrationPaths>,
    /// `%ProgramFiles%` / `%ProgramW6432%` (used to prefer the installed `pwsh.exe` over the Store alias).
    pub program_files: Vec<String>,
    /// Folder of the running exe: never a valid start directory (a double-click starts the process there).
    pub exe_dir: Option<String>,
    /// `<KekenikData>`; handed to kekenik.ps1 as `KEKENIK_DATA_DIR` (it has no $PSScriptRoot when loaded as text).
    pub data_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    /// `request` (the caller supplied a usable directory), `profile`, `home` or `fallback` (the request was invalid).
    pub cwd_source: &'static str,
    pub env: Vec<(String, String)>,
}

/// Variables every Windows child should inherit. Only used for the diagnostics log ("missing: …").
pub const REQUIRED_ENV: [&str; 15] = [
    "SystemRoot", "windir", "SystemDrive", "ProgramData", "ProgramFiles", "LOCALAPPDATA", "APPDATA", "USERPROFILE", "COMPUTERNAME", "USERNAME", "PATH", "PATHEXT", "PSModulePath", "TEMP", "TMP",
];

pub fn missing_required_env(names: &[String]) -> Vec<&'static str> {
    REQUIRED_ENV.iter().copied().filter(|r| !names.iter().any(|n| n.eq_ignore_ascii_case(r))).collect()
}

/// Variables the app itself needs for WebView2; they must never leak into shells.
pub fn is_app_private_env(name: &str) -> bool {
    name.to_ascii_uppercase().starts_with("WEBVIEW2_")
}

/// `auto` (default) and `on` enable the guard, `off` disables it; a per-profile override (set after a detected crash) wins.
pub fn resolve_guard(setting: &str, profile_override: Option<bool>) -> bool {
    profile_override.unwrap_or_else(|| !setting.trim().eq_ignore_ascii_case("off"))
}

/// Random RFC 4122 v4 UUID without extra dependencies (fallback when the UI sends no session id).
pub fn random_uuid() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut bytes = [0u8; 16];
    for (n, chunk) in bytes.chunks_mut(8).enumerate() {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(COUNTER.fetch_add(1, Ordering::SeqCst));
        h.write_u128(nanos);
        h.write_usize(n);
        chunk.copy_from_slice(&h.finish().to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", hex[0..4].concat(), hex[4..6].concat(), hex[6..8].concat(), hex[8..10].concat(), hex[10..16].concat())
}

fn set(env: &mut Vec<(String, String)>, key: &str, value: &str) {
    env.retain(|(k, _)| !k.eq_ignore_ascii_case(key));
    env.push((key.to_string(), value.to_string()));
}

fn has_flag(args: &[String], flags: &[&str]) -> bool {
    args.iter().any(|a| flags.iter().any(|f| a.eq_ignore_ascii_case(f)))
}

fn expand_home(path: &str, home: Option<&str>) -> String {
    match home {
        Some(h) if path == "~" => h.to_string(),
        Some(h) if path.starts_with("~/") || path.starts_with("~\\") => format!("{}{}{}", h.trim_end_matches(['\\', '/']), std::path::MAIN_SEPARATOR, &path[2..]),
        _ => path.to_string(),
    }
}

/// `\\?\C:\x` → `C:\x`, `\\?\UNC\srv\share` → `\\srv\share` (verbatim paths confuse cmd.exe and many tools).
pub fn strip_verbatim(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        path.to_string()
    }
}

fn is_unc(path: &str) -> bool {
    path.starts_with(r"\\") || path.starts_with("//")
}

fn usable_dir(path: &str, allow_unc: bool) -> Option<String> {
    let clean = strip_verbatim(path.trim());
    if clean.is_empty() || (!allow_unc && is_unc(&clean)) {
        return None;
    }
    Path::new(&clean).is_dir().then_some(clean)
}

/// First existing, local directory among the candidates, else the home directory, else `None` (inherit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCwd {
    pub path: Option<String>,
    pub source: &'static str,
}

fn dir_key(p: &str) -> String {
    p.trim().replace('/', "\\").to_lowercase().trim_end_matches('\\').to_string()
}

/// The directory itself or its nearest existing ancestor. Relative paths are rejected (they would resolve against the app's
/// own working directory); `\\?\` prefixes are stripped; UNC only when allowed.
pub fn nearest_existing_dir(path: &str, allow_unc: bool) -> Option<String> {
    let clean = strip_verbatim(path.trim());
    if clean.is_empty() || (!allow_unc && is_unc(&clean)) || !Path::new(&clean).is_absolute() {
        return None;
    }
    let mut p = Path::new(&clean);
    loop {
        if p.is_dir() {
            return Some(p.to_string_lossy().into_owned());
        }
        p = p.parent()?;
        if p.as_os_str().is_empty() {
            return None;
        }
    }
}

/// Start directory of a new shell: the request (or its nearest existing ancestor), else the profile's own, else home.
/// `forbid` (the exe folder) is never returned. `None` only when not even the home directory is usable.
pub fn resolve_cwd_detailed(requested: Option<&str>, profile_cwd: Option<&str>, home: Option<&str>, allow_unc: bool, forbid: &[String]) -> ResolvedCwd {
    let usable = |c: &str| -> Option<String> {
        let found = nearest_existing_dir(&expand_home(c.trim(), home), allow_unc)?;
        (!forbid.iter().any(|f| dir_key(f) == dir_key(&found))).then_some(found)
    };
    let asked = requested.map(str::trim).filter(|c| !c.is_empty());
    if let Some(dir) = asked.and_then(usable) {
        return ResolvedCwd { path: Some(dir), source: "request" };
    }
    let degraded = asked.is_some();
    if let Some(dir) = profile_cwd.map(str::trim).filter(|c| !c.is_empty()).and_then(usable) {
        return ResolvedCwd { path: Some(dir), source: if degraded { "fallback" } else { "profile" } };
    }
    match home.and_then(usable) {
        Some(dir) => ResolvedCwd { path: Some(dir), source: if degraded { "fallback" } else { "home" } },
        None => ResolvedCwd { path: None, source: "fallback" },
    }
}

pub fn resolve_cwd(candidates: &[Option<&str>], home: Option<&str>) -> Option<String> {
    resolve_cwd_with(candidates, home, false)
}

fn resolve_cwd_with(candidates: &[Option<&str>], home: Option<&str>, allow_unc: bool) -> Option<String> {
    for c in candidates.iter().flatten() {
        let c = c.trim();
        if c.is_empty() {
            continue;
        }
        if let Some(dir) = usable_dir(&expand_home(c, home), allow_unc) {
            return Some(dir);
        }
    }
    home.and_then(|h| usable_dir(h, false))
}

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

/// Prefer the installed `%ProgramFiles%\PowerShell\7\pwsh.exe` over a bare `pwsh` or the Store execution alias in `WindowsApps`
/// (alias launches can lose their package context, which breaks COM/AppX activation inside PowerShell).
pub fn prefer_installed_pwsh(program: &str, program_files: &[String], exists: &dyn Fn(&Path) -> bool) -> String {
    let norm = program.replace('/', "\\").to_ascii_lowercase();
    let file = norm.rsplit('\\').next().unwrap_or("");
    if file.trim_end_matches(".exe") != "pwsh" {
        return program.to_string();
    }
    let bare = !norm.contains('\\');
    if !bare && !norm.contains("\\windowsapps\\") {
        return program.to_string();
    }
    for pf in program_files {
        for sub in ["7", "7-preview"] {
            let candidate = Path::new(pf).join("PowerShell").join(sub).join("pwsh.exe");
            if exists(&candidate) {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    program.to_string()
}

fn ps_dot_source(ps1: &str) -> String {
    // Reading the script as text avoids the execution policy (it only governs script *files*), and nothing machine-wide is changed.
    format!(". ([scriptblock]::Create([IO.File]::ReadAllText('{}')))", ps_quote(ps1))
}

pub fn build_launch(i: &LaunchInput) -> Launch {
    let p = i.profile;
    let kind = classify(p);
    // a Linux path (`/home/x`, `~`) is only meaningful to wsl.exe's --cd; the process itself still needs a Windows directory
    let linux_request = kind == ShellKind::Wsl && i.cwd.map(str::trim).is_some_and(|c| c.starts_with('/') || c == "~" || c.starts_with("~/"));
    let forbid: Vec<String> = i.exe_dir.iter().cloned().collect();
    let allow_unc = matches!(kind, ShellKind::Wsl | ShellKind::Powershell | ShellKind::Other);
    let resolved = resolve_cwd_detailed(if linux_request { None } else { i.cwd }, p.cwd.as_deref(), i.home.as_deref(), allow_unc, &forbid);
    let cwd = resolved.path;
    let cwd_source = if linux_request { "request" } else { resolved.source };
    let mut args = p.args.clone();
    let mut program = p.command.clone();
    // Only additions: the child inherits the complete parent environment (the spawn path never clears it).
    let mut env: Vec<(String, String)> = Vec::new();
    set(&mut env, "COLORTERM", "truecolor");
    set(&mut env, "TERM_PROGRAM", "Kekenik");
    set(&mut env, "TERM_PROGRAM_VERSION", i.app_version);
    if let Some(id) = i.session_id.map(str::trim).filter(|s| !s.is_empty()) {
        set(&mut env, "WT_SESSION", id);
    }
    // PowerShell and cmd must not see TERM (some modules treat it as "this is a unix-like terminal").
    if !matches!(kind, ShellKind::Powershell | ShellKind::Cmd) {
        set(&mut env, "TERM", "xterm-256color");
    }

    match kind {
        ShellKind::Powershell => {
            program = prefer_installed_pwsh(&program, &i.program_files, &|c| c.is_file());
            let own_command = has_flag(&args, &["-command", "-c", "-file", "-f", "-encodedcommand", "-e", "-ec"]);
            let no_profile = has_flag(&args, &["-noprofile", "-nop"]);
            if !own_command {
                match i.guard {
                    // Guard: no profile by the engine; kekenik.ps1 dot-sources them (a sanitized copy only when they import the crashing WinGet module).
                    Some(g) if !no_profile => {
                        if !has_flag(&args, &["-nologo", "-nol"]) {
                            args.push("-NoLogo".to_string());
                        }
                        args.push("-NoProfile".to_string());
                        if !has_flag(&args, &["-noexit"]) {
                            args.push("-NoExit".to_string());
                        }
                        args.push("-Command".to_string());
                        args.push(ps_dot_source(&g.ps1));
                        set(&mut env, "KEKENIK_LOAD_PROFILES", "1");
                        if let Some(d) = &i.data_dir {
                            set(&mut env, "KEKENIK_DATA_DIR", d);
                        }
                        if i.integration.is_none() {
                            set(&mut env, "KEKENIK_NO_OSC", "1");
                        }
                    }
                    _ => {
                        if let Some(int) = i.integration {
                            if !has_flag(&args, &["-noexit"]) {
                                args.push("-NoExit".to_string());
                            }
                            args.push("-Command".to_string());
                            args.push(ps_dot_source(&int.ps1));
                        }
                    }
                }
            }
        }
        ShellKind::Cmd => {
            if i.integration.is_some() && !has_flag(&args, &["/c", "/k", "/r"]) {
                set(&mut env, "PROMPT", CMD_PROMPT);
            }
        }
        ShellKind::GitBash | ShellKind::Bash => {
            if kind == ShellKind::GitBash {
                set(&mut env, "CHERE_INVOKING", "1");
                if std::env::var_os("LANG").is_none() {
                    set(&mut env, "LANG", "en_US.UTF-8");
                }
            }
            if let Some(int) = i.integration {
                if !has_flag(&args, &["-c"]) {
                    let login = args.iter().any(|a| a == "--login" || a == "-l");
                    let mut rest: Vec<String> = args.iter().filter(|a| *a != "--login" && *a != "-l").cloned().collect();
                    if !rest.iter().any(|a| a == "-i") {
                        rest.push("-i".to_string());
                    }
                    // `--login` ignores --rcfile, so the wrapper replays the login files itself (KEKENIK_LOGIN).
                    let mut new_args = vec!["--rcfile".to_string(), IntegrationPaths::forward(&int.bashrc)];
                    new_args.extend(rest);
                    args = new_args;
                    if login {
                        set(&mut env, "KEKENIK_LOGIN", "1");
                    }
                    set(&mut env, "KEKENIK_BASH_INTEGRATION", &IntegrationPaths::forward(&int.bash));
                }
            }
        }
        ShellKind::Wsl => {
            if !has_flag(&args, &["--cd"]) {
                let wanted = if linux_request { i.cwd.map(|c| c.trim().to_string()) } else { cwd.clone() };
                if let Some(dir) = wanted {
                    args.push("--cd".to_string());
                    args.push(dir);
                }
            }
            if let Some(int) = i.integration {
                // Works for bash only (other login shells ignore it): the first prompt sources the integration, which re-arms itself.
                set(&mut env, "KEKENIK_BASH_INTEGRATION", &int.bash);
                set(&mut env, "PROMPT_COMMAND", "PROMPT_COMMAND=;[ -r \"$KEKENIK_BASH_INTEGRATION\" ] && . \"$KEKENIK_BASH_INTEGRATION\" && __kekenik_precmd");
                let mut wslenv = i.parent_wslenv.clone().unwrap_or_default();
                for item in ["KEKENIK_BASH_INTEGRATION/p", "PROMPT_COMMAND", "TERM_PROGRAM", "COLORTERM"] {
                    if !wslenv.split(':').any(|e| e == item) {
                        if !wslenv.is_empty() {
                            wslenv.push(':');
                        }
                        wslenv.push_str(item);
                    }
                }
                set(&mut env, "WSLENV", &wslenv);
            }
        }
        ShellKind::Other => {}
    }

    if let Some(extra) = &p.env {
        for (k, v) in extra {
            set(&mut env, k, v);
        }
    }
    for (k, v) in i.env {
        set(&mut env, k, v);
    }
    Launch { program: strip_verbatim(&program), args, cwd, cwd_source, env }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(kind: &str, command: &str, args: &[&str]) -> ProfileDef {
        ProfileDef {
            id: kind.into(),
            name: kind.into(),
            kind: kind.into(),
            command: command.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            detected: true,
            ..Default::default()
        }
    }

    fn paths() -> IntegrationPaths {
        IntegrationPaths {
            dir: "D:\\K\\KekenikData\\shell-integration".into(),
            ps1: r"D:\K\it's\kekenik.ps1".into(),
            bash: r"D:\K\kekenik.bash".into(),
            bashrc: r"D:\K\kekenik-bashrc.sh".into(),
        }
    }

    fn launch_full(p: &ProfileDef, int: Option<&IntegrationPaths>, guard: Option<&IntegrationPaths>) -> Launch {
        let env = HashMap::new();
        build_launch(&LaunchInput {
            profile: p,
            cwd: None,
            env: &env,
            integration: int,
            app_version: "0.7.0",
            home: None,
            parent_wslenv: Some("FOO/p".into()),
            session_id: Some("11111111-2222-4333-8444-555555555555"),
            guard,
            program_files: vec![],
            exe_dir: None,
            data_dir: None,
        })
    }

    fn launch(p: &ProfileDef, int: Option<&IntegrationPaths>) -> Launch {
        launch_full(p, int, None)
    }

    fn get<'a>(l: &'a Launch, k: &str) -> Option<&'a str> {
        l.env.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn base_env_always_set() {
        let l = launch(&profile("custom", "foo.exe", &["x"]), None);
        assert_eq!(get(&l, "TERM"), Some("xterm-256color"));
        assert_eq!(get(&l, "COLORTERM"), Some("truecolor"));
        assert_eq!(get(&l, "TERM_PROGRAM"), Some("Kekenik"));
        assert_eq!(l.args, vec!["x"]);
    }

    #[test]
    fn powershell_injection_escapes_quotes() {
        let int = paths();
        let l = launch(&profile("pwsh", "pwsh.exe", &["-NoLogo"]), Some(&int));
        assert_eq!(&l.args[..3], ["-NoLogo", "-NoExit", "-Command"]);
        assert!(l.args[3].contains("it''s"));
        let off = launch(&profile("pwsh", "pwsh.exe", &["-NoLogo"]), None);
        assert_eq!(off.args, vec!["-NoLogo"]);
        let own = launch(&profile("pwsh", "pwsh.exe", &["-Command", "dir"]), Some(&int));
        assert_eq!(own.args, vec!["-Command", "dir"]);
    }

    #[test]
    fn cmd_uses_prompt_env() {
        let l = launch(&profile("cmd", "cmd.exe", &[]), Some(&paths()));
        assert_eq!(get(&l, "PROMPT"), Some(CMD_PROMPT));
        assert!(launch(&profile("cmd", "cmd.exe", &[]), None).env.iter().all(|(k, _)| k != "PROMPT"));
    }

    #[test]
    fn git_bash_login_and_rcfile() {
        let int = paths();
        let on = launch(&profile("gitbash", "bash.exe", &["--login", "-i"]), Some(&int));
        assert_eq!(on.args, vec!["--rcfile", "D:/K/kekenik-bashrc.sh", "-i"]);
        assert_eq!(get(&on, "KEKENIK_LOGIN"), Some("1"));
        assert_eq!(get(&on, "KEKENIK_BASH_INTEGRATION"), Some("D:/K/kekenik.bash"));
        assert_eq!(get(&on, "CHERE_INVOKING"), Some("1"));
        let off = launch(&profile("gitbash", "bash.exe", &["--login", "-i"]), None);
        assert_eq!(off.args, vec!["--login", "-i"]);
        assert_eq!(get(&off, "CHERE_INVOKING"), Some("1"));
    }

    #[test]
    fn wsl_gets_wslenv_and_cd() {
        let dir = std::env::temp_dir();
        let d = dir.to_string_lossy().to_string();
        let int = paths();
        let p = profile("wsl", "wsl.exe", &["-d", "Ubuntu"]);
        let env = HashMap::new();
        let l = build_launch(&LaunchInput {
            profile: &p,
            cwd: Some(&d),
            env: &env,
            integration: Some(&int),
            app_version: "1",
            home: None,
            parent_wslenv: Some("FOO/p".into()),
            session_id: None,
            guard: None,
            program_files: vec![],
            exe_dir: None,
            data_dir: None,
        });
        assert_eq!(&l.args[..2], ["-d", "Ubuntu"]);
        assert_eq!(l.args[2], "--cd");
        assert_eq!(l.args[3], d);
        let wslenv = get(&l, "WSLENV").unwrap();
        assert!(wslenv.starts_with("FOO/p:") && wslenv.contains("KEKENIK_BASH_INTEGRATION/p") && wslenv.contains("PROMPT_COMMAND"));
    }

    #[test]
    fn classifies_custom_by_command_stem() {
        assert_eq!(classify(&profile("custom", r"C:\Tools\PWSH.exe", &[])), ShellKind::Powershell);
        assert_eq!(classify(&profile("custom", "/usr/bin/bash", &[])), ShellKind::Bash);
        assert_eq!(classify(&profile("custom", "nu.exe", &[])), ShellKind::Other);
    }

    #[test]
    fn cwd_resolution_prefers_existing_dirs_and_expands_home() {
        let tmp = std::env::temp_dir();
        let t = tmp.to_string_lossy().to_string();
        assert_eq!(resolve_cwd(&[Some("/definitely/not/here"), Some(&t)], None).as_deref(), Some(t.as_str()));
        assert_eq!(resolve_cwd(&[Some("~")], Some(&t)).as_deref(), Some(t.as_str()));
        assert_eq!(resolve_cwd(&[None, Some("")], Some(&t)).as_deref(), Some(t.as_str()));
        assert_eq!(resolve_cwd(&[Some("/nope")], None), None);
    }

    #[test]
    fn spawn_env_overrides_profile_env() {
        let mut p = profile("custom", "x.exe", &[]);
        p.env = Some(HashMap::from([("A".to_string(), "profile".to_string())]));
        let env = HashMap::from([("A".to_string(), "spawn".to_string())]);
        let l = build_launch(&LaunchInput { profile: &p, cwd: None, env: &env, integration: None, app_version: "1", home: None, parent_wslenv: None, session_id: None, guard: None, program_files: vec![], exe_dir: None, data_dir: None });
        assert_eq!(get(&l, "A"), Some("spawn"));
    }

    #[test]
    fn term_only_for_unix_like_shells_and_wt_session_everywhere() {
        let int = paths();
        for (kind, cmd) in [("pwsh", "pwsh.exe"), ("cmd", "cmd.exe")] {
            let l = launch(&profile(kind, cmd, &[]), Some(&int));
            assert_eq!(get(&l, "TERM"), None, "{kind}");
            assert_eq!(get(&l, "WT_SESSION"), Some("11111111-2222-4333-8444-555555555555"));
        }
        for (kind, cmd) in [("gitbash", "bash.exe"), ("wsl", "wsl.exe")] {
            assert_eq!(get(&launch(&profile(kind, cmd, &[]), None), "TERM"), Some("xterm-256color"), "{kind}");
        }
    }

    #[test]
    fn environment_is_only_ever_extended() {
        // The launch lists additions only, and never the names the child must inherit from the parent.
        let l = launch(&profile("pwsh", "pwsh.exe", &[]), Some(&paths()));
        for required in REQUIRED_ENV {
            assert!(get(&l, required).is_none(), "{required} must come from the parent environment");
        }
        let src = include_str!("pty.rs");
        assert!(!src.contains(concat!("env_", "clear")), "the spawn path must never clear the environment");
        assert!(missing_required_env(&["Path".to_string(), "SYSTEMROOT".to_string()]).contains(&"windir"));
        assert!(!missing_required_env(&["Path".to_string()]).contains(&"PATH"));
        assert!(is_app_private_env("WebView2_User_Data_Folder") && !is_app_private_env("PATH"));
    }

    #[test]
    fn env_names_are_case_insensitive_unique() {
        let mut p = profile("custom", "x.exe", &[]);
        p.env = Some([("term".to_string(), "dumb".to_string())].into_iter().collect());
        let l = launch(&p, None);
        assert_eq!(l.env.iter().filter(|(k, _)| k.eq_ignore_ascii_case("TERM")).count(), 1);
        assert_eq!(get(&l, "term"), Some("dumb"));
    }

    #[test]
    fn guard_args_load_profiles_through_the_script() {
        let int = paths();
        let l = launch_full(&profile("pwsh", "pwsh.exe", &[]), Some(&int), Some(&int));
        assert_eq!(&l.args[..4], ["-NoLogo", "-NoProfile", "-NoExit", "-Command"]);
        assert!(l.args[4].starts_with(". ([scriptblock]::Create(") && l.args[4].contains("it''s"));
        assert_eq!(get(&l, "KEKENIK_LOAD_PROFILES"), Some("1"));
        assert_eq!(get(&l, "KEKENIK_NO_OSC"), None);
        // integration switched off: the guard still loads the profiles but emits no OSC
        let quiet = launch_full(&profile("pwsh", "pwsh.exe", &[]), None, Some(&int));
        assert_eq!(get(&quiet, "KEKENIK_NO_OSC"), Some("1"));
        // user-supplied flags are respected, never doubled
        let user = launch_full(&profile("pwsh", "pwsh.exe", &["-NoLogo", "-NoExit"]), Some(&int), Some(&int));
        assert_eq!(user.args.iter().filter(|a| a.eq_ignore_ascii_case("-NoLogo")).count(), 1);
        assert_eq!(user.args.iter().filter(|a| a.eq_ignore_ascii_case("-NoExit")).count(), 1);
        // -NoProfile from the user = nothing to guard: previous behaviour
        let np = launch_full(&profile("pwsh", "pwsh.exe", &["-NoProfile"]), Some(&int), Some(&int));
        assert_eq!(np.args.iter().filter(|a| a.eq_ignore_ascii_case("-NoProfile")).count(), 1);
        assert_eq!(get(&np, "KEKENIK_LOAD_PROFILES"), None);
        // own -Command wins
        let own = launch_full(&profile("pwsh", "pwsh.exe", &["-Command", "dir"]), Some(&int), Some(&int));
        assert_eq!(own.args, vec!["-Command", "dir"]);
        // other shells never get the guard
        assert_eq!(launch_full(&profile("cmd", "cmd.exe", &[]), None, Some(&int)).args, Vec::<String>::new());
    }

    #[test]
    fn guard_setting_resolution() {
        assert!(resolve_guard("", None) && resolve_guard("auto", None) && resolve_guard("on", None));
        assert!(!resolve_guard("off", None));
        assert!(resolve_guard("off", Some(true)), "a detected crash overrides the setting");
        assert!(!resolve_guard("auto", Some(false)));
    }

    #[test]
    fn real_pwsh_preferred_over_store_alias() {
        let pf = vec![r"C:\Program Files".to_string()];
        let real = Path::new(r"C:\Program Files").join("PowerShell").join("7").join("pwsh.exe");
        let has_real = |p: &Path| p == real.as_path();
        let none = |_: &Path| false;
        let expect = real.to_string_lossy().into_owned();
        assert_eq!(prefer_installed_pwsh("pwsh.exe", &pf, &has_real), expect);
        assert_eq!(prefer_installed_pwsh(r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\pwsh.exe", &pf, &has_real), expect);
        assert_eq!(prefer_installed_pwsh(r"D:\tools\pwsh.exe", &pf, &has_real), r"D:\tools\pwsh.exe", "explicit paths are respected");
        assert_eq!(prefer_installed_pwsh("pwsh", &pf, &none), "pwsh");
        assert_eq!(prefer_installed_pwsh("powershell.exe", &pf, &has_real), "powershell.exe");
    }

    #[test]
    fn paths_are_cleaned() {
        assert_eq!(strip_verbatim(r"\\?\C:\Users\me"), r"C:\Users\me");
        assert_eq!(strip_verbatim(r"\\?\UNC\srv\share\x"), r"\\srv\share\x");
        assert_eq!(strip_verbatim(r"C:\plain"), r"C:\plain");
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        assert_eq!(resolve_cwd(&[Some(r"\\srv\share"), Some(tmp.as_str())], None).as_deref(), Some(tmp.as_str()), "UNC is skipped");
        assert_eq!(resolve_cwd(&[Some("/definitely/not/here")], Some(tmp.as_str())).as_deref(), Some(tmp.as_str()), "falls back to home");
    }

    #[test]
    fn cwd_walks_up_to_the_nearest_existing_ancestor() {
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let gone = format!("{tmp}{}kekenik-gone{}deeper", std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR);
        let r = resolve_cwd_detailed(Some(&gone), None, None, false, &[]);
        assert_eq!((r.source, r.path.as_deref().map(dir_key)), ("request", Some(dir_key(&tmp))));
        assert_eq!(nearest_existing_dir("relative/dir", false), None);
        assert_eq!(nearest_existing_dir(".", false), None);
    }

    #[test]
    fn cwd_never_returns_the_exe_folder_and_reports_fallbacks() {
        // Two *distinct* real directories: `exe` plays the forbidden exe folder (the request), `home` the user's home.
        let base = std::env::temp_dir().join(format!("kekenik-cwd-{}", std::process::id()));
        let exe = base.join("exe");
        let home = base.join("home");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&exe).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let exe = exe.to_string_lossy().into_owned();
        let home = home.to_string_lossy().into_owned();

        // The forbidden request (the exe folder) is skipped: home is used and the call is reported as a degraded fallback.
        let r = resolve_cwd_detailed(Some(&exe), None, Some(&home), false, &[exe.clone()]);
        assert_eq!(r.path.as_deref().map(dir_key), Some(dir_key(&home)), "the forbidden request is skipped, home is used");
        assert_eq!(r.source, "fallback", "a rejected request always resolves as a fallback");
        assert_ne!(r.path.as_deref().map(dir_key), Some(dir_key(&exe)), "the exe folder is never returned");

        // A relative request is rejected (it would resolve against the app's own working directory): home, reported as fallback.
        let r = resolve_cwd_detailed(Some("rel"), None, Some(&home), false, &[]);
        assert_eq!(r.path.as_deref().map(dir_key), Some(dir_key(&home)));
        assert_eq!(r.source, "fallback");

        // No request at all: the home directory, reported as `home`.
        let r = resolve_cwd_detailed(None, None, Some(&home), false, &[]);
        assert_eq!(r.path.as_deref().map(dir_key), Some(dir_key(&home)));
        assert_eq!(r.source, "home");

        // Nothing usable (no home, no profile directory): inherit the parent's working directory.
        assert_eq!(resolve_cwd_detailed(None, None, None, false, &[]), ResolvedCwd { path: None, source: "fallback" });
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn wsl_linux_paths_go_to_dash_dash_cd_only() {
        let p = profile("wsl", "wsl.exe", &[]);
        let env = HashMap::new();
        let l = build_launch(&LaunchInput { profile: &p, cwd: Some("/home/x/proj"), env: &env, integration: None, app_version: "1", home: Some(std::env::temp_dir().to_string_lossy().into_owned()), parent_wslenv: None, session_id: None, guard: None, program_files: vec![], exe_dir: None, data_dir: None });
        assert_eq!(&l.args[l.args.len() - 2..], ["--cd", "/home/x/proj"]);
        assert!(l.cwd.is_some(), "wsl.exe itself still gets a real Windows directory");
    }

    #[test]
    fn guard_gets_the_data_dir_through_the_environment() {
        let p = profile("pwsh", "pwsh.exe", &[]);
        let env = HashMap::new();
        let g = paths();
        let l = build_launch(&LaunchInput { profile: &p, cwd: None, env: &env, integration: Some(&g), app_version: "1", home: None, parent_wslenv: None, session_id: None, guard: Some(&g), program_files: vec![], exe_dir: None, data_dir: Some(r"E:\Portabl Software\K\KekenikData".into()) });
        assert_eq!(get(&l, "KEKENIK_DATA_DIR"), Some(r"E:\Portabl Software\K\KekenikData"));
        assert_eq!(get(&l, "KEKENIK_LOAD_PROFILES"), Some("1"));
    }

    #[test]
    fn uuid_shape() {
        let a = random_uuid();
        let b = random_uuid();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(a.as_bytes()[14], b'4');
        assert!(matches!(a.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    }
}
