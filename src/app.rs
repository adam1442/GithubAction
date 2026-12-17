//! Application bootstrap, lifecycle and the central [`AppModel`] (Windows only).
//!
//! # Threading model
//!
//! Everything runs on GPUI's main thread. Blocking work (settings writes, registry access,
//! process launching) is pushed to GPUI's background executor and its result is delivered back
//! through a foreground task. The tray's window procedure only enqueues [`AppEvent`]s; a single
//! foreground task drains them. When nothing happens, nothing runs: there are no timers or
//! polling loops (the only timer is a 500 ms save debounce armed while the dock is being dragged).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Entity, PathPromptOptions, QuitMode, SharedString, WindowHandle, point,
    px, size,
};

use crate::animation::{ChannelId, SlideVector, slide_distance};
use crate::appearance::GlassResolved;
use crate::application::folder_stack::{Listing, StackCache};
use crate::application::item::{DropReport, ItemHealth, check_health, triage};
use crate::application::search::{self, Candidate, Source};
use crate::application::{LaunchRequest, Launcher, SystemBackend, system_launcher};
use crate::config::profiles::ProfileError;
use crate::config::settings::{DockItem, DockPosition, ItemKind};
use crate::config::{AppPaths, Config, ConfigStore, LoadStatus};
use crate::dock::behavior::{AutoHide, Step};
use crate::dock::layout::{
    ACTION_TILES, DockLayout, DockMetrics, Rect, SNAP_DISTANCE, hidden_strip, nearest_edge,
    reveal_strip_px, snap_position,
};
use crate::dock::magnify::{
    Grow, MagnifyParams, PointerSample, headroom, magnification_scales, nearest_index,
    redistribute_centers, tile_rect,
};
use crate::dock::monitor::{
    MonitorInfo, monitor_for_point, offset_for_origin, place_on_monitor, select_monitor,
};
use crate::dock::window::dock_window_options;
use crate::dock::{DockCommand, DockState};
use crate::platform::windows::dialog;
use crate::platform::windows::menu::{self, ItemCommand, ItemMenuOptions};
use crate::platform::windows::monitor as win_monitor;
use crate::platform::windows::process::{self, SingleInstance};
use crate::platform::windows::startup;
use crate::platform::windows::tray::{BalloonKind, Tray, TrayState};
use crate::platform::windows::window::{NativeWindow, cursor_position, primary_button_down};
use crate::services::event_bus::{self, AppEvent, EventReceiver, EventSender};
use crate::services::icon_cache::bucket_px;
use crate::services::logging;
use crate::ui::animation_host::{AnimationHost, REVEAL_CHANNEL};
use crate::ui::icon_service::{IconService, IconSlotKey, load_blocking};
use crate::ui::popup::{SearchView, StackPopup, popup_options};
use crate::ui::root::DockView;
use crate::ui::settings_view::{SettingsView, settings_window_options};
use crate::utils::cli::CliArgs;
use crate::{APP_NAME, APP_VERSION};

/// Everything produced before GPUI starts, handed to the GPUI start-up callback.
struct Boot {
    paths: AppPaths,
    store: Arc<ConfigStore>,
    config: Config,
    events: EventSender,
    receiver: EventReceiver,
    open_settings: bool,
}

/// Entry point called by [`crate::run`].
pub fn run() -> ExitCode {
    let args = CliArgs::parse(std::env::args().skip(1));
    if args.show_help {
        dialog::show_info(APP_NAME, CliArgs::HELP);
        return ExitCode::SUCCESS;
    }
    if args.show_version {
        dialog::show_info(APP_NAME, &format!("{APP_NAME} {APP_VERSION}"));
        return ExitCode::SUCCESS;
    }
    if args.remove_startup {
        // Used by uninstallers: succeeds when the entry is already gone.
        return match startup::disable() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                dialog::show_error(
                    APP_NAME,
                    &format!("Could not remove the startup entry.\n\n{err}"),
                );
                ExitCode::FAILURE
            }
        };
    }

    let paths = match AppPaths::detect() {
        Ok(paths) => paths,
        Err(err) => {
            dialog::show_error(
                APP_NAME,
                &format!("GlassDock could not prepare its data folders.\n\n{err}"),
            );
            return ExitCode::FAILURE;
        }
    };
    let logging_ready = logging::init(&paths.log_dir);
    logging::install_panic_hook();
    tracing::info!(
        version = APP_VERSION,
        mode = paths.mode.label(),
        config_dir = %paths.config_dir.display(),
        logging_ready,
        "GlassDock starting"
    );
    if let Some(reason) = &paths.fallback_reason {
        tracing::warn!(%reason, "storage fallback");
    }
    for arg in &args.unknown {
        tracing::warn!(%arg, "ignoring unknown command-line argument");
    }

    // Keep the guard alive for the whole run; dropping it releases the mutex.
    let _instance = match SingleInstance::acquire() {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            tracing::info!("another GlassDock instance is already running; exiting");
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            tracing::warn!(%err, "single-instance check failed; continuing without it");
            None
        }
    };

    let store = Arc::new(ConfigStore::new(paths.settings_file()));
    let outcome = store.load();
    match &outcome.status {
        LoadStatus::Created => tracing::info!("created default settings"),
        LoadStatus::Loaded => tracing::info!("settings loaded"),
        LoadStatus::Migrated { from } => tracing::info!(from, "settings migrated"),
        LoadStatus::NewerSchema { found, backup } => {
            tracing::warn!(found, ?backup, "settings were written by a newer GlassDock")
        }
        LoadStatus::Recovered { backup, reason } => {
            tracing::warn!(%reason, ?backup, "settings were unreadable; defaults restored")
        }
    }

    let (events, receiver) = event_bus::channel();
    let boot = Boot {
        paths,
        store,
        config: outcome.config,
        events,
        receiver,
        open_settings: args.open_settings,
    };

    gpui_platform::application()
        // The dock lives in the tray: closing the settings window (or hiding the dock) must not
        // end the process. Only AppEvent::Exit quits.
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| bootstrap(cx, boot));

    tracing::info!("GlassDock stopped");
    ExitCode::SUCCESS
}

/// Runs inside GPUI once the platform is ready.
fn bootstrap(cx: &mut App, boot: Boot) {
    let Boot {
        paths,
        store,
        config,
        events,
        mut receiver,
        open_settings,
    } = boot;

    let tray = match Tray::new(events.clone(), APP_NAME) {
        Ok(tray) => Some(tray),
        Err(err) => {
            tracing::error!(%err, "could not create the tray icon");
            None
        }
    };
    let tray_available = tray.is_some();
    let startup_status = paths.fallback_reason.clone();
    let model = cx.new(|_| AppModel::new(paths, store, config, tray));

    // Single consumer of the event bus. Awaiting the receiver parks the task until the tray (or
    // any other producer) sends something: no polling.
    let pump = model.clone();
    cx.spawn(async move |cx| {
        while let Some(event) = receiver.recv().await {
            cx.update(|cx| pump.update(cx, |model, cx| model.handle_event(event, cx)));
        }
    })
    .detach();

    model.update(cx, |model, cx| {
        model.start(cx, open_settings, tray_available);
        if let Some(message) = startup_status {
            model.report(cx, "Storage notice", &message, BalloonKind::Warning);
        }
    });
}

/// A created dock window.
struct DockWindow {
    #[allow(dead_code)] // Kept to own the window handle for future per-window operations.
    handle: WindowHandle<DockView>,
    native: NativeWindow,
}

/// Central application state shared (as a GPUI entity) by the dock and settings views.
pub struct AppModel {
    paths: AppPaths,
    store: Arc<ConfigStore>,
    config: Config,
    launcher: Arc<Launcher<SystemBackend>>,
    tray: Option<Tray>,
    dock: DockState,
    dock_window: Option<DockWindow>,
    dock_creating: bool,
    settings_window: Option<WindowHandle<SettingsView>>,
    settings_opening: bool,
    search_window: Option<WindowHandle<SearchView>>,
    search_opening: bool,
    stack_window: Option<WindowHandle<StackPopup>>,
    stack_opening: bool,
    stack_cache: StackCache,
    /// Start-menu shortcuts for quick search: scanned lazily, once, never in the background.
    start_menu: Option<(Instant, Vec<Candidate>)>,
    start_menu_scanning: bool,
    /// Last launched dock item, to swallow double-clicks / repeated requests.
    last_launch: Option<(u64, Instant)>,
    status: Option<SharedString>,
    // ---- multi-monitor placement
    monitors: Vec<MonitorInfo>,
    /// Where the dock window *should* be (physical px); used to tell user drags from ours.
    expected_rect: Rect,
    /// Bounds notifications before this instant are echoes of our own `SetWindowPos`.
    placing_until: Instant,
    /// Latest user-dragged window rectangle waiting for the drag to settle.
    drag_rect: Option<Rect>,
    drag_generation: u64,
    display_generation: u64,
    // ---- behaviour
    autohide: AutoHide,
    hide_generation: u64,
    drag_idle_generation: u64,
    reveal_epoch: u64,
    // ---- appearance / animation
    /// Whether Windows is currently in dark app mode (read once at start-up and on display /
    /// theme refresh; no polling).
    system_dark: bool,
    /// The animation engine host: owns the frame clock and every animation channel.
    animations: AnimationHost,
    /// Pointer along the dock axis (logical window px) and whether it is over the dock.
    pointer_axis: Option<f32>,
    /// Index of the hovered tile (resting layout) and of the pressed tile.
    hovered: Option<usize>,
    pressed: Option<usize>,
    /// Per-tile animation channels for the last frame (slot -> channel id), used to retire the
    /// channels of removed items.
    tile_channels: Vec<u64>,
    /// Tile ids that are still animating in (added) or out (removed), with their channel ids.
    retired_channels: Vec<ChannelId>,
    // ---- items
    icons: IconService,
    health: BTreeMap<u64, ItemHealth>,
    rename_request: Option<u64>,
}

