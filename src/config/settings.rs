//! Versioned settings model.
//!
//! # Compatibility rules (read before changing anything here)
//!
//! * Every struct uses `#[serde(default)]`, so **adding a field is always backwards compatible**.
//! * Enum fields and whole sections are parsed *leniently*: an unknown or malformed value falls
//!   back to its default instead of discarding the entire file.
//! * Unknown top-level keys are preserved in [`Config::extra`] and written back, so a downgrade
//!   does not silently delete data written by a newer GlassDock.
//! * Renaming/removing/re-typing a field requires bumping [`SCHEMA_VERSION`] and adding a step
//!   to [`migrate`].

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub use super::features::{RecentSettings, SearchSettings, StackSettings, TrayAction};
pub use super::profiles::ProfileSet;

pub use crate::animation::{AnimationConfig, DEFAULT_DURATION_MS, Easing};
pub use crate::appearance::{
    AnimationQuality, AppearanceMode, BlurQuality, GlassConfig, PerformanceMode, Preset, Rgba,
};

/// Current on-disk schema version.
///
/// * v3 (Agent 03A): `appearance.glass` (Liquid Glass configuration), `appearance.animation`
///   (animation configuration) and `appearance.icon` (Base/Max icon size, spacing and
///   magnification radius) were added. `performance.mode`, `appearance.theme_mode`,
///   `appearance.animations_enabled` and `dock.corner_radius` are kept for compatibility and are
///   mirrored onto the new fields when a file is loaded.
pub const SCHEMA_VERSION: u32 = 4;
/// Smallest permitted icon edge length in logical pixels.
pub const MIN_ICON_SIZE: u16 = 24;
/// Largest permitted icon edge length in logical pixels.
pub const MAX_ICON_SIZE: u16 = 128;
/// Default icon edge length in logical pixels.
pub const DEFAULT_ICON_SIZE: u16 = 48;
/// Defaults for the layout metrics.
pub const DEFAULT_SPACING: u16 = 8;
pub const DEFAULT_PADDING: u16 = 10;
pub const DEFAULT_MARGIN: u16 = 4;
pub const DEFAULT_CORNER_RADIUS: u16 = 22;
pub const DEFAULT_HIDE_DELAY_MS: u32 = 600;
pub const DEFAULT_SENSITIVITY: u8 = 5;
/// Permitted range for the gap between tiles (logical px).
pub const SPACING_RANGE: (u16, u16) = (0, 32);
/// Permitted range for the padding between panel edge and tiles (logical px).
pub const PADDING_RANGE: (u16, u16) = (0, 32);
/// Permitted range for the gap between the dock and the screen edge (logical px).
pub const MARGIN_RANGE: (u16, u16) = (0, 64);
/// Permitted range for the panel corner radius (logical px).
pub const CORNER_RADIUS_RANGE: (u16, u16) = (0, 64);
/// Permitted range for the auto-hide delay (milliseconds).
pub const HIDE_DELAY_RANGE: (u32, u32) = (0, 5000);
/// Permitted range for the reveal sensitivity (1 = narrow edge strip, 10 = wide strip).
pub const SENSITIVITY_RANGE: (u8, u8) = (1, 10);
/// Longest accepted display name for a dock item (characters).
pub const MAX_LABEL_CHARS: usize = 64;
/// Default maximum (magnified) icon edge length in logical pixels.
pub const DEFAULT_MAX_ICON_SIZE: u16 = 84;
/// Largest permitted magnified icon edge length in logical pixels.
pub const MAX_MAGNIFIED_ICON_SIZE: u16 = 192;
/// Default magnification radius (logical px) around the pointer.
pub const DEFAULT_MAGNIFICATION_RADIUS: u16 = 120;
/// Permitted range for the magnification radius (logical px).
pub const MAGNIFICATION_RADIUS_RANGE: (u16, u16) = (0, 400);
/// Default maximum icon scale multiplier while magnified.
pub const DEFAULT_MAX_SCALE: f32 = 1.5;
/// Permitted range for the maximum icon scale multiplier (magnification).
pub const MAX_SCALE_RANGE: (f32, f32) = (1.0, 2.5);
/// Default neighbour influence (breadth of the magnification falloff).
pub const DEFAULT_NEIGHBOR_INFLUENCE: f32 = 0.45;
/// Permitted range for the neighbour influence.
pub const INFLUENCE_RANGE: (f32, f32) = (0.0, 1.0);
/// Default magnification smoothness (0 = snappy, 1 = soft long glide).
pub const DEFAULT_MAGNIFY_SMOOTHNESS: f32 = 0.5;
/// Permitted range for the magnification smoothness.
pub const SMOOTHNESS_RANGE: (f32, f32) = (0.0, 1.0);
/// Default pointer sensitivity (how far from the dock the pointer still magnifies).
pub const DEFAULT_SENSITIVITY_FACTOR: f32 = 0.6;
/// Permitted range for the pointer sensitivity.
pub const POINTER_SENSITIVITY_RANGE: (f32, f32) = (0.0, 1.0);

