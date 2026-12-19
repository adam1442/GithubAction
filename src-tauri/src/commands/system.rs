use super::blocking;
use crate::state::{lock, Shared};
use kekenik_core::args::OpenRequest;
use tauri::{AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;

/// http / https / mailto only.
fn allowed_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

#[tauri::command]
pub async fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    if !allowed_url(&url) {
        return Err("Only http, https and mailto links can be opened".to_string());
    }
    app.opener().open_url(url.trim(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn paths_are_dirs(paths: Vec<String>) -> Result<Vec<bool>, String> {
    blocking(move || Ok(paths.iter().map(|p| std::fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false)).collect())).await
}

#[tauri::command]
pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub fn data_dir(state: State<'_, Shared>) -> String {
    state.data.path.to_string_lossy().into_owned()
}

#[tauri::command]
pub fn exe_path() -> Option<String> {
    std::env::current_exe().ok().map(|p| kekenik_core::explorer::normalize_exe(&p.to_string_lossy()))
}

#[tauri::command]
pub async fn explorer_status() -> Result<bool, String> {
    blocking(|| {
        #[cfg(windows)]
        {
            Ok(kekenik_core::explorer::registry::is_enabled())
        }
        #[cfg(not(windows))]
        {
            Ok(false)
        }
    })
    .await
}

#[tauri::command]
pub async fn explorer_set(enabled: bool) -> Result<(), String> {
    blocking(move || {
        #[cfg(windows)]
        {
            use kekenik_core::explorer::registry;
            let result = if enabled {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                registry::enable(&exe.to_string_lossy())
            } else {
                registry::disable()
            };
            result.map_err(|e| format!("Could not update the Explorer context menu: {e}"))
        }
        #[cfg(not(windows))]
        {
            let _ = enabled;
            Err("Explorer integration is only available on Windows".to_string())
        }
    })
    .await
}

/// The request of the first launch (`--cwd …` from Explorer). Returned once.
#[tauri::command]
pub fn take_initial_open_request(state: State<'_, Shared>) -> Option<OpenRequest> {
    lock(&state.initial_open).take()
}

#[tauri::command]
pub async fn clipboard_read(app: AppHandle) -> Result<String, String> {
    // an empty clipboard (or non-text content) is not an error for the UI
    Ok(app.clipboard().read_text().unwrap_or_default())
}

#[tauri::command]
pub async fn clipboard_write(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

/// Opens a folder of the portable data directory in Explorer. `target`: `logs` | `data` (nothing else can be requested).
#[tauri::command]
pub async fn open_data_path(app: AppHandle, state: State<'_, Shared>, target: String) -> Result<(), String> {
    let dir = match target.as_str() {
        "logs" => kekenik_core::spawnlog::logs_dir(&state.data.path),
        "data" => state.data.path.clone(),
        _ => return Err("Unknown folder".to_string()),
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener().open_path(dir.to_string_lossy().into_owned(), None::<&str>).map_err(|e| e.to_string())
}
