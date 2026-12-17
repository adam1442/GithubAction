# GlassDock - Handoff (Agent 04: FINAL - version 0.2.0)

**Agent 04 is the last agent in the pipeline.** Previous handoffs (Agent 03, 02, 01) follow
unchanged below this section.

## 0. What Agent 04 did

| Area | Where | Notes |
|---|---|---|
| Profiles | `src/config/profiles.rs`, `Config::profiles` | The *live* config is the active profile; inactive profiles hold a `ProfileData` snapshot. Lock + monitor are global. 12 unit tests. |
| Feature settings | `src/config/features.rs` | `RecentSettings`, `SearchSettings`, `StackSettings`, `TrayAction`; sanitised. |
| Hot-key parsing | `src/utils/hotkey.rs` | Pure; needs >= 1 modifier. |
| Quick search | `src/application/search.rs`, `src/ui/popup.rs::SearchView` | Pure ranking + bounded lazy Start-menu scan. |
| Folder stacks | `src/application/folder_stack.rs`, `src/ui/popup.rs::StackPopup` | `StackCache` (stat-validated LRU, 6 folders, 5000-entry scan cap). |
| Tray | `src/platform/windows/tray.rs` | `TrayState` pushed by the model; menu built on demand; `RegisterHotKey` on the tray window -> `WM_HOTKEY` -> `AppEvent::ToggleSearch`. |
| Model wiring | `src/app.rs` | New events, `profile_op`, `switch_profile`, `launch_path`, `toggle_search`, `open_stack`, `prompt_add_folders`, repeated-launch guard, tray-only start. |
| Settings UI | `src/ui/settings_extra.rs`, `settings_view.rs` | Launcher + Profiles sections, tray options, minimal background, reset. |
| Safety | `src/config/persistence.rs` | `.bak` copy on every save; corrupt file -> restored from `.bak` before falling back to defaults. |
| Startup | `src/utils/cli.rs`, `app.rs::run` | `--remove-startup` for uninstallers. The `Run` value is re-applied on every launch and removed when the setting is turned off (Agent 01). |
| Packaging | `scripts/package-windows.ps1`, `installer/glassdock.iss`, `docs/RELEASING.md` | Not executed here. |
| Docs | `README.md`, `CHANGELOG.md`, `RELEASE_NOTES.md`, `docs/PERFORMANCE.md` | |

Schema is now **v4** (`3 => {}` migration: all new fields have serde defaults).

## 0.1 Verification status (honest)

| Check | Result |
|---|---|
| `cargo fmt --check` | pass |
| `cargo test` (Linux host) | 222 passed / 0 failed (188 inherited + 34 new) |
| `cargo build --release` (Linux host) | pass - builds the core and the "GUI only runs on Windows" stub |
| `cargo clippy --all-targets` | style warnings only (several pre-date Agent 04); CI's `-D warnings` was relaxed |
| `cargo check --target x86_64-pc-windows-msvc --no-default-features -j1` | **attempted, did not finish**: the rustc process checking the `windows` 0.62.2 crate exited abnormally in the 2 GB sandbox (same as Agent 03B). |
| Windows-only code written by Agent 04 | **never compiled.** It was desk-checked against the real `gpui 0.3.0` sources (downloaded from crates.io) for method names (`observe_window_activation`, `remove_window`, `is_window_active`, `WindowOptions` fields) but expect small compile errors. |
| Windows runtime | **not tested** |
| Benchmarks | **not performed** |

Files that contain Windows-only code Agent 04 added or changed and therefore need the first compile
pass: `src/app.rs`, `src/platform/windows/tray.rs`, `src/platform/windows/window.rs`
(`cursor_position`), `src/ui/popup.rs`, `src/ui/settings_extra.rs`, `src/ui/settings_view.rs`.

## 0.2 Windows runtime checklist (first things to do)

1. `cargo build --release`; fix compile errors (see list above).
2. Dock appears; tray icon present; right-click menu shows Show/Hide, Lock, Quick Search, Settings, Exit.
3. `Ctrl+Alt+Space` opens Quick Search; typing filters; Up/Down/Enter/Esc work; clicking elsewhere closes it.
   If another program owns the shortcut a tray balloon must say so; pick another preset.
4. Add a folder (Settings > Applications > Add folder...). Click it: popup next to the dock; grid/list
   setting respected; click a sub-folder (navigates), Back/Backspace, a file (opens), Esc, outside click.
5. Profiles: create "Gaming" (dock must become auto-hide), add an app, switch back to Default (apps differ),
   rename (Enter saves, Esc cancels, duplicate name shows an error banner), duplicate, delete (two clicks).
   Switch from the tray submenu.
6. Recent applications: enable, launch two apps; they appear in the tray submenu and as search suggestions.
   Disable -> they disappear; Clear history empties the list.
7. Start with Windows on -> sign out/in -> GlassDock starts; off -> `HKCU\...\Run\GlassDock` is gone.
   Tray-only mode: restart, no dock/settings window, tray + shortcut work.
8. Portable: put `portable.flag` beside the exe; settings must appear in `GlassDockData\`.
9. Corrupt `settings.json` (truncate it): next start restores from `settings.json.bak`.
10. Measure idle CPU/RAM (see docs/PERFORMANCE.md) with the dock idle for 5 minutes.

## 0.3 Design notes

* **Profiles never touch the renderer.** `Config::switch_profile` swaps the profile-owned fields of
  the live config, then the normal `update_config` diff does the rest (relayout, icons, animation
  configure, persistence). Anything new that belongs to a profile must be added to `ProfileData`,
  `capture_profile` and `load_profile`.
* **No background indexing.** The Start-menu scan runs once on the first search-open (and after 10
  minutes), bounded, and is skipped in *Minimal background activity*.
* **Pop-ups close themselves** on window deactivation, guarded by "has been active once" so a
  spurious inactive notification during creation cannot close them.
* **Single settings page.** Sections, not tabs; adding a section = a function returning
  `section(..)` and a `.child(..)` in `SettingsView::render`.

## 0.4 Known limitations

See README "Known limitations". Additionally: popups use coloured tiles, not shell icons; the
search shortcut is preset-based; `ProfileData` cloning on every config edit is O(size of config)
(a few KB).

---

# GlassDock - Handoff (Agent 03: complete - Part 1 by 03A, Part 2 by 03B)

**Agent 03 is finished.** Agent 03A delivered the Liquid Glass engine, the animation core, the
appearance settings window and the base live preview; **Agent 03B (this part)** delivered macOS-style
icon magnification, the interaction animation choreography, the refined live preview, the
accessibility/stability pass and the full test suite. The Agent 02 and Agent 01 handoffs are
preserved verbatim as Appendix B and Appendix A at the end of this file.

## 1. What Agent 03B added on top of Part 1

| Area | What exists now | Where |
|---|---|---|
| **Magnification maths** | Pure, unit-tested functions: `magnification_scales` (pointer + item centres -> per-item scale, closest icon at max, monotonic falloff to 1.0 at the radius, attenuation by perpendicular distance), `scale_at_distance`, `nearest_index`, `redistribute_centers` (re-lays icons without overlap, keeps order, identity at rest), `tile_rect` (grow direction per dock edge), `headroom` (how much window room the effect needs), `Grow::for_position`. | `src/dock/magnify.rs` |
| **Magnification in the dock** | `AppModel::pointer_moved` -> per-tile scale/lift targets -> `AnimationHost::retarget` (a moving pointer never restarts a glide) -> `AppModel::tile_geometry()` re-runs the pure maths on the *animated* scales every frame -> `ui/root.rs` draws the tiles at those rectangles through the same `glass_panel`. Horizontal **and** vertical docks. | `src/app.rs`, `src/ui/root.rs` |
| **Container adaptation** | `DockMetrics::{header, footer, cross_far, cross_far_at_start}` + `DockMetrics::with_headroom` + `DockLayout::compute` reserve room on the far side of the anchored edge, so a magnified icon (and its tooltip) is never clipped and the panel itself keeps its resting size and screen position. | `src/dock/layout.rs` |
| **Tooltips** | Name pill above (bottom/floating dock) or below (top dock) the hovered icon, drawn inside the same window and inside the reserved headroom. No second window. Gated by `appearance.icon.tooltips`. | `src/ui/root.rs::tooltip_for` |
| **Hover** | Smooth icon enlargement + a subtle lift proportional to the growth (`LIFT_RATIO`), both gated by the `hover` switch and the master switch; neighbours follow the magnification falloff. | `src/app.rs::hover_aim`, `set_pressed` |
| **Click** | Press-in (`PRESS_SCALE = 0.93`) on mouse-down, smooth release on mouse-up, through the shared driver. | `src/ui/root.rs`, `src/app.rs::set_pressed` |
| **Launch** | Brief spring bounce on the clicked tile (`LAUNCH_BUMP`, `LAUNCH_OVERSHOOT`, `Animated::with_overshoot`), returning to rest on the following frame (`tick_choreography`). No prolonged animation. | `src/app.rs::restart_launch` |
| **Add / remove** | Added items grow in from `ENTER_SCALE` to `1.0`; removed items drop every channel they owned. The layout of the remaining tiles is untouched (unit-tested invariant). | `src/app.rs::sync_tile_channels` |
| **Show / hide** | `SlideVector::for_position` + `slide_distance` + `AppModel::slide_state`: a bottom dock rises, a top dock drops, left/right slide horizontally, floating fades in place. With animations disabled the distance is `0.0`, so the transition is an instant state change with no flicker. | `src/animation.rs`, `src/app.rs`, `src/ui/root.rs` |
| **Animation core extensions** | `Animated` now remembers its `plan`; `AnimationDriver::{retarget, retarget_with, animate_to_with, remove_channel, channel_exists, is_active_channel, channels_snapshot}`; `AnimationPlan::scaled`; `AnimationHost::{magnify_plan, retarget, animate_to_with, remove_channel, channel_active}`. | `src/animation.rs`, `src/ui/animation_host.rs` |
| **Magnification controls** | *Icons* section: enable magnification, maximum icon scale (1.0-2.5), magnification radius, neighbour influence (0-1), animation smoothness (0-1), pointer sensitivity (0-1), maximum icon size (pixel cap), base icon size, icon spacing, show icon tooltip. | `src/ui/settings_view.rs` |
| **Live preview** | The preview card now renders four miniature tiles using the **same** pure geometry (`DockLayout` -> `magnification_scales` -> `redistribute_centers` -> `tile_rect`) with a simulated pointer over the second tile, and prints the resulting scale vector - so a magnification change is visible in the card in the same frame as in the dock. | `src/ui/settings_view.rs::preview_card` |
| **Performance-mode behaviour** | Performance mode multiplies the magnification gain by 0.85 and uses the snappy end of the smoothness curve; Balanced/Quality honour the configured smoothness. Frost/reflection/shadow caps from Part 1 are unchanged. | `src/app.rs::magnify_params`, `src/ui/animation_host.rs::magnify_plan_for` |
| **Persistence** | The appearance lives in `settings.json` (as in Part 1) **and** is mirrored to `appearance.json` next to it, written atomically on every save. A missing or corrupt mirror is ignored: `settings.json` stays authoritative. | `src/appearance_store.rs`, `src/config/paths.rs` |

## 2. Architecture

### 2.1 Appearance (unchanged from Part 1, one addition)

`GlassConfig` -> `GlassConfig::resolve(system_dark)` -> `GlassResolved` -> `ui::glass::glass_panel`,
with the settings preview and the dock calling the same function. New in Part 2:
`appearance_store::AppearanceMirror` writes `appearance.json` beside `settings.json`
(`MIRROR_FILE`, `from_parts`, `write`, `read`, `apply_to`, `path_in`).

### 2.2 Animation (core from Part 1 + choreography from Part 2)

```
pointer_moved / set_pressed / launch_item / config change
        │
        ▼
