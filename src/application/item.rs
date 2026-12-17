//! Dock-item validation and drafting: decides what may be added to the dock, extracts shortcut
//! metadata and reports the health of items already on it.
//!
//! Policy (deliberately strict; arbitrary extensions are **never** treated as executables):
//!
//! | Input                  | Drag & drop | File picker | Kind                          |
//! |------------------------|:-----------:|:-----------:|-------------------------------|
//! | `.exe`, `.com`         | yes         | yes         | `Application`                 |
//! | `.lnk`, `.url`         | yes         | yes         | `Shortcut` (or `Folder` if the `.lnk` points at one) |
//! | folder                 | yes         | -           | `Folder`                      |
//! | any other file         | **rejected**| yes         | `File` (opened by its default app) |
//!
//! Everything that touches the file system is blocking: call it from a background executor.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use super::launcher::LaunchBackend;
use super::shortcut::is_shortcut_path;
use crate::config::settings::{DockItem, ItemKind, MAX_LABEL_CHARS};
use crate::utils::label_from_path;

/// Metadata key under which a resolved `.lnk` target is stored.
pub const META_SHORTCUT_TARGET: &str = "shortcut_target";

/// Why a path was not accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RejectReason {
    Empty,
    NotAbsolute,
    Missing,
    /// Extension (without dot, lower-cased) that is not supported for this operation.
    UnsupportedType(String),
    Unreadable(String),
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("the path is empty"),
            Self::NotAbsolute => f.write_str("only absolute paths can be added"),
            Self::Missing => f.write_str("the file or folder does not exist"),
            Self::UnsupportedType(ext) => write!(
                f,
                "\".{ext}\" files cannot be dropped onto the dock; use applications (.exe), shortcuts (.lnk) or folders"
            ),
            Self::Unreadable(why) => write!(f, "it could not be read: {why}"),
        }
    }
}

fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
}

/// Cheap, **I/O-free** classification used while the pointer is moving (drag-over feedback).
/// A path without extension is assumed to be a folder; the real check happens on drop.
pub fn quick_class(path: &Path) -> Result<ItemKind, RejectReason> {
    if path.as_os_str().is_empty() {
        return Err(RejectReason::Empty);
    }
    match extension_of(path).as_deref() {
        Some("exe" | "com") => Ok(ItemKind::Application),
        Some("lnk" | "url") => Ok(ItemKind::Shortcut),
        Some(other) => Err(RejectReason::UnsupportedType(other.to_string())),
        None => Ok(ItemKind::Folder),
    }
}

/// Full validation (touches the file system). `allow_any_file` is `true` for the file picker,
/// where the user explicitly chose a document.
pub fn validate_path(path: &Path, allow_any_file: bool) -> Result<ItemKind, RejectReason> {
    if path.as_os_str().is_empty() {
        return Err(RejectReason::Empty);
    }
    if !path.is_absolute() {
        return Err(RejectReason::NotAbsolute);
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(RejectReason::Missing),
        Err(e) => return Err(RejectReason::Unreadable(e.to_string())),
    };
    if meta.is_dir() {
        return Ok(ItemKind::Folder);
    }
    match extension_of(path).as_deref() {
        Some("exe" | "com") => Ok(ItemKind::Application),
        Some("lnk" | "url") => Ok(ItemKind::Shortcut),
        Some(_) if allow_any_file => Ok(ItemKind::File),
        Some(other) => Err(RejectReason::UnsupportedType(other.to_string())),
        None if allow_any_file => Ok(ItemKind::File),
        None => Err(RejectReason::UnsupportedType(String::new())),
    }
}

/// An item ready to be inserted into the configuration (it has no id yet).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemDraft {
    pub label: String,
    pub target: PathBuf,
    pub kind: ItemKind,
    pub metadata: BTreeMap<String, String>,
}

impl ItemDraft {
    /// Converts the draft into a [`DockItem`] with id `0` (assigned on insertion).
    pub fn into_item(self) -> DockItem {
        let mut item = DockItem::new(0, self.label, self.target, self.kind);
        item.metadata = self.metadata;
        item
    }
}

fn clean_label(label: &str, fallback: &Path) -> String {
    let label: String = label.trim().chars().take(MAX_LABEL_CHARS).collect();
    if label.is_empty() {
        label_from_path(fallback)
    } else {
        label
    }
}

