mod commands;
mod state;

use commands::{git, profiles, pty, storage, system, window};
use kekenik_core::args;
use kekenik_core::explorer;
use state::AppState;
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct WindowState { width: u32, height: u32, x: Option<i32>, y: Option<i32>, maximized: bool, monitor: Option<String> }

fn save_window_state(window: &WebviewWindow) {
    let Ok(size) = window.outer_size() else { return; };
    let position = window.outer_position().ok();
    let maximized = window.is_maximized().unwrap_or(false);
    let monitor = window.current_monitor().ok().flatten().and_then(|m| m.name());
    let value = WindowState { width: size.width, height: size.height, x: position.as_ref().map(|p| p.x), y: position.as_ref().map(|p| p.y), maximized, monitor };
    if let Ok(state) = window.app_handle().try_state::<AppState>() {
        if let Ok(raw) = serde_json::to_string(&value) { let _ = kekenik_core::storage::save(&state.data_dir, "window-state", &raw); }
    }
}
fn restore_window_state(window: &WebviewWindow) {
    let Ok(state) = window.app_handle().try_state::<AppState>() else { return; };
    let Ok(Some(raw)) = kekenik_core::storage::load(&state.data_dir, "window-state") else { return; };
    let Ok(saved) = serde_json::from_str::<WindowState>(&raw) else { return; };
    if saved.width >= 480 && saved.height >= 300 { let _ = window.set_size(tauri::PhysicalSize::new(saved.width, saved.height)); }
    if let (Some(x), Some(y)) = (saved.x, saved.y) { let _ = window.set_position(tauri::PhysicalPosition::new(x, y)); }
    if saved.maximized { let _ = window.maximize(); }
}

fn writable_dir(path: &Path) -> bool {
    if std::fs::create_dir_all(path).is_err() { return false; }
    let probe = path.join(format!(".write-test-{}", std::process::id()));
    std::fs::write(&probe, b"ok").is_ok() && { let _ = std::fs::remove_file(probe); true }
}
fn portable_data_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Kekenik Terminal.exe"));
    let folder = exe.parent().unwrap_or_else(|| Path::new("."));
    let portable = folder.join("KekenikData");
    if writable_dir(&portable) { return portable; }
    let fallback = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("KekenikTerminal");
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

#[cfg(windows)]
fn message_box(title: &str, text: &str, yes_no: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO};
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let flags = if yes_no { MB_YESNO | MB_ICONWARNING } else { MB_OK | MB_ICONERROR };
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), flags) == IDYES || !yes_no }
}
#[cfg(windows)]
fn ensure_webview() -> Result<(), String> {
    if tauri::webview_version().is_ok() { return Ok(()); }
    let message = "Microsoft Edge WebView2 Runtime is required. Install the Evergreen Bootstrapper from https://developer.microsoft.com/microsoft-edge/webview2/ and restart Kekenik Terminal.";
    message_box("WebView2 required", message, false);
    Err(message.into())
}
#[cfg(not(windows))] fn ensure_webview() -> Result<(), String> { Ok(()) }
#[cfg(not(windows))] fn message_box(_title: &str, _text: &str, _yes_no: bool) -> bool { true }

fn confirm_close() -> bool {
    message_box("Close Kekenik Terminal?", "A shell is still running. Close the window and terminate its processes?", true)
}
fn visibility(window: &WebviewWindow, visible: bool) {
    let _ = window.eval(if visible { "window.onVisibilityChange?.(true)" } else { "window.onVisibilityChange?.(false)" });
    let _ = window.emit("window-visibility", visible);
}

pub fn run() {
    if let Err(error) = try_run() { eprintln!("Kekenik Terminal: {error}"); }
}
fn try_run() -> Result<(), String> {
    ensure_webview()?;
    let launch = args::parse_args(std::env::args())?;
    let launch_maximized = launch.maximized;
    let data_dir = portable_data_dir();
    let app_state = AppState::new(data_dir);
    if launch.cwd.is_some() || launch.profile.is_some() {
        app_state.queue_open(args::request_from_launch(&launch, ""));
    }
    tauri::Builder::default()
        // This must remain the first plugin: it forwards a second launch before any window work.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let parsed = args::parse_args(argv).unwrap_or_default();
            let request = args::request_from_launch(&parsed, &cwd);
            if let Some(state) = app.try_state::<AppState>() { state.queue_open(request.clone()); }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize(); let _ = window.show(); let _ = window.set_focus();
            }
            let _ = app.emit("open-request", request);
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            pty::pty_spawn, pty::pty_write, pty::pty_ack, pty::pty_resize, pty::pty_kill, pty::pty_cwd,
            profiles::list_profiles, profiles::refresh_profiles,
            storage::storage_load, storage::storage_save,
            git::git_status, git::git_branches, git::git_log, git::git_diff, git::git_stage, git::git_unstage,
            git::git_commit, git::git_checkout, git::git_show,
            window::window_minimize, window::window_toggle_maximize, window::window_close, window::window_is_maximized,
            window::window_set_always_on_top, window::window_start_dragging, window::app_ready,
            window::set_window_effect, window::window_opacity,
            system::app_version, system::data_dir, system::open_requests_take,
            system::explorer_status, system::explorer_set, system::explorer_path,
        ])
        .setup(move |app| {
            let (data_dir, repair) = {
                let state = app.state::<AppState>();
                let settings = state.native_settings();
                (state.data_dir.clone(), settings.explorer_integration && settings.explorer_auto_repair)
            };
            if repair { let _ = explorer::repair(&explorer::current_exe()); }
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Kekenik Terminal")
                .inner_size(1100.0, 700.0)
                .min_inner_size(480.0, 300.0)
                .center()
                .decorations(false)
                .transparent(true)
                .shadow(true)
                .visible(false)
                .background_color(tauri::window::Color::rgb(9, 11, 24))
                .data_directory(data_dir.join("WebView2"));
            let window = builder.build()?;
            restore_window_state(&window);
            if launch_maximized { let _ = window.maximize(); }
            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                WindowEvent::Focused(visible) => visibility(window, *visible),
                WindowEvent::Resized(size) => {
                    save_window_state(window);
                    if size.width == 0 || size.height == 0 { visibility(window, false); }
                    let maximized = window.is_maximized().unwrap_or(false);
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        if state.maximized.swap(maximized, std::sync::atomic::Ordering::SeqCst) != maximized { let _ = window.emit("maximize-change", maximized); }
                    }
                }
                WindowEvent::Moved(_) => save_window_state(window),
                WindowEvent::CloseRequested { api } => {
                    save_window_state(window);
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        if state.confirm_close() && state.ptys.has_running() && !confirm_close() { api.prevent_close(); }
                    }
                }
                WindowEvent::Destroyed => {
                    save_window_state(window);
                    if let Some(state) = window.app_handle().try_state::<AppState>() { state.ptys.kill_all(); }
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .map_err(|e| e.to_string())?
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = app.try_state::<AppState>() { state.ptys.kill_all(); }
            }
        });
    Ok(())
}
