//! Dock profiles.
//!
//! A profile bundles the four things that define how a dock *looks and what it holds*:
//! the application list, the layout ([`DockSettings`]), the appearance (glass, icons,
//! animations) and the performance mode.
//!
//! # Storage model
//!
//! The **live configuration is always the active profile**: `Config::{items, dock, appearance,
//! performance}` are what the dock renders and what the settings window edits, so none of the
//! existing code needed to learn about profiles. [`Config::profiles`] stores
//! * the profile list (id + name), and
//! * a [`ProfileData`] snapshot for every profile that is **not** active (the active entry holds
//!   `None`, so nothing is stored twice and the two can never disagree).
//!
//! Switching profiles = snapshot the live state into the outgoing entry, then load the incoming
//! snapshot into the live fields. Global preferences (general settings, search, recent history,
//! stack presentation, dock *lock* and *monitor*) are deliberately not part of a profile.

use serde::{Deserialize, Serialize};

use super::settings::{
    AppearanceSettings, Config, DockItem, DockPosition, DockSettings, Orientation,
    PerformanceSettings,
};
use crate::appearance::{AnimationQuality, BlurQuality, PerformanceMode, Preset};

/// Most profiles a user can create.
pub const MAX_PROFILES: usize = 12;
/// Longest profile name (characters).
pub const MAX_PROFILE_NAME: usize = 24;

/// Why a profile operation was refused. The `Display` text is shown to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    #[error("Enter a profile name.")]
    EmptyName,
    #[error("A profile with that name already exists.")]
    DuplicateName,
    #[error("You can have at most {MAX_PROFILES} profiles.")]
    TooMany,
    #[error("The last remaining profile cannot be deleted.")]
    LastProfile,
    #[error("That profile no longer exists.")]
    NotFound,
}

/// Everything a profile owns.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ProfileData {
    pub items: Vec<DockItem>,
    pub dock: DockSettings,
    pub appearance: AppearanceSettings,
    pub performance: PerformanceSettings,
}

/// One entry of the profile list.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: u32,
    pub name: String,
    /// `None` for the active profile (its data is the live configuration).
    #[serde(default)]
    pub data: Option<ProfileData>,
}

/// The profile list plus the active selection.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ProfileSet {
    pub active: u32,
    pub next_id: u32,
    pub list: Vec<Profile>,
}

impl Default for ProfileSet {
    fn default() -> Self {
        Self {
            active: 1,
            next_id: 2,
            list: vec![Profile {
                id: 1,
                name: "Default".into(),
                data: None,
            }],
        }
    }
}

/// Starting points offered when creating a profile. Each one only differs from a blank profile
/// in layout/appearance/animation choices; none of them adds applications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileTemplate {
    Blank,
    Development,
    Gaming,
    Productivity,
    Design,
}

impl ProfileTemplate {
    pub const ALL: [Self; 5] = [
        Self::Blank,
        Self::Development,
        Self::Gaming,
        Self::Productivity,
        Self::Design,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Blank => "New profile",
            Self::Development => "Development",
            Self::Gaming => "Gaming",
            Self::Productivity => "Productivity",
            Self::Design => "Design",
        }
    }

    /// Builds the template's data (empty application list).
    pub fn build(self) -> ProfileData {
        let mut d = ProfileData::default();
        let (dock, app) = (&mut d.dock, &mut d.appearance);
        match self {
            Self::Blank => {}
            Self::Development => {
                dock.icon_size = 40;
                dock.spacing = 6;
                app.glass.apply_preset(Preset::DarkGlass);
                app.animation.duration_ms = 160;
            }
            Self::Gaming => {
                // Cheapest rendering and an out-of-the-way dock.
                dock.auto_hide = true;
                dock.icon_size = 44;
                app.glass.apply_preset(Preset::SolidPerformance);
                app.glass.performance = PerformanceMode::Performance;
                app.glass.blur_quality = BlurQuality::Low;
                app.glass.animation_quality = AnimationQuality::Reduced;
                app.icon.magnification = false;
                d.performance.mode = PerformanceMode::Performance;
            }
            Self::Productivity => {
                dock.position = DockPosition::Left;
                dock.orientation = Orientation::Vertical;
                dock.icon_size = 44;
                app.glass.apply_preset(Preset::FrostedGlass);
            }
            Self::Design => {
                dock.icon_size = 56;
                dock.spacing = 10;
                app.glass.apply_preset(Preset::ClearGlass);
                app.glass.performance = PerformanceMode::Quality;
                app.glass.animation_quality = AnimationQuality::Full;
                app.icon.max_scale = 1.9;
                d.performance.mode = PerformanceMode::Quality;
            }
        }
        d
    }
}

