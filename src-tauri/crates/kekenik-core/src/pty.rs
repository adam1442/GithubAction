//! PTY manager on top of `portable-pty` (ConPTY on Windows).
//!
//! Threads per PTY (all blocked when idle → 0 % CPU, no timers, no polling):
//! * reader  — blocking `read`, scans for OSC 133 C/D, appends to the `FlowController` queue; blocks only when the UI is behind (Active) or the background cap is hit.
//! * pump    — takes ordered chunks (≤ 64 KB, burst-coalesced ≤ 4 ms) from the `FlowController` while the window is visible and acking, and hands them to the sink.
//! * waiter  — `child.wait()`; on exit stores the code and drops the master (ConPTY never reports EOF otherwise).
//! * writer  — owns the PTY writer; `write` only enqueues, so IPC threads never block on a busy shell.
use crate::flow::{Coalesce, FlowController, FlowParams, FlowStats, OscScanner, ScanEvent, DEFAULT_BACKGROUND_CAP, MAX_BACKGROUND_CAP};
use crate::spawnlog::{printable_tail, SpawnLog};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

pub use crate::flow::FLOW_LIMIT;
const READ_BUF: usize = 32 * 1024;
const COALESCE_WINDOW: Duration = Duration::from_millis(4);
/// Coalescing only kicks in while output is streaming; an isolated keystroke echo is sent immediately.
const BURST_GAP: Duration = Duration::from_millis(8);
const COALESCE_MAX: usize = 64 * 1024;
const EXIT_WAIT: Duration = Duration::from_secs(3);
/// A shell that dies this soon after start gets its last output written to the diagnostics log.
const EARLY_EXIT: Duration = Duration::from_secs(20);
const TAIL_BYTES: usize = 2048;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PtyEvent {
    Data(Vec<u8>),
    /// Sent exactly once, after the last `Data`. `None` = killed / unknown.
    Exit(Option<i32>),
}

pub type Sink = Arc<dyn Fn(PtyEvent) + Send + Sync>;

/// A command started / finished according to OSC 133 `C` / `D` (seen by Rust itself, independent of the webview).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandEvent {
    Started,
    Finished { exit_code: Option<i32>, duration_ms: u64 },
}

pub type CommandHook = Arc<dyn Fn(CommandEvent) + Send + Sync>;

/// Snapshot returned by `pty_state`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunState {
    pub running: bool,
    pub last_exit: Option<i32>,
    pub last_duration_ms: Option<u64>,
    pub commands: u64,
}

#[derive(Default)]
struct RunInner {
    run: RunState,
    started: Option<Instant>,
    started_emitted: bool,
    last_emit: Option<Instant>,
}

/// Events closer than this are not forwarded (state is still tracked; `pty_state` and the OSC stream in the UI cover the rest).
const MIN_EVENT_GAP: Duration = Duration::from_millis(20);

