//! Folder-stack listings: what a folder on the dock shows when clicked.
//!
//! The listing is read **once** per folder and cached. A cached listing is reused as long as
//! the folder's own modification time (one `stat` call, no directory enumeration) and the
//! requested options are unchanged, so clicking the same folder repeatedly never re-scans it.
//! Huge folders are cut off after [`SCAN_LIMIT`] directory entries and flagged as truncated.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// Directory entries examined at most per listing (protects against e.g. 200 000-file folders).
pub const SCAN_LIMIT: usize = 5000;
/// Distinct folders kept in the cache.
pub const CACHE_CAPACITY: usize = 6;

/// One file or sub-folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// The visible part of a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Folders first, then files, each group sorted case-insensitively; at most `max` entries.
    pub entries: Vec<StackEntry>,
    /// Entries that were examined and are visible (before cutting at `max`).
    pub total: usize,
    /// `true` when `entries` or the scan itself was cut short.
    pub truncated: bool,
}

#[cfg(windows)]
fn is_hidden(meta: &std::fs::Metadata, _name: &str) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
    meta.file_attributes() & HIDDEN_OR_SYSTEM != 0
}

#[cfg(not(windows))]
fn is_hidden(_meta: &std::fs::Metadata, name: &str) -> bool {
    name.starts_with('.')
}

/// Reads one folder. Unreadable entries are skipped; an unreadable folder is an error.
pub fn read_folder(path: &Path, max: usize, show_hidden: bool) -> io::Result<Listing> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut scanned = 0usize;
    let mut truncated = false;
    for entry in std::fs::read_dir(path)? {
        let Ok(entry) = entry else { continue };
        scanned += 1;
        if scanned > SCAN_LIMIT {
            truncated = true;
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        // `DirEntry::metadata` does not follow symlinks and is free on Windows (already read).
        let Ok(meta) = entry.metadata() else { continue };
        if !show_hidden && is_hidden(&meta, &name) {
            continue;
        }
        let is_dir = meta.is_dir() || entry.path().is_dir();
        let item = StackEntry {
            name,
            path: entry.path(),
            is_dir,
        };
        if is_dir {
            dirs.push(item);
        } else {
            files.push(item);
        }
    }
    let key = |e: &StackEntry| e.name.to_lowercase();
    dirs.sort_by_key(key);
    files.sort_by_key(key);
    let total = dirs.len() + files.len();
    let mut entries = dirs;
    entries.append(&mut files);
    if entries.len() > max {
        entries.truncate(max);
        truncated = true;
    }
    Ok(Listing {
        entries,
        total,
        truncated,
    })
}

struct Cached {
    modified: Option<SystemTime>,
    max: usize,
    show_hidden: bool,
    listing: Arc<Listing>,
    stamp: u64,
}

/// Small LRU cache of folder listings.
#[derive(Default)]
pub struct StackCache {
    map: HashMap<PathBuf, Cached>,
    clock: u64,
    /// Number of real directory enumerations performed (exposed for tests and diagnostics).
    pub reads: u64,
}

impl StackCache {
    /// Returns the listing, re-reading the folder only if it changed or the options differ.
    pub fn get(&mut self, path: &Path, max: usize, show_hidden: bool) -> io::Result<Arc<Listing>> {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        self.clock += 1;
        if let Some(hit) = self.map.get_mut(path)
            && hit.modified == modified
            && modified.is_some()
            && hit.max == max
            && hit.show_hidden == show_hidden
        {
            hit.stamp = self.clock;
            return Ok(hit.listing.clone());
        }
        let listing = Arc::new(read_folder(path, max, show_hidden)?);
        self.reads += 1;
        if self.map.len() >= CACHE_CAPACITY
            && !self.map.contains_key(path)
            && let Some(oldest) = self
                .map
                .iter()
                .min_by_key(|(_, c)| c.stamp)
                .map(|(k, _)| k.clone())
        {
            self.map.remove(&oldest);
        }
        self.map.insert(
            path.to_path_buf(),
            Cached {
                modified,
                max,
                show_hidden,
                listing: listing.clone(),
                stamp: self.clock,
            },
        );
        Ok(listing)
    }

    /// Drops every cached listing (used when the stack settings change).
    pub fn clear(&mut self) {
        self.map.clear();
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::test_support::TempDir;
    use std::fs;

    fn populate(dir: &Path) {
        fs::create_dir_all(dir.join("zeta")).unwrap();
        fs::create_dir_all(dir.join("Alpha")).unwrap();
        fs::write(dir.join("b.txt"), b"1").unwrap();
        fs::write(dir.join("A.txt"), b"1").unwrap();
        fs::write(dir.join(".secret"), b"1").unwrap();
    }

    #[test]
    fn folders_first_sorted_case_insensitively() {
        let t = TempDir::new();
        populate(t.path());
        let l = read_folder(t.path(), 100, false).unwrap();
        let names: Vec<_> = l.entries.iter().map(|e| e.name.as_str()).collect();
        // `.secret` is hidden on the non-Windows test host; on Windows the attribute decides.
        assert_eq!(&names[..4], ["Alpha", "zeta", "A.txt", "b.txt"]);
        assert!(!l.truncated);
        assert!(l.entries[0].is_dir && !l.entries[2].is_dir);
    }

    #[test]
    fn max_entries_truncates_and_says_so() {
        let t = TempDir::new();
        for i in 0..30 {
            fs::write(t.path().join(format!("f{i:02}.txt")), b"x").unwrap();
        }
        let l = read_folder(t.path(), 10, true).unwrap();
        assert_eq!(l.entries.len(), 10);
        assert_eq!(l.total, 30);
        assert!(l.truncated);
    }

    #[test]
    fn missing_folder_is_an_error_not_a_panic() {
        let t = TempDir::new();
        assert!(read_folder(&t.path().join("nope"), 10, false).is_err());
        assert!(
            StackCache::default()
                .get(&t.path().join("nope"), 10, false)
                .is_err()
        );
    }

    #[test]
    fn cache_avoids_rescanning_until_the_folder_changes() {
        let t = TempDir::new();
        populate(t.path());
        let mut cache = StackCache::default();
        let a = cache.get(t.path(), 50, false).unwrap();
        let b = cache.get(t.path(), 50, false).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(cache.reads, 1, "second click must not enumerate the folder");
        // Different options -> a fresh read.
        cache.get(t.path(), 50, true).unwrap();
        assert_eq!(cache.reads, 2);
        // Folder modified (new mtime) -> re-read.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        fs::write(t.path().join("new.txt"), b"x").unwrap();
        let c = cache.get(t.path(), 50, true).unwrap();
        assert_eq!(cache.reads, 3);
        assert!(c.entries.iter().any(|e| e.name == "new.txt"));
    }

    #[test]
    fn cache_is_bounded() {
        let t = TempDir::new();
        let mut cache = StackCache::default();
        for i in 0..(CACHE_CAPACITY + 3) {
            let d = t.path().join(format!("d{i}"));
            fs::create_dir_all(&d).unwrap();
            cache.get(&d, 10, false).unwrap();
        }
        assert_eq!(cache.len(), CACHE_CAPACITY);
        cache.clear();
        assert!(cache.is_empty());
    }
}
