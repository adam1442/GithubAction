//! Back-pressure between the PTY reader and the UI (Fix 03).
//!
//! The reader thread never decides on its own whether the UI is alive. Everything lives in one small state machine:
//! * `Active`     — the window is visible and acking: at most `limit` bytes (un-acked + queued) are outstanding (old behaviour).
//! * `Background` — the window is minimised / hidden (Rust-authoritative): nothing is pushed to the webview, the reader keeps
//!                  draining the console into an in-memory queue (cap `cap`; only then does it block).
//! * `Stalled`    — the window claims to be visible but nothing was acked for `stall_after` while the reader was blocked
//!                  (throttled / occluded / hung renderer): behaves like `Background` until the first ack or a resume.
//!
//! Bytes are never dropped and never reordered. All waits are blocking `Condvar` waits; a timeout is only used while a thread is
//! actually blocked on the UI (stall detection) or for the ≤ 4 ms burst-coalescing window, so an idle PTY costs nothing.
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Active mode: reading pauses while `un-acked + queued` reaches this many bytes (docs/BACKEND_CONTRACT.md → Stage 06).
pub const FLOW_LIMIT: u64 = 128 * 1024;
pub const DEFAULT_BACKGROUND_CAP: usize = 64 * 1024 * 1024;
pub const MAX_BACKGROUND_CAP: usize = 512 * 1024 * 1024;
pub const STALL_AFTER: Duration = Duration::from_millis(1500);
/// Largest slice handed to the sink in one piece (also the resume flush granularity).
pub const DELIVER_CHUNK: usize = 64 * 1024;

