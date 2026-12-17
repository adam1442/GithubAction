//! Launch orchestration.
//!
//! The decision logic (validation, `.lnk` resolution, elevation fallback) is written against the
//! [`LaunchBackend`] trait so it is unit-tested on any host with a mock; the real backend lives in
//! `platform::windows::process`.
//!
//! # Security
//!
//! Nothing here ever builds a `cmd.exe /c "..."` string. Executables are started with
//! `CreateProcessW` (via `std::process::Command`) and everything else through `ShellExecuteExW`
//! with the file, parameters and directory passed as **separate** arguments, so a hostile file
//! name cannot inject commands.
//!
//! # Blocking
//!
//! [`Launcher::launch`] performs blocking file-system and OS calls. Run it on a background
//! executor, never on the UI thread.

use std::path::{Path, PathBuf};

use super::shortcut::{ShortcutInfo, is_shortcut_path};
use crate::error::LaunchError;

/// What to launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchRequest {
    /// Absolute path to an executable, `.lnk`, document or folder.
    pub target: PathBuf,
    /// Raw argument string appended after the target. Overrides arguments stored in a `.lnk`.
    pub arguments: Option<String>,
    /// Working directory. Defaults to the shortcut's, then the executable's own directory.
    pub working_dir: Option<PathBuf>,
}

impl LaunchRequest {
    pub fn new(target: impl Into<PathBuf>) -> Self {
        Self {
            target: target.into(),
            arguments: None,
            working_dir: None,
        }
    }
}

/// How a path should be launched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchKind {
    /// `.exe` / `.com`: started directly.
    Executable,
    /// `.lnk`: resolved, then the real target is started.
    Shortcut,
    /// Anything else (documents, `.bat`, `.url`, ...): opened by the shell's default handler.
    Other,
}

/// Classifies a path by extension.
pub fn classify(path: &Path) -> LaunchKind {
    if is_shortcut_path(path) {
        return LaunchKind::Shortcut;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("com") => {
            LaunchKind::Executable
        }
        _ => LaunchKind::Other,
    }
}

/// Which mechanism started the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMethod {
    /// `CreateProcessW`.
    Process,
    /// `ShellExecuteExW` (handles documents, folders and UAC elevation).
    Shell,
}

/// Successful launch details.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchOutcome {
    pub method: LaunchMethod,
    /// Process id, when known (direct process launches only).
    pub pid: Option<u32>,
}

/// OS-specific operations required by the [`Launcher`].
pub trait LaunchBackend: Send + Sync + 'static {
    /// Reads a `.lnk` file.
    fn resolve_shortcut(&self, shortcut: &Path) -> Result<ShortcutInfo, LaunchError>;
    /// Starts an executable directly. Must return [`LaunchError::ElevationRequired`] when the
    /// program needs administrator rights so the launcher can retry via the shell.
    fn spawn_executable(
        &self,
        exe: &Path,
        arguments: Option<&str>,
        working_dir: &Path,
    ) -> Result<Option<u32>, LaunchError>;
    /// Opens `target` with the shell's `open` verb.
    fn shell_open(
        &self,
        target: &Path,
        arguments: Option<&str>,
        working_dir: Option<&Path>,
    ) -> Result<(), LaunchError>;
}

/// Backend used by the real application: Win32 on Windows, "unsupported" elsewhere.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemBackend;

#[cfg(windows)]
impl LaunchBackend for SystemBackend {
    fn resolve_shortcut(&self, shortcut: &Path) -> Result<ShortcutInfo, LaunchError> {
        crate::platform::windows::process::resolve_shortcut(shortcut)
    }
    fn spawn_executable(
        &self,
        exe: &Path,
        arguments: Option<&str>,
        working_dir: &Path,
    ) -> Result<Option<u32>, LaunchError> {
        crate::platform::windows::process::spawn_executable(exe, arguments, working_dir)
    }
    fn shell_open(
        &self,
        target: &Path,
        arguments: Option<&str>,
        working_dir: Option<&Path>,
    ) -> Result<(), LaunchError> {
        crate::platform::windows::process::shell_open(target, arguments, working_dir)
    }
}

