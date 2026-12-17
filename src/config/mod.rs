//! Configuration: versioned settings, storage locations and persistence.

pub mod features;
pub mod paths;
pub mod persistence;
pub mod profiles;
pub mod settings;

// Appearance and animation configuration live in their own engine modules and are re-exported
// here so `config::settings` stays the single place callers import settings from.
pub mod animation {
    pub use crate::animation::*;
}
pub mod appearance {
    pub use crate::appearance::*;
}

pub use paths::{AppPaths, PORTABLE_MARKER, StorageMode};
pub use persistence::{ConfigStore, LoadOutcome, LoadStatus};
pub use settings::{
    AppearanceSettings, Config, DockItem, DockPosition, DockSettings, GeneralSettings,
    IconSettings, Orientation, PerformanceSettings, SCHEMA_VERSION, ScreenPoint, ThemeMode,
};
