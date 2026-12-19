use super::blocking;
use crate::commands::profiles::cached_profiles;
use crate::state::Shared;
use kekenik_core::integration;
use kekenik_core::profiles::ProfileDef;
use kekenik_core::pty::{Pty, PtyEvent, Sink, SpawnSpec};
use kekenik_core::shell::{build_launch, LaunchInput};
use kekenik_core::storage;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::State;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnArgs {
    pub profile_id: String,
    pub cwd: Option<String>,
    pub cols: u16,
    pub rows: u16,
    pub env: Option<HashMap<String, String>>,
    pub profile: Option<ProfileDef>,
}

fn resolve_profile(st: &Shared, opts: &SpawnArgs) -> Result<ProfileDef, String> {
    if let Some(p) = &opts.profile {
        return Ok(p.clone());
    }
    cached_profiles(st).into_iter().find(|p| p.id == opts.profile_id).ok_or_else(|| "Unknown profile".to_string())
}

fn spawn_pty(st: Shared, opts: SpawnArgs, channel: Channel<InvokeResponseBody>) -> Result<String, String> {
    let profile = resolve_profile(&st, &opts)?;
    let integration = if storage::setting_bool(&st.data.path, "shellIntegration", true) {
        integration::install(&st.data.path.join("shell-integration")).ok()
    } else {
        None
    };
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).ok();
    let env = opts.env.clone().unwrap_or_default();
    let launch = build_launch(&LaunchInput {
        profile: &profile,
        cwd: opts.cwd.as_deref(),
        env: &env,
        integration: integration.as_ref(),
        app_version: env!("CARGO_PKG_VERSION"),
        home,
        parent_wslenv: std::env::var("WSLENV").ok(),
    });
    let id = st.ptys.new_id();
    let exited = Arc::new(AtomicBool::new(false));
    let sink: Sink = {
        let (st, id, exited) = (st.clone(), id.clone(), exited.clone());
        Arc::new(move |event: PtyEvent| match event {
            // raw bytes: no JSON, no base64
            PtyEvent::Data(bytes) => {
                let _ = channel.send(InvokeResponseBody::Raw(bytes));
            }
            // same channel as the data, so the frontend sees the exit strictly after the last byte
            PtyEvent::Exit(code) => {
                let _ = channel.send(InvokeResponseBody::Json(serde_json::json!({ "exit": code }).to_string()));
                exited.store(true, Ordering::SeqCst);
                st.ptys.remove(&id);
            }
        })
    };
    let pty = Pty::spawn(
        &SpawnSpec { program: launch.program, args: launch.args, cwd: launch.cwd, env: launch.env, cols: opts.cols, rows: opts.rows },
        sink,
    )?;
    st.ptys.insert(id.clone(), Arc::new(pty));
    if exited.load(Ordering::SeqCst) {
        st.ptys.remove(&id);
    }
    Ok(id)
}

#[tauri::command]
pub async fn pty_spawn(state: State<'_, Shared>, opts: SpawnArgs, on_event: Channel<InvokeResponseBody>) -> Result<String, String> {
    let st = Shared::clone(state.inner());
    blocking(move || spawn_pty(st, opts, on_event)).await
}

/// Raw body = the bytes, header `x-pty-id` = the PTY. Never blocks: the PTY writer thread owns the actual write.
#[tauri::command]
pub async fn pty_write(state: State<'_, Shared>, request: Request<'_>) -> Result<(), String> {
    let id = request.headers().get("x-pty-id").and_then(|v| v.to_str().ok()).ok_or("Missing x-pty-id header")?.to_string();
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("pty_write expects a raw body".to_string());
    };
    if let Some(pty) = state.ptys.get(&id) {
        pty.write(bytes.clone());
    }
    Ok(())
}

#[tauri::command]
pub async fn pty_resize(state: State<'_, Shared>, id: String, cols: u16, rows: u16) -> Result<(), String> {
    if let Some(pty) = state.ptys.get(&id) {
        pty.resize(cols, rows);
    }
    Ok(())
}

#[tauri::command]
pub async fn pty_ack(state: State<'_, Shared>, id: String, bytes: u64) -> Result<(), String> {
    if let Some(pty) = state.ptys.get(&id) {
        pty.ack(bytes);
    }
    Ok(())
}

#[tauri::command]
pub async fn pty_kill(state: State<'_, Shared>, id: String) -> Result<(), String> {
    let pty = state.ptys.get(&id);
    blocking(move || {
        if let Some(pty) = pty {
            pty.kill();
        }
        Ok(())
    })
    .await
}

/// Best effort: the frontend tracks the cwd through OSC 7 / 9;9, so Rust has nothing to add.
#[tauri::command]
pub async fn pty_cwd(_state: State<'_, Shared>, _id: String) -> Result<Option<String>, String> {
    Ok(None)
}
