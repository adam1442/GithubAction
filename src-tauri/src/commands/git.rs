use crate::state::AppState;
use kekenik_core::git;
use kekenik_core::types::*;
use tauri::State;

async fn blocking<T: Send + 'static, F: FnOnce() -> Result<T, String> + Send + 'static>(f: F) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}
#[tauri::command] pub async fn git_status(state: State<'_, AppState>, cwd: String, opts: Option<GitStatusOptions>) -> Result<Option<GitStatus>, String> {
    let config = state.git_config(); let opts = opts.unwrap_or_default(); blocking(move || git::status(&cwd, &opts, &config)).await
}
#[tauri::command] pub async fn git_branches(state: State<'_, AppState>, cwd: String) -> Result<Vec<GitBranchInfo>, String> {
    let config = state.git_config(); blocking(move || git::branches(&cwd, &config)).await
}
#[tauri::command] pub async fn git_log(state: State<'_, AppState>, cwd: String, limit: usize, opts: Option<GitLogOptions>) -> Result<Vec<GitLogEntry>, String> {
    let config = state.git_config(); let opts = opts.unwrap_or_default(); blocking(move || git::log(&cwd, limit, &opts, &config)).await
}
#[tauri::command] pub async fn git_diff(state: State<'_, AppState>, cwd: String, path: Option<String>, staged: Option<bool>, opts: Option<GitDiffOptions>) -> Result<String, String> {
    let config = state.git_config(); let opts = opts.unwrap_or_default(); blocking(move || git::diff(&cwd, path.as_deref(), staged.unwrap_or(false), &opts, &config)).await
}
#[tauri::command] pub async fn git_stage(state: State<'_, AppState>, cwd: String, paths: Vec<String>) -> Result<(), String> {
    let config = state.git_config(); blocking(move || git::stage(&cwd, &paths, &config)).await
}
#[tauri::command] pub async fn git_unstage(state: State<'_, AppState>, cwd: String, paths: Vec<String>) -> Result<(), String> {
    let config = state.git_config(); blocking(move || git::unstage(&cwd, &paths, &config)).await
}
#[tauri::command] pub async fn git_commit(state: State<'_, AppState>, cwd: String, message: String, amend: Option<bool>) -> Result<(), String> {
    let config = state.git_config(); blocking(move || git::commit(&cwd, &message, amend.unwrap_or(false), &config)).await
}
#[tauri::command] pub async fn git_checkout(state: State<'_, AppState>, cwd: String, reference: String, opts: Option<GitCheckoutOptions>) -> Result<(), String> {
    let config = state.git_config(); let opts = opts.unwrap_or_default(); blocking(move || git::checkout(&cwd, &reference, &opts, &config)).await
}
#[tauri::command] pub async fn git_show(state: State<'_, AppState>, cwd: String, hash: String) -> Result<String, String> {
    let config = state.git_config(); blocking(move || git::show(&cwd, &hash, &config)).await
}