/// Maps an appearance mode onto the legacy [`ThemeMode`] mirror.
pub fn theme_for(mode: AppearanceMode) -> ThemeMode {
    match mode {
        AppearanceMode::Auto => ThemeMode::System,
        AppearanceMode::Light => ThemeMode::Light,
        AppearanceMode::Dark => ThemeMode::Dark,
    }
}

/// Maps the legacy [`ThemeMode`] mirror onto an appearance mode.
pub fn mode_for(theme: ThemeMode) -> AppearanceMode {
    match theme {
        ThemeMode::System => AppearanceMode::Auto,
        ThemeMode::Light => AppearanceMode::Light,
        ThemeMode::Dark => AppearanceMode::Dark,
    }
}

/// Deserializes `T`, falling back to `T::default()` when the value is malformed.
fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Dock layout direction.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    Horizontal,
    Vertical,
}

/// Where the dock is anchored on the screen.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DockPosition {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
    /// Freely placed; uses [`DockSettings::custom_origin`].
    Floating,
}

/// Colour theme preference.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl Orientation {
    pub const ALL: [(Self, &'static str); 2] = [
        (Self::Horizontal, "Horizontal"),
        (Self::Vertical, "Vertical"),
    ];
}
impl DockPosition {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Top, "Top"),
        (Self::Bottom, "Bottom"),
        (Self::Left, "Left"),
        (Self::Right, "Right"),
        (Self::Floating, "Floating"),
    ];
}
impl ThemeMode {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::System, "System"),
        (Self::Light, "Light"),
        (Self::Dark, "Dark"),
    ];
}
/// A point in logical (DPI-independent) screen coordinates.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenPoint {
    pub x: f32,
    pub y: f32,
}

/// Application-lifecycle settings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct GeneralSettings {
    /// Register GlassDock in `HKCU\...\Run`.
    pub launch_at_startup: bool,
    /// Do not open the settings window on launch; live in the tray.
    pub start_minimized_to_tray: bool,
    /// Show the dock window when the application starts.
    pub show_dock_on_startup: bool,
    /// Tray-only mode: never create the dock window at start-up (the dock is reachable from the
    /// tray, the quick-search shortcut and the settings window) and never open settings on launch.
    pub tray_only: bool,
    /// What a double-click on the tray icon does.
    #[serde(deserialize_with = "lenient")]
    pub tray_double_click: TrayAction,
    /// Minimal background activity: no start-up icon-cache pruning and no Start-menu scan for
    /// quick search (search then only covers the dock and recent applications).
    pub minimal_background: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            launch_at_startup: false,
            start_minimized_to_tray: true,
            show_dock_on_startup: true,
            tray_only: false,
            tray_double_click: TrayAction::default(),
            minimal_background: false,
        }
    }
}

/// Dock placement and behaviour settings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct DockSettings {
    pub always_on_top: bool,
    /// Slide the dock out of sight and reveal it when the pointer touches its screen edge.
    pub auto_hide: bool,
    #[serde(deserialize_with = "lenient")]
    pub orientation: Orientation,
    #[serde(deserialize_with = "lenient")]
    pub position: DockPosition,
    /// Icon edge length in logical pixels, clamped to `MIN_ICON_SIZE..=MAX_ICON_SIZE`.
    pub icon_size: u16,
    /// Last user-chosen origin when `position == Floating`, in logical pixels **relative to the
    /// top-left corner of the selected monitor's work area** (Agent 01 stored it relative to the
    /// primary monitor, which is the same thing for single-monitor set-ups).
    #[serde(deserialize_with = "lenient")]
    pub custom_origin: Option<ScreenPoint>,
    /// Gap between neighbouring tiles (logical px).
    pub spacing: u16,
    /// Padding between the glass panel edge and the first/last tile (logical px).
    pub padding: u16,
    /// Distance between the dock and the work-area edge it is anchored to (logical px).
    pub margin: u16,
    /// Corner radius of the glass panel (logical px).
    pub corner_radius: u16,
    /// A locked dock cannot be dragged or reordered; items still launch.
    pub locked: bool,
    /// Device name of the monitor that hosts the dock (e.g. `\\.\DISPLAY2`); `None` = primary.
    #[serde(deserialize_with = "lenient")]
    pub monitor: Option<String>,
    /// How long the pointer must stay away before an auto-hidden dock slides out (ms).
    pub auto_hide_delay_ms: u32,
    /// Width of the invisible reveal strip at the screen edge, `1..=10`.
    pub reveal_sensitivity: u8,
}