#[cfg(not(windows))]
impl LaunchBackend for SystemBackend {
    fn resolve_shortcut(&self, _: &Path) -> Result<ShortcutInfo, LaunchError> {
        Err(LaunchError::UnsupportedPlatform)
    }
    fn spawn_executable(
        &self,
        _: &Path,
        _: Option<&str>,
        _: &Path,
    ) -> Result<Option<u32>, LaunchError> {
        Err(LaunchError::UnsupportedPlatform)
    }
    fn shell_open(&self, _: &Path, _: Option<&str>, _: Option<&Path>) -> Result<(), LaunchError> {
        Err(LaunchError::UnsupportedPlatform)
    }
}

/// Creates the production launcher.
pub fn system_launcher() -> Launcher<SystemBackend> {
    Launcher::new(SystemBackend)
}

/// Validates launch requests and dispatches them to a backend.
pub struct Launcher<B> {
    backend: B,
}

impl<B: LaunchBackend> Launcher<B> {
    pub fn new(backend: B) -> Self {
        Self { backend }
    }

    /// Launches `request`. Blocking; see the module docs.
    pub fn launch(&self, request: &LaunchRequest) -> Result<LaunchOutcome, LaunchError> {
        let target = request.target.as_path();
        if target.as_os_str().is_empty() {
            return Err(LaunchError::EmptyTarget);
        }
        if !target.is_absolute() {
            return Err(LaunchError::NotAbsolute(target.to_path_buf()));
        }
        if !target.exists() {
            return Err(LaunchError::NotFound(target.to_path_buf()));
        }
        let working_dir = match &request.working_dir {
            Some(dir) if dir.is_dir() => Some(dir.clone()),
            Some(dir) => return Err(LaunchError::InvalidWorkingDirectory(dir.clone())),
            None => None,
        };
        let arguments = request
            .arguments
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_owned);

        if target.is_dir() {
            self.backend.shell_open(target, None, None)?;
            return Ok(shell_outcome());
        }
        match classify(target) {
            LaunchKind::Executable => {
                self.run_executable(target, arguments.as_deref(), working_dir.as_deref())
            }
            LaunchKind::Shortcut => self.run_shortcut(target, arguments, working_dir),
            LaunchKind::Other => {
                self.backend
                    .shell_open(target, arguments.as_deref(), working_dir.as_deref())?;
                Ok(shell_outcome())
            }
        }
    }

    fn run_executable(
        &self,
        exe: &Path,
        arguments: Option<&str>,
        working_dir: Option<&Path>,
    ) -> Result<LaunchOutcome, LaunchError> {
        let cwd = working_dir.or_else(|| exe.parent()).unwrap_or(exe);
        match self.backend.spawn_executable(exe, arguments, cwd) {
            Ok(pid) => Ok(LaunchOutcome {
                method: LaunchMethod::Process,
                pid,
            }),
            Err(LaunchError::ElevationRequired) => {
                // The shell shows the UAC consent prompt; CreateProcess cannot.
                self.backend.shell_open(exe, arguments, Some(cwd))?;
                Ok(shell_outcome())
            }
            Err(err) => Err(err),
        }
    }

    fn run_shortcut(
        &self,
        lnk: &Path,
        arguments: Option<String>,
        working_dir: Option<PathBuf>,
    ) -> Result<LaunchOutcome, LaunchError> {
        let info = self.backend.resolve_shortcut(lnk)?;
        let Some(destination) = info.target.clone() else {
            // Not a file-system target (e.g. a packaged app): only the shell can start it.
            self.backend
                .shell_open(lnk, arguments.as_deref(), working_dir.as_deref())?;
            return Ok(shell_outcome());
        };
        if !destination.exists() {
            return Err(LaunchError::ShortcutTargetMissing {
                shortcut: lnk.to_path_buf(),
                target: destination,
            });
        }
        // Explicit request values win; otherwise preserve what the shortcut stored.
        let arguments = arguments.or(info.arguments);
        let working_dir = working_dir.or(info.working_dir.filter(|d| d.is_dir()));
        match classify(&destination) {
            LaunchKind::Executable => {
                self.run_executable(&destination, arguments.as_deref(), working_dir.as_deref())
            }
            _ => {
                self.backend.shell_open(
                    &destination,
                    arguments.as_deref(),
                    working_dir.as_deref(),
                )?;
                Ok(shell_outcome())
            }
        }
    }
}

