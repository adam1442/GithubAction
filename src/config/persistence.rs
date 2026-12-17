//! Loading and saving `settings.json` safely.
//!
//! * Writes are **atomic**: data goes to a temporary sibling file, is flushed, then renamed over
//!   the target, so a crash or power loss never leaves a half-written settings file.
//! * Reads never fail: a missing, unreadable or malformed file yields defaults. Malformed files
//!   are first moved aside (`settings.json.corrupt-<unix time>`) so the user can recover them.
//! * Files written by a *newer* schema are backed up before the first overwrite.
//!
//! These functions perform blocking I/O. Call [`ConfigStore::save`] from a background executor,
//! never from a render or event handler.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use super::settings::{Config, SCHEMA_VERSION, migrate};
use crate::error::ConfigError;

/// How a load attempt ended.
#[derive(Debug, PartialEq, Eq)]
pub enum LoadStatus {
    /// No file existed; defaults were used (and written).
    Created,
    /// File parsed cleanly.
    Loaded,
    /// File was upgraded from an older schema.
    Migrated { from: u32 },
    /// File was written by a newer GlassDock; parsed best-effort, original backed up.
    NewerSchema { found: u32, backup: Option<PathBuf> },
    /// File was unreadable or malformed; defaults were used.
    Recovered {
        backup: Option<PathBuf>,
        reason: String,
    },
}

/// Result of [`ConfigStore::load`]: a usable configuration plus how it was obtained.
#[derive(Debug)]
pub struct LoadOutcome {
    pub config: Config,
    pub status: LoadStatus,
}

/// Handle to the settings file. Cheap to share behind an `Arc`.
#[derive(Debug)]
pub struct ConfigStore {
    path: PathBuf,
    /// Serialises concurrent saves (e.g. a debounced save racing the shutdown save).
    write_lock: Mutex<()>,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            write_lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads the configuration. Never fails; see the module docs for recovery behaviour.
    pub fn load(&self) -> LoadOutcome {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let config = Config::default();
                if let Err(err) = self.save(&config) {
                    tracing::warn!(%err, "could not write initial settings file");
                }
                return LoadOutcome {
                    config,
                    status: LoadStatus::Created,
                };
            }
            Err(err) => {
                return recovered(None, format!("could not read settings: {err}"));
            }
        };

        let value = match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(v) if v.is_object() => v,
            Ok(_) => return self.quarantine("settings root is not a JSON object".into()),
            Err(err) => return self.quarantine(format!("invalid JSON: {err}")),
        };

        let migration = migrate(value);
        let from = migration.from_version;
        match serde_json::from_value::<Config>(migration.value) {
            Ok(mut config) => {
                config.sanitize();
                let status = if from > SCHEMA_VERSION {
                    let backup = self.backup_copy(&format!("v{from}.bak"));
                    LoadStatus::NewerSchema {
                        found: from,
                        backup,
                    }
                } else if from < SCHEMA_VERSION {
                    LoadStatus::Migrated { from }
                } else {
                    LoadStatus::Loaded
                };
                LoadOutcome { config, status }
            }
            Err(err) => self.quarantine(format!("unexpected settings structure: {err}")),
        }
    }

    /// Atomically writes `config` to disk (blocking).
    pub fn save(&self, config: &Config) -> Result<(), ConfigError> {
        let json = serde_json::to_string_pretty(config).map_err(ConfigError::Serialize)?;
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let io = |source| ConfigError::Io {
            path: self.path.clone(),
            source,
        };
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut file = fs::File::create(&tmp).map_err(io)?;
            file.write_all(json.as_bytes()).map_err(io)?;
            file.sync_all().map_err(io)?;
        }
        // Keep the previous (known-good, because it was itself written atomically) file as a
        // one-generation backup that `load` can fall back on if the main file is ever damaged.
        if self.path.exists() {
            let _ = fs::copy(&self.path, self.backup_path());
        }
        // `fs::rename` replaces an existing destination on Windows (MOVEFILE_REPLACE_EXISTING).
        fs::rename(&tmp, &self.path).map_err(io)
    }

    /// Moves a malformed file aside and returns defaults.
    fn quarantine(&self, reason: String) -> LoadOutcome {
        let stamp = unix_seconds();
        let target = PathBuf::from(format!("{}.corrupt-{stamp}", self.path.display()));
        let backup = match fs::rename(&self.path, &target) {
            Ok(()) => Some(target),
            Err(err) => {
                tracing::warn!(%err, "could not move malformed settings aside");
                None
            }
        };
        // Prefer the last known-good copy over throwing the user's dock away.
        if let Some(config) = self.read_backup() {
            tracing::warn!(%reason, ?backup, "settings file was malformed; restored the previous copy");
            return LoadOutcome {
                config,
                status: LoadStatus::Recovered {
                    backup,
                    reason: format!("{reason} (restored from settings.json.bak)"),
                },
            };
        }
        tracing::warn!(%reason, ?backup, "settings file was malformed; using defaults");
        recovered(backup, reason)
    }

    fn backup_path(&self) -> PathBuf {
        PathBuf::from(format!("{}.bak", self.path.display()))
    }

    /// Parses the one-generation backup, if it exists and is valid.
    fn read_backup(&self) -> Option<Config> {
        let text = fs::read_to_string(self.backup_path()).ok()?;
        let value = serde_json::from_str::<serde_json::Value>(&text).ok()?;
        if !value.is_object() {
            return None;
        }
        let mut config = serde_json::from_value::<Config>(migrate(value).value).ok()?;
        config.sanitize();
        Some(config)
    }

    fn backup_copy(&self, suffix: &str) -> Option<PathBuf> {
        let target = PathBuf::from(format!("{}.{suffix}", self.path.display()));
        fs::copy(&self.path, &target).ok().map(|_| target)
    }
}