fn apply_scan(events: &[ScanEvent], inner: &Mutex<RunInner>, hook: Option<&CommandHook>) {
    for ev in events {
        let emit = {
            let mut g = lock(inner);
            let found = match *ev {
                ScanEvent::CommandStart => {
                    if !g.run.running {
                        g.started = Some(Instant::now());
                    }
                    g.run.running = true;
                    let now = Instant::now();
                    if g.last_emit.map_or(true, |t| now.duration_since(t) >= MIN_EVENT_GAP) {
                        g.last_emit = Some(now);
                        g.started_emitted = true;
                        Some(CommandEvent::Started)
                    } else {
                        g.started_emitted = false;
                        None
                    }
                }
                ScanEvent::CommandEnd(code) => {
                    let was_running = g.run.running;
                    g.run.running = false;
                    g.run.last_exit = code;
                    let ms = g.started.take().map_or(0, |t| t.elapsed().as_millis() as u64);
                    if was_running {
                        g.run.last_duration_ms = Some(ms);
                        g.run.commands += 1;
                        let announce = g.started_emitted || ms >= MIN_EVENT_GAP.as_millis() as u64;
                        g.started_emitted = false;
                        if announce {
                            g.last_emit = Some(Instant::now());
                            Some(CommandEvent::Finished { exit_code: code, duration_ms: ms })
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            };
            found
        };
        if let (Some(e), Some(h)) = (emit, hook) {
            h(e);
        }
    }
}

struct ExitSlot {
    code: Mutex<Option<Option<i32>>>,
    cv: Condvar,
    killed: AtomicBool,
}

impl ExitSlot {
    fn set(&self, code: Option<i32>) {
        *lock(&self.code) = Some(code);
        self.cv.notify_all();
    }
    fn wait(&self, timeout: Duration) -> Option<i32> {
        let deadline = Instant::now() + timeout;
        let mut g = lock(&self.code);
        loop {
            if let Some(code) = *g {
                return code;
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            g = self.cv.wait_timeout(g, deadline - now).unwrap_or_else(|p| p.into_inner()).0;
        }
    }
}

type Tail = Arc<Mutex<Vec<u8>>>;

/// Everything the pump thread needs to write the exit line of the diagnostics log.
struct ExitLog {
    log: SpawnLog,
    started: Instant,
    tail: Tail,
    pid: Option<u32>,
}

impl ExitLog {
    fn report(&self, code: Option<i32>, killed: bool) {
        let elapsed = self.started.elapsed();
        let shown = code.map_or("unknown".to_string(), |c| format!("{c} (0x{:08X})", c as u32));
        let pid = self.pid.map_or("?".to_string(), |p| p.to_string());
        if killed {
            // we kill every shell when the window closes: not a failure
            self.log.line(&format!("exit pid={pid} closed-by-app after {} ms", elapsed.as_millis()));
        } else {
            self.log.line(&format!("exit pid={pid} code={shown} after {} ms", elapsed.as_millis()));
        }
        if elapsed < EARLY_EXIT && !killed {
            let text = printable_tail(&lock(&self.tail), TAIL_BYTES);
            self.log.block(&format!("process ended within {} s — last output:", EARLY_EXIT.as_secs()), if text.is_empty() { "(no output)" } else { text.as_str() });
        }
    }
}

fn reader_loop(mut reader: Box<dyn Read + Send>, flow: Arc<FlowController>, run: Arc<Mutex<RunInner>>, hook: Option<CommandHook>, tail: Option<(Tail, Instant)>) {
    let mut buf = vec![0u8; READ_BUF];
    let mut scanner = OscScanner::new();
    let mut events: Vec<ScanEvent> = Vec::new();
    loop {
        if !flow.wait_ready() {
            break;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Some((t, started)) = &tail {
                    if started.elapsed() < EARLY_EXIT {
                        let mut g = lock(t);
                        g.extend_from_slice(&buf[..n]);
                        let len = g.len();
                        if len > TAIL_BYTES {
                            g.drain(..len - TAIL_BYTES);
                        }
                    }
                }
                scanner.feed(&buf[..n], &mut events);
                if !events.is_empty() {
                    apply_scan(&events, &run, hook.as_ref());
                    events.clear();
                }
                flow.push(buf[..n].to_vec());
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    lock(&run).run.running = false;
    flow.finish();
}

fn pump_loop(flow: Arc<FlowController>, sink: Sink, exit: Arc<ExitSlot>, xlog: Option<ExitLog>) {
    let mut last_send: Option<Instant> = None;
    loop {
        let co = Coalesce { last_send, gap: BURST_GAP, window: COALESCE_WINDOW };
        let Some(chunk) = flow.next_chunk(COALESCE_MAX, Some(co)) else { break };
        sink(PtyEvent::Data(chunk));
        last_send = Some(Instant::now());
    }
    let code = exit.wait(EXIT_WAIT);
    let killed = exit.killed.load(Ordering::SeqCst);
    if let Some(x) = &xlog {
        x.report(code, killed);
    }
    let reported = if killed { None } else { code };
    sink(PtyEvent::Exit(reported));
}

#[derive(Debug, Clone, Default)]
pub struct SpawnSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
    /// Diagnostics log (None = disabled).
    pub log: Option<SpawnLog>,
    /// Why this PTY exists (restore|default|new-tab|split|duplicate|open-request|cli|recovery) — diagnostics only.
    pub origin: String,
    /// Where `cwd` came from (osc|pty_cwd|profile|home|request|fallback) — diagnostics only.
    pub cwd_source: String,
    /// Background queue cap in bytes (0 = default 64 MB, max 512 MB).
    pub background_cap: usize,
}

/// Finds an executable like CreateProcess would: explicit paths are checked as is, bare names are searched in PATH (+ PATHEXT on Windows).
pub fn resolve_program(program: &str) -> Option<PathBuf> {
    let direct = Path::new(program);
    let present = |p: &Path| p.exists() || p.symlink_metadata().is_ok();
    if direct.is_absolute() || program.contains('/') || program.contains('\\') {
        return present(direct).then(|| direct.to_path_buf());
    }
    let path = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) && direct.extension().is_none() {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(|e| e.to_string())
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&path) {
        for ext in &exts {
            let candidate = dir.join(format!("{program}{ext}"));
            if present(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    let mut cmd = std::process::Command::new("taskkill");
    cmd.args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    crate::winproc::no_window(&mut cmd);
    let _ = cmd.status();
}

#[cfg(not(windows))]
fn kill_tree(_pid: u32) {}

pub struct Pty {
    writer: Mutex<Option<Sender<Vec<u8>>>>,
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    flow: Arc<FlowController>,
    run: Arc<Mutex<RunInner>>,
    exit: Arc<ExitSlot>,
    pid: Option<u32>,
    size: Mutex<(u16, u16)>,
}

impl Pty {
    pub fn spawn(spec: &SpawnSpec, sink: Sink) -> Result<Pty, String> {
        Pty::spawn_with(spec, sink, None)
    }

    /// `hook` is called from the reader thread for OSC 133 C / D, even while the window is hidden and nothing is delivered.
    pub fn spawn_with(spec: &SpawnSpec, sink: Sink, hook: Option<CommandHook>) -> Result<Pty, String> {
        let spawned_at = Instant::now();
        let program = match resolve_program(&spec.program) {
            Some(p) => p,
            None => {
                if let Some(l) = &spec.log {
                    l.line(&format!("spawn failed: executable not found: {}", spec.program));
                }
                return Err(format!("Executable not found: {}", spec.program));
            }
        };
        let cols = spec.cols.max(1);
        let rows = spec.rows.max(1);
        let pair = native_pty_system()
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| format!("Spawn failed: {e}"))?;
        // `CommandBuilder::new` starts from the complete parent environment (case-insensitive keys on Windows); we only add and remove single names.
        let mut cmd = CommandBuilder::new(program.as_os_str());
        cmd.args(&spec.args);
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        // WebView2 variables of the host app must not leak into shells.
        for (k, _) in std::env::vars_os() {
            if crate::shell::is_app_private_env(&k.to_string_lossy()) {
                cmd.env_remove(&k);
            }
        }
        if let Some(cwd) = &spec.cwd {
            cmd.cwd(cwd);
        }
        if let Some(l) = &spec.log {
            let mut names: Vec<String> = cmd.iter_full_env_as_str().map(|(k, _)| k.to_string()).collect();
            names.sort_by_key(|n| n.to_ascii_uppercase());
            l.line(&format!("spawn exe={} args={:?} cwd={:?} origin={} cwd_source={} conpty={}x{} job_object={}", program.display(), spec.args, spec.cwd, spec.origin, spec.cwd_source, cols, rows, crate::winjob::ENABLED));
            l.line(&format!("env names ({}): {}", names.len(), names.join(",")));
            let missing = crate::shell::missing_required_env(&names);
            if !missing.is_empty() {
                l.line(&format!("env NOT inherited (missing in the parent): {}", missing.join(",")));
            }
        }
        let mut child = match pair.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                if let Some(l) = &spec.log {
                    l.line(&format!("spawn failed: {e}"));
                }
                return Err(format!("Could not start \"{}\": {e}", spec.program));
            }
        };
        drop(pair.slave);
        let pid = child.process_id();
        if let Some(l) = &spec.log {
            l.line(&format!("started pid={}", pid.map_or("?".to_string(), |p| p.to_string())));
        }
        if let Some(pid) = pid {
            crate::winjob::adopt(pid);
        }
        let io = pair.master.try_clone_reader().and_then(|r| pair.master.take_writer().map(|w| (r, w)));
        let (reader, mut writer) = match io {
            Ok(io) => io,
            Err(e) => {
                let _ = child.kill();
                return Err(format!("Spawn failed: {e}"));
            }
        };

        let cap = if spec.background_cap == 0 { DEFAULT_BACKGROUND_CAP } else { spec.background_cap.min(MAX_BACKGROUND_CAP) };
        let flow = Arc::new(FlowController::new(FlowParams { cap, ..FlowParams::default() }));
        if let Some(l) = &spec.log {
            let shared = Mutex::new(l.clone());
            flow.set_logger(Arc::new(move |m: &str| lock(&shared).line(m)));
        }
        let run = Arc::new(Mutex::new(RunInner::default()));
        let exit = Arc::new(ExitSlot { code: Mutex::new(None), cv: Condvar::new(), killed: AtomicBool::new(false) });
        let master = Arc::new(Mutex::new(Some(pair.master)));
        let killer = child.clone_killer();

        let tail: Tail = Arc::new(Mutex::new(Vec::new()));
        let xlog = spec.log.clone().map(|log| ExitLog { log, started: spawned_at, tail: tail.clone(), pid });
        let spawn_thread = |name: &str, f: Box<dyn FnOnce() + Send>| thread::Builder::new().name(name.to_string()).spawn(f).map_err(|e| format!("Spawn failed: {e}"));
        let started = (|| -> Result<Sender<Vec<u8>>, String> {
            let (f, r, h) = (flow.clone(), run.clone(), hook.clone());
            let t = xlog.as_ref().map(|_| (tail.clone(), spawned_at));
            spawn_thread("pty-read", Box::new(move || reader_loop(reader, f, r, h, t)))?;
            let (f, s, e) = (flow.clone(), sink.clone(), exit.clone());
            let x = xlog;
            spawn_thread("pty-pump", Box::new(move || pump_loop(f, s, e, x)))?;
            let (e, m) = (exit.clone(), master.clone());
            spawn_thread(
                "pty-wait",
                Box::new(move || {
                    let code = child.wait().ok().map(|s| s.exit_code() as i32);
                    e.set(code);
                    lock(&m).take();
                }),
            )?;
            let (tx, rx) = mpsc::channel::<Vec<u8>>();
            spawn_thread(
                "pty-write",
                Box::new(move || {
                    while let Ok(data) = rx.recv() {
                        if writer.write_all(&data).is_err() {
                            break;
                        }
                        let _ = writer.flush();
                    }
                }),
            )?;
            Ok(tx)
        })();
        let tx = match started {
            Ok(tx) => tx,
            Err(e) => {
                flow.close();
                if let Some(pid) = pid {
                    kill_tree(pid);
                }
                return Err(e);
            }
        };

        Ok(Pty { writer: Mutex::new(Some(tx)), master, killer: Mutex::new(killer), flow, run, exit, pid, size: Mutex::new((cols, rows)) })
    }

    /// Queues bytes for the shell (never blocks). Ctrl+C bypasses flow control because only *reading* is gated.
    pub fn write(&self, data: Vec<u8>) -> bool {
        match lock(&self.writer).as_ref() {
            Some(tx) => tx.send(data).is_ok(),
            None => false,
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        // a collapsed / hidden webview reports 0×0 or 1×N: never reflow the console with that
        if cols < 2 || rows < 1 {
            return;
        }
        let mut size = lock(&self.size);
        if *size == (cols, rows) {
            return;
        }
        if let Some(master) = lock(&self.master).as_ref() {
            if master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).is_ok() {
                *size = (cols, rows);
            }
        }
    }

    pub fn ack(&self, bytes: u64) {
        self.flow.ack(bytes);
    }

    pub fn unacked(&self) -> u64 {
        self.flow.stats().unacked
    }

    /// Rust-authoritative window visibility (false = minimised / hidden → background queueing).
    pub fn set_ui_visible(&self, visible: bool) {
        self.flow.set_ui_visible(visible);
    }

    /// The frontend is alive again: flush the queue.
    pub fn resume(&self) {
        self.flow.resume();
    }

    pub fn flow_stats(&self) -> FlowStats {
        self.flow.stats()
    }

    pub fn run_state(&self) -> RunState {
        lock(&self.run).run
    }

    /// A command is running or the console produced output recently (keeps the webview at normal memory priority).
    pub fn busy_within(&self, window: Duration) -> bool {
        self.run_state().running || self.flow.output_within(window)
    }

    /// Terminates the process tree. The exit event follows asynchronously.
    pub fn kill(&self) {
        self.exit.killed.store(true, Ordering::SeqCst);
        if let Some(pid) = self.pid {
            kill_tree(pid);
        }
        let _ = lock(&self.killer).kill();
        self.flow.close();
        lock(&self.writer).take();
    }

    pub fn pid(&self) -> Option<u32> {
        self.pid
    }
}

#[derive(Default)]
pub struct PtyManager {
    map: Mutex<HashMap<String, Arc<Pty>>>,
    next: AtomicU64,
    /// Window minimised / hidden according to the window events (authoritative).
    window_hidden: AtomicBool,
    /// The frontend reported `visible = false` (secondary signal, can only make things *more* hidden).
    frontend_hidden: AtomicBool,
}

impl PtyManager {
    pub fn new_id(&self) -> String {
        format!("pty-{}", self.next.fetch_add(1, Ordering::SeqCst) + 1)
    }
    pub fn insert(&self, id: String, pty: Arc<Pty>) {
        if self.is_ui_hidden() {
            pty.set_ui_visible(false);
        }
        lock(&self.map).insert(id, pty);
    }
    pub fn is_ui_hidden(&self) -> bool {
        self.window_hidden.load(Ordering::SeqCst) || self.frontend_hidden.load(Ordering::SeqCst)
    }
    fn apply_ui(&self) {
        let visible = !self.is_ui_hidden();
        let all: Vec<Arc<Pty>> = lock(&self.map).values().cloned().collect();
        for p in all {
            p.set_ui_visible(visible);
        }
    }
    /// From the native window events. Becoming visible also forgets an older "frontend hidden" report.
    pub fn set_window_visible(&self, visible: bool) {
        self.window_hidden.store(!visible, Ordering::SeqCst);
        if visible {
            self.frontend_hidden.store(false, Ordering::SeqCst);
        }
        self.apply_ui();
    }
    /// From `pty_set_ui_state`: the page's own opinion (`document.visibilityState`); never makes a hidden window visible.
    pub fn set_frontend_visible(&self, visible: bool) {
        self.frontend_hidden.store(!visible, Ordering::SeqCst);
        self.apply_ui();
    }
    pub fn running_count(&self) -> usize {
        let all: Vec<Arc<Pty>> = lock(&self.map).values().cloned().collect();
        all.iter().filter(|p| p.run_state().running).count()
    }
    pub fn any_busy(&self, window: Duration) -> bool {
        let all: Vec<Arc<Pty>> = lock(&self.map).values().cloned().collect();
        all.iter().any(|p| p.busy_within(window))
    }
    pub fn get(&self, id: &str) -> Option<Arc<Pty>> {
        lock(&self.map).get(id).cloned()
    }
    pub fn remove(&self, id: &str) -> Option<Arc<Pty>> {
        lock(&self.map).remove(id)
    }
    pub fn kill_all(&self) {
        let all: Vec<Arc<Pty>> = lock(&self.map).drain().map(|(_, p)| p).collect();
        for p in all {
            p.kill();
        }
    }
    pub fn len(&self) -> usize {
        lock(&self.map).len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn run_tracker_reports_start_and_finish_once() {
        let inner = Mutex::new(RunInner::default());
        let seen: Arc<Mutex<Vec<CommandEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let s2 = seen.clone();
        let hook: CommandHook = Arc::new(move |e| lock(&s2).push(e));
        apply_scan(&[ScanEvent::CommandEnd(Some(1))], &inner, Some(&hook)); // prompt D without a command: state only
        assert!(lock(&seen).is_empty());
        apply_scan(&[ScanEvent::CommandStart], &inner, Some(&hook));
        assert!(lock(&inner).run.running);
        thread::sleep(Duration::from_millis(40));
        apply_scan(&[ScanEvent::CommandEnd(Some(7))], &inner, Some(&hook));
        let events = lock(&seen).clone();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0], CommandEvent::Started);
        match events[1] {
            CommandEvent::Finished { exit_code, duration_ms } => {
                assert_eq!(exit_code, Some(7));
                assert!(duration_ms >= 30);
            }
            other => panic!("unexpected {other:?}"),
        }
        let st = lock(&inner).run;
        assert!(!st.running);
        assert_eq!((st.last_exit, st.commands), (Some(7), 1));
    }

    #[cfg(unix)]
    fn collect(spec: SpawnSpec) -> (Vec<u8>, Option<i32>) {
        let (tx, rx) = channel::<PtyEvent>();
        let tx = Mutex::new(tx);
        let sink: Sink = Arc::new(move |ev| {
            let _ = lock(&tx).send(ev);
        });
        let pty = Pty::spawn(&spec, sink).expect("spawn");
        let mut data = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_secs(10)).expect("pty event") {
                PtyEvent::Data(d) => {
                    pty.ack(d.len() as u64);
                    data.extend(d);
                }
                PtyEvent::Exit(code) => return (data, code),
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_command_and_reports_exit() {
        let (data, code) = collect(SpawnSpec {
            program: "sh".into(),
            args: vec!["-c".into(), "printf 'hello-%s' \"$TERM_PROGRAM\"; exit 3".into()],
            cwd: None,
            env: vec![("TERM_PROGRAM".into(), "Kekenik".into())],
            cols: 80,
            rows: 24,
            log: None,
            ..Default::default()
        });
        assert!(String::from_utf8_lossy(&data).contains("hello-Kekenik"));
        assert_eq!(code, Some(3));
    }

    #[cfg(unix)]
    #[test]
    fn flood_with_flow_control_delivers_everything() {
        let (data, code) = collect(SpawnSpec {
            program: "sh".into(),
            args: vec!["-c".into(), "i=0; while [ $i -lt 4000 ]; do echo line-$i-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; i=$((i+1)); done".into()],
            cwd: None,
            env: vec![],
            cols: 80,
            rows: 24,
            log: None,
            ..Default::default()
        });
        let text = String::from_utf8_lossy(&data);
        assert!(text.contains("line-0-") && text.contains("line-3999-"));
        assert_eq!(code, Some(0));
    }

    #[cfg(unix)]
    #[test]
    fn kill_reports_none_and_missing_program_errors() {
        let (tx, rx) = channel::<PtyEvent>();
        let tx = Mutex::new(tx);
        let sink: Sink = Arc::new(move |ev| {
            let _ = lock(&tx).send(ev);
        });
        let pty = Pty::spawn(&SpawnSpec { program: "sleep".into(), args: vec!["30".into()], cwd: None, env: vec![], cols: 80, rows: 24, log: None, ..Default::default() }, sink).unwrap();
        pty.resize(100, 30);
        pty.kill();
        loop {
            if let PtyEvent::Exit(code) = rx.recv_timeout(Duration::from_secs(10)).expect("exit after kill") {
                assert_eq!(code, None);
                break;
            }
        }
        let sink2: Sink = Arc::new(|_| {});
        let err = Pty::spawn(&SpawnSpec { program: "definitely-not-a-program-xyz".into(), args: vec![], cwd: None, env: vec![], cols: 80, rows: 24, log: None, ..Default::default() }, sink2).err().unwrap();
        assert!(err.starts_with("Executable not found"));
    }
}
