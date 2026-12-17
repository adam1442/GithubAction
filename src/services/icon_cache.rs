//! Icon loading service core: cache keys, source selection, a persistent PNG cache and a bounded
//! in-memory cache. The Win32 extraction itself sits behind [`IconExtractor`]
//! (`platform::windows::icons`), so all policy is unit-tested here with a mock.
//!
//! Flow: `DockItem` -> [`icon_source_for`] -> [`IconKey`] -> [`load_png`] (disk hit, else
//! extract + encode + store). Callers run [`load_png`] on a background thread and keep results in
//! a [`BoundedCache`]; identical requests are therefore extracted **once**, even across restarts.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::path::{Path, PathBuf};

use crate::application::launcher::LaunchBackend;
use crate::application::shortcut::is_shortcut_path;
use crate::config::settings::DockItem;
use crate::platform::png;

/// Raster image formats GPUI can decode directly (used for custom icons).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageKind {
    Png,
    Jpeg,
    Bmp,
    Gif,
}

/// Where an icon comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum IconSource {
    /// A plain image file, handed to the renderer as-is.
    Image { path: PathBuf, kind: ImageKind },
    /// Anything the Windows shell can extract an icon from (exe, dll, ico, folder, ...).
    Native { path: PathBuf, index: i32 },
}

/// Cache key of one extracted bitmap.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IconKey {
    pub path: PathBuf,
    pub index: i32,
    /// Edge length in physical pixels (see [`bucket_px`]).
    pub px: u32,
}

/// Straight-alpha BGRA pixels as produced by Win32 (`GetDIBits`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconBitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl IconBitmap {
    /// Fully transparent bitmaps are treated as extraction failures.
    pub fn is_blank(&self) -> bool {
        self.bgra.chunks_exact(4).all(|p| p[3] == 0)
    }

    pub fn to_png(&self) -> Option<Vec<u8>> {
        let mut rgba = self.bgra.clone();
        for p in rgba.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        png::encode_rgba(self.width, self.height, &rgba)
    }
}

/// OS-specific icon extraction.
pub trait IconExtractor: Send + Sync {
    /// Extracts the icon at `index` of `path`, as close to `px` x `px` as possible.
    fn extract(&self, path: &Path, index: i32, px: u32) -> Option<IconBitmap>;
}

/// Rounds a logical size times the monitor scale up to a standard bitmap size, so a handful of
/// distinct sizes are cached instead of one per slider position.
pub fn bucket_px(logical: f32, scale: f32) -> u32 {
    let wanted = (logical * scale.max(1.0)).ceil() as u32;
    [32, 48, 64, 96, 128, 192, 256]
        .into_iter()
        .find(|&b| b >= wanted)
        .unwrap_or(256)
}

fn image_kind(path: &Path) -> Option<ImageKind> {
    match path
        .extension()
        .and_then(|e| e.to_str())?
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => Some(ImageKind::Png),
        "jpg" | "jpeg" => Some(ImageKind::Jpeg),
        "bmp" => Some(ImageKind::Bmp),
        "gif" => Some(ImageKind::Gif),
        _ => None,
    }
}

/// Decides which file supplies the icon for `item` (blocking: may read a `.lnk`).
pub fn icon_source_for<B: LaunchBackend>(backend: &B, item: &DockItem) -> IconSource {
    if let Some(custom) = &item.icon {
        return match image_kind(custom) {
            Some(kind) => IconSource::Image {
                path: custom.clone(),
                kind,
            },
            None => IconSource::Native {
                path: custom.clone(),
                index: 0,
            },
        };
    }
    if is_shortcut_path(&item.target)
        && let Ok(info) = backend.resolve_shortcut(&item.target)
    {
        if let Some((path, index)) = info.icon
            && path.exists()
        {
            return IconSource::Native { path, index };
        }
        if let Some(target) = info.target
            && target.exists()
        {
            return IconSource::Native {
                path: target,
                index: 0,
            };
        }
    }
    IconSource::Native {
        path: item.target.clone(),
        index: 0,
    }
}

/// Persistent PNG cache in the application's cache directory.
#[derive(Clone, Debug)]
pub struct DiskCache {
    dir: PathBuf,
}