impl Default for DockSettings {
    fn default() -> Self {
        Self {
            always_on_top: true,
            auto_hide: false,
            orientation: Orientation::default(),
            position: DockPosition::default(),
            icon_size: DEFAULT_ICON_SIZE,
            custom_origin: None,
            spacing: DEFAULT_SPACING,
            padding: DEFAULT_PADDING,
            margin: DEFAULT_MARGIN,
            corner_radius: DEFAULT_CORNER_RADIUS,
            locked: false,
            monitor: None,
            auto_hide_delay_ms: DEFAULT_HIDE_DELAY_MS,
            reveal_sensitivity: DEFAULT_SENSITIVITY,
        }
    }
}

/// Visual settings.
///
/// `theme_mode` and `animations_enabled` are the Agent 01/02 fields kept for compatibility; the
/// live values are [`AppearanceSettings::glass`] and [`AppearanceSettings::animation`]. Both are
/// mirrored by [`Config::sanitize`], so the two can never disagree.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AppearanceSettings {
    /// Legacy mirror of [`GlassConfig::mode`].
    #[serde(deserialize_with = "lenient")]
    pub theme_mode: ThemeMode,
    /// Legacy mirror of [`AnimationConfig::enabled`].
    pub animations_enabled: bool,
    /// The Liquid Glass configuration (see [`crate::appearance`]).
    #[serde(deserialize_with = "lenient")]
    pub glass: GlassConfig,
    /// Animation configuration (see [`crate::animation`]).
    #[serde(deserialize_with = "lenient")]
    pub animation: AnimationConfig,
    /// Icon geometry (base/max size, spacing, magnification radius).
    #[serde(deserialize_with = "lenient")]
    pub icon: IconSettings,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        let glass = GlassConfig::default();
        Self {
            theme_mode: theme_for(glass.mode),
            animations_enabled: AnimationConfig::default().enabled,
            glass,
            animation: AnimationConfig::default(),
            icon: IconSettings::default(),
        }
    }
}

/// Icon geometry settings (macOS-style magnification, added in Agent 03A, completed in 03B).
///
/// **Base icon size and icon spacing are not duplicated here**: the single source of truth for
/// both is [`DockSettings::icon_size`] / [`DockSettings::spacing`], which the settings window
/// edits from the *Icons* section. This struct owns the magnification controls.
///
/// The effective maximum scale is `min(max_scale, max_icon_size / icon_size)`; see
/// [`crate::dock::magnify::MagnifyParams::from_settings`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct IconSettings {
    /// Master switch for magnification.
    pub magnification: bool,
    /// Largest scale factor an icon may reach, `1.0..=2.5`.
    pub max_scale: f32,
    /// Largest icon edge length while magnified (logical px),
    /// `MIN_ICON_SIZE..=MAX_MAGNIFIED_ICON_SIZE`.
    pub max_icon_size: u16,
    /// Radius around the pointer inside which icons start to grow (logical px).
    pub magnification_radius: u16,
    /// Breadth of the neighbour falloff, `0.0..=1.0` (`0` = only the closest icon grows).
    pub neighbor_influence: f32,
    /// Smoothness of the magnification motion, `0.0..=1.0` (`0` = snappy, `1` = soft glide).
    pub smoothness: f32,
    /// How far from the dock's centre line the pointer still magnifies, `0.0..=1.0`.
    pub sensitivity: f32,
    /// Show a small name label above the magnified icon.
    pub tooltips: bool,
}

impl Default for IconSettings {
    fn default() -> Self {
        Self {
            magnification: true,
            max_scale: DEFAULT_MAX_SCALE,
            max_icon_size: DEFAULT_MAX_ICON_SIZE,
            magnification_radius: DEFAULT_MAGNIFICATION_RADIUS,
            neighbor_influence: DEFAULT_NEIGHBOR_INFLUENCE,
            smoothness: DEFAULT_MAGNIFY_SMOOTHNESS,
            sensitivity: DEFAULT_SENSITIVITY_FACTOR,
            tooltips: true,
        }
    }
}

impl IconSettings {
    /// Clamps every field into its permitted range and repairs non-finite values.
    pub fn sanitize(&mut self) {
        fn fix(value: &mut f32, range: (f32, f32), fallback: f32) {
            if !value.is_finite() {
                *value = fallback;
            }
            *value = value.clamp(range.0, range.1);
        }
        self.max_icon_size = self
            .max_icon_size
            .clamp(MIN_ICON_SIZE, MAX_MAGNIFIED_ICON_SIZE);
        self.magnification_radius = self
            .magnification_radius
            .clamp(MAGNIFICATION_RADIUS_RANGE.0, MAGNIFICATION_RADIUS_RANGE.1);
        fix(&mut self.max_scale, MAX_SCALE_RANGE, DEFAULT_MAX_SCALE);
        fix(
            &mut self.neighbor_influence,
            INFLUENCE_RANGE,
            DEFAULT_NEIGHBOR_INFLUENCE,
        );
        fix(
            &mut self.smoothness,
            SMOOTHNESS_RANGE,
            DEFAULT_MAGNIFY_SMOOTHNESS,
        );
        fix(
            &mut self.sensitivity,
            POINTER_SENSITIVITY_RANGE,
            DEFAULT_SENSITIVITY_FACTOR,
        );
    }

