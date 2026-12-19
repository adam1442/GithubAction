use kekenik_core::pty::{PtyManager, ShellIntegration};
use kekenik_core::{storage, GitConfig, OpenRequest};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSettings {
    #[serde(default = "default_true")] pub shell_integration: bool,
    #[serde(default)] pub explorer_integration: bool,
    #[serde(default = "default_true")] pub explorer_auto_repair: bool,
    #[serde(default)] pub git_path: String,
    #[serde(default)] pub git_max_files: Option<usize>,
    #[serde(default)] pub git_ignore_submodules: bool,
    #[serde(default)] pub confirm_close: bool,
}
fn default_true() -> bool { true }
impl Default for NativeSettings {
    fn default() -> Self { Self { shell_integration: true, explorer_integration: false, explorer_auto_repair: true, git_path: String::new(), git_max_files: None, git_ignore_submodules: false, confirm_close: true } }
}

pub struct AppState {
    pub ptys: PtyManager,
    pub data_dir: PathBuf,
    pub pending_open: Mutex<Vec<OpenRequest>>,
    pub maximized: AtomicBool,
}
impl AppState {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { ptys: PtyManager::new(), data_dir, pending_open: Mutex::new(Vec::new()), maximized: AtomicBool::new(false) }
    }
    pub fn integration(&self) -> ShellIntegration {
        ShellIntegration::new(self.data_dir.join("shell-integration"), self.native_settings().shell_integration)
    }
    pub fn native_settings(&self) -> NativeSettings {
        storage::load(&self.data_dir, "settings").ok().flatten()
            .and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default()
    }
    pub fn git_config(&self) -> GitConfig {
        let s = self.native_settings();
        GitConfig { executable_path: s.git_path, max_files: s.git_max_files, ignore_submodules: s.git_ignore_submodules }
    }
    pub fn confirm_close(&self) -> bool { self.native_settings().confirm_close }
    pub fn queue_open(&self, request: OpenRequest) {
        if let Ok(mut pending) = self.pending_open.lock() { pending.push(request); }
    }
    pub fn take_open(&self) -> Vec<OpenRequest> {
        self.pending_open.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default()
    }
}
