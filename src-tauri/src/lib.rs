mod attention;
mod commands;
mod lowmem;
mod native;
mod state;

use kekenik_core::args::{self, OpenRequest};
use kekenik_core::{applog, host};
use kekenik_core::storage;
use kekenik_core::winui;
use state::{lock, AppState, Shared, WindowState};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const WINDOW_STATE_KEY: &str = "window-state";

fn data_dir() -> Result<storage::DataDir, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    storage::resolve(&exe_dir, local).map_err(|e| e.to_string())
}

fn save_window_state(state: &Shared) {
    let snapshot = *lock(&state.bounds);
    if let Some(ws) = snapshot {
        if let Ok(json) = serde_json::to_string(&ws) {
            let _ = storage::save(&state.data.path, WINDOW_STATE_KEY, &json);
        }
    }
}

fn load_window_state(state: &Shared) -> Option<WindowState> {
    let text = storage::load(&state.data.path, WINDOW_STATE_KEY).ok().flatten()?;
    serde_json::from_str(&text).ok()
}

/// A saved position is only reused when it still lands on a connected monitor.
fn visible_on_a_monitor(app: &tauri::AppHandle, ws: &WindowState) -> bool {
    let Ok(monitors) = app.available_monitors() else { return true };
    if monitors.is_empty() {
        return true;
    }
    monitors.iter().any(|m| {
        let (p, s) = (m.position(), m.size());
        let (cx, cy) = (ws.x + 80, ws.y + 20);
        cx >= p.x && cy >= p.y && cx < p.x + s.width as i32 && cy < p.y + s.height as i32
    })
}

/// The saved frame, clamped to the work area of the monitor it lands on (taskbar excluded, e.g. after a resolution / DPI change).
fn clamp_to_work_area(app: &tauri::AppHandle, ws: &WindowState) -> (i32, i32, u32, u32) {
    let monitors = app.available_monitors().unwrap_or_default();
    let (cx, cy) = (ws.x + 80, ws.y + 20);
    for m in &monitors {
        let (mp, ms) = (m.position(), m.size());
        if cx >= mp.x && cy >= mp.y && cx < mp.x + ms.width as i32 && cy < mp.y + ms.height as i32 {
            let a = m.work_area();
            return host::clamp_to_area(ws.x, ws.y, ws.width, ws.height, (a.position.x, a.position.y, a.size.width, a.size.height));
        }
    }
    (ws.x, ws.y, ws.width, ws.height)
}

/// First run (or a stale saved position): 1100×700 logical, but never larger than the monitor's work area; centred.
fn fit_to_work_area(window: &tauri::WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else { return };
    let scale = monitor.scale_factor().max(0.5);
    let area = monitor.work_area();
    let (w, h) = winui::clamp_launch_size(area.size.width as f64 / scale, area.size.height as f64 / scale);
    let _ = window.set_size(LogicalSize::new(w, h));
    let _ = window.center();
}

