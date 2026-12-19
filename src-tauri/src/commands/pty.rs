use super::blocking;
use crate::commands::profiles::cached_profiles;
use crate::state::Shared;
use kekenik_core::integration;
use kekenik_core::profiles::ProfileDef;
use kekenik_core::pty::{Pty, PtyEvent, Sink, SpawnSpec};
use kekenik_core::shell::{self, build_launch, LaunchInput, ShellKind};
use kekenik_core::spawnlog::SpawnLog;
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
    /// Stable per-pane UUID → `WT_SESSION` (additive, Fix 01).
    pub session_id: Option<String>,
    /// Fix 02 (diagnostics only): why this PTY exists / where `cwd` came from. Logged, never interpreted.
    pub origin: Option<String>,
    pub cwd_source: Option<String>,
}

fn resolve_profile(st: &Shared, opts: &SpawnArgs) -> Result<ProfileDef, String> {
    if let Some(p) = &opts.profile {
        return Ok(p.clone());
    }
    cached_profiles(st).into_iter().find(|p| p.id == opts.profile_id).ok_or_else(|| "Unknown profile".to_string())
}

fn spawn_pty(st: Shared, opts: SpawnArgs, channel: Channel<InvokeResponseBody>) -> Result<String, String> {
    let profile = resolve_profile(&st, &opts)?;
    let data = &st.data.path;
    let is_powershell = shell::classify(&profile) == ShellKind::Powershell;
    let want_integration = storage::setting_bool(data, "shellIntegration", true);
    let guard_on = is_powershell && shell::resolve_guard(&storage::setting_string(data, "guardWinGetCommandNotFound"), profile.guard_override);
    // the scripts are also needed when only the guard is active (it loads the user's profiles)
    let installed = if want_integration || guard_on { integration::install(&data.join("shell-integration")).ok() } else { None };
    let integration_paths = installed.as_ref().filter(|_| want_integration);
    let guard_paths = installed.as_ref().filter(|_| guard_on);
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).ok();
    let env = opts.env.clone().unwrap_or_default();
    let session_id = opts.session_id.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(shell::random_uuid);
    let program_files: Vec<String> = ["ProgramFiles", "ProgramW6432"].iter().filter_map(|k| std::env::var(k).ok()).collect();
    let launch = build_launch(&LaunchInput {
        profile: &profile,
        cwd: opts.cwd.as_deref(),
        env: &env,
        integration: integration_paths,
        app_version: env!("CARGO_PKG_VERSION"),
        home,
        parent_wslenv: std::env::var("WSLENV").ok(),
        session_id: Some(&session_id),
        guard: guard_paths,
        program_files,
        exe_dir: std::env::current_exe().ok().and_then(|p| p.parent().map(|d| shell::strip_verbatim(&d.to_string_lossy()))),
        data_dir: Some(data.to_string_lossy().into_owned()),
    });
    let cwd_source = match launch.cwd_source {
        // the frontend knows whether the directory came from the shell (osc), a restore or an explicit request
        "request" => opts.cwd_source.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "request".to_string()),
        other => other.to_string(),
    };
    // the directory that is really used (validated, may differ from the request) goes first on the channel; the pane model stays truthful
    let linux_cwd = shell::classify(&profile) == ShellKind::Wsl && opts.cwd.as_deref().map(str::trim).is_some_and(|c| c.starts_with('/') || c.starts_with('~'));
    let used_cwd = if linux_cwd { opts.cwd.clone() } else { launch.cwd.clone() };
    if let Some(c) = used_cwd {
        let _ = channel.send(InvokeResponseBody::Json(serde_json::json!({ "cwd": c }).to_string()));
    }
    let id = st.ptys.new_id();
    let log = if storage::setting_bool(data, "diagnosticsLog", true) { SpawnLog::new(data, &format!("{}#{}", profile.id, id)) } else { None };
    if let Some(l) = &log {
        l.line(&format!("launch profile={} kind={:?} guard={} integration={} session={}", profile.id, shell::classify(&profile), guard_paths.is_some(), integration_paths.is_some(), session_id));
    }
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
        &SpawnSpec { program: launch.program, args: launch.args, cwd: launch.cwd, env: launch.env, cols: opts.cols, rows: opts.rows, log, origin: opts.origin.clone().unwrap_or_else(|| "unknown".to_string()), cwd_source },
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

/// Fix 02: one line per start in `<data>/logs/spawn.log` — `startup: kind=<clean|restore|openRequest> tabs=<n>`.
#[tauri::command]
pub fn log_startup(state: State<'_, Shared>, kind: String, tabs: u32) {
    let safe: String = kind.chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect();
    if let Some(l) = SpawnLog::new(&state.data.path, "app") {
        l.line(&format!("startup: kind={safe} tabs={tabs}"));
    }
}