impl AppModel {
    fn new(paths: AppPaths, store: Arc<ConfigStore>, config: Config, tray: Option<Tray>) -> Self {
        let icons = IconService::new(paths.cache_dir.join("icons"));
        let system_dark = crate::platform::windows::theme::system_prefers_dark();
        let animations = AnimationHost::new(
            &config.appearance.glass,
            &config.appearance.animation,
            &config.appearance.icon,
        );
        let mut monitors = win_monitor::enumerate();
        if monitors.is_empty() {
            monitors.push(fallback_monitor());
        }
        Self {
            paths,
            store,
            config,
            launcher: Arc::new(system_launcher()),
            tray,
            dock: DockState::default(),
            dock_window: None,
            dock_creating: false,
            settings_window: None,
            settings_opening: false,
            search_window: None,
            search_opening: false,
            stack_window: None,
            stack_opening: false,
            stack_cache: StackCache::default(),
            start_menu: None,
            start_menu_scanning: false,
            last_launch: None,
            status: None,
            monitors,
            expected_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            placing_until: Instant::now(),
            drag_rect: None,
            drag_generation: 0,
            display_generation: 0,
            autohide: AutoHide::default(),
            hide_generation: 0,
            drag_idle_generation: 0,
            reveal_epoch: 0,
            system_dark,
            animations,
            pointer_axis: None,
            hovered: None,
            pressed: None,
            tile_channels: Vec::new(),
            retired_channels: Vec::new(),
            icons,
            health: BTreeMap::new(),
            rename_request: None,
        }
    }