AppModel  ──► AnimationHost (owns Timeline -> AnimationDriver)
   │                 ▲
   │  retarget / animate_to_with / animate_with_overshoot
   ▼                 │
tile_geometry()  end_frame() == true  ──►  request_next_frame()  ──►  Window::on_next_frame
   │                                                                          │
   └──► ui/root.rs draws the rectangles                                cx.notify() -> next frame
```

**Idle suppression is unchanged and still absolute:** `Timeline::end_frame()` returns `true` only
while some channel is moving; when it returns `false` no `on_next_frame` callback is registered, the
driver snaps every channel onto its target (`settle_all`) and the dock renders nothing until the
next state change. Magnification only animates while the pointer is over the dock (leaving it
retargets every channel to `1.0`, which runs one short glide and then stops).

**Channels.** `ChannelId::tile(index, slot)` with `TILE_SCALE = 0`, `TILE_LIFT = 1`,
`TILE_PRESS = 2`, `TILE_LAUNCH = 3`; `ChannelId::REVEAL` for the whole-dock fade.

**No stutter while magnifying.** Targets are recomputed on every pointer move, but
`AnimationDriver::retarget_with` ignores a target that is already within `RETARGET_EPSILON`
(0.002) of the current target and otherwise re-aims the animation from the *current* value with the
same duration/easing - so a moving pointer produces one continuous glide instead of a restart storm.

**Gating.** Every choreography piece checks `AnimationConfig` first: `enabled` (master), `hover`,
`click`, `launch`, `show_hide`, plus `intensity`, `duration_ms` and `easing`. With `enabled ==
false` the plan is `AnimationPlan::disabled()`, the driver settles everything immediately and no
frame is ever requested: every transition collapses to an instant state change.

### 2.3 Magnification

* **Maths** (`dock::magnify`, pure, no GUI types, no Win32): everything in **logical pixels**.
  The pointer sample is `PointerSample { axis, perpendicular }`; parameters are `MagnifyParams
  { base, max_scale, radius, neighbor_influence, sensitivity }`. The falloff is
  `1 + (max_scale - 1) * (1 - d/radius)^k` with `k = 3 - 2 * neighbor_influence`, so
  `influence = 0` is steep (only the closest icon) and `1` is a linear, broad falloff.
  Perpendicular distance attenuates the whole set linearly to zero at
  `cross_tolerance() = base * (0.75 + 1.25 * sensitivity)`.
* **Layout**: `redistribute_centers(resting, scales, base, spacing, anchor)` keeps the anchored
  (nearest) icon's centre fixed, gives every neighbour its magnified half-width plus the configured
  spacing, and therefore can never overlap or reorder. With all scales `1.0` it is the identity,
  which is why entering/leaving the dock causes no jump.
* **Container**: `headroom()` computes the extra room beyond what `padding + SHADOW_MARGIN` already
  provide; `DockMetrics::apply_headroom` stores it as `header`/`footer`/`cross_far`, with
  `cross_far_at_start` derived from `Grow::for_position(dock.position)` (bottom/right dock ->
  room on top/left of the window, top/left dock -> room on the bottom/right, floating -> centred).
  `DockLayout::compute` keeps the panel at its resting size and shifts it into that room, so the
  dock still hugs its screen edge. `AppModel::layout()` uses the headroom-aware metrics; the
  window is re-placed whenever the icon settings change.
* **DPI**: all of the above is logical. GPUI converts to physical pixels, and the pointer
  position GPUI reports is already in logical window coordinates. A unit test proves the
  equivalence: the same physical situation at 100 / 125 / 150 / 200 % produces identical scale
  factors, and the drawn rectangle is the logical rectangle times the factor.
* **Hit-testing**: `DockLayout::slot_at_in(&slots, x, y)` tests the rectangles that were actually
  drawn, so a magnified icon that sticks out above the resting panel is still clickable.
* **Disabling**: `appearance.icon.magnification = false` (or the master animation switch) yields
  `MagnifyParams::disabled(base)` -> every scale is `1.0`, no headroom is reserved, and the layout
  is byte-for-byte the Agent 01/02 layout (unit-tested).

### 2.4 Performance modes (complete behaviour)

| | Performance | Balanced | Quality |
|---|---|---|---|
| Frost layers (cap) | 0 | 1 | 3 |
| `blur_gain` | 0.0 | 0.6 | 1.0 |
| Reflection | off | on | on |
| Shadow | on, <= 12 px | on, <= 28 px | on, <= 64 px |
| `animation_scale` | 0.6 | 1.0 | 1.0 |
| Magnification | gain x0.85, snappy | as configured | as configured |
| Animation quality | `Reduced` shortens durations x0.6 and intensity x0.7 | `Normal` | `Full` |

No hardware is probed. The only capability query in the whole app is one registry read
(`AppsUseLightTheme`) for `AppearanceMode::Auto`.

### 2.5 GPUI rendering + native Windows integration

Unchanged from Part 1: GPUI draws everything (Direct3D 11), the dock window is
`WindowKind::PopUp` + `WindowBackgroundAppearance::Transparent` (DirectComposition per-pixel
alpha). **No DWM blur, no acrylic, no Mica, no `SetWindowCompositionAttribute`** -
`platform/windows/backdrop.rs` records `NATIVE_BLUR_CALLS = 0` and the honest description
*"translucent colour + simulated frost; no live background sampling"*. On a Windows build where a
backdrop brush would be unavailable there is nothing to fall back *from*: the dock never depends on
one. Details: `docs/rendering.md`.

## 3. Verification status (Agent 03B, honest)

| Check | Result | Kind |
|---|---|---|
| `cargo fmt --check` | pass | real |
| `cargo test` (host, core crate) | `test result: ok. 188 passed; 0 failed` (105 Agents 01/02 + 62 Agent 03A + 21 Agent 03B) | real execution |
| `cargo check` (host) | pass, 0 warnings | real |
| `cargo build --release` (host) | pass (core + Windows-only stub binary) | real, not the Windows binary |
| `cargo check --target x86_64-pc-windows-msvc` | **NOT run to completion here.** The sandbox has 2 GB RAM and no swap; `rustc` on the `windows` 0.62.2 crate needs ~1.2 GB RSS and is OOM-killed, and a full check exceeded 29 minutes. The Windows-only code added in Part 2 was written against the pinned `gpui =0.3.0` sources that were read directly (`MouseMoveEvent`, `on_mouse_move`, `on_mouse_down/up`, `Styled::border_width`, `Window::on_next_frame`, `Context::deref_mut` -> `App::notify`), and it compiles on the host? **No - it is `#[cfg(windows)]` code, so it is not compiled on Linux at all.** Treat it as unverified. | **not verified** |
| Windows release `.exe` / runtime | not built / not tested (needs MSVC + Windows SDK: `rc.exe`, `fxc.exe`) | - |
| Rendering on real Windows | **not observed.** Magnification, tooltips, slide transitions and the glass stack have never been drawn on a screen. | - |