fn recovered(backup: Option<PathBuf>, reason: String) -> LoadOutcome {
    LoadOutcome {
        config: Config::default(),
        status: LoadStatus::Recovered { backup, reason },
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::settings::Orientation;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Self-cleaning temp directory (avoids a dev-dependency).
    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "glassdock-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn file(&self) -> PathBuf {
            self.0.join("settings.json")
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn first_run_creates_defaults_on_disk() {
        let dir = TestDir::new();
        let store = ConfigStore::new(dir.file());
        let out = store.load();
        assert_eq!(out.status, LoadStatus::Created);
        assert_eq!(out.config, Config::default());
        assert!(dir.file().is_file());
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = TestDir::new();
        let store = ConfigStore::new(dir.file());
        let mut cfg = Config::default();
        cfg.dock.orientation = Orientation::Vertical;
        cfg.appearance.glass.mode = crate::appearance::AppearanceMode::Dark;
        cfg.sanitize();
        cfg.add_item("Notepad".into(), PathBuf::from(r"C:\Windows\notepad.exe"));
        store.save(&cfg).unwrap();
        let out = store.load();
        assert_eq!(out.status, LoadStatus::Loaded);
        assert_eq!(out.config, cfg);
        assert!(
            !dir.0.join("settings.json.tmp").exists(),
            "temp file must not linger"
        );
    }

    #[test]
    fn damaged_file_is_restored_from_the_previous_save() {
        let dir = TestDir::new();
        let store = ConfigStore::new(dir.file());
        let mut cfg = Config::default();
        cfg.add_item("Notepad".into(), PathBuf::from(r"C:\Windows\notepad.exe"));
        store.save(&cfg).unwrap();
        store.save(&cfg).unwrap(); // second save creates settings.json.bak
        fs::write(dir.file(), "{ truncated by a power cut").unwrap();
        let out = store.load();
        assert!(matches!(out.status, LoadStatus::Recovered { .. }));
        assert_eq!(out.config.items.len(), 1, "items survive via the backup");
    }

    #[test]
    fn shipped_example_configuration_loads_cleanly() {
        let dir = TestDir::new();
        fs::write(
            dir.file(),
            include_str!("../../config-examples/settings.example.json"),
        )
        .unwrap();
        let out = ConfigStore::new(dir.file()).load();
        assert_eq!(out.status, LoadStatus::Loaded);
        assert_eq!(out.config.profiles.list.len(), 2);
        assert_eq!(out.config.items.len(), 2);
        assert!(out.config.recent.enabled);
    }

    #[test]
    fn v3_files_migrate_into_a_default_profile() {
        let dir = TestDir::new();
        fs::write(
            dir.file(),
            r#"{"schema_version":3,"dock":{"icon_size":60},"items":[{"id":1,"label":"A","target":"C:\\a.exe"}]}"#,
        )
        .unwrap();
        let out = ConfigStore::new(dir.file()).load();
        assert_eq!(out.status, LoadStatus::Migrated { from: 3 });
        assert_eq!(out.config.profiles.list.len(), 1);
        assert_eq!(out.config.active_profile_name(), "Default");
        assert_eq!(out.config.dock.icon_size, 60);
        assert_eq!(out.config.items.len(), 1);
        assert!(!out.config.recent.enabled && out.config.search.enabled);
    }

    #[test]
    fn malformed_json_is_quarantined_and_defaults_used() {
        let dir = TestDir::new();
        fs::write(dir.file(), "{ this is not json").unwrap();
        let out = ConfigStore::new(dir.file()).load();
        let LoadStatus::Recovered { backup, .. } = out.status else {
            panic!("expected Recovered, got {:?}", out.status);
        };
        let backup = backup.expect("corrupt file should be preserved");
        assert_eq!(fs::read_to_string(backup).unwrap(), "{ this is not json");
        assert_eq!(out.config, Config::default());
    }

    #[test]
    fn non_object_root_is_treated_as_malformed() {
        let dir = TestDir::new();
        fs::write(dir.file(), "[1,2,3]").unwrap();
        let out = ConfigStore::new(dir.file()).load();
        assert!(matches!(out.status, LoadStatus::Recovered { .. }));
    }

    #[test]
    fn unversioned_file_is_migrated() {
        let dir = TestDir::new();
        fs::write(dir.file(), r#"{"dock":{"icon_size":80}}"#).unwrap();
        let out = ConfigStore::new(dir.file()).load();
        assert_eq!(out.status, LoadStatus::Migrated { from: 0 });
        assert_eq!(out.config.dock.icon_size, 80);
        assert_eq!(out.config.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn newer_schema_is_backed_up() {
        let dir = TestDir::new();
        fs::write(
            dir.file(),
            r#"{"schema_version":42,"dock":{"icon_size":30}}"#,
        )
        .unwrap();
        let out = ConfigStore::new(dir.file()).load();
        let LoadStatus::NewerSchema { found, backup } = out.status else {
            panic!("expected NewerSchema");
        };
        assert_eq!(found, 42);
        assert!(backup.unwrap().is_file());
        assert_eq!(out.config.dock.icon_size, 30);
    }

    #[test]
    fn out_of_range_values_are_clamped_on_load() {
        let dir = TestDir::new();
        fs::write(
            dir.file(),
            r#"{"schema_version":1,"dock":{"icon_size":9999}}"#,
        )
        .unwrap();
        let out = ConfigStore::new(dir.file()).load();
        assert_eq!(
            out.config.dock.icon_size,
            crate::config::settings::MAX_ICON_SIZE
        );
    }
}

#[cfg(test)]
mod agent02_tests {
    use super::*;
    use crate::config::settings::{DockItem, DockPosition, ItemKind, ScreenPoint};
    use crate::utils::test_support::TempDir;

    #[test]
    fn dock_layout_monitor_lock_items_and_order_survive_a_restart() {
        let dir = TempDir::new();
        let file = dir.path().join("settings.json");
        let mut cfg = Config::default();
        cfg.dock.position = DockPosition::Floating;
        cfg.dock.custom_origin = Some(ScreenPoint { x: 120.5, y: 64.0 });
        cfg.dock.monitor = Some(r"\\.\DISPLAY2".into());
        cfg.dock.locked = true;
        cfg.dock.auto_hide = true;
        cfg.dock.auto_hide_delay_ms = 1500;
        cfg.dock.spacing = 12;
        cfg.dock.margin = 20;
        for (i, name) in ["Zed", "Alpha", "Mid"].iter().enumerate() {
            let mut item = DockItem::new(0, *name, format!("/apps/{i}.exe"), ItemKind::Application);
            item.arguments = Some("--flag".into());
            item.working_dir = Some("/apps".into());
            cfg.insert_item_at(i, item);
        }
        let first = cfg.items[0].id;
        cfg.move_item(first, 3); // Zed to the end
        cfg.sanitize();

        ConfigStore::new(file.clone()).save(&cfg).unwrap();
        let loaded = ConfigStore::new(file).load();
        assert!(matches!(loaded.status, LoadStatus::Loaded));
        assert_eq!(loaded.config, cfg);
        let names: Vec<_> = loaded
            .config
            .items
            .iter()
            .map(|i| i.label.as_str())
            .collect();
        assert_eq!(names, ["Alpha", "Mid", "Zed"], "order is persisted");
    }

    #[test]
    fn an_agent01_settings_file_is_upgraded_without_losing_anything() {
        let dir = TempDir::new();
        let file = dir.path().join("settings.json");
        std::fs::write(
            &file,
            r#"{
              "schema_version": 1,
              "general": {"launch_at_startup": true},
              "dock": {"always_on_top": false, "orientation": "vertical", "position": "floating",
                       "icon_size": 56, "custom_origin": {"x": 10.0, "y": 20.0}},
              "items": [{"id": 7, "label": "Notepad", "target": "C:\\Windows\\notepad.exe",
                         "arguments": "a.txt", "working_dir": "C:\\Temp"}],
              "future_key": {"keep": "me"}
            }"#,
        )
        .unwrap();
        let outcome = ConfigStore::new(file).load();
        assert!(matches!(outcome.status, LoadStatus::Migrated { from: 1 }));
        let c = outcome.config;
        assert_eq!(c.schema_version, SCHEMA_VERSION);
        assert!(c.general.launch_at_startup);
        assert!(!c.dock.always_on_top);
        assert_eq!(c.dock.icon_size, 56);
        assert_eq!(c.dock.custom_origin, Some(ScreenPoint { x: 10.0, y: 20.0 }));
        assert_eq!(c.items[0].id, 7);
        assert_eq!(c.items[0].arguments.as_deref(), Some("a.txt"));
        assert_eq!(c.items[0].kind, ItemKind::Application);
        assert!(!c.dock.locked && c.dock.monitor.is_none());
        assert!(c.extra.contains_key("future_key"));
    }
}
