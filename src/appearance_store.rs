//! Persistence of the appearance configuration **next to** `settings.json`.
//!
//! Agent 03A already persists the whole Liquid Glass configuration inside `settings.json`
//! (`appearance.glass`, `appearance.animation`, `appearance.icon`), which is what the running app
//! loads and saves. This module adds a small, independent mirror so the appearance can also be
//! inspected, copied or edited on its own:
//!
//! * `appearance.json` lives in the same directory as `settings.json`
//!   (`%APPDATA%\GlassDock\` in installed mode, `GlassDockData\` in portable mode),
//! * it is written atomically (temp file + rename) at the same moment as `settings.json`,
//! * on start-up, if `settings.json` has no appearance section but `appearance.json` exists, the
//!   mirror is used as the initial appearance (a repair path, not the normal one),
//! * a missing or corrupt mirror never prevents GlassDock from starting: the copy in
//!   `settings.json` stays authoritative.
//!
//! Nothing in the UI talks to this module directly; `AppModel` calls [`AppearanceMirror::write`]
//! whenever the configuration is persisted.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::animation::AnimationConfig;
use crate::appearance::GlassConfig;
use crate::config::settings::{IconSettings, SCHEMA_VERSION};

/// File name of the appearance mirror.
pub const MIRROR_FILE: &str = "appearance.json";

/// The three appearance sections, exactly as they appear in `settings.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AppearanceMirror {
    pub schema_version: u32,
    pub glass: GlassConfig,
    pub animation: AnimationConfig,
    pub icon: IconSettings,
}

impl Default for AppearanceMirror {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            glass: GlassConfig::default(),
            animation: AnimationConfig::default(),
            icon: IconSettings::default(),
        }
    }
}

impl AppearanceMirror {
    /// Builds the mirror from the three live sections.
    pub fn from_parts(
        glass: &GlassConfig,
        animation: &AnimationConfig,
        icon: &IconSettings,
    ) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            glass: glass.clone(),
            animation: animation.clone(),
            icon: icon.clone(),
        }
    }

    /// Path of the mirror inside `config_dir`.
    pub fn path_in(config_dir: &Path) -> PathBuf {
        config_dir.join(MIRROR_FILE)
    }

    /// Writes the mirror atomically. Blocking I/O: call it from a background executor.
    pub fn write(&self, config_dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(config_dir)?;
        let path = Self::path_in(config_dir);
        let tmp = path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Reads the mirror. Returns `None` when it is missing, unreadable or malformed - the caller
    /// keeps using `settings.json`, which is always authoritative.
    pub fn read(config_dir: &Path) -> Option<Self> {
        let text = fs::read_to_string(Self::path_in(config_dir)).ok()?;
        let mut mirror: Self = serde_json::from_str(&text).ok()?;
        mirror.glass.sanitize();
        mirror.animation.sanitize();
        mirror.icon.sanitize();
        Some(mirror)
    }

    /// Applies the mirror's values onto the three live sections after clamping them.
    pub fn apply_to(
        &self,
        glass: &mut GlassConfig,
        animation: &mut AnimationConfig,
        icon: &mut IconSettings,
    ) {
        *glass = self.glass.clone();
        *animation = self.animation.clone();
        *icon = self.icon.clone();
        glass.sanitize();
        animation.sanitize();
        icon.sanitize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::Preset;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "glassdock-appearance-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample() -> (GlassConfig, AnimationConfig, IconSettings) {
        let glass = Preset::FrostedGlass.config();
        let mut animation = AnimationConfig::default();
        animation.duration_ms = 320;
        animation.easing = crate::animation::Easing::Spring {
            stiffness: 200.0,
            damping: 18.0,
        };
        let mut icon = IconSettings::default();
        icon.max_scale = 1.9;
        icon.neighbor_influence = 0.8;
        icon.tooltips = false;
        (glass, animation, icon)
    }

    #[test]
    fn write_then_read_round_trips() {
        let dir = TempDir::new();
        let (glass, animation, icon) = sample();
        let mirror = AppearanceMirror::from_parts(&glass, &animation, &icon);
        mirror.write(&dir.0).unwrap();
        assert!(AppearanceMirror::path_in(&dir.0).is_file());
        assert_eq!(
            AppearanceMirror::path_in(&dir.0).file_name().unwrap(),
            MIRROR_FILE
        );
        let back = AppearanceMirror::read(&dir.0).unwrap();
        assert_eq!(back, mirror);
        assert_eq!(back.glass, glass);
        assert_eq!(back.animation, animation);
        assert_eq!(back.icon, icon);
        // No temp file is left behind.
        assert!(!dir.0.join("appearance.json.tmp").exists());
    }

    #[test]
    fn missing_or_corrupt_mirror_is_ignored() {
        let dir = TempDir::new();
        assert!(AppearanceMirror::read(&dir.0).is_none());
        fs::write(AppearanceMirror::path_in(&dir.0), "{ not json").unwrap();
        assert!(AppearanceMirror::read(&dir.0).is_none());
        // A partially written mirror still yields a valid, clamped configuration.
        fs::write(
            AppearanceMirror::path_in(&dir.0),
            r#"{"glass":{"opacity":99.0},"icon":{"max_scale":42.0}}"#,
        )
        .unwrap();
        let mirror = AppearanceMirror::read(&dir.0).unwrap();
        assert!(mirror.glass.is_in_range());
        assert!(mirror.icon.max_scale <= 2.5);
    }

    #[test]
    fn apply_to_overwrites_the_live_sections() {
        let dir = TempDir::new();
        let (glass, animation, icon) = sample();
        AppearanceMirror::from_parts(&glass, &animation, &icon)
            .write(&dir.0)
            .unwrap();
        let mirror = AppearanceMirror::read(&dir.0).unwrap();
        let mut live_glass = GlassConfig::default();
        let mut live_animation = AnimationConfig::default();
        let mut live_icon = IconSettings::default();
        mirror.apply_to(&mut live_glass, &mut live_animation, &mut live_icon);
        assert_eq!(live_glass, glass);
        assert_eq!(live_animation, animation);
        assert_eq!(live_icon, icon);
        // And it is the default mirror shape when nothing was written.
        let default_mirror = AppearanceMirror::default();
        assert_eq!(default_mirror.schema_version, SCHEMA_VERSION);
        assert_eq!(default_mirror.glass, GlassConfig::default());
    }

    #[test]
    fn mirror_json_is_stable_and_self_describing() {
        let mirror = AppearanceMirror::default();
        let json = serde_json::to_string(&mirror).unwrap();
        let back: AppearanceMirror = serde_json::from_str(&json).unwrap();
        assert_eq!(back, mirror);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(value.get("glass").is_some());
        assert!(value.get("animation").is_some());
        assert!(value.get("icon").is_some());
        assert_eq!(value["schema_version"], SCHEMA_VERSION);
    }
}
