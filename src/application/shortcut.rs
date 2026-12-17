//! Platform-independent model of a Windows `.lnk` shortcut.
//!
//! Reading the binary `.lnk` format is delegated to the Windows shell (`IShellLinkW`, see
//! `platform::windows::process::resolve_shortcut`); this module normalises what the shell
//! returns so that launch logic and tests do not depend on COM.

use std::path::{Path, PathBuf};

use crate::utils::expand_env_vars;

/// True when `path` has a `.lnk` extension (case-insensitive).
pub fn is_shortcut_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}

/// Raw strings as returned by `IShellLinkW` (empty string = not set).
#[derive(Clone, Debug, Default)]
pub struct RawShortcut {
    pub target: String,
    pub arguments: String,
    pub working_dir: String,
    pub description: String,
    pub icon_path: String,
    pub icon_index: i32,
}

/// Normalised shortcut data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutInfo {
    /// File-system target. `None` for shortcuts to non-file items (UWP apps, Control Panel
    /// applets, ...), which must be launched through the shell using the `.lnk` itself.
    pub target: Option<PathBuf>,
    /// Command-line string stored in the shortcut, verbatim.
    pub arguments: Option<String>,
    pub working_dir: Option<PathBuf>,
    pub description: Option<String>,
    /// Icon source and index; consumed by the icon pipeline in a later milestone.
    pub icon: Option<(PathBuf, i32)>,
}

impl ShortcutInfo {
    /// Normalises raw shell output: empty strings become `None` and `%VAR%` references are
    /// expanded with `lookup`.
    pub fn from_raw(raw: RawShortcut, lookup: impl Fn(&str) -> Option<String> + Copy) -> Self {
        let clean = |s: &str| {
            let s = s.trim();
            (!s.is_empty()).then(|| expand_env_vars(s, lookup))
        };
        Self {
            target: clean(&raw.target).map(PathBuf::from),
            // Arguments are kept byte-for-byte (apart from trimming): they are already a
            // correctly quoted command line and must not be re-parsed.
            arguments: Some(raw.arguments.trim().to_string()).filter(|s| !s.is_empty()),
            working_dir: clean(&raw.working_dir).map(PathBuf::from),
            description: clean(&raw.description),
            icon: clean(&raw.icon_path).map(|p| (PathBuf::from(p), raw.icon_index)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_lnk_extension_case_insensitively() {
        assert!(is_shortcut_path(Path::new(r"C:\x\App.LNK")));
        assert!(!is_shortcut_path(Path::new(r"C:\x\App.exe")));
        assert!(!is_shortcut_path(Path::new(r"C:\x\lnk")));
    }

    #[test]
    fn normalises_raw_shortcut_data() {
        let raw = RawShortcut {
            target: r"%ProgramFiles%\App\app.exe".into(),
            arguments: r#"  --profile "My Profile"  "#.into(),
            working_dir: "".into(),
            description: "  ".into(),
            icon_path: r"%ProgramFiles%\App\app.exe".into(),
            icon_index: 2,
        };
        let info = ShortcutInfo::from_raw(raw, |n| {
            (n == "ProgramFiles").then(|| r"C:\Program Files".to_string())
        });
        assert_eq!(
            info.target,
            Some(PathBuf::from(r"C:\Program Files\App\app.exe"))
        );
        assert_eq!(info.arguments.as_deref(), Some(r#"--profile "My Profile""#));
        assert_eq!(info.working_dir, None);
        assert_eq!(info.description, None);
        assert_eq!(info.icon.unwrap().1, 2);
    }

    #[test]
    fn non_filesystem_shortcut_has_no_target() {
        let info = ShortcutInfo::from_raw(RawShortcut::default(), |_| None);
        assert_eq!(info, ShortcutInfo::default());
    }
}