    /// Multiplier applied to the base animation duration for magnification channels.
    ///
    /// `smoothness = 0` → 0.5x (snappy), `0.5` → 1.0x, `1` → 1.7x (a long, soft glide).
    pub fn motion_scale(&self) -> f32 {
        let s = if self.smoothness.is_finite() {
            self.smoothness
                .clamp(SMOOTHNESS_RANGE.0, SMOOTHNESS_RANGE.1)
        } else {
            DEFAULT_MAGNIFY_SMOOTHNESS
        };
        0.5 + 1.2 * s
    }
}

/// Performance settings.
///
/// `mode` is a mirror of [`GlassConfig::performance`]; the appearance editor and the performance
/// section edit the same value.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PerformanceSettings {
    #[serde(deserialize_with = "lenient")]
    pub mode: PerformanceMode,
}

/// What a dock item points at. Drives the icon fallback, the context menu and validation.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A program (`.exe`, `.com`).
    #[default]
    Application,
    /// A Windows shortcut (`.lnk`) or Internet shortcut (`.url`).
    Shortcut,
    /// A folder (or a shortcut that points at one).
    Folder,
    /// Any other file, added explicitly through the file picker.
    File,
}

/// One launchable entry in the dock.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DockItem {
    /// Stable identifier, unique within [`Config::items`].
    pub id: u64,
    pub label: String,
    /// Absolute path to an executable, `.lnk` shortcut, document or folder.
    pub target: PathBuf,
    /// Raw command-line string appended after the target (never passed through a shell).
    #[serde(default)]
    pub arguments: Option<String>,
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    /// What the item points at (added in schema v2; inferred from the path when migrating).
    #[serde(default, deserialize_with = "lenient")]
    pub kind: ItemKind,
    /// Custom icon: an image (`png`, `jpg`, `bmp`, `gif`) or anything that contains icons
    /// (`ico`, `exe`, `dll`). `None` = use the target's own icon.
    #[serde(default)]
    pub icon: Option<PathBuf>,
    /// Free-form key/value data (for example `shortcut_target`). Preserved verbatim.
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

impl DockItem {
    /// Creates an item with default optional fields.
    pub fn new(
        id: u64,
        label: impl Into<String>,
        target: impl Into<PathBuf>,
        kind: ItemKind,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            target: target.into(),
            arguments: None,
            working_dir: None,
            kind,
            icon: None,
            metadata: BTreeMap::new(),
        }
    }
}

/// The complete persisted configuration.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    #[serde(deserialize_with = "lenient")]
    pub general: GeneralSettings,
    #[serde(deserialize_with = "lenient")]
    pub dock: DockSettings,
    #[serde(deserialize_with = "lenient")]
    pub appearance: AppearanceSettings,
    #[serde(deserialize_with = "lenient_items")]
    pub items: Vec<DockItem>,
    #[serde(deserialize_with = "lenient")]
    pub performance: PerformanceSettings,
    /// Recently launched applications (opt-in).
    #[serde(deserialize_with = "lenient")]
    pub recent: RecentSettings,
    /// Quick-search launcher and its shortcut.
    #[serde(deserialize_with = "lenient")]
    pub search: SearchSettings,
    /// Folder-stack popup presentation.
    #[serde(deserialize_with = "lenient")]
    pub stacks: StackSettings,
    /// Profile list; the active profile is the live configuration (see `config::profiles`).
    #[serde(deserialize_with = "lenient")]
    pub profiles: ProfileSet,
    /// Unknown keys from other versions, preserved verbatim.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            general: GeneralSettings::default(),
            dock: DockSettings::default(),
            appearance: AppearanceSettings::default(),
            items: Vec::new(),
            performance: PerformanceSettings::default(),
            recent: RecentSettings::default(),
            search: SearchSettings::default(),
            stacks: StackSettings::default(),
            profiles: ProfileSet::default(),
            extra: BTreeMap::new(),
        }
    }
}

/// Deserializes the item list, dropping individual malformed entries rather than all of them.
fn lenient_items<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<DockItem>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Array(entries) => entries
            .into_iter()
            .filter_map(|entry| serde_json::from_value(entry).ok())
            .collect(),
        _ => Vec::new(),
    })
}

