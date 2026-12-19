use crate::state::AppState;
use kekenik_core::storage;
use tauri::State;
#[tauri::command] pub fn storage_load(state: State<'_, AppState>, key: String) -> Result<Option<String>, String> { storage::load(&state.data_dir, &key) }
#[tauri::command] pub fn storage_save(state: State<'_, AppState>, key: String, value: String) -> Result<(), String> { storage::save(&state.data_dir, &key, &value) }
