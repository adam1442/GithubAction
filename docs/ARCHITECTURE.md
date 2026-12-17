# GlassDock architecture (Agent 02 update)

## Layers

```
            +-------------------------- pure core (all hosts, unit-tested) --------------------------+
            | config/settings (schema v2)   application/item (validate, draft, health)               |
            | dock/layout (DockLayout)      dock/monitor (selection, per-monitor placement)           |
            | dock/behavior (AutoHide FSM)  services/icon_cache (keys, disk cache, sources, LRU)      |
            | platform/png                  application/launcher + shortcut                           |
            +--------------------------------------------------------------------------------------+
                         ^ traits: LaunchBackend, IconExtractor
            +------------------------- Windows only ------------------------------------------------+
            | platform/windows: window, tray, process, startup, dialog, monitor, icons, menu          |
            | app.rs  AppModel (single owner of state)      ui/: DockView, SettingsView, IconService  |
            +--------------------------------------------------------------------------------------+
```

Policy lives in the core and is tested with mocks; the Windows layer only performs the OS calls.

## Layout model

`DockMetrics { icon, spacing, padding, margin, corner_radius, grip }` + `Orientation` + tile count ->
`DockLayout { window, panel, grip, slots[] }` (logical px, window-relative). The same value is used for

1. sizing the window (content-aware: adding/removing an item changes the size by exactly one slot step),
2. rendering (every tile is absolutely positioned from `slots[i]`),
3. drop hit-testing (`gap_index`, `gap_marker`), so marker, drop target and rendering cannot disagree.

Placement: `place_on_monitor(monitor, size, position, floating_offset, margin)` converts logical size/margin with the
**monitor's** scale and clamps into its work area. Persisted floating positions are logical offsets from the work-area origin.

## Auto-hide (no polling)

```
pointer enters/leaves window or strip --on_hover--> AppModel::pointer_over_dock
file/item drag moves over the dock    --on_drag_move--> AppModel::drag_activity (one-shot idle timer ends it)
                                           |
                              AutoHide::{pointer, suspend, timer_fired, configure, force_reveal}
                                           |  Step::{Reveal, Hide, ArmTimer, CancelTimer}
                              AppModel::run_step -> relayout_dock -> SetWindowPos (deferred)
```

* Collapsed = the window is resized to a thin strip (`hidden_strip`, 3-12 px) flush with the work-area edge. The strip receives
  hover / drag-over events from Windows, the view draws nothing, and nothing outside the strip is covered (Taskbar stays clickable).
* The hide timer is generation-counted; stale timers are harmless. Menus and drags suspend hiding.
* Disabling auto-hide always reveals the dock; the tray's *Show Dock* force-reveals.

## Drag & drop

Windows -> GPUI's `IDropTarget` (CF_HDROP) -> `FileDropEvent` -> GPUI synthesises mouse events and an `ExternalPaths` active drag ->
`DockView::{external_drag_move, external_drop}`.

* Drag over: `quick_class` (extension only, no I/O) decides valid/invalid; marker position from `DockLayout::gap_index`.
* Drop: `AppModel::handle_drop` -> background `triage` (`validate_path`, `.lnk` resolution via `LaunchBackend`) -> `finish_add`
  inserts accepted drafts at the gap, reports rejected paths with one summary balloon.
* GPUI offers no native "drag left" notification for the dock; render checks `cx.has_active_drag()` so feedback disappears on leave.

## Icons

`DockItem` -> `icon_source_for` (custom icon > `.lnk` icon location > `.lnk` target > the file itself) -> `IconKey{path,index,px}`
(`px` bucketed by `bucket_px(icon_size, monitor_scale)`) -> `load_png`: disk cache (name = FNV-1a of path+index+px+size+mtime)
-> `IconExtractor` (`PrivateExtractIconsW` for exe/dll/ico, `SHGetImageList` otherwise) -> PNG (`platform::png`) -> `gpui::Image`.
`AppModel::ensure_icons` spawns each distinct key once on the background executor; rendering only reads `IconService`.

## Threading and re-entrancy

Unchanged from Agent 01 (Appendix A of HANDOFF.md). Additions: the native item menu and the Yes/No confirmation run nested message
loops, so they are called from plain foreground tasks (never inside `Entity::update`); `SetWindowPos` goes through `apply_rect`
(deferred task) and is re-asserted once after 120 ms for DPI-changing moves.

## Settings schema v2

`schema_version = 2`. New in `dock`: `spacing`, `padding`, `margin`, `corner_radius`, `locked`, `monitor`, `auto_hide_delay_ms`,
`reveal_sensitivity` (all with defaults). `items[]`: `kind`, `icon`, `metadata`. v1 -> v2 migration infers `kind` from the path.
Unknown keys are preserved; a newer schema is never overwritten silently (Agent 01 behaviour).