fn shell_outcome() -> LaunchOutcome {
    LaunchOutcome {
        method: LaunchMethod::Shell,
        pid: None,
    }
}

/// Joins arguments into one Windows command-line string using the quoting rules understood by
/// `CommandLineToArgvW` and the MSVC runtime. Use this when building arguments from a list;
/// the result is passed to `CreateProcessW` verbatim, never to a shell.
pub fn build_command_line<S: AsRef<str>>(args: &[S]) -> String {
    args.iter()
        .map(|a| quote_arg(a.as_ref()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                // Backslashes before a quote must be doubled, then the quote escaped.
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    // Trailing backslashes precede our closing quote, so they must be doubled.
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::test_support::TempDir;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Mock {
        calls: Mutex<Vec<String>>,
        shortcut: Mutex<Option<ShortcutInfo>>,
        needs_elevation: bool,
    }
    impl Mock {
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }
    impl LaunchBackend for Mock {
        fn resolve_shortcut(&self, _: &Path) -> Result<ShortcutInfo, LaunchError> {
            Ok(self.shortcut.lock().unwrap().clone().unwrap_or_default())
        }
        fn spawn_executable(
            &self,
            exe: &Path,
            args: Option<&str>,
            cwd: &Path,
        ) -> Result<Option<u32>, LaunchError> {
            self.calls.lock().unwrap().push(format!(
                "spawn {} | {} | {}",
                exe.display(),
                args.unwrap_or("-"),
                cwd.display()
            ));
            if self.needs_elevation {
                return Err(LaunchError::ElevationRequired);
            }
            Ok(Some(1234))
        }
        fn shell_open(
            &self,
            target: &Path,
            args: Option<&str>,
            cwd: Option<&Path>,
        ) -> Result<(), LaunchError> {
            self.calls.lock().unwrap().push(format!(
                "shell {} | {} | {}",
                target.display(),
                args.unwrap_or("-"),
                cwd.map_or("-".into(), |c| c.display().to_string())
            ));
            Ok(())
        }
    }

    fn touch(dir: &TempDir, name: &str) -> PathBuf {
        let p = dir.path().join(name);
        std::fs::write(&p, b"").unwrap();
        p
    }

    #[test]
    fn rejects_empty_relative_and_missing_targets() {
        let l = Launcher::new(Mock::default());
        assert!(matches!(
            l.launch(&LaunchRequest::new("")),
            Err(LaunchError::EmptyTarget)
        ));
        assert!(matches!(
            l.launch(&LaunchRequest::new("app.exe")),
            Err(LaunchError::NotAbsolute(_))
        ));
        let dir = TempDir::new();
        let missing = dir.path().join("missing.exe");
        assert!(matches!(
            l.launch(&LaunchRequest::new(missing)),
            Err(LaunchError::NotFound(_))
        ));
        assert!(
            l.backend.calls().is_empty(),
            "nothing may be launched on validation failure"
        );
    }

    #[test]
    fn rejects_invalid_working_directory() {
        let dir = TempDir::new();
        let exe = touch(&dir, "a.exe");
        let mut req = LaunchRequest::new(exe);
        req.working_dir = Some(dir.path().join("nope"));
        let l = Launcher::new(Mock::default());
        assert!(matches!(
            l.launch(&req),
            Err(LaunchError::InvalidWorkingDirectory(_))
        ));
    }

    #[test]
    fn executables_spawn_directly_with_arguments_and_default_cwd() {
        let dir = TempDir::new();
        let exe = touch(&dir, "App.EXE");
        let mut req = LaunchRequest::new(exe.clone());
        req.arguments = Some("  --flag \"a b\" ".into());
        let l = Launcher::new(Mock::default());
        let out = l.launch(&req).unwrap();
        assert_eq!(out.method, LaunchMethod::Process);
        assert_eq!(out.pid, Some(1234));
        assert_eq!(
            l.backend.calls(),
            vec![format!(
                "spawn {} | --flag \"a b\" | {}",
                exe.display(),
                dir.path().display()
            )]
        );
    }

    #[test]
    fn elevation_required_falls_back_to_shell() {
        let dir = TempDir::new();
        let exe = touch(&dir, "admin.exe");
        let l = Launcher::new(Mock {
            needs_elevation: true,
            ..Default::default()
        });
        let out = l.launch(&LaunchRequest::new(exe)).unwrap();
        assert_eq!(out.method, LaunchMethod::Shell);
        let calls = l.backend.calls();
        assert!(calls[0].starts_with("spawn") && calls[1].starts_with("shell"));
    }

    #[test]
    fn shortcuts_preserve_arguments_and_working_directory() {
        let dir = TempDir::new();
        let lnk = touch(&dir, "My App.lnk");
        let real = touch(&dir, "real.exe");
        let work = dir.path().join("work");
        std::fs::create_dir(&work).unwrap();
        let l = Launcher::new(Mock::default());
        *l.backend.shortcut.lock().unwrap() = Some(ShortcutInfo {
            target: Some(real.clone()),
            arguments: Some("-profile dev".into()),
            working_dir: Some(work.clone()),
            ..Default::default()
        });
        l.launch(&LaunchRequest::new(lnk)).unwrap();
        assert_eq!(
            l.backend.calls(),
            vec![format!(
                "spawn {} | -profile dev | {}",
                real.display(),
                work.display()
            )]
        );
    }

    #[test]
    fn explicit_arguments_override_shortcut_arguments() {
        let dir = TempDir::new();
        let lnk = touch(&dir, "a.lnk");
        let real = touch(&dir, "real.exe");
        let l = Launcher::new(Mock::default());
        *l.backend.shortcut.lock().unwrap() = Some(ShortcutInfo {
            target: Some(real),
            arguments: Some("from-lnk".into()),
            ..Default::default()
        });
        let mut req = LaunchRequest::new(lnk);
        req.arguments = Some("from-request".into());
        l.launch(&req).unwrap();
        assert!(l.backend.calls()[0].contains("from-request"));
    }

    #[test]
    fn shortcut_with_missing_target_reports_a_clear_error() {
        let dir = TempDir::new();
        let lnk = touch(&dir, "dead.lnk");
        let l = Launcher::new(Mock::default());
        *l.backend.shortcut.lock().unwrap() = Some(ShortcutInfo {
            target: Some(dir.path().join("gone.exe")),
            ..Default::default()
        });
        assert!(matches!(
            l.launch(&LaunchRequest::new(lnk)),
            Err(LaunchError::ShortcutTargetMissing { .. })
        ));
    }

    #[test]
    fn non_filesystem_shortcut_goes_through_the_shell() {
        let dir = TempDir::new();
        let lnk = touch(&dir, "uwp.lnk");
        let l = Launcher::new(Mock::default());
        let out = l.launch(&LaunchRequest::new(lnk)).unwrap();
        assert_eq!(out.method, LaunchMethod::Shell);
    }

    #[test]
    fn documents_and_folders_use_the_shell() {
        let dir = TempDir::new();
        let doc = touch(&dir, "notes.txt");
        let l = Launcher::new(Mock::default());
        l.launch(&LaunchRequest::new(doc)).unwrap();
        l.launch(&LaunchRequest::new(dir.path())).unwrap();
        assert!(l.backend.calls().iter().all(|c| c.starts_with("shell")));
    }

    #[test]
    fn command_line_quoting_follows_windows_rules() {
        assert_eq!(build_command_line(&["a", "b c", ""]), r#"a "b c" """#);
        assert_eq!(build_command_line(&[r#"say "hi""#]), r#""say \"hi\"""#);
        assert_eq!(build_command_line(&[r"C:\my dir\"]), r#""C:\my dir\\""#);
        assert_eq!(build_command_line(&[r"C:\plain\path"]), r"C:\plain\path");
        // Shell metacharacters are inert: they are never interpreted by a shell.
        assert_eq!(build_command_line(&["a&calc"]), "a&calc");
    }

    #[test]
    fn classify_by_extension() {
        assert_eq!(classify(Path::new("a.EXE")), LaunchKind::Executable);
        assert_eq!(classify(Path::new("a.lnk")), LaunchKind::Shortcut);
        assert_eq!(classify(Path::new("a.bat")), LaunchKind::Other);
        assert_eq!(classify(Path::new("noext")), LaunchKind::Other);
    }
}
