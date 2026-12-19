use super::blocking;
use crate::state::Shared;
use kekenik_core::storage;
use tauri::State;

#[tauri::command]
pub async fn storage_load(state: State<'_, Shared>, key: String) -> Result<Option<String>, String> {
    let st = Shared::clone(state.inner());
    blocking(move || storage::load(&st.data.path, &key)).await
}

#[tauri::command]
pub async fn storage_save(state: State<'_, Shared>, key: String, value: String) -> Result<(), String> {
    let st = Shared::clone(state.inner());
    blocking(move || storage::save(&st.data.path, &key, &value)).await
}
