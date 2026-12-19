use crate::state::{lock, Shared};
use kekenik_core::winui;
use std::sync::atomic::Ordering;
use tauri::{State, WebviewWindow};

fn e(err: tauri::Error) -> String {
    err.to_string()
}

#[tauri::command]
pub async fn win_minimize(window: WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(e)
}

#[tauri::command]
pub async fn win_toggle_maximize(window: WebviewWindow) -> Result<(), String> {
    if window.is_maximized().map_err(e)? {
        window.unmaximize().map_err(e)
    } else {
        window.maximize().map_err(e)
    }
}

/// Triggers CloseRequested, which saves the window state and kills every shell.
#[tauri::command]
pub async fn win_close(window: WebviewWindow) -> Result<(), String> {
    window.close().map_err(e)
}

/// Close after the user confirmed the "commands are still running" prompt.
#[tauri::command]
pub async fn win_close_force(window: WebviewWindow, state: State<'_, Shared>) -> Result<(), String> {
    state.force_close.store(true, Ordering::SeqCst);
    window.close().map_err(e)
}

/// The page is showing the close prompt (without this ack the window closes by itself after 2 s).
#[tauri::command]
pub async fn close_prompt_ack(state: State<'_, Shared>) -> Result<(), String> {
    state.close_ack.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub async fn win_start_dragging(window: WebviewWindow) -> Result<(), String> {
    window.start_dragging().map_err(e)
}

#[tauri::command]
pub async fn win_is_maximized(window: WebviewWindow) -> Result<bool, String> {
    window.is_maximized().map_err(e)
}

#[tauri::command]
pub async fn win_set_always_on_top(window: WebviewWindow, on_top: bool) -> Result<(), String> {
    window.set_always_on_top(on_top).map_err(e)
}

/// The frontend calls this after its first paint; until then the window is invisible (no white flash).
#[tauri::command]
pub async fn app_ready(window: WebviewWindow, state: State<'_, Shared>) -> Result<(), String> {
    state.shown.store(true, Ordering::SeqCst);
    window.show().map_err(e)?;
    window.set_focus().map_err(e)
}

/// `none` | `acrylic` | `mica`. Acrylic on Windows 10 can lag while dragging the window — it is opt-in.
#[tauri::command]
pub async fn set_window_effect(window: WebviewWindow, effect: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use window_vibrancy::{apply_acrylic, apply_mica, clear_acrylic, clear_mica};
        match effect.as_str() {
            "acrylic" => {
                let _ = clear_mica(&window);
                apply_acrylic(&window, Some((10, 12, 19, 110))).map_err(|err| err.to_string())
            }
            "mica" => {
                let _ = clear_acrylic(&window);
                apply_mica(&window, Some(true)).map_err(|err| err.to_string())
            }
            _ => {
                let _ = clear_acrylic(&window);
                let _ = clear_mica(&window);
                Ok(())
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, effect);
        Ok(())
    }
}

/// Native Windows 11 frame: DWM rounds the corners (or not) and the DWM border is switched off (the page draws a 1 px border).
pub fn apply_native_frame(window: &WebviewWindow, round: bool) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            winui::apply_native_frame(hwnd.0 as isize, round);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, round);
    }
}

/// `auto` | `rounded` | `square`. Windows 10: native shadow only for `square` (the page rounds itself). Windows 11: DWM rounding.
#[tauri::command]
pub async fn set_corner_style(window: WebviewWindow, state: State<'_, Shared>, style: String) -> Result<(), String> {
    let plan = winui::plan(winui::windows_build(), winui::CornerStyle::parse(&style));
    {
        let mut current = lock(&state.chrome);
        if *current == Some((plan.shadow, plan.native_round)) {
            return Ok(());
        }
        *current = Some((plan.shadow, plan.native_round));
    }
    window.set_shadow(plan.shadow).map_err(e)?;
    if plan.win11 {
        apply_native_frame(&window, plan.native_round);
    }
    Ok(())
}
