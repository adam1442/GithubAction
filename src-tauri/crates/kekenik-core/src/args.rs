//! Command-line parsing for the first launch and for forwarded second launches (Explorer, shortcuts).
use serde::Serialize;

/// What the user asked for on the command line. Serialised as the payload of the `open-request` event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    pub new_tab: bool,
    pub maximized: bool,
}

impl OpenRequest {
    /// True when the request asks the frontend to open something (a directory, a profile or an explicit new tab).
    pub fn wants_tab(&self) -> bool {
        self.cwd.is_some() || self.profile_id.is_some() || self.new_tab
    }
}

/// Normalises a path coming from `%V`: Explorer passes `"C:\"` which the C runtime parses as `C:"`.
/// Strips quotes, repairs drive roots (`C:` → `C:\`) and removes trailing separators of other paths.
pub fn clean_path_arg(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('"');
    // everything after a stray quote belongs to swallowed arguments, not to the path
    let mut s = match trimmed.find('"') {
        Some(i) => trimmed[..i].to_string(),
        None => trimmed.to_string(),
    };
    s = s.trim().to_string();
    if s.ends_with("\\.") || s.ends_with("/.") {
        s.truncate(s.len() - 1);
    }
    let bytes = s.as_bytes();
    if bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        s.push('\\');
        return s;
    }
    while s.len() > 3 && (s.ends_with('\\') || s.ends_with('/')) {
        s.pop();
    }
    s
}

fn dir_key(p: &str) -> String {
    p.trim().replace('/', "\\").to_lowercase().trim_end_matches('\\').to_string()
}

/// Windows drive (`C:\…`, `C:/…`), UNC (`\\srv\share`) or rooted path. Relative arguments (`.`, `..`, `src`) are rejected:
/// they would resolve against the app's own working directory (the exe folder for a double-click).
fn is_absolute_arg(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'\\' || b[2] == b'/'))
        || p.starts_with("\\\\")
        || p.starts_with("//")
        || p.starts_with('/')
}

/// The only way a launch can ask for a tab: an explicit `--cwd <dir>` / folder argument (or `--profile` / `--new-tab`).
/// The process's own working directory is never used, and neither is the exe folder (a launcher passing `%~dp0`).
pub fn build_open_request(args: &[String], exe_dir: Option<&str>) -> Option<OpenRequest> {
    let mut req = parse(args);
    if let Some(c) = req.cwd.clone() {
        if !is_absolute_arg(&c) || exe_dir.is_some_and(|d| dir_key(d) == dir_key(&c)) {
            req.cwd = None;
        }
    }
    req.wants_tab().then_some(req)
}

