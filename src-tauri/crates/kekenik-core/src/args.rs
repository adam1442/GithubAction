use crate::types::OpenRequest;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchArgs {
    pub cwd: Option<PathBuf>,
    pub profile: Option<String>,
    pub new_tab: bool,
    pub maximized: bool,
}

/// Remove Explorer's occasional trailing quote without damaging a drive root (`C:\\`).
pub fn clean_path(value: &str) -> String {
    let mut value = value.trim().trim_matches('"').trim().to_string();
    if value.ends_with('\\') && value.len() > 3 {
        let bytes = value.as_bytes();
        if bytes[bytes.len() - 2] != b':' { value.pop(); }
    }
    value
}

pub fn parse_args<I, S>(args: I) -> Result<LaunchArgs, String>
where I: IntoIterator<Item = S>, S: Into<String> {
    let mut out = LaunchArgs::default();
    let mut it = args.into_iter().map(Into::into).peekable();
    let _executable = it.next();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--cwd" => { let v = it.next().ok_or("--cwd requires a directory")?; out.cwd = Some(PathBuf::from(clean_path(&v))); }
            "--profile" => { let v = it.next().ok_or("--profile requires an id or name")?; out.profile = Some(v); }
            "--new-tab" => out.new_tab = true,
            "--maximized" => out.maximized = true,
            "--" => { if let Some(v) = it.next() { out.cwd = Some(PathBuf::from(clean_path(&v))); } }
            _ if arg.starts_with("--cwd=") => out.cwd = Some(PathBuf::from(clean_path(&arg[6..]))),
            _ if arg.starts_with("--profile=") => out.profile = Some(arg[10..].to_string()),
            _ if arg.starts_with('-') => return Err(format!("Unknown argument: {arg}")),
            _ => out.cwd = Some(PathBuf::from(clean_path(&arg))),
        }
    }
    Ok(out)
}

pub fn request_from_launch(args: &LaunchArgs, inherited_cwd: &str) -> OpenRequest {
    OpenRequest {
        cwd: args.cwd.as_ref().map(|p| p.to_string_lossy().into_owned()).or_else(|| Some(inherited_cwd.to_string())),
        profile_id: args.profile.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_explorer_and_cli_args() {
        let a = parse_args(vec!["Kekenik Terminal.exe", "--cwd", "\"C:\\work\\\"", "--profile", "pwsh", "--new-tab", "--maximized"]).unwrap();
        assert_eq!(a.cwd, Some(PathBuf::from("C:\\work")));
        assert_eq!(a.profile.as_deref(), Some("pwsh"));
        assert!(a.new_tab && a.maximized);
    }
    #[test]
    fn preserves_drive_root() { assert_eq!(clean_path("\"C:\\\""), "C:\\"); }
    #[test]
    fn rejects_unknown_flags() { assert!(parse_args(vec!["x", "--wat"]).is_err()); }
}
