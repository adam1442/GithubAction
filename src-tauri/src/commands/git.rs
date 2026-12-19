use super::blocking;
use crate::state::Shared;
use kekenik_core::git::{GitBranchInfo, GitLogEntry, GitRunner, GitStatus, StatusOptions};
use kekenik_core::storage;
use tauri::State;

/// `settings.gitPath` is read per call (the frontend owns settings.json); empty = `git` from PATH.
fn runner(st: &Shared) -> GitRunner {
    GitRunner::new(&storage::setting_string(&st.data.path, "gitPath"))
}

#[tauri::command]
pub async fn git_status(state: State<'_, Shared>, cwd: String, opts: Option<StatusOptions>) -> Result<Option<GitStatus>, String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).status(&cwd, &opts.unwrap_or_default())).await
}

#[tauri::command]
pub async fn git_branches(state: State<'_, Shared>, cwd: String) -> Result<Vec<GitBranchInfo>, String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).branches(&cwd)).await
}

#[tauri::command]
pub async fn git_log(state: State<'_, Shared>, cwd: String, limit: u32, all: Option<bool>) -> Result<Vec<GitLogEntry>, String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).log(&cwd, limit, all.unwrap_or(false))).await
}

#[tauri::command]
pub async fn git_diff(state: State<'_, Shared>, cwd: String, path: Option<String>, staged: Option<bool>, context: Option<u32>) -> Result<String, String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).diff(&cwd, path.as_deref(), staged.unwrap_or(false), context)).await
}

#[tauri::command]
pub async fn git_show(state: State<'_, Shared>, cwd: String, hash: String) -> Result<String, String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).show(&cwd, &hash)).await
}

#[tauri::command]
pub async fn git_stage(state: State<'_, Shared>, cwd: String, paths: Vec<String>) -> Result<(), String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).stage(&cwd, &paths)).await
}

#[tauri::command]
pub async fn git_unstage(state: State<'_, Shared>, cwd: String, paths: Vec<String>) -> Result<(), String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).unstage(&cwd, &paths)).await
}

#[tauri::command]
pub async fn git_commit(state: State<'_, Shared>, cwd: String, message: String, amend: Option<bool>) -> Result<(), String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).commit(&cwd, &message, amend.unwrap_or(false))).await
}

#[tauri::command]
pub async fn git_checkout(state: State<'_, Shared>, cwd: String, reference: String, create: Option<bool>) -> Result<(), String> {
    let st = Shared::clone(state.inner());
    blocking(move || runner(&st).checkout(&cwd, &reference, create.unwrap_or(false))).await
}