impl DiskCache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// File-name stem for `key`, including a stamp of the source file (size + mtime) so edited
    /// executables invalidate their cached icon automatically.
    fn file_for(&self, key: &IconKey) -> PathBuf {
        let stamp = std::fs::metadata(&key.path)
            .ok()
            .map(|m| {
                let secs = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                format!("{}-{secs}", m.len())
            })
            .unwrap_or_default();
        let text = format!(
            "{}|{}|{}|{stamp}",
            key.path.to_string_lossy().to_lowercase(),
            key.index,
            key.px
        );
        self.dir
            .join(format!("{:016x}.png", fnv1a(text.as_bytes())))
    }

    pub fn get(&self, key: &IconKey) -> Option<Vec<u8>> {
        std::fs::read(self.file_for(key))
            .ok()
            .filter(|b| !b.is_empty())
    }

    pub fn put(&self, key: &IconKey, png: &[u8]) {
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let file = self.file_for(key);
        let tmp = file.with_extension("tmp");
        if std::fs::write(&tmp, png).is_ok() && std::fs::rename(&tmp, &file).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Deletes cached icons not touched for `max_age` (housekeeping at start-up).
    pub fn prune(&self, max_age: std::time::Duration) -> usize {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > max_age);
            if old
                && entry
                    .path()
                    .extension()
                    .is_some_and(|e| e == "png" || e == "tmp")
            {
                removed += usize::from(std::fs::remove_file(entry.path()).is_ok());
            }
        }
        removed
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Returns the PNG for `key`: from disk if cached, else extracted, encoded and stored.
/// `None` means "use the fallback icon". Blocking: call from a background thread.
pub fn load_png<E: IconExtractor + ?Sized>(
    disk: &DiskCache,
    extractor: &E,
    key: &IconKey,
) -> Option<Vec<u8>> {
    if let Some(hit) = disk.get(key) {
        return Some(hit);
    }
    let bitmap = extractor.extract(&key.path, key.index, key.px)?;
    if bitmap.is_blank() {
        return None;
    }
    let png = bitmap.to_png()?;
    disk.put(key, &png);
    Some(png)
}

/// A small insertion-ordered cache that evicts its oldest entry when full.
#[derive(Debug)]
pub struct BoundedCache<K, V> {
    capacity: usize,
    map: HashMap<K, V>,
    order: VecDeque<K>,
}