/// Trims, collapses whitespace and limits the length of a profile name.
pub fn clean_name(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_PROFILE_NAME)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl ProfileSet {
    pub fn active_profile(&self) -> &Profile {
        self.list
            .iter()
            .find(|p| p.id == self.active)
            .unwrap_or(&self.list[0])
    }

    pub fn find(&self, id: u32) -> Option<&Profile> {
        self.list.iter().find(|p| p.id == id)
    }

    fn name_taken(&self, name: &str, except: Option<u32>) -> bool {
        self.list
            .iter()
            .any(|p| Some(p.id) != except && p.name.eq_ignore_ascii_case(name))
    }

    /// Returns `base` or `base 2`, `base 3`, ... whichever is free (and fits the length limit).
    fn unique_name(&self, base: &str, except: Option<u32>) -> String {
        if !self.name_taken(base, except) {
            return base.to_owned();
        }
        for n in 2.. {
            let suffix = format!(" {n}");
            let keep = MAX_PROFILE_NAME.saturating_sub(suffix.chars().count());
            let candidate = format!("{}{suffix}", base.chars().take(keep).collect::<String>());
            if !self.name_taken(&candidate, except) {
                return candidate;
            }
        }
        unreachable!("an unused suffix always exists")
    }

    /// Repairs every invariant: non-empty list, unique ids and names, valid active id, snapshots
    /// only on inactive profiles, sane `next_id`.
    pub fn sanitize(&mut self) {
        if self.list.is_empty() {
            *self = Self::default();
            return;
        }
        self.list.truncate(MAX_PROFILES);
        let mut seen = std::collections::BTreeSet::new();
        let mut next = self.list.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        for p in &mut self.list {
            if p.id == 0 || !seen.insert(p.id) {
                p.id = next;
                seen.insert(p.id);
                next += 1;
            }
        }
        if !self.list.iter().any(|p| p.id == self.active) {
            self.active = self.list[0].id;
        }
        self.next_id = self.next_id.max(next);
        // Names: clean, non-empty, unique (case-insensitive).
        for i in 0..self.list.len() {
            let mut name = clean_name(&self.list[i].name);
            if name.is_empty() {
                name = format!("Profile {}", self.list[i].id);
            }
            let id = self.list[i].id;
            let taken = self.list[..i]
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&name));
            if taken {
                let earlier = ProfileSet {
                    active: 0,
                    next_id: 0,
                    list: self.list[..i].to_vec(),
                };
                name = earlier.unique_name(&name, Some(id));
            }
            self.list[i].name = name;
        }
        let active = self.active;
        for p in &mut self.list {
            if p.id == active {
                p.data = None;
            } else if p.data.is_none() {
                p.data = Some(ProfileData::default());
            }
        }
    }
}

impl Config {
    /// Snapshot of the live profile-owned state.
    pub fn capture_profile(&self) -> ProfileData {
        ProfileData {
            items: self.items.clone(),
            dock: self.dock.clone(),
            appearance: self.appearance.clone(),
            performance: self.performance.clone(),
        }
    }

