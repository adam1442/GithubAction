use crate::profiles::ProfileManager;
use crate::types::{ProfileDef, SpawnOptions};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::collections::{HashMap, HashMap as Sessions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

pub const FLOW_LIMIT: usize = 128 * 1024;
const READ_BUFFER: usize = 32 * 1024;
pub type DataCallback = Box<dyn Fn(Vec<u8>) + Send + Sync + 'static>;
pub type ExitCallback = Box<dyn Fn(Option<i32>) + Send + Sync + 'static>;

#[derive(Debug, Clone)]
pub struct ShellIntegration { pub enabled: bool, pub directory: PathBuf }
impl ShellIntegration {
    pub fn new(directory: PathBuf, enabled: bool) -> Self { Self { enabled, directory } }
}

struct Flow { unacked: usize, closed: bool }
struct PtySession {
    flow: Mutex<Flow>, cv: Condvar,
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    master: Mutex<Option<Box<dyn MasterPty>>>,
    killer: Mutex<Option<Box<dyn ChildKiller + Send + Sync>>>,
    reader: Mutex<Option<JoinHandle<()>>>,
    size: Mutex<(u16, u16)>,
    on_data: DataCallback, on_exit: ExitCallback,
    exited: AtomicBool, kill_requested: AtomicBool,
}

impl PtySession {
    fn finish(&self, code: Option<i32>) {
        if self.exited.swap(true, Ordering::SeqCst) { return; }
        if let Ok(mut flow) = self.flow.lock() { flow.closed = true; flow.unacked = 0; }
        self.cv.notify_all();
        (self.on_exit)(code);
    }
    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        if self.exited.load(Ordering::SeqCst) { return Ok(()); }
        let mut slot = self.writer.lock().map_err(|_| "PTY writer lock failed")?;
        let writer = slot.as_mut().ok_or("PTY is closed")?;
        writer.write_all(bytes).and_then(|_| writer.flush()).map_err(|e| format!("PTY write failed: {e}"))
    }
    fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        if self.exited.load(Ordering::SeqCst) { return Ok(()); }
        let mut size = self.size.lock().map_err(|_| "PTY size lock failed")?;
        if *size == (cols, rows) { return Ok(()); }
        let master = self.master.lock().map_err(|_| "PTY master lock failed")?;
        let master = master.as_ref().ok_or("PTY is closed")?;
        master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).map_err(|e| e.to_string())?;
        *size = (cols, rows);
        Ok(())
    }
    fn ack(&self, n: usize) {
        if let Ok(mut flow) = self.flow.lock() {
            flow.unacked = flow.unacked.saturating_sub(n);
            if flow.unacked <= FLOW_LIMIT { self.cv.notify_all(); }
        }
    }
    fn kill(&self) {
        self.kill_requested.store(true, Ordering::SeqCst);
        if let Ok(mut slot) = self.killer.lock() { if let Some(killer) = slot.as_mut() { let _ = killer.kill(); } }
        if let Ok(mut slot) = self.writer.lock() { slot.take(); }
        if let Ok(mut slot) = self.master.lock() { slot.take(); }
        if let Ok(mut slot) = self.reader.lock() {
            if let Some(handle) = slot.take() {
                if handle.thread().id() != std::thread::current().id() { let _ = handle.join(); }
            }
        }
        self.finish(None);
    }
}

pub struct PtyManager {
    sessions: Mutex<Sessions<String, Arc<PtySession>>>,
    next: AtomicU64,
    profiles: ProfileManager,
}
impl Default for PtyManager { fn default() -> Self { Self::new() } }
impl PtyManager {
    pub fn new() -> Self { Self { sessions: Mutex::new(HashMap::new()), next: AtomicU64::new(1), profiles: ProfileManager::new() } }
    pub fn list_profiles(&self) -> Result<Vec<ProfileDef>, String> { self.profiles.list() }
    pub fn refresh_profiles(&self) -> Result<Vec<ProfileDef>, String> { self.profiles.refresh() }

