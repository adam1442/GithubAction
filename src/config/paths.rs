//! Storage-location resolution for installed and portable mode.
//!
//! * **Installed mode** (default): settings in `%APPDATA%\GlassDock`, logs/cache in
//!   `%LOCALAPPDATA%\GlassDock`.
//! * **Portable mode**: enabled by a file named [`PORTABLE_MARKER`] next to the executable.
//!   Everything lives in `<exe dir>\GlassDockData\`. Nothing is written to `%APPDATA%`.
//!
//! The two modes never share files. If portable mode is requested but the folder is not
//! writable (e.g. the exe sits in `C:\Program Files`), the app falls back to installed mode
//! and records why in [`AppPaths::fallback_reason`] rather than failing or prompting for admin.

use std::path::{Path, PathBuf};

use crate::error::ConfigError;

/// Name of the marker file that enables portable mode.
pub const PORTABLE_MARKER: &str = "portable.flag";
/// Per-user directory name used in both modes.
const APP_DIR: &str = "GlassDock";
/// Data folder created next to the executable in portable mode.
const PORTABLE_DIR: &str = "GlassDockData";

/// Which storage layout is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageMode {
    Installed,
    Portable,
}

impl StorageMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Installed => "Installed",
            Self::Portable => "Portable",
        }
    }
}

/// Environment inputs for path resolution, injectable for tests.
#[derive(Clone, Debug)]
pub struct PathEnv {
    pub exe_dir: PathBuf,
    /// `%APPDATA%` (roaming).
    pub config_root: Option<PathBuf>,
    /// `%LOCALAPPDATA%`.
    pub local_root: Option<PathBuf>,
}

impl PathEnv {
    /// Reads the real process environment. Non-Windows hosts fall back to XDG-style locations so
    /// the core can be exercised in development and CI.
    pub fn from_process() -> Result<Self, ConfigError> {
        let exe = std::env::current_exe().map_err(|source| ConfigError::Io {
            path: PathBuf::from("<current_exe>"),
            source,
        })?;
        let exe_dir = exe
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| ConfigError::NoDirectory("executable has no parent directory".into()))?;
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let home = var("HOME");
        Ok(Self {
            exe_dir,
            config_root: var("APPDATA")
                .or_else(|| var("XDG_CONFIG_HOME"))
                .or_else(|| home.as_ref().map(|h| h.join(".config"))),
            local_root: var("LOCALAPPDATA")
                .or_else(|| var("XDG_DATA_HOME"))
                .or_else(|| home.as_ref().map(|h| h.join(".local/share"))),
        })
    }
}

/// Resolved directories for the running instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub mode: StorageMode,
    pub exe_dir: PathBuf,
    /// Holds `settings.json`.
    pub config_dir: PathBuf,
    /// Reserved for future persistent data (icon cache index, usage stats, ...).
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    /// Disposable caches (extracted icons, thumbnails).
    pub cache_dir: PathBuf,
    /// Set when portable mode was requested but could not be used.
    pub fallback_reason: Option<String>,
}

impl AppPaths {
    /// Pure resolution step: decides the layout without touching the filesystem.
    pub fn resolve(env: &PathEnv, portable_requested: bool) -> Result<Self, ConfigError> {
        if portable_requested {
            let root = env.exe_dir.join(PORTABLE_DIR);
            return Ok(Self {
                mode: StorageMode::Portable,
                exe_dir: env.exe_dir.clone(),
                config_dir: root.join("config"),
                data_dir: root.join("data"),
                log_dir: root.join("logs"),
                cache_dir: root.join("cache"),
                fallback_reason: None,
            });
        }
        let config_root = env
            .config_root
            .as_ref()
            .ok_or_else(|| ConfigError::NoDirectory("%APPDATA% is not set".into()))?;
        let local_root = env.local_root.as_ref().unwrap_or(config_root);
        let local = local_root.join(APP_DIR);
        Ok(Self {
            mode: StorageMode::Installed,
            exe_dir: env.exe_dir.clone(),
            config_dir: config_root.join(APP_DIR),
            data_dir: local.join("data"),
            log_dir: local.join("logs"),
            cache_dir: local.join("cache"),
            fallback_reason: None,
        })
    }