/// Setting `backgroundBufferMB` → bytes (0 = default 64 MB, max 512 MB).
pub fn cap_from_mb(mb: u64) -> usize {
    let mb = if mb == 0 { 64 } else { mb.min(512) };
    (mb as usize) * 1024 * 1024
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Active,
    Background,
    Stalled,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Active => "active",
            Mode::Background => "background",
            Mode::Stalled => "stalled",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FlowParams {
    pub limit: u64,
    pub cap: usize,
    pub stall_after: Duration,
}

impl Default for FlowParams {
    fn default() -> Self {
        FlowParams { limit: FLOW_LIMIT, cap: DEFAULT_BACKGROUND_CAP, stall_after: STALL_AFTER }
    }
}

/// Burst coalescing: while output streams (previous send < `gap` ago) wait up to `window` so one IPC message carries more bytes.
#[derive(Debug, Clone, Copy)]
pub struct Coalesce {
    pub last_send: Option<Instant>,
    pub gap: Duration,
    pub window: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowStats {
    pub mode: Mode,
    pub unacked: u64,
    pub queued: u64,
    pub total_in: u64,
    pub total_out: u64,
    pub total_acked: u64,
    pub stalls: u32,
    pub cap_hits: u32,
    /// Milliseconds since the last byte was read (None = nothing read yet).
    pub idle_ms: Option<u64>,
}

pub type LogFn = Arc<dyn Fn(&str) + Send + Sync>;

struct State {
    queue: VecDeque<Vec<u8>>,
    queued: usize,
    unacked: u64,
    ui_visible: bool,
    stalled: bool,
    closed: bool,
    eof: bool,
    last_ack: Instant,
    last_output: Option<Instant>,
    total_in: u64,
    total_out: u64,
    total_acked: u64,
    stalls: u32,
    cap_hits: u32,
}

fn mode_of(s: &State) -> Mode {
    if !s.ui_visible {
        Mode::Background
    } else if s.stalled {
        Mode::Stalled
    } else {
        Mode::Active
    }
}

fn wait<'a>(cv: &Condvar, guard: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
    cv.wait(guard).unwrap_or_else(|p| p.into_inner())
}

pub struct FlowController {
    st: Mutex<State>,
    producer: Condvar,
    consumer: Condvar,
    params: FlowParams,
    log: Mutex<Option<LogFn>>,
}

impl FlowController {
    pub fn new(params: FlowParams) -> Self {
        FlowController {
            st: Mutex::new(State {
                queue: VecDeque::new(),
                queued: 0,
                unacked: 0,
                ui_visible: true,
                stalled: false,
                closed: false,
                eof: false,
                last_ack: Instant::now(),
                last_output: None,
                total_in: 0,
                total_out: 0,
                total_acked: 0,
                stalls: 0,
                cap_hits: 0,
            }),
            producer: Condvar::new(),
            consumer: Condvar::new(),
            params,
            log: Mutex::new(None),
        }
    }

    pub fn set_logger(&self, f: LogFn) {
        *lock(&self.log) = Some(f);
    }

    fn note(&self, msg: &str) {
        let f = lock(&self.log).clone();
        if let Some(f) = f {
            f(msg);
        }
    }

    fn has_room(&self, s: &State) -> bool {
        match mode_of(s) {
            Mode::Active => s.unacked + (s.queued as u64) < self.params.limit,
            Mode::Background | Mode::Stalled => s.queued < self.params.cap,
        }
    }

    fn deliverable(&self, s: &State) -> bool {
        !s.queue.is_empty() && mode_of(s) == Mode::Active && s.unacked < self.params.limit
    }

    fn enter_stalled(&self, s: &mut State) {
        if s.stalled {
            return;
        }
        s.stalled = true;
        s.stalls += 1;
        self.producer.notify_all();
        self.note(&format!("flow: UI did not ack for {} ms → background queueing (unacked={} queued={})", self.params.stall_after.as_millis(), s.unacked, s.queued));
    }

    /// Reader side. Blocks (no CPU) while there is no room: in `Active` until the UI acks (→ `Stalled` after `stall_after` without
    /// any ack), in `Background`/`Stalled` only when the queue cap is reached. Returns false once closed.
    pub fn wait_ready(&self) -> bool {
        let mut s = lock(&self.st);
        let mut blocked_since: Option<Instant> = None;
        let mut cap_logged = false;
        loop {
            if s.closed {
                return false;
            }
            if self.has_room(&s) {
                return true;
            }
            match mode_of(&s) {
                Mode::Active => {
                    let since = *blocked_since.get_or_insert_with(Instant::now);
                    let waited = since.max(s.last_ack).elapsed();
                    if waited >= self.params.stall_after {
                        self.enter_stalled(&mut s);
                        blocked_since = None;
                        continue;
                    }
                    s = self.producer.wait_timeout(s, self.params.stall_after - waited).unwrap_or_else(|p| p.into_inner()).0;
                }
                Mode::Background | Mode::Stalled => {
                    blocked_since = None;
                    if !cap_logged {
                        cap_logged = true;
                        s.cap_hits += 1;
                        self.note(&format!("flow: background queue cap reached ({} bytes) → reader blocks until the UI is back", s.queued));
                    }
                    s = wait(&self.producer, s);
                }
            }
        }
    }

    /// Reader side: appends bytes read from the console (never blocks; `wait_ready` made room for one read).
    pub fn push(&self, data: Vec<u8>) {
        if data.is_empty() {
            return;
        }
        let mut s = lock(&self.st);
        if s.closed {
            return;
        }
        let len = data.len();
        s.total_in += len as u64;
        s.queued += len;
        s.last_output = Some(Instant::now());
        let merged = match s.queue.back_mut() {
            Some(back) if back.len() + len <= DELIVER_CHUNK => {
                back.extend_from_slice(&data);
                true
            }
            _ => false,
        };
        if !merged {
            s.queue.push_back(data);
        }
        drop(s);
        self.consumer.notify_one();
    }

    /// Reader side: the console reached EOF (the queue is still delivered).
    pub fn finish(&self) {
        lock(&self.st).eof = true;
        self.consumer.notify_all();
    }

    /// Kill / shutdown: wakes every waiter, drops the queue.
    pub fn close(&self) {
        let mut s = lock(&self.st);
        s.closed = true;
        s.queue.clear();
        s.queued = 0;
        drop(s);
        self.producer.notify_all();
        self.consumer.notify_all();
    }

    /// Sink side. Blocks until a chunk (≤ `max` bytes, strictly in order) may be delivered: window visible, UI acking and
    /// `un-acked < limit`. Returns `None` when closed or when the reader hit EOF and the queue is empty.
    pub fn next_chunk(&self, max: usize, coalesce: Option<Coalesce>) -> Option<Vec<u8>> {
        let max = max.max(1);
        let mut s = lock(&self.st);
        let mut blocked_since: Option<Instant> = None;
        loop {
            if s.closed {
                return None;
            }
            if s.queue.is_empty() {
                if s.eof {
                    return None;
                }
                blocked_since = None;
                s = wait(&self.consumer, s);
                continue;
            }
            match mode_of(&s) {
                Mode::Active if s.unacked < self.params.limit => {
                    if let Some(c) = coalesce {
                        let streaming = c.last_send.map_or(false, |t| t.elapsed() < c.gap);
                        if streaming {
                            let deadline = Instant::now() + c.window;
                            while s.queued < max && !s.eof && !s.closed {
                                let now = Instant::now();
                                if now >= deadline {
                                    break;
                                }
                                s = self.consumer.wait_timeout(s, deadline - now).unwrap_or_else(|p| p.into_inner()).0;
                            }
                            if s.closed {
                                return None;
                            }
                            if !self.deliverable(&s) {
                                continue;
                            }
                        }
                    }
                    break;
                }
                Mode::Active => {
                    let since = *blocked_since.get_or_insert_with(Instant::now);
                    let waited = since.max(s.last_ack).elapsed();
                    if waited >= self.params.stall_after {
                        self.enter_stalled(&mut s);
                        blocked_since = None;
                        continue;
                    }
                    s = self.consumer.wait_timeout(s, self.params.stall_after - waited).unwrap_or_else(|p| p.into_inner()).0;
                }
                Mode::Background | Mode::Stalled => {
                    blocked_since = None;
                    s = wait(&self.consumer, s);
                }
            }
        }
        let mut out: Vec<u8> = Vec::new();
        while out.len() < max {
            let Some(mut front) = s.queue.pop_front() else { break };
            let room = max - out.len();
            if front.len() <= room {
                if out.is_empty() {
                    out = front;
                } else {
                    out.extend_from_slice(&front);
                }
            } else {
                let rest = front.split_off(room);
                out.extend_from_slice(&front);
                s.queue.push_front(rest);
            }
        }
        s.queued -= out.len();
        s.unacked += out.len() as u64;
        s.total_out += out.len() as u64;
        drop(s);
        self.producer.notify_all();
        Some(out)
    }

    /// The webview parsed `n` bytes. The first ack after a stall proves the UI is alive again.
    pub fn ack(&self, n: u64) {
        let mut s = lock(&self.st);
        s.unacked = s.unacked.saturating_sub(n);
        s.total_acked += n;
        s.last_ack = Instant::now();
        let was_stalled = s.stalled;
        s.stalled = false;
        drop(s);
        if was_stalled {
            self.note("flow: ack received → back to active delivery");
        }
        self.producer.notify_all();
        self.consumer.notify_all();
    }

    /// Rust-authoritative window state (minimised / hidden = false). Showing the window also clears a stall: the queue flushes.
    pub fn set_ui_visible(&self, visible: bool) {
        let mut s = lock(&self.st);
        let changed = s.ui_visible != visible;
        s.ui_visible = visible;
        if visible {
            s.stalled = false;
            s.last_ack = Instant::now();
        }
        let queued = s.queued;
        drop(s);
        if changed {
            self.note(&format!("flow: window {} (queued={queued})", if visible { "visible → flushing" } else { "hidden → background queueing" }));
        }
        self.producer.notify_all();
        self.consumer.notify_all();
    }

    /// The frontend says it is alive (`pty_resume`): leave `Stalled` and flush.
    pub fn resume(&self) {
        let mut s = lock(&self.st);
        s.stalled = false;
        s.last_ack = Instant::now();
        drop(s);
        self.producer.notify_all();
        self.consumer.notify_all();
    }

    pub fn mode(&self) -> Mode {
        mode_of(&lock(&self.st))
    }

    pub fn output_within(&self, d: Duration) -> bool {
        lock(&self.st).last_output.map_or(false, |t| t.elapsed() < d)
    }

    pub fn stats(&self) -> FlowStats {
        let s = lock(&self.st);
        FlowStats {
            mode: mode_of(&s),
            unacked: s.unacked,
            queued: s.queued as u64,
            total_in: s.total_in,
            total_out: s.total_out,
            total_acked: s.total_acked,
            stalls: s.stalls,
            cap_hits: s.cap_hits,
            idle_ms: s.last_output.map(|t| t.elapsed().as_millis() as u64),
        }
    }
}

/// What the scanner found in the output stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanEvent {
    /// `ESC ] 133 ; C` — a command started executing.
    CommandStart,
    /// `ESC ] 133 ; D [; code]` — the command finished.
    CommandEnd(Option<i32>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScanState {
    Ground,
    Esc,
    Osc,
    OscEsc,
}

const MAX_OSC: usize = 40;

/// Tiny streaming OSC 133 `C` / `D` detector. It keeps its state between `feed` calls, so sequences split at any byte boundary
/// (also between `ESC` and `\`) are recognised. Everything else costs one `memchr`-style scan for `ESC`.
pub struct OscScanner {
    state: ScanState,
    buf: Vec<u8>,
    overflow: bool,
}

impl Default for OscScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl OscScanner {
    pub fn new() -> Self {
        OscScanner { state: ScanState::Ground, buf: Vec::with_capacity(MAX_OSC), overflow: false }
    }

    fn begin(&mut self) {
        self.buf.clear();
        self.overflow = false;
        self.state = ScanState::Osc;
    }

    pub fn feed(&mut self, data: &[u8], out: &mut Vec<ScanEvent>) {
        let mut i = 0;
        while i < data.len() {
            match self.state {
                ScanState::Ground => match data[i..].iter().position(|&b| b == 0x1B) {
                    Some(p) => {
                        i += p + 1;
                        self.state = ScanState::Esc;
                    }
                    None => return,
                },
                ScanState::Esc => {
                    let b = data[i];
                    i += 1;
                    match b {
                        b']' => self.begin(),
                        0x1B => {}
                        _ => self.state = ScanState::Ground,
                    }
                }
                ScanState::Osc => {
                    let b = data[i];
                    i += 1;
                    match b {
                        0x07 => {
                            self.finish(out);
                            self.state = ScanState::Ground;
                        }
                        0x1B => self.state = ScanState::OscEsc,
                        0x18 | 0x1A => self.state = ScanState::Ground,
                        _ => {
                            if self.buf.len() < MAX_OSC {
                                self.buf.push(b);
                            } else {
                                self.overflow = true;
                            }
                        }
                    }
                }
                ScanState::OscEsc => {
                    let b = data[i];
                    i += 1;
                    match b {
                        b'\\' => {
                            self.finish(out);
                            self.state = ScanState::Ground;
                        }
                        b']' => self.begin(),
                        0x1B => {}
                        _ => self.state = ScanState::Ground,
                    }
                }
            }
        }
    }

    fn finish(&mut self, out: &mut Vec<ScanEvent>) {
        if self.overflow {
            return;
        }
        let Some(rest) = self.buf.strip_prefix(b"133;") else { return };
        let boundary = |r: &[u8]| r.len() == 1 || r[1] == b';';
        match rest.first() {
            Some(b'C') if boundary(rest) => out.push(ScanEvent::CommandStart),
            Some(b'D') if boundary(rest) => {
                let code = if rest.len() > 2 {
                    let field = rest[2..].split(|&b| b == b';').next().unwrap_or(&[]);
                    std::str::from_utf8(field).ok().and_then(|t| t.trim().parse::<i64>().ok()).map(|v| v as i32)
                } else {
                    None
                };
                out.push(ScanEvent::CommandEnd(code));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;

    fn pattern(i: usize, len: usize) -> Vec<u8> {
        (0..len).map(|k| ((i * 31 + k * 7) % 251) as u8).collect()
    }

    fn checksum(mut acc: u64, d: &[u8]) -> u64 {
        for &b in d {
            acc = acc.wrapping_mul(1_099_511_628_211).wrapping_add(b as u64 + 1);
        }
        acc
    }

    fn params(cap: usize, stall_ms: u64) -> FlowParams {
        FlowParams { limit: FLOW_LIMIT, cap, stall_after: Duration::from_millis(stall_ms) }
    }

    /// Producer thread: `chunks` reads of `len` bytes through wait_ready/push; reports the checksum of what it produced.
    fn producer(fc: Arc<FlowController>, chunks: usize, len: usize) -> mpsc::Receiver<u64> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut sum = 0u64;
            for i in 0..chunks {
                if !fc.wait_ready() {
                    break;
                }
                let d = pattern(i, len);
                sum = checksum(sum, &d);
                fc.push(d);
            }
            fc.finish();
            let _ = tx.send(sum);
        });
        rx
    }

    /// Sink thread: delivers until EOF, acking every chunk; returns (checksum, bytes).
    fn consumer(fc: Arc<FlowController>) -> thread::JoinHandle<(u64, u64)> {
        thread::spawn(move || {
            let (mut sum, mut n) = (0u64, 0u64);
            while let Some(c) = fc.next_chunk(DELIVER_CHUNK, None) {
                assert!(c.len() <= DELIVER_CHUNK);
                sum = checksum(sum, &c);
                n += c.len() as u64;
                fc.ack(c.len() as u64);
            }
            (sum, n)
        })
    }

    #[test]
    fn background_queues_50_mib_without_any_ack_and_flushes_in_order() {
        let fc = Arc::new(FlowController::new(params(DEFAULT_BACKGROUND_CAP, 1500)));
        fc.set_ui_visible(false);
        let total = 1600 * 32 * 1024;
        let rx = producer(fc.clone(), 1600, 32 * 1024);
        let produced = rx.recv_timeout(Duration::from_secs(30)).expect("producer must never block while the window is hidden");
        let st = fc.stats();
        assert_eq!(st.mode, Mode::Background);
        assert_eq!(st.queued, total as u64);
        assert!(st.queued <= DEFAULT_BACKGROUND_CAP as u64);
        assert_eq!(st.total_out, 0, "nothing may be pushed to the webview while hidden");
        fc.set_ui_visible(true);
        let (sum, n) = consumer(fc.clone()).join().unwrap();
        assert_eq!(n, total as u64);
        assert_eq!(sum, produced, "bytes must arrive complete and in order");
    }

    #[test]
    fn active_without_acks_switches_to_stalled_after_the_timeout() {
        let fc = Arc::new(FlowController::new(params(DEFAULT_BACKGROUND_CAP, 1500)));
        let started = Instant::now();
        let rx = producer(fc.clone(), 40, 32 * 1024);
        let produced = rx.recv_timeout(Duration::from_secs(20)).expect("the stall detector must unblock the producer");
        assert!(started.elapsed() >= Duration::from_millis(1400), "must wait the full stall window first");
        let st = fc.stats();
        assert_eq!(st.mode, Mode::Stalled);
        assert_eq!(st.stalls, 1);
        assert_eq!(st.total_in, 40 * 32 * 1024);
        fc.ack(1);
        assert_eq!(fc.mode(), Mode::Active, "the first ack proves the UI is back");
        let (sum, n) = consumer(fc.clone()).join().unwrap();
        assert_eq!(n, 40 * 32 * 1024);
        assert_eq!(sum, produced);
    }

    #[test]
    fn resume_flush_is_ordered_while_visibility_flaps() {
        let fc = Arc::new(FlowController::new(params(DEFAULT_BACKGROUND_CAP, 200)));
        let rx = producer(fc.clone(), 600, 20_000);
        let sink = consumer(fc.clone());
        for i in 0..6 {
            fc.set_ui_visible(i % 2 == 1);
            thread::sleep(Duration::from_millis(15));
        }
        fc.set_ui_visible(true);
        let produced = rx.recv_timeout(Duration::from_secs(30)).expect("producer");
        let (sum, n) = sink.join().unwrap();
        assert_eq!(n, 600 * 20_000);
        assert_eq!(sum, produced);
    }

    #[test]
    fn cap_blocks_the_producer_until_the_window_returns() {
        let cap = 1024 * 1024;
        let fc = Arc::new(FlowController::new(params(cap, 1500)));
        fc.set_ui_visible(false);
        let rx = producer(fc.clone(), 128, 32 * 1024); // 4 MiB
        assert!(rx.recv_timeout(Duration::from_millis(400)).is_err(), "must block at the cap");
        let st = fc.stats();
        assert!(st.queued >= cap as u64 && st.queued <= (cap + 32 * 1024) as u64, "queued = {}", st.queued);
        assert_eq!(st.cap_hits, 1);
        fc.set_ui_visible(true);
        let sink = consumer(fc.clone());
        let produced = rx.recv_timeout(Duration::from_secs(20)).expect("producer proceeds after resume");
        let (sum, n) = sink.join().unwrap();
        assert_eq!(n, 128 * 32 * 1024);
        assert_eq!(sum, produced);
    }

    #[test]
    fn close_wakes_a_blocked_producer() {
        let fc = Arc::new(FlowController::new(params(1024, 1500)));
        fc.set_ui_visible(false);
        let f2 = fc.clone();
        let t = thread::spawn(move || {
            f2.push(vec![0u8; 2048]);
            f2.wait_ready()
        });
        thread::sleep(Duration::from_millis(100));
        fc.close();
        assert!(!t.join().unwrap());
    }

    fn scan_all(chunks: &[&[u8]]) -> Vec<ScanEvent> {
        let mut sc = OscScanner::new();
        let mut out = Vec::new();
        for c in chunks {
            sc.feed(c, &mut out);
        }
        out
    }

    #[test]
    fn scanner_finds_c_and_d_with_both_terminators() {
        let input = b"x\x1b]133;A\x07prompt\x1b]133;C\x07out\x1b]133;D;3\x1b\\more\x1b]133;D\x07";
        assert_eq!(scan_all(&[input]), vec![ScanEvent::CommandStart, ScanEvent::CommandEnd(Some(3)), ScanEvent::CommandEnd(None)]);
    }

    #[test]
    fn scanner_survives_every_split_point() {
        let input: &[u8] = b"abc\x1b]0;title\x07\x1b[31mred\x1b]133;C\x07...\x1b]133;D;-1073741510\x1b\\tail\x1b]133;D;0;aid=1\x07";
        let whole = scan_all(&[input]);
        assert_eq!(whole, vec![ScanEvent::CommandStart, ScanEvent::CommandEnd(Some(-1073741510)), ScanEvent::CommandEnd(Some(0))]);
        for cut in 0..=input.len() {
            assert_eq!(scan_all(&[&input[..cut], &input[cut..]]), whole, "split at {cut}");
        }
        let single: Vec<&[u8]> = input.chunks(1).collect();
        assert_eq!(scan_all(&single), whole);
    }

    #[test]
    fn scanner_ignores_other_sequences_and_oversized_payloads() {
        let mut long = b"\x1b]133;D;".to_vec();
        long.extend(std::iter::repeat(b'9').take(500));
        long.push(0x07);
        let input: Vec<u8> = [&b"\x1b]133;B\x07\x1b]1330;C\x07\x1b]133;CX\x07"[..], &long[..], &b"\x1b[133;C"[..]].concat();
        assert!(scan_all(&[&input]).is_empty());
        // an interrupted OSC does not poison the next one
        assert_eq!(scan_all(&[b"\x1b]133;D;\x1b]133;C\x07"]), vec![ScanEvent::CommandStart]);
    }
}
