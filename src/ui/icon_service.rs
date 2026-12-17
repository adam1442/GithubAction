//! Icon loading for the dock views.
//!
//! * [`IconService`] holds a bounded in-memory cache keyed by item + icon size. Lookups during
//!   rendering are read-only hash probes; **no I/O happens while painting**.
//! * [`load_blocking`] does the heavy lifting (`.lnk` resolution, shell/`PrivateExtractIcons`
//!   extraction, PNG encoding, persistent disk cache) and is always run on a background thread by
//!   `AppModel::ensure_icons`.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Image, ImageFormat};

use crate::application::launcher::SystemBackend;
use crate::config::settings::DockItem;
use crate::platform::windows::icons::WinIconExtractor;
use crate::services::icon_cache::{
    BoundedCache, DiskCache, IconKey, IconSource, ImageKind, icon_source_for, load_png,
};

/// Everything that makes one rendered icon distinct.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IconSlotKey {
    pub id: u64,
    pub target: PathBuf,
    pub custom: Option<PathBuf>,
    pub px: u32,
}

impl IconSlotKey {
    pub fn new(item: &DockItem, px: u32) -> Self {
        Self {
            id: item.id,
            target: item.target.clone(),
            custom: item.icon.clone(),
            px,
        }
    }
}

enum Slot {
    Loading,
    Ready(Arc<Image>),
    /// Extraction failed: the view draws the fallback tile and we do not retry until the key
    /// changes (different icon, target or size).
    Failed,
}

/// Raw encoded image produced on a background thread.
pub type LoadedIcon = (ImageFormat, Vec<u8>);

pub struct IconService {
    disk: DiskCache,
    slots: BoundedCache<IconSlotKey, Slot>,
}

impl IconService {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self {
            disk: DiskCache::new(cache_dir),
            slots: BoundedCache::new(256),
        }
    }

    pub fn disk(&self) -> DiskCache {
        self.disk.clone()
    }

    /// The ready icon, if any. `None` means "draw the fallback".
    pub fn get(&self, key: &IconSlotKey) -> Option<Arc<Image>> {
        match self.slots.get(key) {
            Some(Slot::Ready(image)) => Some(image.clone()),
            _ => None,
        }
    }

    /// Marks `key` as being loaded. Returns `false` if it is already loading/loaded/failed, so
    /// the same icon is never requested twice.
    pub fn begin(&mut self, key: &IconSlotKey) -> bool {
        if self.slots.contains(key) {
            return false;
        }
        self.slots.insert(key.clone(), Slot::Loading);
        true
    }

    pub fn finish(&mut self, key: IconSlotKey, loaded: Option<LoadedIcon>) {
        let slot = match loaded {
            Some((format, bytes)) => Slot::Ready(Arc::new(Image::from_bytes(format, bytes))),
            None => Slot::Failed,
        };
        // Re-insert: updates the entry in place without changing its eviction age.
        self.slots.insert(key, slot);
    }
}

/// Resolves and loads the icon of `item` at `px` pixels. Blocking.
pub fn load_blocking(disk: &DiskCache, item: &DockItem, px: u32) -> Option<LoadedIcon> {
    match icon_source_for(&SystemBackend, item) {
        IconSource::Image { path, kind } => {
            let bytes = std::fs::read(path).ok()?;
            let format = match kind {
                ImageKind::Png => ImageFormat::Png,
                ImageKind::Jpeg => ImageFormat::Jpeg,
                ImageKind::Bmp => ImageFormat::Bmp,
                ImageKind::Gif => ImageFormat::Gif,
            };
            Some((format, bytes))
        }
        IconSource::Native { path, index } => {
            let key = IconKey { path, index, px };
            load_png(disk, &WinIconExtractor, &key).map(|png| (ImageFormat::Png, png))
        }
    }
}
