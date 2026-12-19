use kekenik_core::args::OpenRequest;
use kekenik_core::profiles::ProfileDef;
use kekenik_core::pty::PtyManager;
use kekenik_core::storage::DataDir;
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};

/// Persisted as `window-state.json` inside the portable data folder (physical pixels).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

pub struct AppState {
    pub data: DataDir,
    pub ptys: PtyManager,
    pub profiles: Mutex<Option<Vec<ProfileDef>>>,
    /// Request of the very first launch (Explorer / shortcut). The frontend takes it once it is ready.
    pub initial_open: Mutex<Option<OpenRequest>>,
    pub bounds: Mutex<Option<WindowState>>,
    pub shown: AtomicBool,
    pub hidden: AtomicBool,
    pub maximized: AtomicBool,
    /// Set when the user confirmed closing a window with running commands (or the page never answered the prompt).
    pub force_close: AtomicBool,
    /// The page showed the close prompt (otherwise a one-shot guard closes the window anyway).
    pub close_ack: AtomicBool,
    /// Last `pty_set_ui_state` report of the page (secondary signal, diagnostics).
    pub frontend_focused: AtomicBool,
    /// Last applied native frame: `(shadow, native_round)`; avoids redundant DWM calls.
    pub chrome: Mutex<Option<(bool, bool)>>,
}

pub type Shared = Arc<AppState>;

impl AppState {
    pub fn new(data: DataDir, initial: Option<OpenRequest>) -> Self {
        AppState {
            data,
            ptys: PtyManager::default(),
            profiles: Mutex::new(None),
            initial_open: Mutex::new(initial),
            bounds: Mutex::new(None),
            shown: AtomicBool::new(false),
            hidden: AtomicBool::new(false),
            maximized: AtomicBool::new(false),
            force_close: AtomicBool::new(false),
            close_ack: AtomicBool::new(false),
            frontend_focused: AtomicBool::new(true),
            chrome: Mutex::new(None),
        }
    }
}

/// Poison-tolerant lock (a panicking command must not wedge the whole app).
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}