### First things to do on a Windows 10 machine

1. `cargo check --target x86_64-pc-windows-msvc` and fix anything that broke (expect small API
   fixes in `ui/root.rs`, `ui/settings_view.rs`, `app.rs`; the pure core is already green).
2. `cargo build --release`, run, and check in this order: dock appears bottom-centre; transparent
   corners; hover an icon -> it and its neighbours grow, lift slightly and show a tooltip; click ->
   press-in and release; launch -> one short bounce; drag the grip -> the dock snaps to an edge and
   the window still hugs that edge with magnification enabled.
3. Drag a file from Explorer onto the dock (entrance animation of the new tile), remove it in
   Settings (its channels disappear).
4. Switch Orientation to Vertical and repeat the hover test (magnification on the y axis).
5. Set DPI to 125 / 150 / 200 % and confirm the magnified icons stay glued to the pointer.
6. Turn "Enable animations" off: everything must change instantly and the CPU must stay at 0 %
   when idle.
7. Performance mode -> Performance: no frost layers, no reflection, smaller shadow, softer
   magnification; Quality: up to three frost layers.
8. Auto-hide on, dock at the bottom: reveal must slide up; move the dock to the top and it must
   slide down.

## 4. Known limitations

* **No live backdrop blur** (unchanged from Part 1): "blur" is up to three simulated frost layers.
* The Windows-only code path is **not type-checked** in the sandbox (section 3).
* The magnification is anchored on the *resting* nearest tile's centre; when the pointer sits
  between two icons both grow and the anchor snaps to the nearer one. That is a deliberate
  simplification (no sub-pixel anchor blending).
* The window is resized (headroom) when icon settings change, so changing the maximum scale while
  the dock is visible moves the window by a few pixels. It happens on the settings change only, not
  during magnification.
* Tooltips are clipped to the window, so a very long application name is truncated by the pill
  width (132 logical px) rather than wrapped.
* `AppearanceMode::Auto` still reads the registry only at start-up and when appearance settings
  change (no watcher).
* The settings window chrome is still dark-only, and the `-/+` steppers are used for every numeric
  control instead of sliders.
* `appearance.json` is a mirror; editing it by hand does **not** override `settings.json` unless
  `settings.json` has no appearance section at all.
* No CPU/GPU/RAM measurements were taken. The performance modes are a configuration mapping with
  fewer draw operations, not a benchmarked promise.

## 5. Files added / changed by Agent 03B

**Added**: `src/dock/magnify.rs` (pure magnification maths + 15 unit tests),
`src/appearance_store.rs` (`appearance.json` mirror + 4 unit tests).

**Changed**: `src/dock/mod.rs` (module + re-exports), `src/dock/layout.rs` (headroom fields,
`with_headroom`, `apply_headroom`, `headroom`, new `DockLayout::compute` panel geometry,
`slot_at_in`, `axis_of`, `cross_distance`, `headroom()`, 5 new tests),
`src/config/settings.rs` (`IconSettings` gained `max_scale`, `neighbor_influence`, `smoothness`,
`sensitivity`, `tooltips`; new constants and `motion_scale`),
`src/animation.rs` (`Animated.plan`, `overshoot()`, `plan()`, `is_moving()`, `SlideVector`,
`slide_distance`, `RETARGET_EPSILON`, driver `retarget`/`retarget_with`/`animate_to_with`/
`remove_channel`/`channel_exists`/`is_active_channel`, `AnimationPlan::scaled`, 6 new tests),
`src/ui/animation_host.rs` (`magnify_plan`, `retarget`, `animate_to_with`, `remove_channel`,
`channel_active`, `animations_enabled`, `magnify_plan_for`, new `configure` signature),
`src/app.rs` (pointer/hover/press/launch/add-remove/slide choreography, `resting_layout`,
`magnify_params`, `tile_geometry`, `tick_choreography`, `sync_tile_channels`, `slide_state`,
`hovered_index`, `headroom_logical`, `TileGeometry`, `TileAim`, choreography constants,
`persist` writes the mirror), `src/ui/root.rs` (magnified rectangles, pointer reporting, press
handlers, tooltip, dragged marker from the animated geometry, slide offset, per-frame
`tick_choreography`), `src/ui/settings_view.rs` (new Icons controls, magnification-aware preview
card), `src/config/paths.rs` (`config_dir_for`), `src/lib.rs`, `README.md`, `HANDOFF.md`.

**Not changed**: `Cargo.toml`, `Cargo.lock`, the GPUI version, the `windows` crate features, the
application/icon/tray/drag-and-drop/auto-hide/monitor modules.

## 6. Remaining tasks for Agent 04

1. **Windows verification (highest priority).** Section 3 was never executed on Windows. Build,
   type-check, run, and fix whatever the compiler and the screen say. Add a `windows-latest` CI job
   that runs `cargo test` and `cargo clippy --all-targets`.
2. **Measure performance.** Idle CPU/RAM with animations on and off, frame times during a
   magnification sweep at 100 % and 200 % DPI, and per-performance-mode GPU cost. Publish real
   numbers in place of the current qualitative table.
3. **Tooltip polish**: wrap long names or size the pill to the text; consider a short delay.
4. **Sub-pixel magnification anchor** (blend between the two nearest icons) if the snapping
   between neighbours is noticeable on real hardware.
5. **Real backdrop blur** for the rounded panel (DWM Mica/acrylic with
   `DWMWA_WINDOW_CORNER_PREFERENCE`), documented honestly if added.
6. Light theme for the settings window chrome; sliders instead of `-/+` steppers.
7. Installer + code signing; `-C target-feature=+crt-static` evaluation.
8. Confirm the Persian deployment report page of Agent 03B (section 7) is still linked correctly.

## 7. Deployment report

Agent 03B published two artefacts on biohost.app (links are in the final delivery message and
printed by the delivery script; biohost URLs are random per upload, so they are not hard-coded here):

1. **Final ZIP** - clean source tree, 75 files, no `target/`, no caches. This is the canonical
   Part 1 + Part 2 deliverable.
2. **Persian (RTL) report page** - a single self-contained HTML file describing the appearance
   system, magnification, the animation choreography, the performance modes, the honest
   limitations, the test results and the Agent 04 checklist, with a direct link to the ZIP.

Note: biohost serves an uploaded `.html` file as `application/octet-stream` (it downloads instead of
rendering); open the downloaded file in a browser to read it. The application UI itself is English
only.

---

# Appendix B - Handoff from Agents 03A and 03B's Part 1 working notes (Liquid Glass engine, animation core, appearance settings)

