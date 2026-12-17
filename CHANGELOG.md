# Changelog

## 0.2.0 - Agent 04 (final integration)

### Added
- **Profiles** (`config::profiles`): create (empty or Development / Gaming / Productivity / Design
  templates), rename, duplicate, delete, switch. Each profile owns applications, dock layout,
  appearance (glass, icons, animations) and performance mode. The dock lock and the chosen monitor
  stay global. Switching from Settings and from the tray menu.
- **Folder stacks** (`application::folder_stack`, `ui::popup::StackPopup`): folders on the dock open
  a grid/list popup; open files, navigate into folders, "Open in Explorer"; Esc / outside click
  closes; cached and bounded listings. "Add folder..." button in Settings.
- **Quick Search** (`application::search`, `ui::popup::SearchView`): global shortcut (4 presets,
  default `Ctrl+Alt+Space`), ranked search over dock items, recents and Start-menu shortcuts,
  keyboard navigation.
- **Recent applications**: opt-in, limit 1-12, clear history; tray submenu and search suggestions.
- **Quick actions in the tray**: Lock/Unlock, Quick Search, Profile submenu, Recent submenu;
  configurable double-click action.
- **Tray-only mode**, **Minimal background activity**, **Reset settings** (two-click confirm),
  read-only Language row.
- `--remove-startup` command-line flag for uninstallers; Inno Setup script and PowerShell
  packaging script; `config-examples/settings.example.json`.
- `settings.json.bak` one-generation backup used automatically when the main file is corrupt.
- Duplicate launch requests for the same dock item within 700 ms are ignored.

### Changed
- Settings schema 3 -> 4 (adds `general.tray_only`, `general.tray_double_click`,
  `general.minimal_background`, `recent`, `search`, `stacks`, `profiles`). Existing configurations
  migrate with no data loss; the current dock becomes the "Default" profile.
- Settings window sections reordered (General, Dock, Behavior, Appearance, Icons, Animations,
  Performance, Launcher, Profiles, Applications, About).
- Version 0.1.0 -> 0.2.0.

### Verification
- 222 unit tests pass on the Linux host (188 before this release; 34 added).
- Windows-only code added in this release is **not compiled** (see HANDOFF.md).

## 0.1.0 - Agents 01-03
Dock core, tray, startup, portable mode, icons, drag & drop, auto-hide, multi-monitor, Liquid Glass
engine, animation engine, magnification. See HANDOFF.md appendices.