impl Config {
    /// Clamps values into their valid ranges and repairs invariants. Always call after loading
    /// or after bulk edits.
    pub fn sanitize(&mut self) {
        self.schema_version = SCHEMA_VERSION;
        self.appearance.glass.sanitize();
        self.appearance.animation.sanitize();
        self.appearance.icon.sanitize();
        self.recent.sanitize();
        self.search.sanitize();
        self.stacks.sanitize();
        self.profiles.sanitize();
        let a = &mut self.appearance;
        // Keep the new fields and the legacy mirrors in sync (the live value is the new field).
        a.theme_mode = theme_for(a.glass.mode);
        a.animations_enabled = a.animation.enabled;
        let performance = a.glass.performance;
        let corner_radius = a.glass.corner_radius.round().clamp(0.0, 255.0) as u16;
        self.dock.corner_radius = corner_radius;
        self.performance.mode = performance;
        let d = &mut self.dock;
        d.icon_size = d.icon_size.clamp(MIN_ICON_SIZE, MAX_ICON_SIZE);
        d.spacing = d.spacing.clamp(SPACING_RANGE.0, SPACING_RANGE.1);
        d.padding = d.padding.clamp(PADDING_RANGE.0, PADDING_RANGE.1);
        d.margin = d.margin.clamp(MARGIN_RANGE.0, MARGIN_RANGE.1);
        d.corner_radius = d
            .corner_radius
            .clamp(CORNER_RADIUS_RANGE.0, CORNER_RADIUS_RANGE.1);
        d.auto_hide_delay_ms = d
            .auto_hide_delay_ms
            .clamp(HIDE_DELAY_RANGE.0, HIDE_DELAY_RANGE.1);
        d.reveal_sensitivity = d
            .reveal_sensitivity
            .clamp(SENSITIVITY_RANGE.0, SENSITIVITY_RANGE.1);
        if d.monitor.as_deref().is_some_and(|m| m.trim().is_empty()) {
            d.monitor = None;
        }
        if let Some(p) = self.dock.custom_origin
            && !(p.x.is_finite() && p.y.is_finite())
        {
            self.dock.custom_origin = None;
        }
        // Ensure item ids are unique, re-numbering duplicates.
        let mut seen = std::collections::BTreeSet::new();
        let mut next = self.items.iter().map(|i| i.id).max().unwrap_or(0) + 1;
        for item in &mut self.items {
            if !seen.insert(item.id) {
                item.id = next;
                next += 1;
                seen.insert(item.id);
            }
        }
    }

    fn next_id(&self) -> u64 {
        self.items.iter().map(|i| i.id).max().unwrap_or(0) + 1
    }

    /// Appends a new application item and returns its id.
    /// "Reset to Defaults": restores the appearance, icon and animation sections (the preset
    /// becomes `Dark Glass`, the animation settings and the icon geometry return to their
    /// defaults) and leaves everything else - dock placement, items, general settings - alone.
    pub fn reset_appearance(&mut self) {
        self.appearance.glass = GlassConfig::default();
        self.appearance.animation = AnimationConfig::default();
        self.appearance.icon = IconSettings::default();
        self.sanitize();
    }

    /// Restores every setting to its default but keeps what the user built: the profile list
    /// (names and contents) and the active profile's applications. The recent history is cleared.
    pub fn reset_settings(&mut self) {
        let items = std::mem::take(&mut self.items);
        let profiles = std::mem::take(&mut self.profiles);
        let extra = std::mem::take(&mut self.extra);
        *self = Config::default();
        self.items = items;
        self.profiles = profiles;
        self.extra = extra;
        self.sanitize();
    }

    /// Applies a named Liquid Glass preset (replaces the whole glass configuration).
    pub fn apply_preset(&mut self, preset: Preset) {
        self.appearance.glass.apply_preset(preset);
        self.sanitize();
    }

    pub fn add_item(&mut self, label: String, target: PathBuf) -> u64 {
        let kind = infer_kind(&target);
        self.insert_item_at(self.items.len(), DockItem::new(0, label, target, kind))
    }

    /// Inserts `item` at gap `index` (`0..=len`, clamped), assigns it a fresh unique id and
    /// returns that id.
    pub fn insert_item_at(&mut self, index: usize, mut item: DockItem) -> u64 {
        item.id = self.next_id();
        let id = item.id;
        let index = index.min(self.items.len());
        self.items.insert(index, item);
        id
    }

    /// Removes an item by id. Returns `true` if something was removed.
    pub fn remove_item(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != before
    }