    /// Replaces the live profile-owned state. The dock lock and the chosen monitor are global
    /// preferences and survive the swap.
    fn load_profile(&mut self, data: ProfileData) {
        let (locked, monitor) = (self.dock.locked, self.dock.monitor.clone());
        self.items = data.items;
        self.dock = data.dock;
        self.dock.locked = locked;
        self.dock.monitor = monitor;
        self.appearance = data.appearance;
        self.performance = data.performance;
        // Free-floating position belongs to the profile's own layout; keep what it stored.
    }

    /// Name of the active profile.
    pub fn active_profile_name(&self) -> &str {
        &self.profiles.active_profile().name
    }

    /// Makes `id` the active profile. Returns `false` when it does not exist or is already active.
    pub fn switch_profile(&mut self, id: u32) -> bool {
        if id == self.profiles.active || self.profiles.find(id).is_none() {
            return false;
        }
        let live = self.capture_profile();
        let outgoing = self.profiles.active;
        let incoming = self
            .profiles
            .list
            .iter_mut()
            .find(|p| p.id == id)
            .and_then(|p| p.data.take())
            .unwrap_or_default();
        if let Some(p) = self.profiles.list.iter_mut().find(|p| p.id == outgoing) {
            p.data = Some(live);
        }
        self.profiles.active = id;
        self.load_profile(incoming);
        self.sanitize();
        true
    }

    /// Switches to the next profile in list order (wrapping). Used by tray/shortcuts.
    pub fn next_profile_id(&self) -> u32 {
        let list = &self.profiles.list;
        let pos = list
            .iter()
            .position(|p| p.id == self.profiles.active)
            .unwrap_or(0);
        list[(pos + 1) % list.len()].id
    }

    /// Creates a profile from a template and returns its id. Does not switch to it.
    pub fn create_profile(
        &mut self,
        name: &str,
        template: ProfileTemplate,
    ) -> Result<u32, ProfileError> {
        self.add_profile(name, template.build())
    }

    fn add_profile(&mut self, name: &str, data: ProfileData) -> Result<u32, ProfileError> {
        let name = clean_name(name);
        if name.is_empty() {
            return Err(ProfileError::EmptyName);
        }
        if self.profiles.list.len() >= MAX_PROFILES {
            return Err(ProfileError::TooMany);
        }
        if self.profiles.name_taken(&name, None) {
            return Err(ProfileError::DuplicateName);
        }
        let id = self.profiles.next_id.max(1);
        self.profiles.next_id = id + 1;
        self.profiles.list.push(Profile {
            id,
            name,
            data: Some(data),
        });
        Ok(id)
    }

    /// Creates a template profile with an automatically chosen free name ("Gaming", "Gaming 2"...).
    pub fn create_profile_auto(&mut self, template: ProfileTemplate) -> Result<u32, ProfileError> {
        let name = self.profiles.unique_name(template.name(), None);
        self.create_profile(&name, template)
    }

    pub fn rename_profile(&mut self, id: u32, name: &str) -> Result<(), ProfileError> {
        let name = clean_name(name);
        if name.is_empty() {
            return Err(ProfileError::EmptyName);
        }
        if self.profiles.name_taken(&name, Some(id)) {
            return Err(ProfileError::DuplicateName);
        }
        let p = self
            .profiles
            .list
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(ProfileError::NotFound)?;
        p.name = name;
        Ok(())
    }

    /// Copies a profile (applications included) under a free name ("<name> copy", ...).
    pub fn duplicate_profile(&mut self, id: u32) -> Result<u32, ProfileError> {
        let source = self.profiles.find(id).ok_or(ProfileError::NotFound)?;
        let base = clean_name(&format!("{} copy", source.name));
        let data = if id == self.profiles.active {
            self.capture_profile()
        } else {
            source.data.clone().unwrap_or_default()
        };
        let name = self.profiles.unique_name(&base, None);
        self.add_profile(&name, data)
    }

