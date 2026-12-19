pub mod git;
pub mod profiles;
pub mod pty;
pub mod storage;
pub mod system;
pub mod window;

/// Runs blocking work (process spawn, file IO) on Tauri's blocking pool so IPC threads stay free.
pub async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}