    fn session(&self, id: &str) -> Result<Arc<PtySession>, String> {
        self.sessions.lock().map_err(|_| "PTY registry lock failed")?.get(id).cloned().ok_or_else(|| format!("Unknown PTY: {id}"))
    }
    fn reap(&self) {
        if let Ok(mut sessions) = self.sessions.lock() { sessions.retain(|_, s| !s.exited.load(Ordering::SeqCst)); }
    }
    pub fn has_running(&self) -> bool {
        self.sessions.lock().map(|s| s.values().any(|p| !p.exited.load(Ordering::SeqCst))).unwrap_or(false)
    }

    pub fn spawn(&self, opts: SpawnOptions, on_data: DataCallback, on_exit: ExitCallback, integration: ShellIntegration) -> Result<String, String> {
        self.reap();
        let profile = self.profiles.resolve(&opts)?;
        let profile = prepare_profile(profile, &opts, &integration)?;
        let looks_like_path = profile.command.contains('/') || profile.command.contains('\\') || Path::new(&profile.command).is_absolute();
        if looks_like_path && !Path::new(&profile.command).is_file() { return Err(format!("Executable not found: {}", profile.command)); }
        let size = PtySize { rows: opts.rows.max(1), cols: opts.cols.max(1), pixel_width: 0, pixel_height: 0 };
        let pair = native_pty_system().openpty(size).map_err(|e| format!("Spawn failed: {e}"))?;
        let slave = pair.slave;
        let master = pair.master;
        let mut command = CommandBuilder::new(&profile.command);
        command.args(&profile.args);
        if let Some(cwd) = profile.cwd.as_ref().filter(|v| !v.is_empty()) { command.cwd(cwd); }
        if let Some(env) = profile.env.as_ref() { for (key, value) in env { command.env(key, value); } }
        let mut child = slave.spawn_command(command).map_err(|e| format!("Could not start \"{}\": {e}", profile.command))?;
        drop(slave);
        let mut reader = master.try_clone_reader().map_err(|e| format!("Could not read PTY: {e}"))?;
        let writer = master.take_writer().map_err(|e| format!("Could not write PTY: {e}"))?;
        let killer = child.clone_killer();
        let id = format!("pty-{}", self.next.fetch_add(1, Ordering::Relaxed));
        let session = Arc::new(PtySession {
            flow: Mutex::new(Flow { unacked: 0, closed: false }), cv: Condvar::new(),
            writer: Mutex::new(Some(writer)), master: Mutex::new(Some(master)), killer: Mutex::new(Some(killer)),
            reader: Mutex::new(None), size: Mutex::new((size.cols, size.rows)), on_data, on_exit,
            exited: AtomicBool::new(false), kill_requested: AtomicBool::new(false),
        });
        let thread_session = session.clone();
        let handle = std::thread::Builder::new().name(format!("kekenik-pty-{id}")).spawn(move || {
            let mut buffer = [0u8; READ_BUFFER];
            loop {
                {
                    let mut flow = match thread_session.flow.lock() { Ok(v) => v, Err(_) => break };
                    while flow.unacked > FLOW_LIMIT && !flow.closed {
                        flow = match thread_session.cv.wait(flow) { Ok(v) => v, Err(_) => return };
                    }
                    if flow.closed { break; }
                }
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        {
                            let mut flow = match thread_session.flow.lock() { Ok(v) => v, Err(_) => break };
                            if flow.closed { break; }
                            flow.unacked = flow.unacked.saturating_add(n);
                        }
                        (thread_session.on_data)(buffer[..n].to_vec());
                    }
                    Err(_) => break,
                }
            }
            let status = child.wait().ok();
            let code = if thread_session.kill_requested.load(Ordering::SeqCst) { None } else { status.map(|s| s.exit_code() as i32) };
            thread_session.finish(code);
        }).map_err(|e| format!("Could not start PTY reader: {e}"))?;
        *session.reader.lock().map_err(|_| "PTY reader lock failed")? = Some(handle);
        self.sessions.lock().map_err(|_| "PTY registry lock failed")?.insert(id.clone(), session);
        Ok(id)
    }

    pub fn write(&self, id: &str, bytes: &[u8]) -> Result<(), String> { self.session(id)?.write(bytes) }
    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> { self.session(id)?.resize(cols, rows) }
    pub fn ack(&self, id: &str, n: usize) -> Result<(), String> { self.session(id)?.ack(n); Ok(()) }
    pub fn cwd(&self, id: &str) -> Result<Option<String>, String> { self.session(id)?; Ok(None) }
    pub fn kill(&self, id: &str) -> Result<(), String> {
        let session = self.session(id)?;
        session.kill();
        if let Ok(mut sessions) = self.sessions.lock() { sessions.remove(id); }
        Ok(())
    }
    pub fn kill_all(&self) {
        let sessions: Vec<Arc<PtySession>> = self.sessions.lock().map(|s| s.values().cloned().collect()).unwrap_or_default();
        for session in sessions { session.kill(); }
    }
}
impl Drop for PtyManager { fn drop(&mut self) { self.kill_all(); } }

