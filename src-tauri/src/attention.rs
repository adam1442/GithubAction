//! Background command notifications that do not depend on the webview: events for the page, taskbar flash, overlay badge, progress.
use crate::state::Shared;
use kekenik_core::pty::CommandEvent;
use kekenik_core::storage;
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Emitter, Manager, UserAttentionType, WebviewWindow};

fn setting_u64(st: &Shared, name: &str, default: u64) -> u64 {
    storage::setting(&st.data.path, name).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64))).unwrap_or(default)
}

fn progress(w: &WebviewWindow, status: ProgressBarStatus) {
    let _ = w.set_progress_bar(ProgressBarState { status: Some(status), progress: None });
}

#[cfg(windows)]
fn badge(w: &WebviewWindow, ok: bool) {
    let rgb = if ok { (46, 204, 113) } else { (239, 68, 68) };
    let rgba = kekenik_core::host::dot_rgba(16, rgb);
    let _ = w.set_overlay_icon(Some(tauri::image::Image::new_owned(rgba, 16, 16)));
}

#[cfg(not(windows))]
fn badge(_w: &WebviewWindow, _ok: bool) {}

/// Window is back in front: remove the flash, the badge and the taskbar progress.
pub fn clear(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.request_user_attention(None);
        #[cfg(windows)]
        let _ = w.set_overlay_icon(None);
        progress(&w, ProgressBarStatus::None);
    }
}

/// Called from the PTY reader thread for OSC 133 C / D, also while the window is hidden and nothing is delivered to the page.
pub fn on_command(app: &AppHandle, st: &Shared, id: &str, ev: CommandEvent) {
    let window = app.get_webview_window("main");
    let away = window.as_ref().map_or(false, |w| !w.is_focused().unwrap_or(true) || w.is_minimized().unwrap_or(false));
    match ev {
        CommandEvent::Started => {
            let _ = app.emit("command-started", serde_json::json!({ "id": id }));
            if away && storage::setting_bool(&st.data.path, "taskbarProgress", false) {
                if let Some(w) = &window {
                    progress(w, ProgressBarStatus::Indeterminate);
                }
            }
        }
        CommandEvent::Finished { exit_code, duration_ms } => {
            let _ = app.emit("command-finished", serde_json::json!({ "id": id, "exitCode": exit_code, "durationMs": duration_ms }));
            let Some(w) = &window else { return };
            if storage::setting_bool(&st.data.path, "taskbarProgress", false) {
                progress(w, ProgressBarStatus::None);
            }
            let threshold_ms = setting_u64(st, "longCommandSeconds", 10).saturating_mul(1000);
            if away && duration_ms >= threshold_ms && storage::setting_bool(&st.data.path, "notifyLongCommands", true) {
                let _ = w.request_user_attention(Some(UserAttentionType::Informational));
                badge(w, exit_code.map_or(true, |c| c == 0));
            }
        }
    }
}