fn create_main_window(app: &tauri::AppHandle, state: &Shared, open: &OpenRequest) -> tauri::Result<()> {
    // Windows 11: DWM rounds + shadows the window. Windows 10: transparent window, the page rounds itself, no (rectangular) native shadow.
    let build = winui::windows_build();
    let plan = winui::plan(build, winui::CornerStyle::parse(&storage::setting_string(&state.data.path, "cornerStyle")));
    *lock(&state.chrome) = Some((plan.shadow, plan.native_round));
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Kekenik Terminal")
        .inner_size(1100.0, 700.0)
        .min_inner_size(480.0, 300.0)
        .center()
        .decorations(false)
        .transparent(true)
        .shadow(plan.shadow)
        // REPLACES wry's default arguments (merged inside `host::browser_args`): keeps a working terminal from being throttled in the background
        .additional_browser_args(&host::browser_args(storage::setting_bool(&state.data.path, "keepRenderingActiveInBackground", true)))
        // the page reads the OS flavour synchronously (data-os) before its first paint
        .initialization_script(winui::env_script(build))
        .resizable(true)
        .visible(false)
        // fully transparent: the page paints its own (theme) background, which keeps Window opacity / Acrylic possible.
        // The window itself stays hidden until the first paint, so no white flash can be seen.
        .background_color(tauri::window::Color(0, 0, 0, 0))
        // WebView2 cache, cookies and local storage live next to the exe, never in %LOCALAPPDATA%
        .data_directory(state.data.path.join("WebView2"))
        .build()?;

    if plan.win11 {
        commands::window::apply_native_frame(&window, plan.native_round);
    }

    let mut restored = false;
    if let Some(ws) = load_window_state(state) {
        if visible_on_a_monitor(app, &ws) && ws.width >= 480 && ws.height >= 300 {
            let (x, y, w, h) = clamp_to_work_area(app, &ws);
            let _ = window.set_size(PhysicalSize::new(w, h));
            let _ = window.set_position(PhysicalPosition::new(x, y));
            restored = true;
        }
        *lock(&state.bounds) = Some(WindowState { maximized: false, ..ws });
        if ws.maximized {
            let _ = window.maximize();
        }
    }
    if !restored {
        fit_to_work_area(&window);
    }
    if open.maximized {
        let _ = window.maximize();
    }
    state.maximized.store(window.is_maximized().unwrap_or(false), Ordering::SeqCst);

    // Safety net: if the frontend never reports `app_ready` (crash during startup) the user still gets a window.
    let (handle, st) = (app.clone(), state.clone());
    let _ = std::thread::Builder::new().name("show-fallback".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        if !st.shown.swap(true, Ordering::SeqCst) {
            if let Some(w) = handle.get_webview_window("main") {
                let _ = w.show();
            }
        }
    });
    Ok(())
}

fn notify_visibility(window: &tauri::Window, visible: bool, state: &Shared) {
    if let Some(w) = window.app_handle().get_webview_window("main") {
        let _ = w.eval(format!("window.onVisibilityChange && window.onVisibilityChange({visible})"));
        // never trim the webview while a command runs or printed something in the last 10 s; always back to normal on show
        let low = !visible && !state.ptys.any_busy(Duration::from_secs(10));
        lowmem::set_low(&w, low);
    }
}

fn on_window_event(window: &tauri::Window, event: &WindowEvent, state: &Shared) {
    match event {
        WindowEvent::Resized(_) | WindowEvent::Moved(_) | WindowEvent::Focused(_) => {
            let minimized = window.is_minimized().unwrap_or(false);
            let maximized = window.is_maximized().unwrap_or(false);
            if state.hidden.swap(minimized, Ordering::SeqCst) != minimized {
                // authoritative: hidden → PTYs queue in the background, visible → the queue flushes
                state.ptys.set_window_visible(!minimized);
                notify_visibility(window, !minimized, state);
            }
            if let WindowEvent::Focused(true) = event {
                state.ptys.set_window_visible(!minimized);
                attention::clear(window.app_handle());
            }
            if state.maximized.swap(maximized, Ordering::SeqCst) != maximized {
                let _ = window.emit("maximize-change", maximized);
            }
            if minimized {
                return;
            }
            let mut bounds = lock(&state.bounds);
            if maximized {
                if let Some(b) = bounds.as_mut() {
                    b.maximized = true;
                } else if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
                    *bounds = Some(WindowState { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized: true });
                }
            } else if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
                *bounds = Some(WindowState { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized: false });
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            let running = state.ptys.running_count();
            if running > 0 && storage::setting_bool(&state.data.path, "confirmClose", true) && !state.force_close.load(Ordering::SeqCst) {
                api.prevent_close();
                state.close_ack.store(false, Ordering::SeqCst);
                let _ = window.emit("close-requested", serde_json::json!({ "running": running }));
                let (handle, st) = (window.app_handle().clone(), state.clone());
                let _ = std::thread::Builder::new().name("close-guard".into()).spawn(move || {
                    std::thread::sleep(Duration::from_secs(2));
                    if !st.close_ack.load(Ordering::SeqCst) {
                        // the page never showed the prompt (hung renderer): the window must stay closable
                        st.force_close.store(true, Ordering::SeqCst);
                        if let Some(w) = handle.get_webview_window("main") {
                            let _ = w.close();
                        }
                    }
                });
                return;
            }
            save_window_state(state);
            state.ptys.kill_all();
        }
        _ => {}
    }
}