/// Validates `path` and gathers its metadata. `.lnk` files are resolved through `backend`; the
/// item keeps pointing at the `.lnk` itself (so arguments and working directory stay in the
/// shortcut), and the resolved target is recorded as metadata for health checks and the UI.
pub fn describe_path<B: LaunchBackend>(
    backend: &B,
    path: &Path,
    allow_any_file: bool,
) -> Result<ItemDraft, RejectReason> {
    let mut kind = validate_path(path, allow_any_file)?;
    let mut metadata = BTreeMap::new();
    let mut label = label_from_path(path);
    if is_shortcut_path(path) {
        match backend.resolve_shortcut(path) {
            Ok(info) => {
                if let Some(target) = &info.target {
                    metadata.insert(
                        META_SHORTCUT_TARGET.to_string(),
                        target.display().to_string(),
                    );
                    if target.is_dir() {
                        kind = ItemKind::Folder;
                    }
                }
                // Prefer the file name: shortcut descriptions are often long sentences.
                label = clean_label(&label, path);
            }
            Err(err) => {
                // An unreadable shortcut is still launchable through the shell; keep it.
                tracing::debug!(%err, path = %path.display(), "shortcut metadata unavailable");
            }
        }
    }
    Ok(ItemDraft {
        label: clean_label(&label, path),
        target: path.to_path_buf(),
        kind,
        metadata,
    })
}

/// Outcome of triaging several dropped paths.
#[derive(Debug, Default, PartialEq)]
pub struct DropReport {
    pub accepted: Vec<ItemDraft>,
    pub rejected: Vec<(PathBuf, RejectReason)>,
}

impl DropReport {
    /// One-sentence user-facing summary of the rejected paths (`None` if nothing was rejected).
    pub fn rejection_summary(&self) -> Option<String> {
        let (path, reason) = self.rejected.first()?;
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into(),
        );
        Some(if self.rejected.len() == 1 {
            format!("Could not add {name}: {reason}.")
        } else {
            format!(
                "Skipped {} items that cannot be added (first: {name}: {reason}).",
                self.rejected.len()
            )
        })
    }
}

/// Validates every path, skipping duplicates within the batch.
pub fn triage<B: LaunchBackend>(
    backend: &B,
    paths: &[PathBuf],
    allow_any_file: bool,
) -> DropReport {
    let mut report = DropReport::default();
    for path in paths {
        if report.accepted.iter().any(|d| &d.target == path) {
            continue;
        }
        match describe_path(backend, path, allow_any_file) {
            Ok(draft) => report.accepted.push(draft),
            Err(reason) => report.rejected.push((path.clone(), reason)),
        }
    }
    report
}

/// Condition of an item that is already on the dock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemHealth {
    Ok,
    /// The target file or folder no longer exists.
    MissingTarget,
    /// A `.lnk` exists but the program it points to does not.
    BrokenShortcut,
    /// The configured working directory does not exist.
    MissingWorkingDir,
    /// The stored path is relative or empty and can never be launched.
    InvalidPath,
}

impl ItemHealth {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok)
    }

    pub fn describe(&self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::MissingTarget => "The file or folder no longer exists",
            Self::BrokenShortcut => "The shortcut points to something that no longer exists",
            Self::MissingWorkingDir => "The working directory no longer exists",
            Self::InvalidPath => "The stored path is not valid",
        }
    }
}

