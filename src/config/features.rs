//! Settings for the Agent 04 features: recent applications, quick search, folder stacks and the
//! tray double-click action. Kept in their own module so `settings.rs` stays readable.
//!
//! Every struct has serde defaults and a `sanitize` that repairs out-of-range values, so a
//! hand-edited or older `settings.json` can never produce an invalid state.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::utils::hotkey::Hotkey;

/// What a double-click on the tray icon does.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrayAction {
    /// Show the dock when hidden, hide it when visible.
    #[default]
    ToggleDock,
    OpenSettings,
    QuickSearch,
}

impl TrayAction {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::ToggleDock, "Toggle dock"),
        (Self::OpenSettings, "Settings"),
        (Self::QuickSearch, "Quick Search"),
    ];
}

/// Presentation of a folder-stack popup.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StackView {
    #[default]
    Grid,
    List,
}

impl StackView {
    pub const ALL: [(Self, &'static str); 2] = [(Self::Grid, "Grid"), (Self::List, "List")];
}

/// One remembered launch.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RecentEntry {
    pub label: String,
    pub target: PathBuf,
}

/// Smallest and largest number of remembered launches.
pub const RECENT_LIMIT_RANGE: (u8, u8) = (1, 12);

/// Recently launched applications (opt-in, off by default).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct RecentSettings {
    pub enabled: bool,
    pub limit: u8,
    /// Newest first.
    pub entries: Vec<RecentEntry>,
}

impl Default for RecentSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            limit: 6,
            entries: Vec::new(),
        }
    }
}

impl RecentSettings {
    /// Remembers a launch (newest first, no duplicates). Returns `true` when the list changed.
    /// Does nothing while the feature is disabled, so no history accumulates behind the user's back.
    pub fn record(&mut self, label: &str, target: &std::path::Path) -> bool {
        if !self.enabled || target.as_os_str().is_empty() {
            return false;
        }
        let key = target.to_string_lossy().to_lowercase();
        let same = |e: &RecentEntry| e.target.to_string_lossy().to_lowercase() == key;
        if self.entries.first().is_some_and(same) {
            return false;
        }
        self.entries.retain(|e| !same(e));
        self.entries.insert(
            0,
            RecentEntry {
                label: label.to_owned(),
                target: target.to_path_buf(),
            },
        );
        self.entries.truncate(usize::from(self.limit));
        true
    }

    /// Forgets the whole history.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn sanitize(&mut self) {
        self.limit = self.limit.clamp(RECENT_LIMIT_RANGE.0, RECENT_LIMIT_RANGE.1);
        self.entries.retain(|e| !e.target.as_os_str().is_empty());
        self.entries.truncate(usize::from(self.limit));
    }
}

/// Shortcuts offered in the settings window (all verified to parse by a unit test).
pub const SHORTCUT_PRESETS: [&str; 4] = [
    "Ctrl+Alt+Space",
    "Ctrl+Shift+Space",
    "Alt+Space",
    "Ctrl+Alt+G",
];
pub const DEFAULT_SHORTCUT: &str = SHORTCUT_PRESETS[0];

/// Quick-search launcher.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct SearchSettings {
    pub enabled: bool,
    /// Global shortcut, e.g. `Ctrl+Alt+Space` (see [`Hotkey::parse`]).
    pub shortcut: String,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            shortcut: DEFAULT_SHORTCUT.to_owned(),
        }
    }
}

impl SearchSettings {
    /// The parsed shortcut, or `None` when search is disabled.
    pub fn hotkey(&self) -> Option<Hotkey> {
        if self.enabled {
            Hotkey::parse(&self.shortcut)
        } else {
            None
        }
    }

    pub fn sanitize(&mut self) {
        match Hotkey::parse(&self.shortcut) {
            Some(h) => self.shortcut = h.canonical(),
            None => self.shortcut = DEFAULT_SHORTCUT.to_owned(),
        }
    }
}

pub const STACK_ENTRIES_RANGE: (u16, u16) = (20, 500);

/// Folder-stack popup behaviour.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct StackSettings {
    pub view: StackView,
    pub show_hidden: bool,
    /// Entries shown at most; larger folders are truncated (and say so).
    pub max_entries: u16,
}

impl Default for StackSettings {
    fn default() -> Self {
        Self {
            view: StackView::Grid,
            show_hidden: false,
            max_entries: 120,
        }
    }
}

impl StackSettings {
    pub fn sanitize(&mut self) {
        self.max_entries = self
            .max_entries
            .clamp(STACK_ENTRIES_RANGE.0, STACK_ENTRIES_RANGE.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn recent_is_opt_in() {
        let mut r = RecentSettings::default();
        assert!(!r.record("Notepad", Path::new(r"C:\n.exe")));
        assert!(r.entries.is_empty());
    }

    #[test]
    fn recent_dedupes_orders_and_limits() {
        let mut r = RecentSettings {
            enabled: true,
            limit: 3,
            entries: vec![],
        };
        for n in ["a", "b", "c", "d"] {
            assert!(r.record(n, Path::new(&format!(r"C:\{n}.exe"))));
        }
        let labels: Vec<_> = r.entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["d", "c", "b"]);
        // Re-launching moves the entry to the front (case-insensitively), never duplicates.
        assert!(r.record("B", Path::new(r"C:\B.EXE")));
        assert_eq!(r.entries[0].label, "B");
        assert_eq!(r.entries.len(), 3);
        // Launching the newest entry again is a no-op (no needless disk write).
        assert!(!r.record("B", Path::new(r"C:\b.exe")));
        r.clear();
        assert!(r.entries.is_empty());
    }

    #[test]
    fn recent_sanitize_shrinks_to_new_limit() {
        let mut r = RecentSettings {
            enabled: true,
            limit: 99,
            entries: (0..20)
                .map(|i| RecentEntry {
                    label: i.to_string(),
                    target: PathBuf::from(format!("C:\\{i}.exe")),
                })
                .collect(),
        };
        r.sanitize();
        assert_eq!(r.limit, 12);
        assert_eq!(r.entries.len(), 12);
        r.limit = 2;
        r.sanitize();
        assert_eq!(r.entries.len(), 2);
    }

    #[test]
    fn every_preset_shortcut_parses() {
        for p in SHORTCUT_PRESETS {
            assert!(Hotkey::parse(p).is_some(), "{p}");
        }
    }

    #[test]
    fn invalid_shortcut_falls_back_to_default() {
        let mut s = SearchSettings {
            enabled: true,
            shortcut: "banana".into(),
        };
        s.sanitize();
        assert_eq!(s.shortcut, DEFAULT_SHORTCUT);
        s.enabled = false;
        assert!(s.hotkey().is_none());
    }

    #[test]
    fn stack_limits_are_clamped() {
        let mut s = StackSettings {
            max_entries: 5000,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.max_entries, 500);
    }
}