    /// Moves item `id` so it ends up in front of the item that currently sits at gap `gap`
    /// (`0..=len`, where `len` means "to the end"). The gap index refers to the list **before**
    /// the move, which is what a pointer-driven insertion marker naturally produces.
    /// Returns `true` if the order changed.
    pub fn move_item(&mut self, id: u64, gap: usize) -> bool {
        let Some(from) = self.items.iter().position(|i| i.id == id) else {
            return false;
        };
        let gap = gap.min(self.items.len());
        let to = if gap > from { gap - 1 } else { gap };
        if to == from {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        true
    }

    /// Renames an item. The name is trimmed and truncated to [`MAX_LABEL_CHARS`]; an empty name
    /// is rejected. Returns `true` if the label changed.
    pub fn rename_item(&mut self, id: u64, label: &str) -> bool {
        let clean: String = label.trim().chars().take(MAX_LABEL_CHARS).collect();
        if clean.is_empty() {
            return false;
        }
        match self.items.iter_mut().find(|i| i.id == id) {
            Some(item) if item.label != clean => {
                item.label = clean;
                true
            }
            _ => false,
        }
    }

    /// Sets or clears the custom icon of an item.
    pub fn set_item_icon(&mut self, id: u64, icon: Option<PathBuf>) -> bool {
        match self.items.iter_mut().find(|i| i.id == id) {
            Some(item) if item.icon != icon => {
                item.icon = icon;
                true
            }
            _ => false,
        }
    }
}

/// Guesses the [`ItemKind`] of a path from its extension only (no file-system access).
pub fn infer_kind(path: &std::path::Path) -> ItemKind {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("exe" | "com") => ItemKind::Application,
        Some("lnk" | "url") => ItemKind::Shortcut,
        Some(_) => ItemKind::File,
        None => ItemKind::Folder,
    }
}

/// Fills in `kind` for items written before schema v2.
fn infer_item_kinds(value: &mut Value) {
    let Some(items) = value.get_mut("items").and_then(Value::as_array_mut) else {
        return;
    };
    for item in items {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        if obj.contains_key("kind") {
            continue;
        }
        let kind = obj
            .get("target")
            .and_then(Value::as_str)
            .map(|t| infer_kind(std::path::Path::new(t)))
            .unwrap_or_default();
        if let Ok(v) = serde_json::to_value(kind) {
            obj.insert("kind".into(), v);
        }
    }
}

/// Seeds the v3 appearance section from the v2 legacy fields (`appearance.theme_mode`,
/// `appearance.animations_enabled`, `performance.mode`, `dock.corner_radius`) so an upgraded
/// file keeps the look the user had.
fn migrate_glass_from_legacy(value: &mut Value) {
    let Some(root) = value.as_object_mut() else {
        return;
    };
    let theme = root
        .get("appearance")
        .and_then(|a| a.get("theme_mode"))
        .and_then(Value::as_str)
        .unwrap_or("system");
    let animations = root
        .get("appearance")
        .and_then(|a| a.get("animations_enabled"))
        .and_then(Value::as_bool);
    let performance = root
        .get("performance")
        .and_then(|p| p.get("mode"))
        .and_then(Value::as_str)
        .unwrap_or("balanced");
    let corner_radius = root
        .get("dock")
        .and_then(|d| d.get("corner_radius"))
        .and_then(Value::as_u64);

    let mut glass = GlassConfig::default();
    glass.mode = match theme {
        "light" => AppearanceMode::Light,
        "dark" => AppearanceMode::Dark,
        _ => AppearanceMode::Auto,
    };
    glass.performance = match performance {
        // v2 called the cheap mode `power_saver`.
        "power_saver" | "performance" => PerformanceMode::Performance,
        "quality" => PerformanceMode::Quality,
        _ => PerformanceMode::Balanced,
    };
    if let Some(radius) = corner_radius {
        glass.corner_radius = radius as f32;
    }
    glass.sanitize();
    let mut animation = AnimationConfig::default();
    if let Some(enabled) = animations {
        animation.enabled = enabled;
    }

    let appearance = root
        .entry("appearance".to_string())
        .or_insert_with(|| Value::Object(Default::default()));
    if let Some(obj) = appearance.as_object_mut() {
        obj.entry("glass".to_string())
            .or_insert_with(|| serde_json::to_value(&glass).unwrap_or(Value::Null));
        obj.entry("animation".to_string())
            .or_insert_with(|| serde_json::to_value(&animation).unwrap_or(Value::Null));
    }
}

/// Result of [`migrate`].
#[derive(Debug)]
pub struct Migration {
    pub value: Value,
    /// Schema version found in the file (0 when absent).
    pub from_version: u32,
}