/// Checks an item against the file system (blocking; run it on a background thread, and cache
/// the result instead of calling it while rendering).
pub fn check_health(item: &DockItem) -> ItemHealth {
    if item.target.as_os_str().is_empty() || !item.target.is_absolute() {
        return ItemHealth::InvalidPath;
    }
    if !item.target.exists() {
        return ItemHealth::MissingTarget;
    }
    if let Some(target) = item.metadata.get(META_SHORTCUT_TARGET)
        && !Path::new(target).exists()
    {
        return ItemHealth::BrokenShortcut;
    }
    if let Some(dir) = &item.working_dir
        && !dir.is_dir()
    {
        return ItemHealth::MissingWorkingDir;
    }
    ItemHealth::Ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::shortcut::ShortcutInfo;
    use crate::error::LaunchError;
    use crate::utils::test_support::TempDir;

    struct Backend(Option<ShortcutInfo>);
    impl LaunchBackend for Backend {
        fn resolve_shortcut(&self, p: &Path) -> Result<ShortcutInfo, LaunchError> {
            self.0
                .clone()
                .ok_or_else(|| LaunchError::ShortcutUnreadable {
                    path: p.to_path_buf(),
                    reason: "test".into(),
                })
        }
        fn spawn_executable(
            &self,
            _: &Path,
            _: Option<&str>,
            _: &Path,
        ) -> Result<Option<u32>, LaunchError> {
            unreachable!()
        }
        fn shell_open(
            &self,
            _: &Path,
            _: Option<&str>,
            _: Option<&Path>,
        ) -> Result<(), LaunchError> {
            unreachable!()
        }
    }

    fn touch(dir: &TempDir, name: &str) -> PathBuf {
        let p = dir.path().join(name);
        std::fs::write(&p, b"x").unwrap();
        p
    }

    #[test]
    fn quick_class_is_extension_only() {
        assert_eq!(quick_class(Path::new("a/B.EXE")), Ok(ItemKind::Application));
        assert_eq!(quick_class(Path::new("a/b.lnk")), Ok(ItemKind::Shortcut));
        assert_eq!(quick_class(Path::new("a/folder")), Ok(ItemKind::Folder));
        assert_eq!(
            quick_class(Path::new("a/b.txt")),
            Err(RejectReason::UnsupportedType("txt".into()))
        );
        assert_eq!(quick_class(Path::new("")), Err(RejectReason::Empty));
    }

    #[test]
    fn arbitrary_extensions_are_never_executables() {
        let dir = TempDir::new();
        for name in ["run.txt", "run.bat", "run.dll", "run.png", "run.exe.txt"] {
            let p = touch(&dir, name);
            assert!(
                matches!(
                    validate_path(&p, false),
                    Err(RejectReason::UnsupportedType(_))
                ),
                "{name} must be rejected for drops"
            );
            assert_eq!(
                validate_path(&p, true),
                Ok(ItemKind::File),
                "{name} via picker"
            );
        }
        assert_eq!(
            validate_path(&touch(&dir, "ok.exe"), false),
            Ok(ItemKind::Application)
        );
        assert_eq!(
            validate_path(&touch(&dir, "ok.LNK"), false),
            Ok(ItemKind::Shortcut)
        );
        assert_eq!(validate_path(dir.path(), false), Ok(ItemKind::Folder));
    }

    #[test]
    fn invalid_paths_are_reported_precisely() {
        let dir = TempDir::new();
        assert_eq!(
            validate_path(Path::new(""), false),
            Err(RejectReason::Empty)
        );
        assert_eq!(
            validate_path(Path::new("relative/app.exe"), false),
            Err(RejectReason::NotAbsolute)
        );
        assert_eq!(
            validate_path(&dir.path().join("gone.exe"), false),
            Err(RejectReason::Missing)
        );
    }

    #[test]
    fn shortcut_metadata_is_extracted_and_folder_targets_detected() {
        let dir = TempDir::new();
        let lnk = touch(&dir, "My App.lnk");
        let exe = touch(&dir, "real.exe");
        let info = ShortcutInfo {
            target: Some(exe.clone()),
            ..Default::default()
        };
        let d = describe_path(&Backend(Some(info)), &lnk, false).unwrap();
        assert_eq!(d.label, "My App");
        assert_eq!(d.kind, ItemKind::Shortcut);
        assert_eq!(d.target, lnk, "the item keeps pointing at the .lnk");
        assert_eq!(
            d.metadata.get(META_SHORTCUT_TARGET).map(String::as_str),
            Some(exe.to_str().unwrap())
        );

        let folder_info = ShortcutInfo {
            target: Some(dir.path().to_path_buf()),
            ..Default::default()
        };
        let d = describe_path(&Backend(Some(folder_info)), &lnk, false).unwrap();
        assert_eq!(d.kind, ItemKind::Folder);

        // Unreadable shortcut: still accepted (the shell may know how to open it).
        let d = describe_path(&Backend(None), &lnk, false).unwrap();
        assert_eq!(d.kind, ItemKind::Shortcut);
        assert!(d.metadata.is_empty());
    }

    #[test]
    fn triage_splits_accepts_rejects_and_dedupes() {
        let dir = TempDir::new();
        let good = touch(&dir, "a.exe");
        let bad = touch(&dir, "notes.txt");
        let report = triage(
            &Backend(None),
            &[
                good.clone(),
                bad.clone(),
                good.clone(),
                dir.path().join("zzz.exe"),
            ],
            false,
        );
        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.rejected.len(), 2);
        assert_eq!(report.rejected[0].0, bad);
        let msg = report.rejection_summary().unwrap();
        assert!(msg.contains("Skipped 2"), "{msg}");
        assert!(DropReport::default().rejection_summary().is_none());
    }

    #[test]
    fn health_detects_missing_targets_directories_and_broken_shortcuts() {
        let dir = TempDir::new();
        let exe = touch(&dir, "a.exe");
        let mut item = DockItem::new(1, "A", exe.clone(), ItemKind::Application);
        assert!(check_health(&item).is_ok());

        item.working_dir = Some(dir.path().join("nope"));
        assert_eq!(check_health(&item), ItemHealth::MissingWorkingDir);
        item.working_dir = None;

        item.metadata.insert(
            META_SHORTCUT_TARGET.into(),
            dir.path().join("gone.exe").display().to_string(),
        );
        assert_eq!(check_health(&item), ItemHealth::BrokenShortcut);

        std::fs::remove_file(&exe).unwrap();
        assert_eq!(check_health(&item), ItemHealth::MissingTarget);
        item.target = PathBuf::from("relative.exe");
        assert_eq!(check_health(&item), ItemHealth::InvalidPath);
    }
}