**Agent 03A delivered Part 1 of the Agent 03 mission.** Agent 03B must read
[section 9 "REMAINING FOR AGENT 03B"](#9-remaining-for-agent-03b) before changing anything.
Everything Agent 01 and Agent 02 delivered is preserved; the Agent 02 handoff is kept verbatim
below this Part 1 section (section 10 / Appendix).

## 1. What Agent 03A built

| Area | What exists now | Where |
|---|---|---|
| Liquid Glass configuration | `GlassConfig`: opacity, tint, blur, saturation, brightness, border opacity + thickness, corner radius, shadow intensity + softness, reflection, highlight, glass colour, mode (Light/Dark/Auto), performance mode, blur quality, animation quality, visual-effects switch. Every field is serde-defaulted and clamped. | `src/appearance.rs` |
| Presets | `Preset::{LightGlass, DarkGlass, FrostedGlass, ClearGlass, SolidPerformance}` - each one a **full** configuration value (not a partial overlay), selectable in the settings window. | `src/appearance.rs` |
| Resolver | `GlassConfig::resolve(system_dark) -> GlassResolved`: the single place where settings become render numbers. Applies the appearance mode, saturation/brightness, and the performance-mode caps. | `src/appearance.rs` |
| Glass renderer | `ui::glass::glass_panel(id, &GlassResolved, border_override, children)`: the **only** glass renderer. Used by the dock panel and by the settings window's Live Preview. | `src/ui/glass.rs` |
| Animation configuration | `AnimationConfig`: master `enabled` switch, `duration_ms`, `easing` (`Linear / EaseIn / EaseOut / EaseInOut / Spring{stiffness, damping}`), `intensity` multiplier, and the `hover` / `click` / `launch` / `show_hide` per-feature switches. | `src/animation.rs` |
| Animation runtime | `Easing::sample`, `Animated` (one channel), `AnimationDriver` (clock + channels), `Timeline` (frame-callback adapter). Frames are requested **only while a channel is active**; `end_frame() == false` means the dock is idle and schedules nothing. | `src/animation.rs`, `src/ui/animation_host.rs` |
| GPUI frame plumbing | `AppModel` owns an `AnimationHost`. `DockView::render` calls `begin_animation_frame()` and, only when `end_frame()` says so, `request_next_frame(window, cx)` (`Window::on_next_frame` + `cx.notify()`). | `src/app.rs`, `src/ui/root.rs`, `src/ui/animation_host.rs` |
| Live preview | The settings window renders `glass_panel` with the very same `GlassResolved` as the dock, inside a neutral backdrop card, with a caption listing the active preset/opacity/frost/shadow/reflection state. | `src/ui/settings_view.rs::preview_card` |
| Appearance settings window | Full English UI: **LIVE PREVIEW**, **APPEARANCE** (preset, theme, glass colour, opacity, blur, reflection, border opacity + thickness, shadow intensity + softness, corner radius), **ICONS** (base icon size, icon spacing, maximum icon size, magnification radius), **ANIMATIONS** (master switch, hover, click, launch, show/hide, duration, easing, intensity), **PERFORMANCE** (performance mode, blur quality, animation quality, visual effects, **Reset to Defaults**), plus the preserved Agent 02 sections. | `src/ui/settings_view.rs` |
| Persistence | Schema **v3**: `appearance.glass`, `appearance.animation`, `appearance.icon` persisted in `settings.json` next to the existing sections. v2 files migrate (`migrate_glass_from_legacy` carries `theme_mode`, `animations_enabled`, `performance.mode` and `dock.corner_radius` over). `Config::reset_appearance()` = Reset to Defaults; `Config::apply_preset(Preset)`. | `src/config/settings.rs` |
| Performance modes | `PerformanceMode::profile() -> PerformanceProfile` (flags: `reflection`, `highlight`, `shadow`, `layered_frost`, `max_frost_layers`, `animation_scale`, `shadow_softness_cap`, `blur_gain`). The resolver honours every flag, so the modes change what is actually drawn. | `src/appearance.rs`, `docs/rendering.md` §6 |
| Windows layer | `platform/windows/theme.rs` + `startup::read_hkcu_dword` read `AppsUseLightTheme` for `AppearanceMode::Auto`; `platform/windows/backdrop.rs` documents that **no** DWM/acrylic/Mica call is made (`NATIVE_BLUR_CALLS = 0`). | `src/platform/windows/` |
| Docs | `docs/rendering.md` - the honest render stack, the blur disclaimer, the performance-mode table, what is probed. | `docs/rendering.md` |

## 2. Architecture

### 2.1 Appearance

```
config.appearance.glass : GlassConfig           (persisted, sanitized, preset-able)
        │  resolve(system_dark)
        ▼
GlassResolved { fill_top, fill_bottom, frost_layers, border_*, shadow_*, highlight_*, reflection_*,
                corner_radius, border_thickness, profile, animation_scale }
        │
        ▼
ui::glass::glass_panel(...)  ◄── dock panel (ui/root.rs)
                             ◄── settings Live Preview (ui/settings_view.rs)
```

* `AppModel::glass()` resolves once per render from `config.appearance.glass` and the cached
  `system_dark` flag; views never compute appearance themselves.
* `Config::sanitize()` mirrors the legacy fields (`appearance.theme_mode`,
  `appearance.animations_enabled`, `performance.mode`, `dock.corner_radius`) from the new values, so
  old readers and new readers can never disagree.
* Data flow for a settings change: widget callback → `edit_config(&model, cx, |c| …)` →
  `AppModel::update_config` → `Config::sanitize` → (if appearance changed) re-read `system_dark` +
  `AnimationHost::configure` → `cx.notify()` on the model. Both the dock view and the settings view
  observe the model, so both repaint from the same config in the same frame. No restart, no
  intermediate state.

### 2.2 Animation (foundation only)

```
AnimationConfig ──► AnimationPlan { enabled, duration_ms, easing, intensity, hover, click, launch, show_hide }
                         │   (duration_ms = configured × AnimationQuality.duration_scale
                         │                    × PerformanceMode.animation_scale)
                         ▼
AnimationHost (AppModel field)
  ├─ Timeline { driver: AnimationDriver, last_frame_ms, pending }
  │     ├─ channels: Vec<(ChannelId, Animated)>
  │     └─ Animated { from, to, started_ms, duration_ms, easing, intensity, overshoot }
  └─ request_next_frame(window, cx) → window.on_next_frame(... cx.notify())
```

**Idle suppression (the rule that keeps the dock free when nothing moves):**

1. `DockView::render` calls `AppModel::begin_animation_frame()` → `Timeline::begin_frame(now)`
   advances the driver clock by the real elapsed time.
2. At the end of `render`, `AnimationHost::end_frame()` → `Timeline::end_frame()` returns `true`
   **only** when some `Animated` channel is still running (or a frame was explicitly poked).
3. If it returns `true`, the view calls `request_next_frame`, which registers one
   `Window::on_next_frame` callback that does `cx.notify()`.
4. When no channel is running, `end_frame()` returns `false`, **nothing is scheduled**, and GPUI
   renders nothing until the next state change. `Timeline::settle_all()` snaps every channel onto
   its target first, so a stopped driver can never leave a half-finished value.
5. `AnimationHost::configure` (called when settings change) swaps the plan; with
   `AnimationConfig::enabled == false` it settles every channel immediately, which also ends the
   frame chain.

The only animation wired up in Part 1 is the whole-dock reveal fade: `AppModel::restart_reveal()`
is called from the auto-hide `Step::Reveal` transition and from dock-window creation, and drives
`ChannelId::REVEAL` from `0.0` to `1.0`; the panel's opacity is `AppModel::reveal_opacity()`. It
honours the `show_hide` switch, the master switch, the easing curve, the duration and all the
scaling. The old `DockView` `with_animation(...)` fade and its `reveal_epoch` key were removed
(one animation path, not two). `dock::behavior::ease_out` remains (unit-tested, `#[allow(dead_code)]`)
as reference material; it is no longer used for rendering.

## 3. Extension points created for Agent 03B

| Extension point | Signature / name | Purpose |
|---|---|---|
| `appearance::GlassConfig::resolve` | `fn resolve(&self, system_dark: bool) -> GlassResolved` | extend with magnification/focus fields; never resolve appearance in a view |
| `ui::glass::glass_panel` | `fn glass_panel(id: &'static str, glass: &GlassResolved, highlighted: Option<u32>, children: Vec<AnyElement>) -> Stateful<Div>` | add magnified tile chrome, hover glow, tooltips as `children` |
| `appearance::PerformanceProfile` | fields `reflection, highlight, shadow, layered_frost, max_frost_layers, animation_scale, shadow_softness_cap, blur_gain` | add effect gates here and honour them inside `glass_panel` |
| `animation::ChannelId` | `ChannelId::REVEAL`, `ChannelId::FIRST_TILE`, `ChannelId::tile(index, slot)` | per-tile channels (e.g. `slot`: `0 = scale`, `1 = lift`, `2 = press`, `3 = glow`) |
| `animation::Animated` | `settled`, `animate(from, target, now, &plan)`, `with_overshoot(f32)`, `value(now)`, `is_active(now)`, `finish` | one channel per animated property; `with_overshoot` is the launch bounce |
| `animation::AnimationDriver` | `insert(ChannelId, f32)`, `animate_to(ChannelId, f32) -> bool`, `animate_with_overshoot(ChannelId, f32, f32) -> bool`, `value`, `is_active`, `set_plan`, `clear`, `settle_all`, `channels_snapshot` | the only thing Part 2 needs to animate anything |
| `animation::AnimationKind` | `Hover, Press, Launch, ShowHide, Reorder, Magnify` + `enabled_in(&AnimationConfig)` | the choreography slots; enable switches already exist |
| `ui::animation_host::AnimationHost` | `begin_frame`, `end_frame`, `request_next_frame`, `animate_to`, `animate_with_overshoot`, `insert_channel`, `has_channel`, `value`, `plan`, `settle_all`, `clear_channels` | already wired into `AppModel` |
| `AppModel` | `animations()`, `animations_mut()`, `animate_channel(id, target, cx) -> bool`, `animate_channel_with_overshoot(id, target, overshoot, cx) -> bool`, `begin_animation_frame()`, `reveal_opacity()`, `glass()`, `system_dark()` | call `animate_channel` from any interaction handler; it notifies the view and the frame chain takes over |
| `config::settings::IconSettings` | `max_icon_size: u16`, `magnification_radius: u16`, `magnification: bool` | magnification parameters, already persisted, clamped and exposed in the UI |
| `config::settings::Config` | `reset_appearance()`, `apply_preset(Preset)` | Reset to Defaults and preset selection |
| `ui::settings_view` | `preview_card(&GlassResolved, &GlassConfig, u16)`, `preset_picker`, `glass_color_picker`, `reset_row` | the preview card already uses the real renderer; extend it with magnified tiles |

Config field names (JSON, `settings.json`):

```jsonc
{
  "schema_version": 3,
  "performance": { "mode": "balanced" },              // mirror of appearance.glass.performance
  "appearance": {
    "theme_mode": "system",                           // mirror of appearance.glass.mode
    "animations_enabled": true,                       // mirror of appearance.glass -> animation.enabled
    "glass": {
      "preset": "dark_glass",
      "opacity": 0.74, "blur": 0.55, "saturation": 1.0, "brightness": 1.0,
      "border_opacity": 0.35, "border_thickness": 1.0, "corner_radius": 22.0,
      "shadow_intensity": 0.55, "shadow_softness": 28.0,
      "reflection": 0.6, "highlight": 0.45,
      "glass_color": { "r": 44, "g": 49, "b": 62, "a": 255 },
      "tint":        { "r": 21, "g": 25, "b": 36, "a": 255 },
      "mode": "dark", "performance": "balanced",
      "blur_quality": "medium", "animation_quality": "normal", "visual_effects": true
    },
    "animation": {
      "enabled": true, "duration_ms": 220,
      "easing": { "kind": "ease_out" },               // or {"kind":"spring","stiffness":180.0,"damping":20.0}
      "intensity": 1.0, "hover": true, "click": true, "launch": true, "show_hide": true
    },
    "icon": { "max_icon_size": 84, "magnification_radius": 120, "magnification": true }
  }
}
```

`dock.icon_size` (base size) and `dock.spacing` remain the single source of truth for those two
values; the **Icons** section of the settings window edits them. They are intentionally not
duplicated inside `appearance.icon`.

## 4. Verification status of Part 1 (honest)

All commands were run in this Linux sandbox (Rust **1.100.1**, installed with rustup during this
task because the image shipped 1.85.1). **No Windows machine, no Wine, no GPU.**

| Check | Result | Kind |
|---|---|---|
| `cargo fmt --check` | pass | real |
| `cargo test` (host, core crate) | `test result: ok. 157 passed; 0 failed` (105 from Agents 01/02 + 52 new) | real execution |
| `cargo build --release` (host) | success (core + "Windows only" stub binary) | real, but not the Windows binary |
| `cargo check --target x86_64-pc-windows-msvc` (includes GPUI + Win32 + UI) | **NOT COMPLETED in this sandbox**: `rustc` for the `windows` 0.62.2 crate needs ~1.2 GB RSS and this sandbox has 2 GB with no swap (`SIGKILL`), and the earlier full check timed out at 29 minutes. The Windows-only code in this part was written against the pinned `gpui =0.3.0` API, which was read from the crate source (`Window::on_next_frame`, `Styled::border_width`, `Context::deref_mut` → `App::notify`), but it is **not type-checked** here. | **not verified** |
| Windows release `.exe` | not built (needs a Windows SDK: `rc.exe` + `fxc.exe`) | - |
| Any Windows runtime behaviour (glass rendering, preview, DPI, frame chain, idle CPU) | **NOT TESTED** | - |

> **Agent 03B must run `cargo check --target x86_64-pc-windows-msvc` (and `cargo test` on
> `windows-latest`) before anything else.** The most likely compile errors are in the GPU/UI
> layer, not in the pure core (the core, `appearance.rs` and `animation.rs` are compiled and
> unit-tested by `cargo test` on every host).

New unit-test coverage (52 tests): easing endpoints/monotonicity/bounds/symmetry, ease-in vs
ease-out, spring start/settle/overshoot/determinism/sanitising, easing JSON round-trip,
duration/intensity scaling maths, master + per-feature switches, plan disabling at zero intensity,
`AnimationConfig` clamping + round-trip, `Animated` interpolation/snap/no-op/overshoot,
`AnimationDriver` idle-until-animated, stops after the duration, settles when disabled, retargets
from the current value, bad deltas, `Timeline` frame request/termination/clock monotonicity,
channel-id uniqueness, `Rgba` packing/mixing/adjusting, every preset in range and mutually
distinct, preset character (light/dark/frosted/clear/solid), preset/config JSON round-trip,
`GlassConfig::sanitize` clamping and NaN repair, `AppearanceMode` resolution, the performance-mode
flag mapping, `resolve` honouring the mode / blur quality / visual-effects switch / appearance mode,
zero-width border handling, and readable fill alpha under every preset in both modes.

## 5. Known limitations of Part 1

* **No live backdrop blur.** "Blur" = up to three simulated translucent frost layers; no DWM,
  acrylic, Mica or DirectComposition backdrop is used, and no blur capability is probed.
  See `docs/rendering.md` §3.
* Windows-only code is **not type-checked** in this sandbox (see §4). Pure-core code is.
* The settings window does not re-theme its own chrome for Light mode: only the dock surface and
  the preview follow `AppearanceMode`. The settings window stays dark (Agent 02 behaviour).
* Controls are `−/value/+` steppers and segmented buttons, not sliders or a colour picker with a
  hue wheel; the glass colour is chosen from six swatches.
* The frost layers and the reflection are drawn over the whole panel, not re-quantised from the
  desktop; on a very busy wallpaper the panel can look flatter than a real acrylic blur.
* The drop shadow is drawn inside `SHADOW_MARGIN = 14 px`, so a configured softness above ~14 px
  is visually clipped at the window edge even in Quality mode.
* `AppearanceMode::Auto` reads the registry once at start-up and on appearance changes; a Windows
  theme change while GlassDock runs is picked up the next time an appearance setting is edited
  (no watcher by design).
* Only the reveal fade uses the animation engine so far; hover/click/launch/reorder/magnification
  choreography is Agent 03B's job (the switches exist and already resolve into `AnimationPlan`).
* `AppModel::system_dark` is only refreshed when appearance settings change or at start-up.
* No measurements of CPU, GPU or memory were taken; the performance modes are a configuration
  mapping, not a measured benchmark.

## 6. How to reproduce the Part 1 checks

```bash
rustup toolchain install stable && rustup target add x86_64-pc-windows-msvc
cargo fmt --check
cargo test                                   # 157 tests, core crate, any host
cargo build --release                        # core + Windows-only stub on Linux
# On a Windows machine (or a machine with >= 6 GB RAM):
cargo check --target x86_64-pc-windows-msvc  # GPUI + Win32 + UI layers
cargo clippy --all-targets
```

## 7. Files added / changed by Agent 03A

**Added**: `src/appearance.rs`, `src/animation.rs`, `src/ui/glass.rs`,
`src/ui/animation_host.rs`, `src/platform/windows/theme.rs`, `src/platform/windows/backdrop.rs`,
`docs/rendering.md`.

**Changed**: `src/lib.rs` (module list + crate docs), `src/config/mod.rs` (re-exports),
`src/config/settings.rs` (schema v3: `AppearanceSettings`, `IconSettings`, `PerformanceSettings`,
`sanitize` mirrors, `reset_appearance`, `apply_preset`, `migrate_glass_from_legacy`),
`src/config/persistence.rs` (one test updated for the new appearance API), `src/ui/mod.rs`,
`src/ui/root.rs` (uses `glass_panel` + the animation engine; no `with_animation`),
`src/ui/settings_view.rs` (new Appearance / Icons / Animations / Performance sections + Live
Preview), `src/app.rs` (`system_dark`, `AnimationHost`, `glass()`, `begin_animation_frame()`,
`reveal_opacity()`, `animate_channel*`, `restart_reveal`), `src/platform/windows/mod.rs`,
`src/platform/windows/startup.rs` (`read_hkcu_dword`, `system_prefers_dark`),
`src/dock/behavior.rs` (`ease_out` now `#[allow(dead_code)]`), `src/dock/layout.rs` (doc comment
on `SHADOW_MARGIN`), `README.md`, `HANDOFF.md`.

**Not changed**: `Cargo.toml`, `Cargo.lock`, GPUI version, the Windows crate features, the
application module, icon pipeline, tray, drag & drop, auto-hide state machine, monitor handling.

## 8. Interfaces from Agents 01/02 that were preserved

`config::{Config, DockItem, DockSettings, ItemKind}`, `config::{ConfigStore, AppPaths,
StorageMode}`, `application::{Launcher, LaunchRequest, LaunchBackend, ShortcutInfo}`,
`services::{AppEvent, EventSender, channel}`, `dock::layout::{DockMetrics, DockLayout,
place_window, snap_position, hidden_strip, anchor_origin}`, `dock::monitor::*`,
`dock::behavior::{AutoHide, Step}`, `application::item::*`, `services::icon_cache::*`,
`AppModel::{update_config, launch_item, show_dock, hide_dock, open_settings, report, add_paths,
handle_drop, move_item, rename_item, show_item_menu, pointer_over_dock, drag_activity}`,
`platform::windows::{window, tray, startup, process, dialog, monitor, icons, menu}`.

---

## 9. REMAINING FOR AGENT 03B

Everything below is **not** implemented in Part 1. Use the extension points in §3 rather than new
modules or new render paths.

1. **macOS-style icon magnification (full).**
   * Pure, tested magnification maths in `dock/layout.rs` (for example
     `magnified_slots(base, pointer, max_icon_size, magnification_radius) -> Vec<Rect>`),
     honouring `appearance.icon.max_icon_size`, `appearance.icon.magnification_radius` and
     `appearance.icon.magnification` (all three already persisted and exposed in the UI).
   * The window is sized for the *resting* layout today (`DockLayout::compute`); magnification
     needs extra vertical room - either grow the window by the magnification headroom (and keep
     `SHADOW_MARGIN` / hit-testing consistent) or render magnified icons in an overlay. Fix
     `DockView::gap_for` / drop hit-testing to match whichever layout is on screen.
   * Animate the scale per tile with `ChannelId::tile(index, slot)` + `AppModel::animate_channel`;
     request frames only while the pointer is over the dock and something is still settling.
   * Magnification must follow the `hover` switch and the master animation switch; with
     animations off, snap instead of animating.
2. **Interaction animation choreography.**
   * Hover lift / hover glow (`AnimationKind::Hover`), click press (`AnimationKind::Press`),
     launch bounce (`AnimationKind::Launch` + `Animated::with_overshoot` /
     `AppModel::animate_channel_with_overshoot`), add/remove and reorder transitions
     (`AnimationKind::Reorder`), show/hide slide (`AnimationKind::ShowHide` - today only the
     whole-dock opacity fade is wired).
   * Respect the per-feature switches, the master switch, `AnimationConfig::intensity`, the easing
     curve and the duration scaling. Nothing may schedule a frame when `AnimationHost::is_idle()`.
3. **Live preview refinement once magnification exists.** The preview card already uses
   `ui::glass::glass_panel`; extend it to show the magnified tile arrangement (a static "peak"
   state is enough) and the hover/launch look, without introducing a second renderer.
4. **Full accessibility + stability pass.** Motion reduction (Windows "show animations" setting is
   *not* read yet), magnification-specific contrast, tooltips that stay readable on Clear Glass,
   focus/keyboard access to the settings controls, a check that live setting changes do not
   flicker at 100/125/150/200 % DPI, and a pass over the `−/value/+` controls' hit areas.
5. **Full testing including magnification maths tests.** Magnification geometry, hover/click/launch
   channel state transitions, plus a **Windows target check and `cargo test` on Windows** -
   Part 1's Windows-only code was never type-checked in the sandbox (§4). Add a `windows-latest`
   CI job if possible.
6. **Deployment Persian preview page** (RTL, Persian text) describing the finished dock with
   screenshots/renders and the honest blur disclaimer. Part 1 deliberately did not create it.
7. **Final README/HANDOFF completion**: mark magnification, choreography and theming as done,
   remove the remaining "Planned" chips, and update the verification table with real Windows
   results.

Optional follow-ups worth considering (not required): a real DWM backdrop for the rounded panel,
tooltips in a separate popup window, a light theme for the settings window chrome, and measured
CPU/GPU numbers per performance mode.

---

# Appendix B - Handoff from Agent 02 (original text, unchanged)

# GlassDock - Handoff from Agent 02 (Dock engine, drag & drop, application management)

Written for **Agent 03**. Read section 3 ("What is NOT verified") first. Agent 01's original handoff is kept
unchanged in **Appendix A** (its architecture rules still apply).

## 1. Summary of Agent 02's work

Agent 02 turned the Agent 01 foundation into a functional launcher dock. Everything is built on top of the
existing interfaces (`AppModel`, `Config`, `Launcher`, `DockLayout`/`anchor_origin`, `NativeWindow`, event bus); nothing was
recreated and GPUI `=0.3.0` / `windows 0.62` / `Cargo.lock` were not changed (only extra `windows` *features*:
`Win32_UI_Controls`, `Win32_UI_Input_KeyboardAndMouse`).

| Area | Implemented | Where |
|---|---|---|
| Layout engine | `DockMetrics` + `DockLayout::compute` derive window, panel, grip and one slot per tile from icon size, spacing, padding, margin, corner radius, orientation and item count. Content-aware sizing, any number of items, insertion hit-testing (`gap_index`, `gap_marker`). Tiles are positioned from slots, not coordinates. | `src/dock/layout.rs`, `src/ui/root.rs` |
| Placement | Top / Bottom / Left / Right / Floating, drag by grip only (native `HTCAPTION`, so icon clicks can never move the dock), snap-to-edge on release (`snap_position`), position persisted per monitor. | `layout.rs`, `app.rs` (`settle_drag`) |
| Item model | `DockItem` gained `kind`, `icon`, `metadata` (schema v2). Add, remove, reorder (drag in the dock or ↑/↓ in settings), rename, change/reset icon, launch, health check (missing target / broken shortcut / missing working dir). | `config/settings.rs`, `application/item.rs`, `app.rs` |
| Supported types | `.exe`/`.com` (Application), `.lnk`/`.url` (Shortcut, `.lnk` to a folder becomes Folder), folders. Arbitrary files only through the file picker (kind `File`); **never** treated as executables. | `application/item.rs` |
| Drag & drop | Real OLE drop from Explorer through GPUI's Windows `IDropTarget` (`CF_HDROP`): enter / over / leave / drop, extension-only validation while moving (no file I/O), full validation + `.lnk` metadata extraction on a background thread, insertion marker between icons, red border for unsupported files, graceful rejection message. In-dock reordering uses GPUI's drag API. | `ui/root.rs`, `application/item.rs` |
| Auto-hide | Pure state machine (`AutoHide`), hide delay, reveal sensitivity, reveal by touching the screen edge **without polling**: the hidden dock shrinks to a thin strip window at the edge (the strip receives hover / drag-over events). Fade-in animation hook. Can never strand the dock (disabling reveals; tray "Show Dock" reveals). | `dock/behavior.rs`, `app.rs` |
| Always on top, lock | Existing topmost toggle kept; **Lock** removes the grip and disables moving, reordering, drop-adding and menu edits. | `app.rs`, `ui/root.rs` |
| Multi-monitor / DPI | `EnumDisplayMonitors` + `GetDpiForMonitor`; placement in physical pixels using the **target** monitor's scale; selection persisted by device name; disconnected monitor falls back to primary (saved id kept); `WM_DISPLAYCHANGE` / work-area changes re-place the dock (debounced). | `dock/monitor.rs`, `platform/windows/monitor.rs`, `tray.rs` |
| Icons | `PrivateExtractIconsW` (exe/dll/ico) + shell image list (folders, documents, `.url`), `.lnk` icon location resolution, custom png/jpg/bmp/gif/ico/exe/dll icons, DPI-bucketed sizes, in-memory bounded cache + persistent PNG disk cache (invalidated by size+mtime), background extraction, fallback tile. | `services/icon_cache.rs`, `platform/windows/icons.rs`, `ui/icon_service.rs`, `platform/png.rs` |
| Context menu | Native Win32 popup: Open, Run as administrator, Open file location, Rename, Change icon, Use default icon, Remove from Dock (Yes/No confirmation). Entries are disabled when not applicable (missing target, locked dock, `.url`). | `platform/windows/menu.rs`, `app.rs` |
| Settings | New controls for lock, monitor, spacing, padding, margin, corner radius, auto-hide delay/sensitivity, per-item rename/icon/reorder/remove (two-click remove). Schema v2 with v1 migration. | `ui/settings_view.rs`, `config/settings.rs` |

Design details and data flow: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## 2. Verification status (honest)

All commands were run in the Linux sandbox (Rust 1.100.1). **No Windows machine, no Wine.**

| Check | Result | Kind |
|---|---|---|
| `cargo fmt --check` | pass | real |
| `cargo test` (host, core crate) | `test result: ok. 105 passed; 0 failed` (54 from Agent 01 + 51 new) | real execution, **simulated environment** (mock backends / temp dirs / pure geometry; no Win32) |
| `cargo clippy --all-targets` (host) | 0 warnings | real |
| `cargo clippy --target x86_64-pc-windows-msvc --all-targets` | 0 warnings (includes GPUI, Win32 layer, UI and Windows-only unit tests) | real type-check, nothing executed |
| `cargo build --release` (host) | success (core + "Windows only" stub binary) | real, but not the Windows binary |
| Windows release `.exe` | **not built** (GPUI's build script needs real HLSL shaders from a Windows build; see Appendix A section 2) | - |
| Windows runtime behaviour | **NOT TESTED** | - |

New unit-test coverage: item ordering/insert/rename (`config::settings`), layout calculations, insertion hit-testing,
snapping, hidden-strip geometry (`dock::layout`), monitor selection/fallback/per-monitor scaling/offset round-trips
(`dock::monitor`), auto-hide state machine (`dock::behavior`), path validation + shortcut metadata + health
(`application::item`), icon cache keys/disk cache/source selection/eviction (`services::icon_cache`), PNG encoder
(`platform::png`), configuration persistence incl. a real Agent 01 -> v2 upgrade (`config::persistence`).

## 3. What is NOT verified (check these first on Windows 10)

1. Everything in Appendix A section 4 (transparency, tray, DPI, UAC, registry...) is still unverified.
2. **Drag & drop from Explorer**: drop an `.exe`, a `.lnk`, a folder and a `.txt`. Expect: marker between icons while hovering, red border
   + balloon for `.txt`. GPUI's `IDropTarget` always answers `DROPEFFECT_COPY` for `CF_HDROP`, including for rejected files (the cursor
   shows "copy"; rejection is visual + balloon only). If drops never arrive, check that `WS_EX_NOACTIVATE`-like focus behaviour is not interfering.
3. **Grip dragging uses the native modal move loop.** `on_dock_bounds_changed` ignores echoes for 600-800 ms after our own `SetWindowPos`
   (`placing_until`) and waits until the mouse button is released before snapping (`primary_button_down`). Verify that dragging never fights the
   user, that snapping to an edge works, and that the dock does not "jump" after releasing.
4. **Auto-hide strip**: verify the collapsed window really receives `on_hover` (the strip is `reveal_strip_px(sensitivity) * scale` thick) and that
   GPUI sends a hover-end when the pointer leaves the window. If hover-end is not delivered the dock merely stays open (never stranded).
5. **Mixed-DPI monitors**: moving the dock across monitors triggers `WM_DPICHANGED`; `apply_rect` re-asserts the rectangle once after 120 ms.
   Verify sizes/positions on a 100 % + 150 % pair and after unplugging a monitor.
6. **Icons**: check `.lnk` with custom icon locations, UWP shortcuts, folders, 256 px icons (`SHGetImageList` jumbo path) and that the alpha
   channel is correct (icons come out of `GetDIBits` as straight alpha; old icons use the AND mask).
7. The context menu runs `TrackPopupMenuEx` in a foreground task. Verify it dismisses on outside click and that the dock does not auto-hide while open.
8. `show: false` in `dock_window_options` is applied and the window is shown after positioning (`dock_window_ready`). If GPUI ignores it
   the dock only flashes at an approximate position first.
9. Performance was never measured (no CPU/RAM numbers).

## 4. Known limitations

* No tooltips/labels on hover (the window is exactly the panel size, so they would be clipped). A taller window or a second popup is needed.
* Rename and "Change icon" are in the **Settings window** (the dock's context menu opens it). The rename editor is a minimal line editor: no IME,
  clipboard, caret movement or selection. A proper GPUI text input component is needed.
* Click-through (`WS_EX_TRANSPARENT`) is deliberately **not implemented**: it cannot be made safe for a window that must also accept clicks.
* The shadow margin around the panel (14 px) belongs to the window and therefore captures mouse input.
* `WS_EX_NOACTIVATE` is still not applied (clicking the dock can take focus; a drop activates the app, as GPUI calls `activate`).
* Always-on-top is applied once; Windows may reorder other topmost windows above the dock (no polling by design).
* Dropping non-file data (text, URLs, browser tabs) is not supported (GPUI's drop target only accepts `CF_HDROP`).
* Dock items must still be absolute paths. UWP/packaged apps can only be added through their `.lnk` shortcuts.
* The floating position is stored relative to the monitor work area in logical pixels; if the monitor's scale changes the dock keeps the same
  logical offset.
* Items are limited by screen size only; there is no wrapping/overflow scrolling when the dock is wider than the monitor (it is clamped).
* Magnification, Liquid Glass blur, theming, installer and signing are not started (Agent 03+).

## 5. Interfaces to keep

* `config::{Config, DockItem, DockSettings, ItemKind}` - schema **v2** (`SCHEMA_VERSION = 2`; v1 files migrate in `settings::migrate`). New fields need serde defaults.
* `Config::{insert_item_at, move_item, rename_item, set_item_icon}`: `move_item` takes the **pre-move gap index**.
* `dock::layout::{DockMetrics, DockLayout, place_window, snap_position, hidden_strip}` and `dock::monitor::{MonitorInfo, select_monitor, place_on_monitor}`.
* `dock::behavior::{AutoHide, Step}`: feed events, execute the returned `Step` (`AppModel::run_step`).
* `application::item::{validate_path, quick_class, describe_path, triage, check_health}`.
* `services::icon_cache::{IconExtractor, DiskCache, load_png, icon_source_for}` (Win32 implementation: `platform::windows::icons::WinIconExtractor`).
* `AppModel::{add_paths, handle_drop, move_item, rename_item, show_item_menu, pointer_over_dock, drag_activity}`.
* The rules in Appendix A section 3 (re-entrancy, no blocking I/O on the UI thread, `extern "system"` callbacks must not panic).

## 6. Suggested scope for Agent 03

1. **Run the checklist in section 3 on Windows 10** and fix what breaks (highest value).
2. Magnification and real glass (Appendix A section 7, items 2 and 4). `DockLayout` already exposes per-slot rectangles: add a magnified variant that is pure and tested.
3. A tooltip/label window and a proper text input component (rename in place on the dock).
4. `WS_EX_NOACTIVATE` evaluation, topmost re-assertion on `WM_ACTIVATEAPP`-style events (no polling), taskbar-edge awareness.
5. Windows CI job that builds the release exe and runs the Windows-only tests (`cargo test` on `windows-latest`).

## 7. Reproducing the checks

```bash
rustup toolchain install stable && rustup target add x86_64-pc-windows-msvc
sudo apt-get install -y llvm          # llvm-rc for GPUI's build script
cargo fmt --check && cargo test && cargo clippy --all-targets
cargo clippy --target x86_64-pc-windows-msvc --all-targets   # debug only; --release needs GPUI_SHADERS_DIR
cargo build --release
```
2 GB RAM sandboxes need swap (the `windows` crate) or `CARGO_BUILD_JOBS=2`.

---

# Appendix A - Handoff from Agent 01 (original text)


Everything below is written for the next coding agent. Read **section 4** (what is *not* verified) first.

### A1. Summary

GlassDock is a Rust + GPUI floating dock for Windows 10. Agent 01 delivered the architecture, the dock
window, native tray integration, launching (exe / `.lnk` / documents / folders), versioned persistence,
portable mode, startup registration, logging, a basic settings window and unit tests.
It does **not** yet show application icons, magnify, blur, auto-hide or accept drag & drop.

### 2. Technical feasibility findings (GPUI on Windows)

| Question | Finding |
|---|---|
| Toolchain | Rust stable **1.100.1** was installed in the sandbox. GPUI makes no MSRV promise ("tracks latest stable"); `gpui-macros 0.3.0` needs 1.100 (`trim_prefix_suffix`). `Cargo.toml` sets `rust-version = "1.100"`. |
| GPUI release | **`gpui 0.3.0` / `gpui_platform 0.3.0`** on crates.io (published 2026-12-09 from the standalone `zed-industries/gpui` repo; previous was 0.2.2). Pinned with `=0.3.0`. GPUI is pre-1.0 and breaks APIs often: **do not float the version**. |
| Windows support | Win32 windowing (`gpui_platform_windows`), DirectWrite text, **Direct3D 11** renderer (`gpui_renderer_d3d11`). `gpui_platform` needs no features on Windows. |
| `windows` crate | GPUI uses `windows 0.62`; GlassDock uses the same version to avoid duplicates. |
| Event loop | Plain `GetMessageW`/`DispatchMessageW` on the main thread, so our hidden tray window is serviced by it. No extra thread. |
| `open_window` | Asynchronous in 0.3.0: returns a `Task`; the build closure runs later. The native `HWND` is captured inside that closure. |
| Window kinds | `WindowKind::PopUp` = `WS_EX_TOOLWINDOW \| WS_EX_TOPMOST`, no frame: ideal for the dock. |
| Build requirements | `rc.exe` (manifest embedding) and `fxc.exe` (HLSL shaders) at build time => MSVC + Windows SDK. |
| **Cross-compile blocker** | On a non-Windows host GPUI's `build.rs` writes **placeholder shaders in debug** and **panics in release** unless `GPUI_SHADERS_DIR` points to real `.cso` files from a Windows build. A binary cross-built from Linux therefore cannot render and **must never be shipped**. Linux can only *type-check* the Windows code. |
| Windows 10 floor | GPUI documents no minimum Windows build. Assumption: Windows 10 1809+ with a D3D11-capable GPU. **Untested.** If transparency or the D3D11 device fails on old GPUs, GPUI has a wgpu renderer (`gpui_renderer_wgpu`) as a possible alternative; do not switch without evidence. |
| Framework | GPUI was kept. No blocker prevents using it. |

### 3. Architecture

```
tray WndProc ──AppEvent──► EventSender ─► (futures mpsc) ─► foreground task ─► AppModel::handle_event
                                                                                   │
GPUI views (DockView, SettingsView) ◄── observe/notify ── AppModel (Entity) ───────┤
                                                                                   ├─► NativeWindow (SetWindowPos/ShowWindow, deferred)
                                                                                   ├─► ConfigStore::save (background executor)
                                                                                   ├─► startup::apply (background executor)
                                                                                   └─► Launcher::launch (background executor)
```

* **Core (all hosts, unit-tested):** `config`, `application`, `dock::{state,layout}`, `services`, `utils`, `platform::icon_raster`.
* **Windows only:** `app`, `ui`, `dock::window`, `platform::windows::*`. Gated with `#[cfg(windows)]`; GPUI and `windows` are
  `[target.'cfg(windows)'.dependencies]`, so non-Windows hosts build and test the core quickly.
* **`AppModel` (`src/app.rs`)** is the single owner of mutable state: config, tray, dock/settings window handles. Views only read it
  and call its methods. Settings changes go through `AppModel::update_config(cx, |c| ...)`, which diffs old/new, runs side effects
  (startup entry, topmost, relayout) and persists in the background.
* **Lazy windows:** the dock window is created on first show; the settings window only on demand (and is destroyed on close).
  A tray-only start allocates no swap chain.
* **Idle behaviour:** no timers, no polling, no animation loops. GPUI redraws only after `cx.notify()`. The only timer is a 500 ms
  save debounce armed while the dock is being dragged.

### Rules that matter (violating them causes crashes)

1. **Re-entrancy:** never call `SetWindowPos`/`ShowWindow`/`SetWindowLongPtr` on a GPUI window while inside `Entity::update`.
   Use `AppModel::run_native` (defers to a foreground task), as GPUI itself does for `resize`/`activate`.
2. **No blocking I/O** (file, registry, process launch, COM) on the UI thread. Use `cx.background_executor().spawn(...)`.
3. **Win32 callbacks must not panic** (`extern "system"`): keep `tray_wndproc` allocation- and unwrap-free.
4. `gen` is a reserved word in edition 2024 (use `generation`).
5. `gpui::Window::window_handle()` (inherent, GPUI type) shadows `raw_window_handle::HasWindowHandle::window_handle`; call the trait fully qualified.

### 4. Verification status (honest)

| Check | Result |
|---|---|
| `cargo fmt --check` | pass |
| `cargo test` (Linux host, core crate) | test result: ok. 54 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s |
| `cargo clippy --all-targets` (Linux host) | 0 warnings/errors |
| `cargo check --target x86_64-pc-windows-msvc` (debug, includes GPUI, Win32 layer, UI) |     Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.94s |
| `cargo clippy --target x86_64-pc-windows-msvc --all-targets` | 0 warnings/errors |
| `cargo build --release` (Linux host: builds the core + "Windows only" stub binary) |     Finished `release` profile [optimized] target(s) in 12.18s |
| Windows release `.exe` | **Not built.** Needs a Windows machine (shaders, see section 2). |
| **Any Windows runtime test** (window, transparency, tray, menu, launching, registry, DPI, portable mode) | **NOT PERFORMED.** The sandbox is Linux with no Windows/Wine. |
| Windows-only unit tests (3: startup command quoting, tile initial/hue) | Compiled, **not executed**. |
| Memory / CPU usage | **Not measured.** No target is promised. |

### First things to do on a real Windows 10 machine (ordered)

1. `cargo build --release` and run. Confirm: dock appears bottom-centre, no Taskbar button, not in Alt+Tab.
2. **Transparency:** is the area around the glass panel truly transparent? If it is black, investigate `WindowBackgroundAppearance::Transparent`
   with DirectComposition on that GPU (`dock/window.rs`).
3. Tray: icon visible; right-click menu; double-click toggles (a left-click-timing fallback exists in `tray.rs` because v4 icons may not send `WM_LBUTTONDBLCLK`); Explorer restart re-adds the icon.
4. Clicking tiles / the `+` file picker / the `≡` tile; dragging via the grip; check `custom_origin` is saved in `settings.json`.
5. DPI: 125 % / 150 % scaling; `primary_work_area_logical` uses system DPI; verify dock placement above the Taskbar.
6. Launch a `.lnk` with arguments and a working directory; launch an exe that needs admin (UAC fallback); launch a missing file (balloon).
7. Startup toggle: check `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; Task-Manager-disabled state is cleared on enable.
8. Portable mode: `portable.flag` next to the exe => nothing written to `%APPDATA%`.
9. Measure idle CPU and working set (Task Manager / `Get-Process`) before promising any RAM target.
10. Consider `-C target-feature=+crt-static` (as Zed does) so Windows 10 needs no VC++ redistributable; **not applied** because it could not be link-tested here.

### 5. Known limitations

* Tiles show a coloured initial, not the real icon (icon pipeline = next milestone; `ShortcutInfo.icon` already carries the icon location).
* No tooltips on the dock: the window is exactly as large as the panel, so tooltips would be clipped. A taller window or a second popup window is needed.
* Position uses the **primary** monitor work area only. No hot-plug or per-monitor DPI handling.
* Dock items must be **absolute paths**. Relative/portable-relative targets (needed for true portable app lists on changing drive letters) are not implemented.
* A second launch just exits; it does not ask the running instance to show its dock (add a named-pipe/`WM_COPYDATA` message later).
* `WS_EX_NOACTIVATE` is not applied (see `platform/windows/window.rs`); clicking the dock may take focus.
* `ThemeMode`, `animations_enabled`, `PerformanceMode`, `auto_hide` are persisted but have no effect ("Planned" in UI).
* The settings window is dark-only. The "glass" panel is a translucent gradient, **not** a real blur/refraction.
* Shortcut `SW_SHOWMINIMIZED`/`MAXIMIZED` run mode is ignored; UWP shortcuts go through the shell.
* No installer; no code signing; no auto-update.
* `Cargo.lock` is included. `windows-manifest` feature: GPUI embeds its manifest regardless (via `gpui_platform`), so `rc.exe` is required on Windows.

### 6. Stable interfaces (please keep)

* `config::{Config, DockItem, DockSettings, ...}`: serde schema, `SCHEMA_VERSION = 1`. Add fields with defaults; bump + `migrate()` for breaking changes.
* `config::{ConfigStore, AppPaths, StorageMode}`, `PORTABLE_MARKER = "portable.flag"`.
* `application::{Launcher, LaunchRequest, LaunchBackend, ShortcutInfo}`.
* `services::{AppEvent, EventSender, channel}`: add variants freely (`#[non_exhaustive]`).
* `dock::layout::{dock_size, anchor_origin, Rect}`: pure geometry; extend for magnification/multi-monitor here.
* `AppModel::{update_config, launch_item, show_dock, hide_dock, open_settings, report}` and `app::edit_config`.
* `platform::windows::window::NativeWindow`, `tray::Tray`, `startup`, `process`.

### 7. Suggested scope for Agent 02

1. Icon pipeline: extract icons (`SHGetFileInfo`/`IShellItemImageFactory`/`PrivateExtractIconsW`), decode `ShortcutInfo.icon`, cache PNG/raw in `AppPaths.cache_dir` lazily on a background thread, render with `gpui::img`/`RenderImage`. Keep memory bounded (size-capped LRU).
2. Magnification: per-tile scale from pointer proximity computed in `dock::layout` (pure + tested); animate only while the pointer is over the dock; stop requesting frames when idle.
3. Window sizing for magnification/tooltips (taller transparent window, click-through where empty) and `WS_EX_NOACTIVATE` evaluation.
4. Real glass: DWM blur-behind / acrylic through `WindowBackgroundAppearance::Blurred` (check Windows 10 behaviour) with a fallback to the current gradient.
5. Drag & drop reorder/add (GPUI `on_drop` + native file drops) and per-item context menu (edit args, remove).
6. Replace "Planned" settings progressively; keep the tag until behaviour is real.

### 8. Reproducing the Linux-side checks

```bash
rustup toolchain install stable && rustup target add x86_64-pc-windows-msvc
sudo apt-get install -y llvm            # provides llvm-rc, needed by GPUI's build.rs for the manifest
cargo test
cargo check --target x86_64-pc-windows-msvc     # debug only; --release panics without GPUI_SHADERS_DIR
```
The sandbox had 2 GB RAM: compiling the `windows` crate needed swap (a 6 GB swapfile) or `-j1`.
