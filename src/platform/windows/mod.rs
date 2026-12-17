//! Win32 integration layer (Windows only).
//!
//! GPUI owns the main thread's message loop (`GetMessageW`/`DispatchMessageW`). Every native
//! window created here (e.g. the hidden tray window) lives on that same thread, so GPUI's loop
//! dispatches its messages as well: no extra threads and no polling are needed.
//!
//! **Re-entrancy rule:** native calls that synchronously send messages into GPUI's own windows
//! (`SetWindowPos`, `ShowWindow`, ...) must not be made while GPUI holds its application borrow
//! (i.e. inside `Entity::update`). GPUI itself defers such calls to its foreground executor; the
//! application model does the same via `AppModel::run_native`.

pub mod backdrop;
pub mod dialog;
pub mod icons;
pub mod menu;
pub mod monitor;
pub mod process;
pub mod startup;
pub mod theme;
pub mod tray;
pub mod window;

use crate::error::PlatformError;

/// Converts a `windows` crate error into a [`PlatformError`], tagging the failing operation.
pub(crate) fn win_err(operation: &'static str, err: windows::core::Error) -> PlatformError {
    PlatformError::Win32 {
        operation,
        code: err.code().0,
        message: err.message(),
    }
}

/// Decodes a NUL-terminated UTF-16 buffer.
pub(crate) fn from_wide_buf(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}
