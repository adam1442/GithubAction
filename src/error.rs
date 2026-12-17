//! Error types shared across the crate.
//!
//! Each subsystem owns a focused error enum; [`GlassDockError`] aggregates them for
//! top-level reporting (log + native message box).

use std::path::PathBuf;

/// Errors raised while locating, reading or writing configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// No usable directory could be determined for configuration or data.
    #[error("could not determine a storage directory: {0}")]
    NoDirectory(String),
    /// A filesystem operation failed.
    #[error("I/O error on `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// Settings could not be serialized.
    #[error("failed to serialize settings: {0}")]
    Serialize(#[source] serde_json::Error),
}

/// Errors raised while launching applications.
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("the launch target is empty")]
    EmptyTarget,
    #[error("the launch target `{0}` is not an absolute path")]
    NotAbsolute(PathBuf),
    #[error("the file `{0}` does not exist")]
    NotFound(PathBuf),
    #[error("the working directory `{0}` does not exist or is not a directory")]
    InvalidWorkingDirectory(PathBuf),
    #[error("the shortcut `{path}` could not be read: {reason}")]
    ShortcutUnreadable { path: PathBuf, reason: String },
    #[error("the shortcut `{shortcut}` points to `{target}`, which does not exist")]
    ShortcutTargetMissing { shortcut: PathBuf, target: PathBuf },
    /// The program requires administrator rights (Win32 error 740). The launcher retries through
    /// the shell, which shows the UAC prompt; this variant is only surfaced if that also fails.
    #[error("the program requires elevation")]
    ElevationRequired,
    #[error("{operation} failed: {message} (code {code})")]
    Os {
        operation: &'static str,
        code: i32,
        message: String,
    },
    #[error("launching applications is only supported on Windows")]
    UnsupportedPlatform,
}

/// Errors raised by the Win32 integration layer.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("{operation} failed: {message} (code {code:#x})")]
    Win32 {
        operation: &'static str,
        code: i32,
        message: String,
    },
    #[error("{0}")]
    Other(String),
}

/// Top-level error type.
#[derive(Debug, thiserror::Error)]
pub enum GlassDockError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Launch(#[from] LaunchError),
    #[error(transparent)]
    Platform(#[from] PlatformError),
    #[error("{0}")]
    Gui(String),
}

/// Convenience result alias for top-level operations.
pub type Result<T> = std::result::Result<T, GlassDockError>;