/// Upgrades a parsed JSON document to [`SCHEMA_VERSION`] in place.
///
/// Add one `match` arm per historical version when the schema changes. Documents *newer* than
/// this build are returned untouched; the caller decides how to treat them.
pub fn migrate(mut value: Value) -> Migration {
    let from_version = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .map_or(0, |v| v.min(u32::MAX as u64) as u32);
    let mut version = from_version;
    while version < SCHEMA_VERSION {
        match version {
            // v0 -> v1: files written before versioning existed have the same structure.
            0 => {}
            // v1 -> v2: dock items gained `kind`, `icon` and `metadata`; the dock gained layout,
            // lock, monitor and auto-hide settings. All have serde defaults, only `kind` needs
            // inferring from the existing target paths.
            1 => infer_item_kinds(&mut value),
            // v2 -> v3: Liquid Glass + animation configuration. Every new field has a serde
            // default, so the migration only has to carry the legacy mirrors over.
            2 => migrate_glass_from_legacy(&mut value),
            // v3 -> v4 (Agent 04): profiles, recent applications, quick search, folder stacks and
            // tray options. Every new field has a serde default, so nothing needs rewriting: the
            // existing live configuration simply becomes the "Default" profile.
            3 => {}
            _ => break,
        }
        version += 1;
    }
    if from_version < SCHEMA_VERSION
        && let Some(obj) = value.as_object_mut()
    {
        obj.insert("schema_version".into(), Value::from(SCHEMA_VERSION));
    }
    Migration {
        value,
        from_version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let cfg = Config::default();
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn empty_object_yields_defaults() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn unknown_enum_value_falls_back_without_losing_other_fields() {
        let cfg: Config = serde_json::from_str(
            r#"{"dock":{"orientation":"diagonal","icon_size":64},"general":{"launch_at_startup":true}}"#,
        )
        .unwrap();
        // The whole `dock` section survived: only the bad field was defaulted.
        assert_eq!(cfg.dock.orientation, Orientation::Horizontal);
        assert_eq!(cfg.dock.icon_size, 64);
        assert!(cfg.general.launch_at_startup);
    }

    #[test]
    fn wrong_section_type_resets_only_that_section() {
        let cfg: Config =
            serde_json::from_str(r#"{"dock":"oops","appearance":{"theme_mode":"dark"}}"#).unwrap();
        assert_eq!(cfg.dock, DockSettings::default());
        assert_eq!(cfg.appearance.theme_mode, ThemeMode::Dark);
    }

    #[test]
    fn malformed_items_are_dropped_individually() {
        let cfg: Config = serde_json::from_str(
            r#"{"items":[{"id":1,"label":"A","target":"C:\\a.exe"},{"id":"bad"},{"id":2,"label":"B","target":"C:\\b.exe","arguments":"-x"}]}"#,
        )
        .unwrap();
        assert_eq!(cfg.items.len(), 2);
        assert_eq!(cfg.items[1].arguments.as_deref(), Some("-x"));
    }

    #[test]
    fn unknown_top_level_keys_are_preserved() {
        let cfg: Config = serde_json::from_str(r#"{"future_feature":{"a":1}}"#).unwrap();
        let out = serde_json::to_value(&cfg).unwrap();
        assert_eq!(out["future_feature"]["a"], 1);
    }

    #[test]
    fn sanitize_clamps_and_dedupes() {
        let mut cfg = Config::default();
        cfg.dock.icon_size = 4000;
        cfg.dock.custom_origin = Some(ScreenPoint {
            x: f32::NAN,
            y: 0.0,
        });
        let a = cfg.add_item("A".into(), PathBuf::from("C:/a.exe"));
        cfg.items.push(DockItem::new(
            a,
            "dup",
            PathBuf::from("C:/b.exe"),
            ItemKind::Application,
        ));
        cfg.sanitize();
        assert_eq!(cfg.dock.icon_size, MAX_ICON_SIZE);
        assert!(cfg.dock.custom_origin.is_none());
        assert_ne!(cfg.items[0].id, cfg.items[1].id);
        cfg.dock.icon_size = 1;
        cfg.sanitize();
        assert_eq!(cfg.dock.icon_size, MIN_ICON_SIZE);
    }

    #[test]
    fn add_and_remove_items() {
        let mut cfg = Config::default();
        let id = cfg.add_item("X".into(), PathBuf::from("C:/x.exe"));
        assert!(cfg.remove_item(id));
        assert!(!cfg.remove_item(id));
    }

    #[test]
    fn migrate_stamps_unversioned_documents() {
        let m = migrate(serde_json::json!({"dock": {}}));
        assert_eq!(m.from_version, 0);
        assert_eq!(m.value["schema_version"], SCHEMA_VERSION);
    }

    #[test]
    fn migrate_leaves_newer_documents_alone() {
        let m = migrate(serde_json::json!({"schema_version": 99}));
        assert_eq!(m.from_version, 99);
        assert_eq!(m.value["schema_version"], 99);
    }

    fn labels(cfg: &Config) -> Vec<&str> {
        cfg.items.iter().map(|i| i.label.as_str()).collect()
    }

    fn sample(n: usize) -> (Config, Vec<u64>) {
        let mut cfg = Config::default();
        let ids = (0..n)
            .map(|i| {
                cfg.add_item(
                    ["A", "B", "C", "D"][i].into(),
                    PathBuf::from(format!("C:/{i}.exe")),
                )
            })
            .collect();
        (cfg, ids)
    }

    #[test]
    fn move_item_uses_pre_move_gap_indices() {
        let (mut cfg, ids) = sample(4);
        // Drag A into the gap between C and D (gap 3 in the original list).
        assert!(cfg.move_item(ids[0], 3));
        assert_eq!(labels(&cfg), ["B", "C", "A", "D"]);
        // Drag D to the very front.
        assert!(cfg.move_item(ids[3], 0));
        assert_eq!(labels(&cfg), ["D", "B", "C", "A"]);
        // Drag D to the very end.
        assert!(cfg.move_item(ids[3], 99));
        assert_eq!(labels(&cfg), ["B", "C", "A", "D"]);
    }

    #[test]
    fn move_item_to_its_own_position_is_a_no_op() {
        let (mut cfg, ids) = sample(3);
        assert!(!cfg.move_item(ids[1], 1), "gap before itself");
        assert!(!cfg.move_item(ids[1], 2), "gap after itself");
        assert!(!cfg.move_item(12345, 0), "unknown id");
        assert_eq!(labels(&cfg), ["A", "B", "C"]);
    }

    #[test]
    fn insert_at_gap_assigns_unique_ids_and_clamps() {
        let (mut cfg, ids) = sample(2);
        let id = cfg.insert_item_at(1, DockItem::new(0, "X", "C:/x.exe", ItemKind::Application));
        assert!(!ids.contains(&id));
        assert_eq!(labels(&cfg), ["A", "X", "B"]);
        cfg.insert_item_at(
            100,
            DockItem::new(0, "Y", "C:/y.exe", ItemKind::Application),
        );
        assert_eq!(labels(&cfg), ["A", "X", "B", "Y"]);
    }

    #[test]
    fn rename_trims_truncates_and_rejects_empty() {
        let (mut cfg, ids) = sample(1);
        assert!(!cfg.rename_item(ids[0], "   "));
        assert!(cfg.rename_item(ids[0], "  Editor  "));
        assert_eq!(cfg.items[0].label, "Editor");
        assert!(!cfg.rename_item(ids[0], "Editor"), "unchanged");
        assert!(cfg.rename_item(ids[0], &"x".repeat(500)));
        assert_eq!(cfg.items[0].label.chars().count(), MAX_LABEL_CHARS);
    }

    #[test]
    fn v1_documents_migrate_with_inferred_kinds_and_new_defaults() {
        let v1 = serde_json::json!({
            "schema_version": 1,
            "dock": {"position": "left", "icon_size": 64, "custom_origin": {"x": 5.0, "y": 6.0}},
            "items": [
                {"id": 1, "label": "Edit", "target": "C:/Apps/edit.exe"},
                {"id": 2, "label": "Link", "target": "C:/Users/me/x.LNK", "arguments": "-a"},
                {"id": 3, "label": "Docs", "target": "C:/Users/me/Documents"}
            ]
        });
        let m = migrate(v1);
        assert_eq!(m.from_version, 1);
        let cfg: Config = serde_json::from_value(m.value).unwrap();
        assert_eq!(cfg.schema_version, SCHEMA_VERSION);
        assert_eq!(cfg.dock.position, DockPosition::Left);
        assert_eq!(cfg.dock.icon_size, 64);
        assert_eq!(cfg.dock.spacing, DEFAULT_SPACING);
        assert!(!cfg.dock.locked);
        assert_eq!(cfg.dock.monitor, None);
        let kinds: Vec<_> = cfg.items.iter().map(|i| i.kind).collect();
        assert_eq!(
            kinds,
            [ItemKind::Application, ItemKind::Shortcut, ItemKind::Folder]
        );
        assert_eq!(cfg.items[1].arguments.as_deref(), Some("-a"));
    }

    #[test]
    fn new_dock_fields_round_trip_and_are_clamped() {
        let mut cfg = Config::default();
        cfg.dock.locked = true;
        cfg.dock.monitor = Some(r"\\.\DISPLAY2".into());
        cfg.dock.spacing = 500;
        cfg.dock.reveal_sensitivity = 0;
        cfg.items
            .push(DockItem::new(1, "A", "C:/a.exe", ItemKind::Application));
        cfg.items[0].icon = Some("C:/icons/a.png".into());
        cfg.items[0].metadata.insert("note".into(), "x".into());
        cfg.sanitize();
        assert_eq!(cfg.dock.spacing, SPACING_RANGE.1);
        assert_eq!(cfg.dock.reveal_sensitivity, SENSITIVITY_RANGE.0);
        let json = serde_json::to_string(&cfg).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back, cfg);
    }
}
