//! Small, dependency-free helpers shared by several modules.

pub mod cli;
pub mod hotkey;
#[cfg(test)]
pub(crate) mod test_support;

use std::ffi::OsStr;
use std::path::Path;

/// Encodes an OS string as a NUL-terminated UTF-16 buffer for Win32 `PCWSTR` parameters.
///
/// On Windows this preserves unpaired surrogates in file names; elsewhere it is lossy,
/// which only matters for tests.
pub fn to_wide(s: &OsStr) -> Vec<u16> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        s.encode_wide().chain(std::iter::once(0)).collect()
    }
    #[cfg(not(windows))]
    {
        s.to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    }
}

/// Copies `s` into a fixed-size, NUL-terminated UTF-16 array, truncating if necessary.
/// Used for the fixed-length string fields of Win32 structures (e.g. tray tooltips).
pub fn fixed_wide<const N: usize>(s: &str) -> [u16; N] {
    let mut out = [0u16; N];
    for (slot, unit) in out
        .iter_mut()
        .take(N.saturating_sub(1))
        .zip(s.encode_utf16())
    {
        *slot = unit;
    }
    out
}

/// Expands `%NAME%` references using `lookup`. Unknown variables are left untouched, matching
/// the behaviour of `ExpandEnvironmentStringsW`. Shortcut files frequently store paths such as
/// `%windir%\system32` unexpanded.
pub fn expand_env_vars(input: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push('%');
            out.push_str(after);
            return out;
        };
        let name = &after[..end];
        match if name.is_empty() { None } else { lookup(name) } {
            Some(value) => out.push_str(&value),
            None => {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Derives a display label for a launch target: the file stem, or the whole path as a fallback.
pub fn label_from_path(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_known_variables_and_keeps_unknown() {
        let lookup = |n: &str| (n == "windir").then(|| r"C:\Windows".to_string());
        assert_eq!(
            expand_env_vars(r"%windir%\system32\%nope%\x", lookup),
            r"C:\Windows\system32\%nope%\x"
        );
    }

    #[test]
    fn handles_unbalanced_and_empty_percent_signs() {
        let lookup = |_: &str| Some("X".to_string());
        assert_eq!(expand_env_vars("100%", lookup), "100%");
        assert_eq!(expand_env_vars("a%%b", lookup), "a%%b");
        assert_eq!(expand_env_vars("no vars", lookup), "no vars");
    }

    #[test]
    fn fixed_wide_truncates_and_terminates() {
        let buf: [u16; 4] = fixed_wide("abcdef");
        assert_eq!(buf, [97, 98, 99, 0]);
        let buf: [u16; 8] = fixed_wide("ab");
        assert_eq!(&buf[..3], &[97, 98, 0]);
    }

    #[test]
    fn label_uses_file_stem() {
        let path = Path::new("Apps").join("Notepad++.exe");
        assert_eq!(label_from_path(&path), "Notepad++");
        assert_eq!(label_from_path(Path::new("/")), "/");
    }
}
