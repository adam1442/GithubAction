use crate::state::AppState;
use kekenik_core::types::SpawnOptions;
use kekenik_core::pty::DataCallback;
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::State;

#[tauri::command]
pub fn pty_spawn(state: State<'_, AppState>, opts: SpawnOptions, on_data: Channel<InvokeResponseBody>, on_exit: Channel<Option<i32>>) -> Result<String, String> {
    let integration = state.integration();
    let data: DataCallback = Box::new(move |bytes| { let _ = on_data.send(InvokeResponseBody::Raw(bytes)); });
    state.ptys.spawn(opts, data, Box::new(move |code| { let _ = on_exit.send(code); }), integration)
}
#[tauri::command]
pub fn pty_write(state: State<'_, AppState>, request: Request<'_>) -> Result<(), String> {
    let id = request.headers().get("x-kekenik-pty-id").and_then(|v| v.to_str().ok()).ok_or("Missing PTY id header")?;
    let bytes = match request.body() { InvokeBody::Raw(bytes) => bytes.clone(), _ => return Err("Expected a raw PTY write body".into()) };
    state.ptys.write(id, &bytes)
}
#[tauri::command] pub fn pty_ack(state: State<'_, AppState>, id: String, n: usize) -> Result<(), String> { state.ptys.ack(&id, n) }
#[tauri::command] pub fn pty_resize(state: State<'_, AppState>, id: String, cols: u16, rows: u16) -> Result<(), String> { state.ptys.resize(&id, cols, rows) }
#[tauri::command] pub fn pty_kill(state: State<'_, AppState>, id: String) -> Result<(), String> { state.ptys.kill(&id) }
#[tauri::command] pub fn pty_cwd(state: State<'_, AppState>, id: String) -> Result<Option<String>, String> { state.ptys.cwd(&id) }