pub fn run() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let open = args::parse(&argv);
    // the exe folder is the process's working directory after a double-click: it must never become a tab's directory
    let exe_dir: Option<String> = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| kekenik_core::shell::strip_verbatim(&d.to_string_lossy())));
    let second_instance_exe_dir = exe_dir.clone();

    #[cfg(windows)]
    {
        if let Err(err) = tauri::webview_version() {
            native::webview2_missing(&err.to_string());
            return;
        }
    }

    let data = match data_dir() {
        Ok(d) => d,
        Err(err) => {
            native::fatal(&format!("Kekenik Terminal could not find a writable folder for its data.\n\n{err}\n\nMove the app folder to a location you can write to."));
            return;
        }
    };
    // Rust panics are written to <data>/logs/app.log before the process aborts
    let panic_dir = data.path.clone();
    std::panic::set_hook(Box::new(move |info| {
        let _ = applog::append(&panic_dir, "rust-panic", &info.to_string());
    }));
    let state: Shared = Arc::new(AppState::new(data, args::build_open_request(&argv, exe_dir.as_deref())));
    let setup_state = state.clone();

    let app = tauri::Builder::default()
        // must be the first plugin: a second launch forwards its arguments here and exits
        .plugin(tauri_plugin_single_instance::init(move |app, argv, _cwd| {
            let request = args::parse(argv.get(1..).unwrap_or(&[]));
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
                if request.maximized {
                    let _ = w.maximize();
                }
            }
            if let Some(tab_request) = args::build_open_request(argv.get(1..).unwrap_or(&[]), second_instance_exe_dir.as_deref()) {
                let _ = app.emit("open-request", tab_request);
            }
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state.clone())
        .invoke_handler(tauri::generate_handler![
            commands::pty::pty_spawn,
            commands::pty::pty_write,
            commands::pty::pty_resize,
            commands::pty::pty_ack,
            commands::pty::pty_kill,
            commands::pty::pty_cwd,
            commands::pty::log_startup,
            commands::pty::pty_set_ui_state,
            commands::pty::pty_resume,
            commands::pty::pty_state,
            commands::pty::log_frontend,
            commands::profiles::list_profiles,
            commands::profiles::refresh_profiles,
            commands::git::git_status,
            commands::git::git_branches,
            commands::git::git_log,
            commands::git::git_diff,
            commands::git::git_show,
            commands::git::git_stage,
            commands::git::git_unstage,
            commands::git::git_commit,
            commands::git::git_checkout,
            commands::storage::storage_load,
            commands::storage::storage_save,
            commands::system::open_external,
            commands::system::paths_are_dirs,
            commands::system::app_version,
            commands::system::data_dir,
            commands::system::exe_path,
            commands::system::explorer_status,
            commands::system::explorer_set,
            commands::system::take_initial_open_request,
            commands::system::clipboard_read,
            commands::system::clipboard_write,
            commands::window::win_minimize,
            commands::window::win_toggle_maximize,
            commands::window::win_close,
            commands::window::win_close_force,
            commands::window::close_prompt_ack,
            commands::window::win_start_dragging,
            commands::window::win_is_maximized,
            commands::window::win_set_always_on_top,
            commands::window::app_ready,
            commands::window::set_window_effect,
            commands::window::set_corner_style,
            commands::system::open_data_path,
        ])
        .setup(move |app| {
            #[cfg(windows)]
            {
                if storage::setting_bool(&setup_state.data.path, "explorerAutoRepair", true) {
                    // the portable folder may have been moved: silently re-point the Explorer entries at this exe
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = kekenik_core::explorer::registry::repair_if_moved(&exe.to_string_lossy());
                    }
                }
            }
            create_main_window(app.handle(), &setup_state, &open)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            let state = window.state::<Shared>();
            on_window_event(window, event, state.inner());
        })
        .build(tauri::generate_context!())
        .expect("failed to build the Kekenik Terminal application");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            handle.state::<Shared>().ptys.kill_all();
        }
    });
}