impl<K: Hash + Eq + Clone, V> BoundedCache<K, V> {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.map.get(key)
    }

    pub fn contains(&self, key: &K) -> bool {
        self.map.contains_key(key)
    }

    pub fn insert(&mut self, key: K, value: V) {
        if self.map.insert(key.clone(), value).is_none() {
            self.order.push_back(key);
            while self.map.len() > self.capacity {
                if let Some(oldest) = self.order.pop_front() {
                    self.map.remove(&oldest);
                }
            }
        }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::shortcut::ShortcutInfo;
    use crate::config::settings::ItemKind;
    use crate::error::LaunchError;
    use crate::utils::test_support::TempDir;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Counting(AtomicUsize, bool);
    impl IconExtractor for Counting {
        fn extract(&self, _: &Path, _: i32, px: u32) -> Option<IconBitmap> {
            self.0.fetch_add(1, Ordering::SeqCst);
            self.1.then(|| IconBitmap {
                width: 2,
                height: 2,
                bgra: [10, 20, 30, 255].repeat((px.min(1) * 4) as usize),
            })
        }
    }

    struct Lnk(ShortcutInfo);
    impl LaunchBackend for Lnk {
        fn resolve_shortcut(&self, _: &Path) -> Result<ShortcutInfo, LaunchError> {
            Ok(self.0.clone())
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

    fn key(path: &Path, px: u32) -> IconKey {
        IconKey {
            path: path.to_path_buf(),
            index: 0,
            px,
        }
    }

    #[test]
    fn sizes_are_bucketed_with_dpi() {
        assert_eq!(bucket_px(48.0, 1.0), 48);
        assert_eq!(bucket_px(48.0, 1.5), 96, "72 px needed -> 96");
        assert_eq!(bucket_px(24.0, 1.0), 32);
        assert_eq!(bucket_px(128.0, 2.0), 256);
        assert_eq!(bucket_px(500.0, 3.0), 256);
    }

    #[test]
    fn an_icon_is_extracted_once_then_served_from_disk() {
        let dir = TempDir::new();
        let disk = DiskCache::new(dir.path().join("icons"));
        let exe = dir.path().join("a.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let ex = Counting(AtomicUsize::new(0), true);
        let k = key(&exe, 48);
        let first = load_png(&disk, &ex, &k).unwrap();
        let second = load_png(&disk, &ex, &k).unwrap();
        assert_eq!(first, second);
        assert_eq!(
            ex.0.load(Ordering::SeqCst),
            1,
            "second call must hit the cache"
        );
        // A different size is a different entry.
        load_png(&disk, &ex, &key(&exe, 96)).unwrap();
        assert_eq!(ex.0.load(Ordering::SeqCst), 2);
        assert_eq!(&first[1..4], b"PNG");
    }

    #[test]
    fn modifying_the_source_invalidates_the_cache() {
        let dir = TempDir::new();
        let disk = DiskCache::new(dir.path().join("icons"));
        let exe = dir.path().join("a.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let ex = Counting(AtomicUsize::new(0), true);
        load_png(&disk, &ex, &key(&exe, 48)).unwrap();
        std::fs::write(&exe, b"MZ-new-version-with-different-size").unwrap();
        load_png(&disk, &ex, &key(&exe, 48)).unwrap();
        assert_eq!(ex.0.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn failed_or_blank_extractions_yield_the_fallback() {
        let dir = TempDir::new();
        let disk = DiskCache::new(dir.path().join("icons"));
        let failing = Counting(AtomicUsize::new(0), false);
        assert!(load_png(&disk, &failing, &key(Path::new("x.exe"), 48)).is_none());
        let blank = IconBitmap {
            width: 1,
            height: 1,
            bgra: vec![1, 2, 3, 0],
        };
        assert!(blank.is_blank());
    }

    #[test]
    fn source_selection_prefers_custom_icon_then_shortcut_icon_then_target() {
        let dir = TempDir::new();
        let exe = dir.path().join("app.exe");
        let ico = dir.path().join("app.ico");
        std::fs::write(&exe, b"x").unwrap();
        std::fs::write(&ico, b"x").unwrap();
        let backend = Lnk(ShortcutInfo {
            target: Some(exe.clone()),
            icon: Some((ico.clone(), 3)),
            ..Default::default()
        });

        let mut item = DockItem::new(1, "A", dir.path().join("a.lnk"), ItemKind::Shortcut);
        assert_eq!(
            icon_source_for(&backend, &item),
            IconSource::Native {
                path: ico.clone(),
                index: 3
            }
        );
        // Shortcut without icon location: the target's icon.
        let no_icon = Lnk(ShortcutInfo {
            target: Some(exe.clone()),
            ..Default::default()
        });
        assert_eq!(
            icon_source_for(&no_icon, &item),
            IconSource::Native {
                path: exe.clone(),
                index: 0
            }
        );
        // Custom PNG wins over everything and is not extracted.
        item.icon = Some(dir.path().join("mine.PNG"));
        assert_eq!(
            icon_source_for(&backend, &item),
            IconSource::Image {
                path: dir.path().join("mine.PNG"),
                kind: ImageKind::Png
            }
        );
        // Custom .exe/.dll/.ico icon source goes through the shell extractor.
        item.icon = Some(dir.path().join("icons.dll"));
        assert!(matches!(
            icon_source_for(&backend, &item),
            IconSource::Native { .. }
        ));
        // Plain executable.
        let plain = DockItem::new(2, "P", &exe, ItemKind::Application);
        assert_eq!(
            icon_source_for(&backend, &plain),
            IconSource::Native {
                path: exe,
                index: 0
            }
        );
    }

    #[test]
    fn bounded_cache_evicts_oldest_first() {
        let mut c = BoundedCache::new(2);
        c.insert("a", 1);
        c.insert("b", 2);
        c.insert("a", 10); // update, not a new entry
        assert_eq!(c.len(), 2);
        c.insert("c", 3);
        assert!(!c.contains(&"a"));
        assert_eq!(c.get(&"b"), Some(&2));
        assert_eq!(c.get(&"c"), Some(&3));
        c.clear();
        assert!(c.is_empty());
    }

    #[test]
    fn prune_removes_only_old_png_files() {
        let dir = TempDir::new();
        let disk = DiskCache::new(dir.path().to_path_buf());
        std::fs::write(dir.path().join("a.png"), b"x").unwrap();
        assert_eq!(disk.prune(std::time::Duration::from_secs(3600)), 0);
        assert_eq!(disk.prune(std::time::Duration::ZERO), 1);
    }
}