fn write_integration(directory: &Path) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|e| format!("Could not create shell integration directory: {e}"))?;
    let files = [
        ("kekenik.ps1", include_str!("../../../resources/shell-integration/kekenik.ps1")),
        ("kekenik.bash", include_str!("../../../resources/shell-integration/kekenik.bash")),
        ("kekenik-cmd.txt", include_str!("../../../resources/shell-integration/kekenik-cmd.txt")),
    ];
    for (name, contents) in files { std::fs::write(directory.join(name), contents).map_err(|e| format!("Could not write {name}: {e}"))?; }
    let bash = directory.join("kekenik.bash").to_string_lossy().replace('\'', "'\"'\"'");
    let wrapper = format!("# Kekenik portable bash wrapper\nif [ -f \"$HOME/.bashrc\" ]; then . \"$HOME/.bashrc\"; fi\n. '{bash}'\n");
    std::fs::write(directory.join("bash-rc.sh"), wrapper).map_err(|e| format!("Could not write bash wrapper: {e}"))
}

fn prepare_profile(mut profile: ProfileDef, opts: &SpawnOptions, integration: &ShellIntegration) -> Result<ProfileDef, String> {
    if opts.cwd.is_some() { profile.cwd = opts.cwd.clone(); }
    let env = profile.env.get_or_insert_with(HashMap::new);
    for (key, value) in [("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("TERM_PROGRAM", "Kekenik"), ("LANG", "C.UTF-8")] { env.insert(key.into(), value.into()); }
    if let Some(extra) = opts.env.as_ref() { for (key, value) in extra { env.insert(key.clone(), value.clone()); } }
    match profile.kind.as_str() {
        "pwsh" | "powershell" if integration.enabled => {
            write_integration(&integration.directory)?;
            let script = integration.directory.join("kekenik.ps1").to_string_lossy().replace('\'', "''");
            profile.args.extend(["-NoExit".into(), "-Command".into(), format!(". '{script}'")]);
        }
        "gitbash" => {
            env.insert("CHERE_INVOKING".into(), "1".into());
            if integration.enabled {
                write_integration(&integration.directory)?;
                profile.args.extend(["--rcfile".into(), integration.directory.join("bash-rc.sh").to_string_lossy().into_owned()]);
            }
        }
        "cmd" if integration.enabled => {
            write_integration(&integration.directory)?;
            let line = include_str!("../../../resources/shell-integration/kekenik-cmd.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).last().unwrap_or("PROMPT=$P$G");
            let prompt = line.strip_prefix("PROMPT=").unwrap_or(line);
            profile.args = vec!["/K".into(), format!("PROMPT={prompt}")];
        }
        "wsl" => {
            if let Some(cwd) = profile.cwd.as_ref().filter(|v| !v.is_empty()) { profile.args.extend(["--cd".into(), cwd.clone()]); }
        }
        _ => {}
    }
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn inline_profile_is_preferred() {
        let manager = ProfileManager::new();
        let inline = ProfileDef { id: "inline".into(), name: "Inline".into(), kind: "custom".into(), command: "missing".into(), args: vec![], cwd: None, env: None, icon: None, color: None, detected: false, accent: None, theme_id: None, font_size: None, hidden: None };
        let opts = SpawnOptions { profile_id: "does-not-exist".into(), cwd: None, cols: 80, rows: 24, env: None, profile: Some(inline) };
        assert_eq!(manager.resolve(&opts).unwrap().id, "inline");
    }
}