    /// Detects the layout for the running process: checks for the portable marker, creates the
    /// directories, and falls back to installed mode if portable storage is not writable.
    pub fn detect() -> Result<Self, ConfigError> {
        let env = PathEnv::from_process()?;
        let marker = env.exe_dir.join(PORTABLE_MARKER).is_file();
        let mut paths = Self::resolve(&env, marker)?;
        match paths.ensure_dirs() {
            Ok(()) => Ok(paths),
            Err(err) if marker => {
                let mut fallback = Self::resolve(&env, false)?;
                fallback.fallback_reason = Some(format!(
                    "Portable mode was requested but `{}` is not writable ({err}); using installed mode.",
                    paths.config_dir.display()
                ));
                fallback.ensure_dirs()?;
                Ok(fallback)
            }
            Err(err) => Err(err),
        }
    }

    /// Creates every directory (idempotent).
    pub fn ensure_dirs(&mut self) -> Result<(), ConfigError> {
        for dir in [
            &self.config_dir,
            &self.data_dir,
            &self.log_dir,
            &self.cache_dir,
        ] {
            std::fs::create_dir_all(dir).map_err(|source| ConfigError::Io {
                path: dir.clone(),
                source,
            })?;
        }
        Ok(())
    }

    /// Full path of the settings file.
    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }
}

/// Directory that holds `settings.json` (and nothing else that GlassDock writes).
///
/// Used by [`crate::appearance::store::save_appearance`] to persist the appearance configuration
/// next to the main settings file, honouring portable mode automatically because `AppPaths`
/// already resolved the storage mode.
pub fn config_dir_for(paths: &AppPaths) -> PathBuf {
    paths.config_dir.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> PathEnv {
        PathEnv {
            exe_dir: PathBuf::from("/apps/glassdock"),
            config_root: Some(PathBuf::from("/roaming")),
            local_root: Some(PathBuf::from("/local")),
        }
    }

    #[test]
    fn installed_layout_uses_appdata_roots() {
        let p = AppPaths::resolve(&env(), false).unwrap();
        assert_eq!(p.mode, StorageMode::Installed);
        assert_eq!(p.config_dir, PathBuf::from("/roaming/GlassDock"));
        assert_eq!(p.log_dir, PathBuf::from("/local/GlassDock/logs"));
        assert_eq!(
            p.settings_file(),
            PathBuf::from("/roaming/GlassDock/settings.json")
        );
    }

    #[test]
    fn portable_layout_stays_next_to_the_executable() {
        let p = AppPaths::resolve(&env(), true).unwrap();
        assert_eq!(p.mode, StorageMode::Portable);
        for dir in [&p.config_dir, &p.data_dir, &p.log_dir, &p.cache_dir] {
            assert!(dir.starts_with("/apps/glassdock/GlassDockData"), "{dir:?}");
        }
    }

    #[test]
    fn modes_never_share_directories() {
        let a = AppPaths::resolve(&env(), false).unwrap();
        let b = AppPaths::resolve(&env(), true).unwrap();
        assert_ne!(a.config_dir, b.config_dir);
        assert_ne!(a.log_dir, b.log_dir);
    }

    #[test]
    fn installed_mode_without_appdata_is_an_error() {
        let mut e = env();
        e.config_root = None;
        assert!(matches!(
            AppPaths::resolve(&e, false),
            Err(ConfigError::NoDirectory(_))
        ));
        // Portable mode does not need %APPDATA% at all.
        assert!(AppPaths::resolve(&e, true).is_ok());
    }

    #[test]
    fn local_root_falls_back_to_config_root() {
        let mut e = env();
        e.local_root = None;
        let p = AppPaths::resolve(&e, false).unwrap();
        assert_eq!(p.log_dir, PathBuf::from("/roaming/GlassDock/logs"));
    }
}
