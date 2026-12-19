use crate::state::AppState;
use kekenik_core::types::ProfileDef;
use tauri::State;
#[tauri::command] pub fn list_profiles(state: State<'_, AppState>) -> Result<Vec<ProfileDef>, String> { state.ptys.list_profiles() }
#[tauri::command] pub fn refresh_profiles(state: State<'_, AppState>) -> Result<Vec<ProfileDef>, String> { state.ptys.refresh_profiles() }