    // ---- read access for views -------------------------------------------------------------

    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }
    pub fn dock_visible(&self) -> bool {
        self.dock.visible
    }
    pub fn status(&self) -> Option<&SharedString> {
        self.status.as_ref()
    }
    pub fn monitors(&self) -> &[MonitorInfo] {
        &self.monitors
    }
    /// Whether the dock is drawn in full (always `true` unless auto-hide collapsed it).
    pub fn revealed(&self) -> bool {
        self.autohide.is_revealed()
    }
    /// Changes every time the dock is revealed. Kept for diagnostics/tests; the fade itself now
    /// lives in the shared animation engine (`reveal_opacity`).
    #[allow(dead_code)]
    pub fn reveal_epoch(&self) -> u64 {
        self.reveal_epoch
    }
    /// Whether Windows is in dark app mode (`AppearanceMode::Auto` resolves against this).
    pub fn system_dark(&self) -> bool {
        self.system_dark
    }
    /// The Liquid Glass configuration resolved for the current appearance mode. This is the
    /// **single** input of the glass renderer (see `ui::glass`).
    pub fn glass(&self) -> GlassResolved {
        self.config.appearance.glass.resolve(self.system_dark)
    }
    /// The animation host (read-only: `begin_frame` needs `&mut`).
    pub fn animations(&self) -> &AnimationHost {
        &self.animations
    }
    /// Mutable access to the animation host, for the dock view's frame callback.
    pub fn animations_mut(&mut self) -> &mut AnimationHost {
        &mut self.animations
    }
    pub fn item_health(&self, id: u64) -> Option<&ItemHealth> {
        self.health.get(&id)
    }
    /// The layout derived from the current settings (pure; recomputed on demand).
    pub fn layout(&self) -> DockLayout {
        DockLayout::compute(
            DockMetrics::with_headroom(&self.config.dock, &self.config.appearance.icon),
            self.config.dock.orientation,
            self.config.items.len() + ACTION_TILES,
        )
    }

    /// Resting layout **without** magnification/tooltip headroom (the pure icon row), used to
    /// compute where the icons sit before the effect is applied.
    pub fn resting_layout(&self) -> DockLayout {
        DockLayout::compute(
            DockMetrics::from_settings(&self.config.dock),
            self.config.dock.orientation,
            self.config.items.len() + ACTION_TILES,
        )
    }

    /// Magnification parameters resolved from the current settings (disabled when the feature,
    /// the animations or the performance mode switch it off).
    pub fn magnify_params(&self) -> MagnifyParams {
        let icon = &self.config.appearance.icon;
        let base = f32::from(self.config.dock.icon_size);
        if !icon.magnification || !self.config.appearance.animation.enabled {
            return MagnifyParams::disabled(base);
        }
        // Performance mode: magnification runs with a fixed, snappy interpolation (the frame
        // budget matters more than the curve); Balanced/Quality use the configured smoothness.
        let params = MagnifyParams::from_settings(base, icon);
        if self.config.appearance.glass.performance
            == crate::appearance::PerformanceMode::Performance
        {
            MagnifyParams {
                max_scale: 1.0 + (params.max_scale - 1.0) * 0.85,
                ..params
            }
        } else {
            params
        }
    }

    /// The headroom reserved for magnification and tooltips (logical px), re-exported for the
    /// settings window's diagnostics line.
    pub fn headroom_logical(&self) -> (f32, f32, f32) {
        let icon = &self.config.appearance.icon;
        let base = f32::from(self.config.dock.icon_size);
        let params = if icon.magnification {
            MagnifyParams::from_settings(base, icon)
        } else {
            MagnifyParams::disabled(base)
        };
        let room = headroom(
            base,
            &params,
            f32::from(self.config.dock.padding),
            crate::dock::layout::SHADOW_MARGIN,
            icon.tooltips,
        );
        (room.main_each, room.main_each, room.cross_far)
    }
    /// Ready icon for `item` at the current size, or `None` (draw the fallback tile).
    pub fn icon_for(&self, item: &DockItem) -> Option<Arc<gpui::Image>> {
        self.icons.get(&IconSlotKey::new(item, self.icon_px()))
    }
    fn icon_px(&self) -> u32 {
        bucket_px(f32::from(self.config.dock.icon_size), self.monitor().scale)
    }
    /// A pending "rename this item" request from the dock context menu (consumed by settings).
    pub fn take_rename_request(&mut self) -> Option<u64> {
        self.rename_request.take()
    }
    pub fn has_rename_request(&self) -> bool {
        self.rename_request.is_some()
    }

    // ---- lifecycle -------------------------------------------------------------------------

    fn start(&mut self, cx: &mut Context<Self>, force_settings: bool, tray_available: bool) {
        self.apply_startup_setting(cx);
        let step = self.autohide.configure(
            self.config.dock.auto_hide,
            Duration::from_millis(u64::from(self.config.dock.auto_hide_delay_ms)),
        );
        let _ = step; // The timer is armed once the dock window exists (dock_window_ready).
        self.ensure_icons(cx);
        self.refresh_health(cx);
        if !self.config.general.minimal_background {
            let disk = self.icons.disk();
            cx.background_executor()
                .spawn(async move {
                    disk.prune(Duration::from_secs(60 * 60 * 24 * 30));
                })
                .detach();
        }
        self.sync_tray_state();
        self.sync_hotkey(true);
        // Without a tray icon the user would have no way to reach or quit the app, so fall back
        // to showing the dock and the settings window.
        let tray_only = self.config.general.tray_only && tray_available;
        let show_dock = (self.config.general.show_dock_on_startup && !tray_only) || !tray_available;
        if show_dock {
            self.show_dock(cx);
        }
        if force_settings
            || (!self.config.general.start_minimized_to_tray && !tray_only)
            || !tray_available
        {
            self.open_settings(cx);
        }
    }

    fn handle_event(&mut self, event: AppEvent, cx: &mut Context<Self>) {
        tracing::debug!(?event, "event");
        match event {
            AppEvent::ShowDock => self.show_dock(cx),
            AppEvent::HideDock => self.hide_dock(cx),
            AppEvent::ToggleDock => {
                if self.dock.visible {
                    self.hide_dock(cx)
                } else {
                    self.show_dock(cx)
                }
            }
            AppEvent::OpenSettings => self.open_settings(cx),
            AppEvent::LaunchItem(id) => self.launch_item(id, cx),
            AppEvent::ToggleSearch => self.toggle_search(cx),
            AppEvent::ToggleLock => {
                self.update_config(cx, |c| c.dock.locked = !c.dock.locked);
            }
            AppEvent::SwitchProfile(id) => self.switch_profile(id, cx),
            AppEvent::LaunchRecent(index) => {
                if let Some(entry) = self.config.recent.entries.get(index).cloned() {
                    self.launch_path(entry.label, entry.target, true, cx);
                }
            }
            AppEvent::DisplayChanged => self.on_display_changed(cx),
            AppEvent::Exit => self.exit(cx),
        }
    }

    /// Graceful shutdown: flush settings (synchronously, deliberately: the process is about to
    /// end and a background write could be lost), remove the tray icon, quit GPUI.
    pub fn exit(&mut self, cx: &mut Context<Self>) {
        tracing::info!("exit requested");
        if let Err(err) = self.store.save(&self.config) {
            tracing::error!(%err, "could not save settings on exit");
        }
        self.tray = None; // Drop removes the tray icon and releases the global shortcut.
        cx.quit();
    }

    // ---- dock visibility -------------------------------------------------------------------

    pub fn show_dock(&mut self, cx: &mut Context<Self>) {
        self.dock.apply(DockCommand::Show);
        if let Some(window) = &self.dock_window {
            let native = window.native;
            self.run_native(cx, move || native.show_no_activate());
            // Showing from the tray must always produce a usable dock, even when auto-hide had
            // collapsed it; the hide timer is re-armed afterwards.
            let step = self.autohide.force_reveal();
            self.run_step(step, cx);
        } else if !self.dock_creating {
            self.create_dock_window(cx);
        }
        self.sync_tray();
        cx.notify();
    }

    pub fn hide_dock(&mut self, cx: &mut Context<Self>) {
        self.dock.apply(DockCommand::Hide);
        if let Some(window) = &self.dock_window {
            let native = window.native;
            self.run_native(cx, move || native.hide());
        }
        self.sync_tray();
        cx.notify();
    }

    fn sync_tray(&self) {
        self.sync_tray_state();
    }

    /// Pushes the data the tray menu needs (visibility, lock, profiles, recents, double-click
    /// action). Called only when one of those changes; the tray builds its menu on demand.
    fn sync_tray_state(&self) {
        let Some(tray) = &self.tray else { return };
        let c = &self.config;
        tray.set_state(TrayState {
            dock_visible: self.dock.visible,
            locked: c.dock.locked,
            search_enabled: c.search.enabled,
            double_click: c.general.tray_double_click,
            profiles: c
                .profiles
                .list
                .iter()
                .map(|p| (p.id, p.name.clone()))
                .collect(),
            active_profile: c.profiles.active,
            recents: if c.recent.enabled {
                c.recent.entries.iter().map(|e| e.label.clone()).collect()
            } else {
                Vec::new()
            },
        });
    }

    /// Registers the quick-search shortcut with Windows. `startup` also reports a conflict.
    fn sync_hotkey(&self, report_conflict: bool) {
        let Some(tray) = &self.tray else { return };
        if let Err(err) = tray.set_hotkey(self.config.search.hotkey()) {
            tracing::warn!(%err, shortcut = %self.config.search.shortcut, "could not register the search shortcut");
            if report_conflict {
                tray.notify(
                    "Quick Search",
                    &format!(
                        "The shortcut {} is already used by another program. Choose a different one in Settings.",
                        self.config.search.shortcut
                    ),
                    BalloonKind::Warning,
                );
            }
        }
    }

    /// Runs a native window call outside GPUI's application borrow (see `platform::windows`).
    fn run_native(&self, cx: &mut Context<Self>, call: impl FnOnce() + 'static) {
        cx.spawn(async move |_, _| call()).detach();
    }

    /// Lazily creates the dock window the first time it is needed, so a tray-only start does not
    /// pay for a GPU swap chain.
    fn create_dock_window(&mut self, cx: &mut Context<Self>) {
        self.dock_creating = true;
        let rect = self.target_rect();
        self.expected_rect = rect;
        let scale = self.monitor().scale;
        // Approximate logical bounds only: the exact physical rectangle is applied right after
        // creation (see `dock_window_ready`), before the window is shown.
        let origin = (rect.x / scale, rect.y / scale);
        let size = (rect.w / scale, rect.h / scale);

        let model = cx.entity();
        let native_slot: Rc<Cell<Option<NativeWindow>>> = Rc::new(Cell::new(None));
        let slot = native_slot.clone();
        let task = cx.open_window(dock_window_options(origin, size), move |window, cx| {
            slot.set(NativeWindow::from_gpui(window));
            cx.new(|cx| DockView::new(model, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |model, cx| {
                model.dock_creating = false;
                match (result, native_slot.get()) {
                    (Ok(handle), Some(native)) => model.dock_window_ready(handle, native, cx),
                    (Ok(_), None) => model.report(
                        cx,
                        "Dock window",
                        "The dock window was created but its native handle is unavailable.",
                        BalloonKind::Error,
                    ),
                    (Err(err), _) => {
                        tracing::error!(%err, "failed to create the dock window");
                        model.report(
                            cx,
                            "Dock window",
                            &format!("Could not create the dock: {err}"),
                            BalloonKind::Error,
                        );
                    }
                }
            });
        })
        .detach();
    }

    fn dock_window_ready(
        &mut self,
        handle: WindowHandle<DockView>,
        native: NativeWindow,
        cx: &mut Context<Self>,
    ) {
        tracing::info!("dock window created");
        let topmost = self.config.dock.always_on_top;
        let visible = self.dock.visible;
        self.dock_window = Some(DockWindow { handle, native });
        // Start fully revealed (so the user sees the dock), then let auto-hide tuck it away.
        let step = self.autohide.force_reveal();
        self.animations.insert_channel(
            REVEAL_CHANNEL,
            if self.config.appearance.animation.enabled {
                0.0
            } else {
                1.0
            },
        );
        self.restart_reveal();
        let rect = self.target_rect();
        self.expected_rect = rect;
        self.placing_until = Instant::now() + Duration::from_millis(800);
        self.run_native(cx, move || {
            native.ensure_tool_window();
            if let Err(err) = native.set_bounds_physical(rect) {
                tracing::warn!(%err, "could not place the dock window");
            }
            if let Err(err) = native.set_topmost(topmost) {
                tracing::warn!(%err, "could not set topmost state");
            }
            if visible {
                native.show_no_activate();
            } else {
                native.hide();
            }
        });
        self.run_step(step, cx);
        cx.notify();
    }

    // ---- geometry --------------------------------------------------------------------------

    /// The monitor that hosts the dock. A saved monitor that is no longer connected silently
    /// falls back to the primary one (the saved id is kept so the dock returns when it is
    /// plugged in again).
    fn monitor(&self) -> MonitorInfo {
        select_monitor(&self.monitors, self.config.dock.monitor.as_deref())
            .cloned()
            .unwrap_or_else(fallback_monitor)
    }

    /// Full-size and collapsed-strip rectangles in physical pixels.
    fn rects(&self) -> (Rect, Rect) {
        let monitor = self.monitor();
        let dock = &self.config.dock;
        let layout = self.layout();
        let full = place_on_monitor(
            &monitor,
            layout.window,
            dock.position,
            dock.custom_origin,
            f32::from(dock.margin),
        );
        let edge = match dock.position {
            DockPosition::Floating => nearest_edge(monitor.work_area, full.origin(), full.size()).0,
            edge => edge,
        };
        let strip = hidden_strip(
            monitor.work_area,
            full.origin(),
            full.size(),
            edge,
            (reveal_strip_px(dock.reveal_sensitivity) * monitor.scale).round(),
        );
        (full, strip)
    }

    fn target_rect(&self) -> Rect {
        let (full, strip) = self.rects();
        if self.autohide.is_revealed() {
            full
        } else {
            strip
        }
    }

    /// Re-applies size and anchor after a layout-affecting change.
    fn relayout_dock(&mut self, cx: &mut Context<Self>) {
        let rect = self.target_rect();
        self.apply_rect(rect, cx);
    }

    /// Moves the dock window to `rect` (physical px) outside GPUI's borrow, re-asserting once
    /// after a DPI-changing move (Windows resizes the window on `WM_DPICHANGED`).
    fn apply_rect(&mut self, rect: Rect, cx: &mut Context<Self>) {
        self.expected_rect = rect;
        self.placing_until = Instant::now() + Duration::from_millis(600);
        let Some(window) = &self.dock_window else {
            return;
        };
        let native = window.native;
        cx.spawn(async move |_, cx| {
            if let Err(err) = native.set_bounds_physical(rect) {
                tracing::warn!(%err, "could not move the dock window");
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let drifted = native.bounds_physical().is_some_and(|b| {
                (b.x - rect.x).abs() > 1.5
                    || (b.y - rect.y).abs() > 1.5
                    || (b.w - rect.w).abs() > 1.5
                    || (b.h - rect.h).abs() > 1.5
            });
            if drifted {
                let _ = native.set_bounds_physical(rect);
            }
        })
        .detach();
    }

    /// Called by the dock view whenever the native window bounds change. Echoes of our own moves
    /// are ignored; anything else is the user dragging the grip.
    pub fn on_dock_bounds_changed(&mut self, cx: &mut Context<Self>) {
        let Some(window) = &self.dock_window else {
            return;
        };
        if Instant::now() < self.placing_until || !self.autohide.is_revealed() {
            return;
        }
        let Some(actual) = window.native.bounds_physical() else {
            return;
        };
        let expected = self.expected_rect;
        if (actual.x - expected.x).abs() < 2.0 && (actual.y - expected.y).abs() < 2.0 {
            return;
        }
        // Remember the latest rectangle and settle once the pointer stops moving.
        self.drag_rect = Some(actual);
        self.drag_generation += 1;
        let generation = self.drag_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let _ = this.update(cx, |model, cx| {
                if model.drag_generation == generation {
                    model.settle_drag(cx);
                }
            });
        })
        .detach();
    }

    /// The user finished dragging: pick the monitor under the dock, snap to a nearby edge or
    /// stay floating, and persist.
    fn settle_drag(&mut self, cx: &mut Context<Self>) {
        // The grip uses a native modal move loop: never snap the window under the user's hand
        // while a mouse button is still held, even if the pointer paused for a moment.
        if primary_button_down() {
            let generation = self.drag_generation;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let _ = this.update(cx, |model, cx| {
                    if model.drag_generation == generation {
                        model.settle_drag(cx);
                    }
                });
            })
            .detach();
            return;
        }
        let Some(rect) = self.drag_rect.take() else {
            return;
        };
        let (cx_mid, cy_mid) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let Some(monitor) = monitor_for_point(&self.monitors, cx_mid, cy_mid).cloned() else {
            return;
        };
        let snap = snap_position(
            monitor.work_area,
            rect.origin(),
            rect.size(),
            SNAP_DISTANCE * monitor.scale,
        );
        let offset = offset_for_origin(&monitor, rect.origin());
        let monitor_id = monitor.id.clone();
        self.update_config(cx, |config| {
            config.dock.monitor = Some(monitor_id);
            match snap {
                Some(edge) => {
                    config.dock.position = edge;
                    config.dock.custom_origin = None;
                }
                None => {
                    config.dock.position = DockPosition::Floating;
                    config.dock.custom_origin = Some(offset);
                }
            }
        });
        // Even when the settings did not change (e.g. re-snapped to the same edge) the window
        // must return to its computed position.
        self.relayout_dock(cx);
    }

    fn on_display_changed(&mut self, cx: &mut Context<Self>) {
        self.display_generation += 1;
        let generation = self.display_generation;
        cx.spawn(async move |this, cx| {
            // Display changes arrive in bursts; handle the last one.
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = this.update(cx, |model, cx| {
                if model.display_generation == generation {
                    model.refresh_monitors();
                    model.relayout_dock(cx);
                    model.ensure_icons(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Re-reads the monitor list.
    pub fn refresh_monitors(&mut self) {
        let list = win_monitor::enumerate();
        if !list.is_empty() {
            self.monitors = list;
        }
    }

    // ---- auto-hide -------------------------------------------------------------------------

    fn sync_autohide(&mut self, cx: &mut Context<Self>) {
        let step = self.autohide.configure(
            self.config.dock.auto_hide,
            Duration::from_millis(u64::from(self.config.dock.auto_hide_delay_ms)),
        );
        self.run_step(step, cx);
    }

    fn run_step(&mut self, step: Step, cx: &mut Context<Self>) {
        match step {
            Step::None => {}
            Step::Reveal => {
                self.hide_generation += 1;
                self.reveal_epoch += 1;
                // Restart the whole-dock reveal fade through the shared animation engine.
                self.restart_reveal();
                self.relayout_dock(cx);
                cx.notify();
            }
            Step::Hide => {
                self.relayout_dock(cx);
                cx.notify();
            }
            Step::CancelTimer => self.hide_generation += 1,
            Step::ArmTimer(delay) => {
                self.hide_generation += 1;
                let generation = self.hide_generation;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    let _ = this.update(cx, |model, cx| {
                        if model.hide_generation == generation {
                            let step = model.autohide.timer_fired();
                            model.run_step(step, cx);
                        }
                    });
                })
                .detach();
            }
        }
    }

    /// The pointer entered or left the dock window (or its reveal strip).
    pub fn pointer_over_dock(&mut self, inside: bool, cx: &mut Context<Self>) {
        let step = self.autohide.pointer(inside);
        self.run_step(step, cx);
        if !inside {
            // The pointer left the dock: release the hover, which lets the icons glide back.
            self.pointer_moved(None, cx);
        }
    }

    /// A file or item is being dragged over the dock. Counts as "pointer inside"; since GPUI
    /// reports no "drag left" event, a one-shot timer ends the state when drag moves stop.
    pub fn drag_activity(&mut self, cx: &mut Context<Self>) {
        let step = self.autohide.pointer(true);
        self.run_step(step, cx);
        if !self.autohide.is_enabled() {
            return;
        }
        self.drag_idle_generation += 1;
        let generation = self.drag_idle_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = this.update(cx, |model, cx| {
                if model.drag_idle_generation == generation {
                    model.pointer_over_dock(false, cx);
                }
            });
        })
        .detach();
    }

    // ---- settings window -------------------------------------------------------------------

    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.refresh_monitors();
        if let Some(handle) = self.settings_window {
            if handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
            self.settings_window = None; // The user closed it.
        }
        if self.settings_opening {
            return;
        }
        self.settings_opening = true;
        let model = cx.entity();
        let options = settings_window_options(cx);
        let task = cx.open_window(options, move |window, cx| {
            cx.new(|cx| SettingsView::new(model, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |model, cx| {
                model.settings_opening = false;
                match result {
                    Ok(handle) => model.settings_window = Some(handle),
                    Err(err) => {
                        tracing::error!(%err, "failed to open the settings window");
                        model.report(
                            cx,
                            "Settings",
                            &format!("Could not open settings: {err}"),
                            BalloonKind::Error,
                        );
                    }
                }
            });
        })
        .detach();
    }

    // ---- animation (Agent 03A: driver plumbing; choreography is Agent 03B) ------------------

    /// Starts a render frame of the animation engine (called once per dock render).
    ///
    /// The driver advances its clock by the real time elapsed since the previous frame. This
    /// function never starts an animation by itself: the reveal fade is started by
    /// [`AppModel::restart_reveal`] (from the reveal transition) and everything else will be
    /// started by the Agent 03B choreography through [`AppModel::animate_channel`].
    pub fn begin_animation_frame(&mut self) {
        let _ = self.animations.begin_frame();
    }

    /// Value of the reveal fade in `0.0..=1.0` (used for the whole-dock opacity only).
    pub fn reveal_opacity(&self) -> f32 {
        self.animations.value(REVEAL_CHANNEL).clamp(0.0, 1.0)
    }

    /// Fires when the dock goes from collapsed to revealed: restarts the reveal fade.
    fn restart_reveal(&mut self) {
        if !self.config.appearance.animation.show_hide || !self.config.appearance.animation.enabled
        {
            // Animations off: jump straight to the visible state (no flicker, no frame chain).
            self.animations.insert_channel(REVEAL_CHANNEL, 1.0);
            self.animations.settle_all();
            return;
        }
        self.animations.insert_channel(REVEAL_CHANNEL, 0.0);
        self.animations.animate_to(REVEAL_CHANNEL, 1.0);
    }

    // ---- interaction choreography (Agent 03B) ----------------------------------------------

    /// Channel for a tile's animated scale: `ChannelId::tile(index, TILE_SCALE)`.
    fn scale_channel(index: usize) -> ChannelId {
        ChannelId::tile(index, TILE_SCALE)
    }
    /// Channel for a tile's animated lift (logical px).
    fn lift_channel(index: usize) -> ChannelId {
        ChannelId::tile(index, TILE_LIFT)
    }
    /// Channel for a tile's press amount (`0..=1`).
    fn press_channel(index: usize) -> ChannelId {
        ChannelId::tile(index, TILE_PRESS)
    }
    /// Channel for a tile's launch bounce (`0..=1`, overshoots).
    fn launch_channel(index: usize) -> ChannelId {
        ChannelId::tile(index, TILE_LAUNCH)
    }

    /// The index of the tile the pointer is hovering (resting layout), if any.
    pub fn hovered_index(&self) -> Option<usize> {
        self.hovered
    }

    /// The pointer moved to `axis` logical pixels along the dock (window coordinates), or left
    /// the dock (`None`). Drives hover and magnification.
    pub fn pointer_moved(&mut self, axis: Option<f32>, cx: &mut Context<Self>) {
        let axis = axis.filter(|a| a.is_finite());
        if self.pointer_axis == axis {
            return;
        }
        self.pointer_axis = axis;
        let hovered = axis.and_then(|a| {
            let resting = self.resting_layout();
            let centers: Vec<f32> = resting
                .slots
                .iter()
                .map(|s| match resting.orientation {
                    crate::config::settings::Orientation::Horizontal => s.x + s.w / 2.0,
                    crate::config::settings::Orientation::Vertical => s.y + s.h / 2.0,
                })
                .collect();
            nearest_index(a, &centers).filter(|i| {
                // Only a pointer that is really over the tile row hovers something.
                self.config.appearance.animation.hover && *i < self.config.items.len()
            })
        });
        self.hovered = hovered;
        let mut busy = false;
        for index in 0..self.config.items.len() + ACTION_TILES {
            let aim = self.hover_aim(index);
            busy |= self.animations.retarget(
                Self::scale_channel(index),
                aim.scale,
                &self.animations.magnify_plan(),
            );
            busy |= self.animations.retarget(
                Self::lift_channel(index),
                aim.lift,
                &self.animations.magnify_plan(),
            );
        }
        if busy {
            cx.notify();
        }
    }

    /// The magnification target (scale, lift) for tile `index` right now.
    fn hover_aim(&self, index: usize) -> TileAim {
        let base = f32::from(self.config.dock.icon_size);
        let resting = self.resting_layout();
        let orientation = resting.orientation;
        let centers: Vec<f32> = resting
            .slots
            .iter()
            .map(|s| match orientation {
                crate::config::settings::Orientation::Horizontal => s.x + s.w / 2.0,
                crate::config::settings::Orientation::Vertical => s.y + s.h / 2.0,
            })
            .collect();
        let params = self.magnify_params();
        let animation = &self.config.appearance.animation;
        let pointer = self.pointer_axis.filter(|_| animation.hover);
        let scales = match pointer {
            Some(axis) => magnification_scales(PointerSample::new(axis, 0.0), &centers, &params),
            None => vec![1.0; centers.len()],
        };
        let scale = scales.get(index).copied().unwrap_or(1.0);
        // A subtle lift proportional to the growth, scaled by the animation intensity and
        // switched off when hover animation is disabled.
        let lift = if animation.hover && animation.intensity > 0.0 {
            (scale - 1.0) * base * LIFT_RATIO * animation.intensity
        } else {
            0.0
        };
        // A launch bounce adds on top of the hover scale (its own channel animates 0 -> 1 -> 0).
        let bounce = self
            .animations
            .value(Self::launch_channel(index))
            .clamp(0.0, 2.0);
        TileAim {
            scale: scale + bounce,
            lift,
        }
    }

    /// A tile was pressed (mouse down) or released. Drives the press-in effect.
    pub fn set_pressed(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if self.pressed == index {
            return;
        }
        let previous = self.pressed;
        self.pressed = index;
        let plan = self.animations.magnify_plan();
        let click_on = self.config.appearance.animation.click;
        let mut busy = false;
        for slot in [previous, index].into_iter().flatten() {
            let target = if click_on && Some(slot) == self.pressed {
                PRESS_SCALE
            } else {
                1.0
            };
            busy |= self
                .animations
                .animate_to_with(Self::press_channel(slot), target, &plan);
        }
        if busy {
            cx.notify();
        }
    }

    /// The current press factor for a tile (`1.0` when not pressed).
    pub fn press_factor(&self, index: usize) -> f32 {
        let channel = Self::press_channel(index);
        if !self.animations.has_channel(channel) {
            return 1.0;
        }
        self.animations.value(channel).clamp(0.0, 1.5)
    }

    /// A launch bounce for the tile at `index` (called from `launch_item`).
    fn restart_launch(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.config.appearance.animation.launch || !self.config.appearance.animation.enabled {
            return;
        }
        let channel = Self::launch_channel(index);
        // 0 -> 1 with a spring overshoot, then back to 0. Both legs use the shared engine.
        self.animations
            .animate_with_overshoot(channel, LAUNCH_BUMP, LAUNCH_OVERSHOOT);
        cx.notify();
    }

    /// Called every frame from the dock view while the animation driver is running: keeps the
    /// launch bounces returning to rest and retires finished channels.
    pub fn tick_choreography(&mut self) -> bool {
        let mut busy = false;
        for index in 0..self.config.items.len() + ACTION_TILES {
            let channel = Self::launch_channel(index);
            let value = self.animations.value(channel);
            if value > 0.001 && !self.animations.channel_active(channel) {
                // The bump is over: drop back to rest.
                busy |= self.animations.animate_to(channel, 0.0);
            } else if value > 0.001 {
                busy = true;
            }
        }
        busy
    }

    /// Computes the magnified geometry for every tile: the axis centres and the rectangles that
    /// the dock view must draw. Pure maths from `dock::magnify`, driven by the animated scale
    /// values, so the layout always matches what is on screen.
    pub fn tile_geometry(&self) -> TileGeometry {
        let layout = self.layout();
        let resting = self.resting_layout();
        let orientation = layout.orientation;
        let base = f32::from(self.config.dock.icon_size);
        let spacing = f32::from(self.config.dock.spacing);
        let count = layout.slots.len();

        let resting_centers: Vec<f32> = resting
            .slots
            .iter()
            .map(|s| match orientation {
                crate::config::settings::Orientation::Horizontal => s.x + s.w / 2.0,
                crate::config::settings::Orientation::Vertical => s.y + s.h / 2.0,
            })
            .collect();
        let scales: Vec<f32> = (0..count)
            .map(|index| {
                let channel = Self::scale_channel(index);
                let aim = if self.animations.has_channel(channel) {
                    self.animations.value(channel).clamp(0.05, 8.0)
                } else {
                    1.0
                };
                aim * self.press_factor(index)
            })
            .collect();
        let lifts: Vec<f32> = (0..count)
            .map(|index| {
                let channel = Self::lift_channel(index);
                if self.animations.has_channel(channel) {
                    self.animations.value(channel).max(0.0)
                } else {
                    0.0
                }
            })
            .collect();
        let anchor = self
            .pointer_axis
            .and_then(|axis| nearest_index(axis, &resting_centers))
            .unwrap_or(0);
        let centers = redistribute_centers(&resting_centers, &scales, base, spacing, anchor);
        let grow = Grow::for_position(self.config.dock.position);
        let rects: Vec<Rect> = layout
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                tile_rect(
                    orientation,
                    grow,
                    *slot,
                    centers.get(index).copied().unwrap_or(slot.x),
                    base,
                    scales.get(index).copied().unwrap_or(1.0),
                    lifts.get(index).copied().unwrap_or(0.0),
                )
            })
            .collect();
        TileGeometry { rects, scales }
    }

    /// Runs the add/remove/launch/reveal transitions after a configuration change.
    ///
    /// * added items fade and scale in (channel created at 0.35 and animated to 1.0),
    /// * removed items drop their channels so they can never be drawn again,
    /// * nothing else moves: the layout of the remaining tiles stays exactly as it was
    ///   (`dock::layout` invariant, unit-tested).
    fn sync_tile_channels(&mut self, before_ids: &[u64], cx: &mut Context<Self>) {
        let after: Vec<u64> = self.config.items.iter().map(|i| i.id).collect();
        if !self.config.appearance.animation.enabled {
            self.animations.clear_channels();
            self.tile_channels = after;
            return;
        }
        let plan = self.animations.magnify_plan();
        let mut busy = false;
        // Removed items: drop every channel the tile owned so it can never be drawn again.
        for index in after.len()..before_ids.len() {
            for channel in [
                Self::scale_channel(index),
                Self::lift_channel(index),
                Self::press_channel(index),
                Self::launch_channel(index),
            ] {
                self.animations.remove_channel(channel);
            }
        }
        // Added items (always at the end of the id list because `Config` appends): start small
        // and grow in. The other tiles keep their exact layout, so nothing jumps.
        for index in before_ids.len()..after.len() {
            for channel in [
                Self::scale_channel(index),
                Self::lift_channel(index),
                Self::press_channel(index),
                Self::launch_channel(index),
            ] {
                self.animations.remove_channel(channel);
            }
            self.animations
                .insert_channel(Self::scale_channel(index), ENTER_SCALE);
            busy |= self
                .animations
                .animate_to_with(Self::scale_channel(index), 1.0, &plan);
        }
        self.tile_channels = after;
        self.hovered = self.hovered.filter(|i| *i < self.config.items.len());
        self.pressed = self.pressed.filter(|i| *i < self.config.items.len());
        if busy {
            cx.notify();
        }
    }

    /// Direction-aware show/hide state for the dock view: the vector the dock slides along and
    /// the reveal progress (`0.0` = fully shown).
    pub fn slide_state(&self) -> (SlideVector, f32, f32) {
        let vector = SlideVector::for_position(self.config.dock.position);
        let progress = 1.0 - self.reveal_opacity();
        let layout = self.layout();
        let panel_thickness = match self.config.dock.orientation {
            crate::config::settings::Orientation::Horizontal => layout.panel.h,
            crate::config::settings::Orientation::Vertical => layout.panel.w,
        };
        let enabled =
            self.config.appearance.animation.show_hide && self.config.appearance.animation.enabled;
        let distance = if enabled {
            slide_distance(panel_thickness)
        } else {
            0.0
        };
        (vector, progress, distance)
    }

    /// Animates any channel of the shared driver (extension point for Agent 03B's
    /// hover / click / launch / reorder / magnification choreography).
    pub fn animate_channel(&mut self, id: ChannelId, target: f32, cx: &mut Context<Self>) -> bool {
        let started = self.animations.animate_to(id, target);
        if started {
            // One notify renders a frame; the view, having seen `is_active()`, requests the
            // following frames until the channel settles.
            cx.notify();
        }
        started
    }

    /// Same as [`AppModel::animate_channel`] with a bounce extent (launch bounce, Part 2).
    pub fn animate_channel_with_overshoot(
        &mut self,
        id: ChannelId,
        target: f32,
        overshoot: f32,
        cx: &mut Context<Self>,
    ) -> bool {
        let started = self
            .animations
            .animate_with_overshoot(id, target, overshoot);
        if started {
            cx.notify();
        }
        started
    }

    // ---- configuration ---------------------------------------------------------------------

    /// Applies an edit to the configuration, runs side effects for whatever changed, and
    /// persists in the background.
    pub fn update_config(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Config)) {
        let before = self.config.clone();
        edit(&mut self.config);
        self.config.sanitize();
        if self.config == before {
            return;
        }
        let after = self.config.clone();
        let (old, new) = (&before, &after);
        // Re-resolve the system appearance mode (one registry read, only when appearance
        // settings actually changed) and hand the new configuration to the animation engine.
        if old.appearance.glass != new.appearance.glass
            || old.appearance.animation != new.appearance.animation
            || old.appearance.icon != new.appearance.icon
        {
            self.system_dark = crate::platform::windows::theme::system_prefers_dark();
            self.animations.configure(
                &new.appearance.glass,
                &new.appearance.animation,
                &new.appearance.icon,
            );
        }
        // Added / removed items: retire their channels and start the entrance animation. The
        // rest of the tiles keep their layout (no jump), see `dock::layout` tests.
        if old.items.len() != new.items.len() {
            let before: Vec<u64> = old.items.iter().map(|i| i.id).collect();
            self.sync_tile_channels(&before, cx);
        }
        if old.general.launch_at_startup != new.general.launch_at_startup {
            self.apply_startup_setting(cx);
        }
        if old.dock.always_on_top != new.dock.always_on_top
            && let Some(window) = &self.dock_window
        {
            let (native, topmost) = (window.native, new.dock.always_on_top);
            self.run_native(cx, move || {
                if let Err(err) = native.set_topmost(topmost) {
                    tracing::warn!(%err, "could not change always-on-top");
                }
            });
        }
        if old.dock.auto_hide != new.dock.auto_hide
            || old.dock.auto_hide_delay_ms != new.dock.auto_hide_delay_ms
        {
            self.sync_autohide(cx);
        }
        if old.search != new.search {
            self.sync_hotkey(true);
        }
        if old.stacks != new.stacks {
            self.stack_cache.clear();
        }
        self.sync_tray_state();
        let items_changed = old.items != new.items;
        let headroom_changed = old.appearance.icon != new.appearance.icon;
        if old.dock != new.dock || old.items.len() != new.items.len() || headroom_changed {
            self.relayout_dock(cx);
        }
        if items_changed
            || old.dock.icon_size != new.dock.icon_size
            || old.dock.monitor != new.dock.monitor
        {
            self.ensure_icons(cx);
        }
        if items_changed {
            self.refresh_health(cx);
        }
        self.persist(cx);
        cx.notify();
    }

    /// Writes settings on a background thread, plus the `appearance.json` mirror next to them.
    fn persist(&self, cx: &mut Context<Self>) {
        let config = self.config.clone();
        let store = self.store.clone();
        let mirror = crate::appearance_store::AppearanceMirror::from_parts(
            &config.appearance.glass,
            &config.appearance.animation,
            &config.appearance.icon,
        );
        let config_dir = self.paths.config_dir.clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(err) = store.save(&config) {
                    tracing::error!(%err, "could not save settings");
                }
                if let Err(err) = mirror.write(&config_dir) {
                    // The mirror is a convenience copy: `settings.json` stays authoritative.
                    tracing::warn!(%err, "could not write the appearance mirror");
                }
            })
            .detach();
    }

    /// Makes the registry match the "launch at startup" setting (background thread).
    fn apply_startup_setting(&self, cx: &mut Context<Self>) {
        let enabled = self.config.general.launch_at_startup;
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                    startup::apply(enabled, &exe).map_err(|e| e.to_string())
                })
                .await;
            if let Err(message) = outcome {
                tracing::error!(%message, "could not update the startup entry");
                let _ = this.update(cx, |model, cx| {
                    model.report(
                        cx,
                        "Startup",
                        &format!("Could not update the Windows startup entry: {message}"),
                        BalloonKind::Warning,
                    );
                });
            }
        })
        .detach();
    }

    // ---- dock items ------------------------------------------------------------------------

    /// Opens the native file picker and appends the chosen files to the dock.
    pub fn prompt_add_items(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add to GlassDock".into()),
        });
        cx.spawn(async move |this, cx| match picker.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |model, cx| model.add_paths(paths, None, true, cx));
            }
            Ok(Err(err)) => tracing::warn!(%err, "file picker failed"),
            _ => {} // Cancelled.
        })
        .detach();
    }

    /// Validates `paths` on a background thread and adds the accepted ones in front of gap `gap`
    /// (`None` = at the end). `allow_any_file` is `true` for the file picker only; dropped files
    /// must be applications, shortcuts or folders.
    pub fn add_paths(
        &mut self,
        paths: Vec<PathBuf>,
        gap: Option<usize>,
        allow_any_file: bool,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let report = cx
                .background_executor()
                .spawn(async move { triage(&SystemBackend, &paths, allow_any_file) })
                .await;
            let _ = this.update(cx, |model, cx| model.finish_add(report, gap, cx));
        })
        .detach();
    }

    fn finish_add(&mut self, report: DropReport, gap: Option<usize>, cx: &mut Context<Self>) {
        let summary = report.rejection_summary();
        let before = self.config.items.len();
        let existing: Vec<String> = self
            .config
            .items
            .iter()
            .map(|i| i.target.to_string_lossy().to_lowercase())
            .collect();
        let drafts: Vec<_> = report
            .accepted
            .into_iter()
            .filter(|d| !existing.contains(&d.target.to_string_lossy().to_lowercase()))
            .collect();
        let duplicates =
            before + drafts.len() == before && summary.is_none() && !existing.is_empty();
        if !drafts.is_empty() {
            self.update_config(cx, |config| {
                let start = gap.unwrap_or(config.items.len());
                for (offset, draft) in drafts.into_iter().enumerate() {
                    config.insert_item_at(start + offset, draft.into_item());
                }
            });
        }
        if let Some(summary) = summary {
            self.report(cx, "Cannot add item", &summary, BalloonKind::Warning);
        } else if duplicates {
            self.report(
                cx,
                "Already in the dock",
                "That item is already on the dock.",
                BalloonKind::Info,
            );
        }
    }

    /// Items dropped from Explorer onto the dock at insertion gap `gap`.
    pub fn handle_drop(&mut self, paths: Vec<PathBuf>, gap: usize, cx: &mut Context<Self>) {
        if self.config.dock.locked {
            self.report(
                cx,
                "Dock is locked",
                "Unlock the dock in Settings before adding applications.",
                BalloonKind::Warning,
            );
            return;
        }
        self.add_paths(paths, Some(gap), false, cx);
    }

    pub fn remove_item(&mut self, id: u64, cx: &mut Context<Self>) {
        self.update_config(cx, |config| {
            config.remove_item(id);
        });
    }

    /// Reorders by dragging: item `id` goes in front of the item at gap `gap`.
    pub fn move_item(&mut self, id: u64, gap: usize, cx: &mut Context<Self>) {
        if self.config.dock.locked {
            return;
        }
        self.update_config(cx, |config| {
            config.move_item(id, gap);
        });
    }

    pub fn move_item_by(&mut self, id: u64, delta: isize, cx: &mut Context<Self>) {
        let Some(from) = self.config.items.iter().position(|i| i.id == id) else {
            return;
        };
        let gap = if delta < 0 {
            from.saturating_sub(1)
        } else {
            from + 2
        };
        self.update_config(cx, |config| {
            config.move_item(id, gap);
        });
    }

    pub fn rename_item(&mut self, id: u64, label: String, cx: &mut Context<Self>) {
        self.update_config(cx, |config| {
            config.rename_item(id, &label);
        });
    }

    /// Asks the settings window to start renaming `id` (opening it if necessary).
    pub fn begin_rename(&mut self, id: u64, cx: &mut Context<Self>) {
        self.rename_request = Some(id);
        self.open_settings(cx);
        cx.notify();
    }

    /// Lets the user pick a custom icon for `id`.
    pub fn prompt_change_icon(&mut self, id: u64, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose an icon (png, jpg, bmp, gif, ico, exe, dll)".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picker.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |model, cx| model.set_item_icon(id, Some(path), cx));
            }
        })
        .detach();
    }

    pub fn set_item_icon(&mut self, id: u64, icon: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(path) = &icon {
            let supported = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .is_some_and(|e| {
                    [
                        "png", "jpg", "jpeg", "bmp", "gif", "ico", "exe", "dll", "icl",
                    ]
                    .contains(&e.as_str())
                });
            if !supported {
                self.report(
                    cx,
                    "Change icon",
                    "Choose a png, jpg, bmp, gif or ico image, or an exe/dll that contains icons.",
                    BalloonKind::Warning,
                );
                return;
            }
        }
        self.update_config(cx, |config| {
            config.set_item_icon(id, icon);
        });
    }

    /// Starts background loading for every icon that is not cached yet. Cheap when everything is
    /// cached, so it may be called after any item or size change.
    fn ensure_icons(&mut self, cx: &mut Context<Self>) {
        let px = self.icon_px();
        let pending: Vec<(IconSlotKey, DockItem)> = self
            .config
            .items
            .iter()
            .map(|item| (IconSlotKey::new(item, px), item.clone()))
            .filter(|(key, _)| self.icons.begin(key))
            .collect();
        for (key, item) in pending {
            let disk = self.icons.disk();
            cx.spawn(async move |this, cx| {
                let loaded = cx
                    .background_executor()
                    .spawn(async move { load_blocking(&disk, &item, px) })
                    .await;
                let _ = this.update(cx, |model, cx| {
                    model.icons.finish(key, loaded);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Re-checks which items point at missing files (background thread; never while painting).
    fn refresh_health(&mut self, cx: &mut Context<Self>) {
        let items = self.config.items.clone();
        cx.spawn(async move |this, cx| {
            let health = cx
                .background_executor()
                .spawn(async move {
                    items
                        .iter()
                        .map(|item| (item.id, check_health(item)))
                        .collect::<BTreeMap<_, _>>()
                })
                .await;
            let _ = this.update(cx, |model, cx| {
                if model.health != health {
                    model.health = health;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ---- item context menu -----------------------------------------------------------------

    /// Shows the native context menu for item `id` (right click on a tile).
    pub fn show_item_menu(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(item) = self.config.items.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        let Some(window) = &self.dock_window else {
            return;
        };
        let native = window.native;
        let missing = matches!(
            self.health.get(&id),
            Some(ItemHealth::MissingTarget | ItemHealth::InvalidPath)
        );
        let is_url = item
            .target
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("url"));
        let options = ItemMenuOptions {
            can_run_as_admin: matches!(item.kind, ItemKind::Application | ItemKind::Shortcut)
                && !is_url
                && !missing,
            can_open_location: !missing,
            has_custom_icon: item.icon.is_some(),
            locked: self.config.dock.locked,
        };
        // Never auto-hide while the menu is open.
        let step = self.autohide.suspend(true);
        self.run_step(step, cx);
        cx.spawn(async move |this, cx| {
            // Nested message loop: this runs in a plain foreground task, outside any entity
            // update, so GPUI is free to process messages meanwhile.
            let mut choice = menu::show_item_menu(&native, options);
            if choice == Some(ItemCommand::Remove)
                && !dialog::confirm(
                    "Remove from Dock",
                    &format!(
                        "Remove \"{}\" from the dock?\n\nThe application itself is not deleted.",
                        item.label
                    ),
                )
            {
                choice = None;
            }
            let _ = this.update(cx, |model, cx| {
                let step = model.autohide.suspend(false);
                model.run_step(step, cx);
                if let Some(command) = choice {
                    model.run_item_command(id, command, cx);
                }
            });
        })
        .detach();
    }

    fn run_item_command(&mut self, id: u64, command: ItemCommand, cx: &mut Context<Self>) {
        let Some(item) = self.config.items.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        match command {
            ItemCommand::Open => self.launch_item(id, cx),
            ItemCommand::RunAsAdmin => {
                cx.spawn(async move |this, cx| {
                    let target = item.target.clone();
                    let outcome = cx
                        .background_executor()
                        .spawn(async move {
                            process::run_as_admin(
                                &target,
                                item.arguments.as_deref(),
                                item.working_dir.as_deref(),
                            )
                        })
                        .await;
                    if let Err(err) = outcome {
                        // 1223 = the user dismissed the UAC prompt: not an error.
                        if !err.to_string().contains("1223") {
                            let _ = this.update(cx, |model, cx| {
                                model.report(
                                    cx,
                                    "Run as administrator",
                                    &err.to_string(),
                                    BalloonKind::Warning,
                                );
                            });
                        }
                    }
                })
                .detach();
            }
            ItemCommand::OpenLocation => {
                let target = item.target.clone();
                cx.background_executor()
                    .spawn(async move {
                        if let Err(err) = process::reveal_in_explorer(&target) {
                            tracing::warn!(%err, "could not open the file location");
                        }
                    })
                    .detach();
            }
            ItemCommand::Rename => self.begin_rename(id, cx),
            ItemCommand::ChangeIcon => self.prompt_change_icon(id, cx),
            ItemCommand::ResetIcon => self.set_item_icon(id, None, cx),
            ItemCommand::Remove => self.remove_item(id, cx),
        }
    }

    /// Launches a dock item on a background thread and reports failures to the user.
    pub fn launch_item(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(item) = self.config.items.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        // Folders open a stack popup instead of an Explorer window.
        if item.kind == ItemKind::Folder && item.target.is_dir() {
            self.open_stack(id, cx);
            return;
        }
        // Swallow repeated requests for the same item (double-click, key repeat, shortcuts).
        if let Some((last, when)) = self.last_launch
            && last == id
            && when.elapsed() < Duration::from_millis(700)
        {
            return;
        }
        self.last_launch = Some((id, Instant::now()));
        // Launch choreography: a brief spring bounce on the clicked tile (gated by the
        // "Launch animation" switch and by the master switch).
        if let Some(index) = self.config.items.iter().position(|i| i.id == id) {
            self.restart_launch(index, cx);
        }
        let request = LaunchRequest {
            target: item.target.clone(),
            arguments: item.arguments.clone(),
            working_dir: item.working_dir.clone(),
        };
        let launcher = self.launcher.clone();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { launcher.launch(&request) })
                .await;
            let _ = this.update(cx, |model, cx| match outcome {
                Ok(done) => {
                    tracing::info!(label = %item.label, ?done, "launched");
                    model.status = None;
                    if item.kind != ItemKind::Folder {
                        model.record_recent(&item.label, &item.target, cx);
                    }
                    cx.notify();
                }
                Err(err) => {
                    tracing::warn!(label = %item.label, %err, "launch failed");
                    model.refresh_health(cx);
                    model.report(
                        cx,
                        &format!("Could not open {}", item.label),
                        &err.to_string(),
                        BalloonKind::Warning,
                    );
                }
            });
        })
        .detach();
    }

    // ---- profiles, recents, quick search, folder stacks (Agent 04) -------------------------------

    /// Runs a profile operation through the normal config pipeline. A refused operation (for
    /// example a duplicate name) is shown in the settings window instead of being ignored.
    pub fn profile_op(
        &mut self,
        cx: &mut Context<Self>,
        op: impl FnOnce(&mut Config) -> Result<(), ProfileError>,
    ) {
        let mut outcome = Ok(());
        self.update_config(cx, |config| outcome = op(config));
        self.status = outcome.err().map(|e| SharedString::from(e.to_string()));
        cx.notify();
    }

    /// Activates a profile and says which one is now active.
    pub fn switch_profile(&mut self, id: u32, cx: &mut Context<Self>) {
        let mut switched = false;
        self.update_config(cx, |c| switched = c.switch_profile(id));
        if switched {
            let name = self.config.active_profile_name().to_owned();
            self.report(
                cx,
                "Profile",
                &format!("Switched to \"{name}\"."),
                BalloonKind::Info,
            );
        }
    }

    fn record_recent(&mut self, label: &str, target: &std::path::Path, cx: &mut Context<Self>) {
        if self.config.recent.record(label, target) {
            self.sync_tray_state();
            self.persist(cx);
        }
    }

    /// Opens any file, folder or shortcut on a background thread; failures are reported.
    pub fn launch_path(
        &mut self,
        label: String,
        target: PathBuf,
        record: bool,
        cx: &mut Context<Self>,
    ) {
        let launcher = self.launcher.clone();
        let request = LaunchRequest::new(target.clone());
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { launcher.launch(&request) })
                .await;
            let _ = this.update(cx, |model, cx| match outcome {
                Ok(_) => {
                    if record {
                        model.record_recent(&label, &target, cx);
                    }
                }
                Err(err) => {
                    tracing::warn!(%label, %err, "launch failed");
                    model.report(
                        cx,
                        &format!("Could not open {label}"),
                        &err.to_string(),
                        BalloonKind::Warning,
                    );
                }
            });
        })
        .detach();
    }

    /// Opens a file or folder chosen in a folder-stack popup.
    pub fn open_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let label = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        self.launch_path(label, path, false, cx);
    }

    /// Launches a quick-search result.
    pub fn launch_candidate(&mut self, candidate: Candidate, cx: &mut Context<Self>) {
        match candidate.source {
            Source::Dock(id) => self.launch_item(id, cx),
            Source::Recent | Source::StartMenu => {
                self.launch_path(candidate.label, candidate.target, true, cx)
            }
        }
    }

    /// Cached listing of a folder for the stack popup (one `stat`, no re-scan while unchanged).
    pub fn stack_listing(
        &mut self,
        folder: &std::path::Path,
    ) -> Result<std::sync::Arc<Listing>, String> {
        let s = &self.config.stacks;
        self.stack_cache
            .get(folder, usize::from(s.max_entries), s.show_hidden)
            .map_err(|e| format!("Could not read this folder: {e}"))
    }

    fn search_candidates(&self) -> Vec<Candidate> {
        let mut out = Vec::new();
        if self.config.recent.enabled {
            out.extend(self.config.recent.entries.iter().map(|e| Candidate {
                label: e.label.clone(),
                target: e.target.clone(),
                source: Source::Recent,
            }));
        }
        out.extend(self.config.items.iter().map(|i| Candidate {
            label: i.label.clone(),
            target: i.target.clone(),
            source: Source::Dock(i.id),
        }));
        if let Some((_, menu)) = &self.start_menu {
            out.extend(menu.iter().cloned());
        }
        out
    }

    /// Bounds (logical px) of a pop-up of `w` x `h` logical px. `anchor_to_dock` places it next
    /// to the dock at the pointer; otherwise it is centred horizontally in the work area.
    fn popup_bounds(&self, w: f32, h: f32, anchor_to_dock: bool) -> Bounds<gpui::Pixels> {
        let monitor = self.monitor();
        let (scale, area) = (monitor.scale, monitor.work_area);
        let (pw, ph) = (w * scale, h * scale);
        let (mut x, mut y) = if anchor_to_dock {
            let dock = self.target_rect();
            let gap = 10.0 * scale;
            let (cx, cy) = cursor_position().unwrap_or((dock.x + dock.w / 2.0, dock.y));
            if self.config.dock.orientation == crate::config::settings::Orientation::Vertical {
                let left_of_dock = dock.x + dock.w / 2.0 > area.x + area.w / 2.0;
                (
                    if left_of_dock {
                        dock.x - pw - gap
                    } else {
                        dock.x + dock.w + gap
                    },
                    cy - ph / 2.0,
                )
            } else {
                let above = dock.y + dock.h / 2.0 > area.y + area.h / 2.0;
                (
                    cx - pw / 2.0,
                    if above {
                        dock.y - ph - gap
                    } else {
                        dock.y + dock.h + gap
                    },
                )
            }
        } else {
            (area.x + (area.w - pw) / 2.0, area.y + area.h * 0.2)
        };
        x = x.clamp(area.x, (area.x + area.w - pw).max(area.x));
        y = y.clamp(area.y, (area.y + area.h - ph).max(area.y));
        Bounds::new(point(px(x / scale), px(y / scale)), size(px(w), px(h)))
    }

    /// Shows the quick-search window, or closes it if it is open.
    pub fn toggle_search(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.search_window.take()
            && handle
                .update(cx, |_, window, _| window.remove_window())
                .is_ok()
        {
            return; // It was open: this press closed it.
        }
        if !self.config.search.enabled || self.search_opening {
            return;
        }
        self.search_opening = true;
        let stale = self
            .start_menu
            .as_ref()
            .is_none_or(|(when, _)| when.elapsed() > search::STALE_AFTER);
        let candidates = self.search_candidates();
        let model = cx.entity();
        let bounds = self.popup_bounds(600.0, 400.0, false);
        let task = cx.open_window(popup_options(bounds), move |window, cx| {
            cx.new(|cx| SearchView::new(model, candidates, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |model, cx| {
                model.search_opening = false;
                match result {
                    Ok(handle) => model.search_window = Some(handle),
                    Err(err) => tracing::error!(%err, "failed to open the search window"),
                }
                if stale && !model.start_menu_scanning && !model.config.general.minimal_background {
                    model.scan_start_menu(cx);
                }
            });
        })
        .detach();
    }

    /// One bounded, on-demand scan of the Start menu on a background thread.
    fn scan_start_menu(&mut self, cx: &mut Context<Self>) {
        self.start_menu_scanning = true;
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async { search::scan_start_menu(&search::start_menu_roots()) })
                .await;
            let _ = this.update(cx, |model, cx| {
                model.start_menu_scanning = false;
                model.start_menu = Some((Instant::now(), found));
                if let Some(handle) = model.search_window {
                    let candidates = model.search_candidates();
                    let _ = handle.update(cx, |view, _, cx| view.set_candidates(candidates, cx));
                }
            });
        })
        .detach();
    }

    /// Opens the folder-stack popup for a dock item that points at a folder.
    pub fn open_stack(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(folder) = self
            .config
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.target.clone())
        else {
            return;
        };
        if let Some(handle) = self.stack_window.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
        if self.stack_opening {
            return;
        }
        self.stack_opening = true;
        let model = cx.entity();
        let layout = self.config.stacks.view;
        let bounds = self.popup_bounds(404.0, 440.0, true);
        let task = cx.open_window(popup_options(bounds), move |window, cx| {
            cx.new(|cx| StackPopup::new(model, folder, layout, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |model, _| {
                model.stack_opening = false;
                match result {
                    Ok(handle) => model.stack_window = Some(handle),
                    Err(err) => tracing::error!(%err, "failed to open the folder popup"),
                }
            });
        })
        .detach();
    }

    /// Opens a folder picker and adds the chosen folders to the dock.
    pub fn prompt_add_folders(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add folder to GlassDock".into()),
        });
        cx.spawn(async move |this, cx| match picker.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |model, cx| model.add_paths(paths, None, false, cx));
            }
            Ok(Err(err)) => tracing::warn!(%err, "folder picker failed"),
            _ => {}
        })
        .detach();
    }

    /// Opens the folder that contains `settings.json` in Explorer.
    pub fn open_config_folder(&mut self, cx: &mut Context<Self>) {
        let folder = self.paths.config_dir.clone();
        let launcher = self.launcher.clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(err) = launcher.launch(&LaunchRequest::new(folder)) {
                    tracing::warn!(%err, "could not open the config folder");
                }
            })
            .detach();
    }

    // ---- user feedback ---------------------------------------------------------------------

    /// Records a status message (shown in settings) and raises a tray balloon.
    pub fn report(
        &mut self,
        cx: &mut Context<Self>,
        title: &str,
        message: &str,
        kind: BalloonKind,
    ) {
        self.status = Some(format!("{title}: {message}").into());
        if let Some(tray) = &self.tray {
            tray.notify(title, message, kind);
        }
        cx.notify();
    }
}

