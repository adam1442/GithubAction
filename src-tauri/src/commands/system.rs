use crate::state::AppState;
use kekenik_core::explorer;
use kekenik_core::types::OpenRequest;
use tauri::State;
#[tauri::command] pub fn app_version() -> String { env!("CARGO_PKG_VERSION").into() }
#[tauri::command] pub fn data_dir(state: State<'_, AppState>) -> String { state.data_dir.to_string_lossy().into_owned() }
#[tauri::command] pub fn open_requests_take(state: State<'_, AppState>) -> Vec<OpenRequest> { state.take_open() }
#[tauri::command] pub fn explorer_status() -> Result<bool, String> { explorer::status() }
#[tauri::command] pub fn explorer_set(enabled: bool) -> Result<(), String> { explorer::set_enabled(&explorer::current_exe(), enabled) }
#[tauri::command] pub fn explorer_path() -> String { explorer::current_exe().to_string_lossy().into_owned() }