    /// Deletes a profile. Deleting the active one activates its neighbour.
    pub fn delete_profile(&mut self, id: u32) -> Result<(), ProfileError> {
        if self.profiles.find(id).is_none() {
            return Err(ProfileError::NotFound);
        }
        if self.profiles.list.len() <= 1 {
            return Err(ProfileError::LastProfile);
        }
        if id == self.profiles.active {
            let pos = self
                .profiles
                .list
                .iter()
                .position(|p| p.id == id)
                .unwrap_or(0);
            let neighbour = if pos == 0 { 1 } else { pos - 1 };
            let target = self.profiles.list[neighbour].id;
            self.switch_profile(target);
        }
        self.profiles.list.retain(|p| p.id != id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cfg_with_items(names: &[&str]) -> Config {
        let mut c = Config::default();
        for n in names {
            c.add_item((*n).into(), PathBuf::from(format!(r"C:\{n}.exe")));
        }
        c
    }

    #[test]
    fn default_has_one_active_profile() {
        let c = Config::default();
        assert_eq!(c.profiles.list.len(), 1);
        assert_eq!(c.active_profile_name(), "Default");
        assert!(c.profiles.list[0].data.is_none());
    }

    #[test]
    fn profiles_keep_independent_state() {
        let mut c = cfg_with_items(&["a", "b"]);
        c.dock.icon_size = 60;
        let dev = c
            .create_profile("Dev", ProfileTemplate::Development)
            .unwrap();
        assert!(c.switch_profile(dev));
        assert!(c.items.is_empty(), "a new profile starts with no apps");
        assert_eq!(c.dock.icon_size, 40, "template layout applied");
        c.add_item("code".into(), PathBuf::from(r"C:\code.exe"));
        c.appearance.glass.opacity = 0.5;
        // Back to Default: its apps/layout are intact and Dev's edits did not leak.
        assert!(c.switch_profile(1));
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.dock.icon_size, 60);
        assert_ne!(c.appearance.glass.opacity, 0.5);
        // And Dev kept its own edits.
        assert!(c.switch_profile(dev));
        assert_eq!(c.items.len(), 1);
        assert_eq!(c.appearance.glass.opacity, 0.5);
    }

    #[test]
    fn lock_and_monitor_are_global() {
        let mut c = Config::default();
        c.dock.locked = true;
        c.dock.monitor = Some(r"\\.\DISPLAY2".into());
        let id = c.create_profile_auto(ProfileTemplate::Gaming).unwrap();
        c.switch_profile(id);
        assert!(c.dock.locked);
        assert_eq!(c.dock.monitor.as_deref(), Some(r"\\.\DISPLAY2"));
        assert!(c.dock.auto_hide, "Gaming template hides the dock");
        assert_eq!(c.performance.mode, PerformanceMode::Performance);
    }

    #[test]
    fn switching_to_unknown_or_active_is_a_noop() {
        let mut c = Config::default();
        assert!(!c.switch_profile(1));
        assert!(!c.switch_profile(99));
    }

    #[test]
    fn rename_validates() {
        let mut c = Config::default();
        let b = c.create_profile("Work", ProfileTemplate::Blank).unwrap();
        assert_eq!(c.rename_profile(b, "   "), Err(ProfileError::EmptyName));
        assert_eq!(
            c.rename_profile(b, "default"),
            Err(ProfileError::DuplicateName)
        );
        assert_eq!(c.rename_profile(b, "Work"), Ok(()), "own name is allowed");
        assert_eq!(c.rename_profile(77, "x"), Err(ProfileError::NotFound));
        assert!(c.rename_profile(b, "  Deep   Work ").is_ok());
        assert_eq!(c.profiles.find(b).unwrap().name, "Deep Work");
        let long = "x".repeat(100);
        c.rename_profile(b, &long).unwrap();
        assert_eq!(
            c.profiles.find(b).unwrap().name.chars().count(),
            MAX_PROFILE_NAME
        );
    }

    #[test]
    fn duplicate_copies_apps_and_picks_a_free_name() {
        let mut c = cfg_with_items(&["a", "b", "c"]);
        let copy = c.duplicate_profile(1).unwrap();
        assert_eq!(c.profiles.find(copy).unwrap().name, "Default copy");
        let copy2 = c.duplicate_profile(1).unwrap();
        assert_eq!(c.profiles.find(copy2).unwrap().name, "Default copy 2");
        assert_eq!(c.profiles.active, 1, "duplicating does not switch");
        c.switch_profile(copy);
        assert_eq!(c.items.len(), 3);
        // Duplicating an inactive profile copies its stored data.
        let again = c.duplicate_profile(1).unwrap();
        c.switch_profile(again);
        assert_eq!(c.items.len(), 3);
    }

    #[test]
    fn delete_rules() {
        let mut c = cfg_with_items(&["a"]);
        assert_eq!(c.delete_profile(1), Err(ProfileError::LastProfile));
        let b = c.create_profile_auto(ProfileTemplate::Design).unwrap();
        c.switch_profile(b);
        // Deleting the active profile activates a neighbour and keeps its data.
        assert_eq!(c.delete_profile(b), Ok(()));
        assert_eq!(c.profiles.active, 1);
        assert_eq!(c.items.len(), 1);
        assert_eq!(c.profiles.list.len(), 1);
        assert_eq!(c.delete_profile(b), Err(ProfileError::NotFound));
    }

    #[test]
    fn limits_and_automatic_names() {
        let mut c = Config::default();
        let a = c.create_profile_auto(ProfileTemplate::Gaming).unwrap();
        let b = c.create_profile_auto(ProfileTemplate::Gaming).unwrap();
        assert_eq!(c.profiles.find(a).unwrap().name, "Gaming");
        assert_eq!(c.profiles.find(b).unwrap().name, "Gaming 2");
        while c.profiles.list.len() < MAX_PROFILES {
            c.create_profile_auto(ProfileTemplate::Blank).unwrap();
        }
        assert_eq!(
            c.create_profile_auto(ProfileTemplate::Blank),
            Err(ProfileError::TooMany)
        );
    }

    #[test]
    fn next_profile_wraps() {
        let mut c = Config::default();
        let b = c.create_profile_auto(ProfileTemplate::Design).unwrap();
        assert_eq!(c.next_profile_id(), b);
        c.switch_profile(b);
        assert_eq!(c.next_profile_id(), 1);
    }

    #[test]
    fn sanitize_repairs_a_damaged_profile_set() {
        let mut set = ProfileSet {
            active: 42,
            next_id: 0,
            list: vec![
                Profile {
                    id: 5,
                    name: " ".into(),
                    data: None,
                },
                Profile {
                    id: 5,
                    name: "Same".into(),
                    data: None,
                },
                Profile {
                    id: 6,
                    name: "same".into(),
                    data: Some(ProfileData::default()),
                },
            ],
        };
        set.sanitize();
        let ids: std::collections::BTreeSet<_> = set.list.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids.contains(&set.active));
        assert!(set.next_id > *ids.iter().max().unwrap());
        let mut names: Vec<_> = set.list.iter().map(|p| p.name.to_lowercase()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 3, "names are unique");
        assert!(set.list.iter().all(|p| !p.name.is_empty()));
        let active = set.active;
        for p in &set.list {
            assert_eq!(p.data.is_none(), p.id == active);
        }
        let mut empty = ProfileSet {
            list: vec![],
            ..ProfileSet::default()
        };
        empty.sanitize();
        assert_eq!(empty.list.len(), 1);
    }

    #[test]
    fn profiles_survive_a_json_round_trip() {
        let mut c = cfg_with_items(&["a"]);
        let id = c
            .create_profile_auto(ProfileTemplate::Productivity)
            .unwrap();
        c.switch_profile(id);
        c.add_item("b".into(), PathBuf::from(r"C:\b.exe"));
        let json = serde_json::to_string(&c).unwrap();
        let mut back: Config = serde_json::from_str(&json).unwrap();
        back.sanitize();
        assert_eq!(back.profiles, c.profiles);
        assert_eq!(back.items, c.items);
        assert_eq!(back.dock.orientation, Orientation::Vertical);
    }
}