/// Animation channel slots for one tile (see [`ChannelId::tile`]).
pub const TILE_SCALE: u8 = 0;
pub const TILE_LIFT: u8 = 1;
pub const TILE_PRESS: u8 = 2;
pub const TILE_LAUNCH: u8 = 3;

/// Lift (in units of the icon growth) applied while an icon is hovered.
pub const LIFT_RATIO: f32 = 0.18;
/// Scale factor applied while a tile is pressed.
pub const PRESS_SCALE: f32 = 0.93;
/// Scale a newly added tile starts from (it grows in to 1.0).
pub const ENTER_SCALE: f32 = 0.55;
/// Launch bounce bump, in scale units, and its spring overshoot.
pub const LAUNCH_BUMP: f32 = 0.12;
pub const LAUNCH_OVERSHOOT: f32 = 0.6;

/// The animated target for one tile.
struct TileAim {
    scale: f32,
    lift: f32,
}

/// The magnified geometry of one frame.
pub struct TileGeometry {
    /// One rectangle per slot (application tiles first, then the action tiles).
    pub rects: Vec<Rect>,
    /// The scale each tile was drawn at.
    pub scales: Vec<f32>,
}

/// Used only if Windows reports no monitors at all (should never happen).
fn fallback_monitor() -> MonitorInfo {
    let area = Rect::new(0.0, 0.0, 1280.0, 720.0);
    MonitorInfo {
        id: String::new(),
        bounds: area,
        work_area: area,
        scale: 1.0,
        primary: true,
    }
}

/// Convenience used by views: an `Entity<AppModel>` update that edits the configuration.
pub fn edit_config(model: &Entity<AppModel>, cx: &mut App, edit: impl FnOnce(&mut Config)) {
    model.update(cx, |model, cx| model.update_config(cx, edit));
}
