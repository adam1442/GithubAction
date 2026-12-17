//! Structured logging via `tracing`, written to `glassdock.log` in the log directory.
//!
//! * Level: `GLASSDOCK_LOG` environment variable (`error`, `warn`, `info`, `debug`, `trace`),
//!   default `info`.
//! * The log file is rotated once at startup when it exceeds [`MAX_LOG_BYTES`] (one `.1` backup).
//! * Writes go through a mutex-protected file handle: no background logging thread.
//! * Records from the `log` crate (used by GPUI and its dependencies) are forwarded as well.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use tracing_subscriber::fmt::MakeWriter;

/// Rotate the log at startup when it grows beyond this size.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

#[derive(Clone)]
struct SharedFile(Arc<Mutex<File>>);

impl Write for SharedFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if cfg!(debug_assertions) {
            // Mirror to the console in debug builds; ignore failures (no console in GUI mode).
            let _ = io::stderr().write_all(buf);
        }
        self.0.lock().unwrap_or_else(|e| e.into_inner()).write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).flush()
    }
}

impl<'a> MakeWriter<'a> for SharedFile {
    type Writer = SharedFile;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// Parses a level name (case-insensitive).
pub fn parse_level(name: &str) -> Option<tracing::Level> {
    name.trim().to_ascii_lowercase().parse().ok()
}

/// Rotates `glassdock.log` to `glassdock.log.1` when it is larger than `max_bytes`.
pub fn rotate_if_needed(log_file: &Path, max_bytes: u64) {
    if fs::metadata(log_file).is_ok_and(|m| m.len() > max_bytes) {
        let backup = log_file.with_extension("log.1");
        let _ = fs::remove_file(&backup);
        let _ = fs::rename(log_file, backup);
    }
}

/// Installs the global subscriber. Returns `false` if the log file could not be opened (logging
/// then goes nowhere; the application continues).
pub fn init(log_dir: &Path) -> bool {
    let log_file = log_dir.join("glassdock.log");
    rotate_if_needed(&log_file, MAX_LOG_BYTES);
    let Ok(file) = OpenOptions::new().create(true).append(true).open(&log_file) else {
        return false;
    };
    let level = std::env::var("GLASSDOCK_LOG")
        .ok()
        .and_then(|v| parse_level(&v))
        .unwrap_or(tracing::Level::INFO);
    tracing_subscriber::fmt()
        .with_writer(SharedFile(Arc::new(Mutex::new(file))))
        .with_max_level(level)
        .with_ansi(false)
        .try_init()
        .is_ok()
}

/// Routes panics to the log (with a backtrace) so crashes are diagnosable in GUI-subsystem
/// builds, where stderr is invisible.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!(panic = %info, %backtrace, "unhandled panic");
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::test_support::TempDir;

    #[test]
    fn parses_levels() {
        assert_eq!(parse_level("DEBUG"), Some(tracing::Level::DEBUG));
        assert_eq!(parse_level(" warn "), Some(tracing::Level::WARN));
        assert_eq!(parse_level("loud"), None);
    }

    #[test]
    fn rotates_only_oversized_logs() {
        let dir = TempDir::new();
        let log = dir.path().join("glassdock.log");
        fs::write(&log, vec![b'x'; 100]).unwrap();
        rotate_if_needed(&log, 1000);
        assert!(log.exists());
        rotate_if_needed(&log, 10);
        assert!(!log.exists());
        assert!(dir.path().join("glassdock.log.1").exists());
    }
}
