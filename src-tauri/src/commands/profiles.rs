use super::blocking;
use crate::state::{lock, Shared};
use kekenik_core::profiles::{detect, ProfileDef};
use tauri::State;

/// Detected profiles, cached in memory for the lifetime of the app.
pub fn cached_profiles(st: &Shared) -> Vec<ProfileDef> {
    let mut guard = lock(&st.profiles);
    guard.get_or_insert_with(detect).clone()
}

#[tauri::command]
pub async fn list_profiles(state: State<'_, Shared>) -> Result<Vec<ProfileDef>, String> {
    let st = Shared::clone(state.inner());
    blocking(move || Ok(cached_profiles(&st))).await
}

#[tauri::command]
pub async fn refresh_profiles(state: State<'_, Shared>) -> Result<Vec<ProfileDef>, String> {
    let st = Shared::clone(state.inner());
    blocking(move || {
        let fresh = detect();
        *lock(&st.profiles) = Some(fresh.clone());
        Ok(fresh)
    })
    .await
}