/// Parses arguments WITHOUT the executable name. Unknown flags are ignored.
pub fn parse(args: &[String]) -> OpenRequest {
    let mut req = OpenRequest::default();
    let mut positional: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (a, None),
        };
        match flag {
            "--cwd" | "--profile" => {
                let value = match inline {
                    Some(v) => Some(v),
                    None => {
                        i += 1;
                        args.get(i).cloned()
                    }
                };
                if let Some(v) = value {
                    if flag == "--cwd" {
                        let cleaned = clean_path_arg(&v);
                        if !cleaned.is_empty() {
                            req.cwd = Some(cleaned);
                        }
                    } else if !v.trim().is_empty() {
                        req.profile_id = Some(v.trim().to_string());
                    }
                }
            }
            "--new-tab" => req.new_tab = true,
            "--maximized" => req.maximized = true,
            _ if !a.starts_with('-') && positional.is_none() => {
                let cleaned = clean_path_arg(a);
                if !cleaned.is_empty() {
                    positional = Some(cleaned);
                }
            }
            _ => {}
        }
        i += 1;
    }
    if req.cwd.is_none() {
        req.cwd = positional;
    }
    req
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_flags() {
        let r = parse(&v(&["--cwd", r"C:\Users\me\proj", "--profile", "pwsh", "--new-tab", "--maximized"]));
        assert_eq!(r.cwd.as_deref(), Some(r"C:\Users\me\proj"));
        assert_eq!(r.profile_id.as_deref(), Some("pwsh"));
        assert!(r.new_tab && r.maximized && r.wants_tab());
    }

    #[test]
    fn parses_equals_and_positional() {
        assert_eq!(parse(&v(&["--cwd=D:\\x"])).cwd.as_deref(), Some("D:\\x"));
        assert_eq!(parse(&v(&[r"D:\work"])).cwd.as_deref(), Some(r"D:\work"));
        assert_eq!(parse(&v(&["--profile=Git Bash"])).profile_id.as_deref(), Some("Git Bash"));
    }

    #[test]
    fn explicit_cwd_beats_positional() {
        assert_eq!(parse(&v(&["E:\\a", "--cwd", "F:\\b"])).cwd.as_deref(), Some("F:\\b"));
    }

    #[test]
    fn drive_root_quirk() {
        // `--cwd "C:\"` arrives as `C:"`
        assert_eq!(parse(&v(&["--cwd", "C:\""])).cwd.as_deref(), Some("C:\\"));
        assert_eq!(clean_path_arg("C:"), "C:\\");
        assert_eq!(clean_path_arg("C:\\"), "C:\\");
        assert_eq!(clean_path_arg("\"D:\\Projects\\\""), "D:\\Projects");
        assert_eq!(clean_path_arg("C:\\Users\\me\\"), "C:\\Users\\me");
        assert_eq!(clean_path_arg("C:\\."), "C:\\");
    }

    #[test]
    fn swallowed_arguments_are_cut() {
        assert_eq!(clean_path_arg("C:\" --new-tab"), "C:\\");
    }

    #[test]
    fn open_request_builder() {
        let exe = r"E:\Portabl Software\Kekenik-Terminal-0.7.0-win10-x64-portable";
        assert_eq!(build_open_request(&[], Some(exe)), None, "no args → no request");
        assert_eq!(build_open_request(&v(&["--maximized"]), Some(exe)), None);
        let r = build_open_request(&v(&["--cwd", r"D:\x"]), Some(exe)).unwrap();
        assert_eq!(r.cwd.as_deref(), Some(r"D:\x"));
        let r = build_open_request(&v(&[r"D:\x\"]), Some(exe)).unwrap();
        assert_eq!(r.cwd.as_deref(), Some(r"D:\x"), "positional with trailing backslash");
        let r = build_open_request(&v(&["--cwd", "D:\\x\\\""]), Some(exe)).unwrap();
        assert_eq!(r.cwd.as_deref(), Some(r"D:\x"), "trailing-backslash/quote quirk");
        let r = build_open_request(&v(&["--cwd", "C:\""]), Some(exe)).unwrap();
        assert_eq!(r.cwd.as_deref(), Some("C:\\"));
    }

    #[test]
    fn exe_folder_and_relative_paths_are_never_emitted() {
        let exe = r"E:\Portabl Software\Kekenik-Terminal-0.7.0-win10-x64-portable";
        assert_eq!(build_open_request(&v(&[exe]), Some(exe)), None);
        assert_eq!(build_open_request(&v(&["--cwd", &format!("{exe}\\")]), Some(exe)), None);
        assert_eq!(build_open_request(&v(&["--cwd", &exe.to_uppercase().replace('\\', "/")]), Some(exe)), None);
        assert_eq!(build_open_request(&v(&["."]), Some(exe)), None);
        assert_eq!(build_open_request(&v(&["--cwd", r"..\x"]), Some(exe)), None);
        // the profile request survives even when the directory is dropped
        let r = build_open_request(&v(&[exe, "--profile", "pwsh"]), Some(exe)).unwrap();
        assert_eq!((r.cwd, r.profile_id.as_deref()), (None, Some("pwsh")));
    }

    #[test]
    fn empty_is_no_request() {
        assert!(!parse(&[]).wants_tab());
        assert!(!parse(&v(&["--maximized"])).wants_tab());
    }
}
