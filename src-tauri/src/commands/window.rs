use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{Emitter, WebviewWindow};

fn err<E: std::fmt::Display>(e: E) -> String { e.to_string() }
#[tauri::command] pub fn window_minimize(window: WebviewWindow) -> Result<(), String> { window.minimize().map_err(err) }
#[tauri::command] pub fn window_toggle_maximize(window: WebviewWindow) -> Result<(), String> {
    let maximized = window.is_maximized().map_err(err)?;
    if maximized { window.unmaximize().map_err(err)?; } else { window.maximize().map_err(err)?; }
    let _ = window.emit("maximize-change", !maximized);
    Ok(())
}
#[tauri::command] pub fn window_close(window: WebviewWindow) -> Result<(), String> { window.close().map_err(err) }
#[tauri::command] pub fn window_is_maximized(window: WebviewWindow) -> Result<bool, String> { window.is_maximized().map_err(err) }
#[tauri::command] pub fn window_set_always_on_top(window: WebviewWindow, value: bool) -> Result<(), String> { window.set_always_on_top(value).map_err(err) }
#[tauri::command] pub fn window_start_dragging(window: WebviewWindow) -> Result<(), String> { window.start_dragging().map_err(err) }
#[tauri::command] pub fn app_ready(window: WebviewWindow) -> Result<(), String> {
    window.show().map_err(err)?;
    let _ = window.eval("window.onVisibilityChange?.(true)");
    let _ = window.emit("window-visibility", true);
    window.set_focus().map_err(err)
}
#[tauri::command] pub fn set_window_effect(window: WebviewWindow, effect: String) -> Result<(), String> {
    if effect == "none" { return window.set_effects(None).map_err(err); }
    let effect = if effect == "mica" { Effect::Mica } else { Effect::Acrylic };
    window.set_effects(EffectsBuilder::new().effect(effect).state(EffectState::Active).build()).map_err(err)
}
#[tauri::command] pub fn window_opacity(window: WebviewWindow, opacity: f64) -> Result<(), String> {
    let opacity = opacity.clamp(0.5, 1.0);
    window.eval(format!("document.documentElement.style.setProperty('--window-opacity', '{opacity}')")).map_err(err)
}
