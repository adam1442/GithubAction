//! GlassDock - a lightweight, macOS-inspired floating application dock for Windows 10.
//!
//! # Crate layout
//!
//! The crate is split into a **platform-independent core** that builds and is unit-tested on
//! every host, and a **Windows-only shell** (GPUI UI + Win32 integration):
//!
//! | Module          | Windows only | Responsibility                                               |
//! |-----------------|--------------|--------------------------------------------------------------|
//! | [`config`]      | no           | Versioned settings, storage-mode detection, atomic persistence |
//! | [`application`] | no           | Launch requests, `.lnk` model, launch orchestration          |
//! | [`dock`]        | partly       | Dock state machine, pure layout maths, dock window creation  |
//! | [`services`]    | no           | Event bus, logging                                           |
//! | [`platform`]    | partly       | Win32: tray, startup registry, process launching, window styles |
//! | `app`           | yes          | Application bootstrap, lifecycle and the central `AppModel`  |
//! | `ui`            | yes          | GPUI views (dock, settings window) and small components      |
//!
//! See `HANDOFF.md` for the full architecture description.

// Pixel buffers are processed in 4-byte (BGRA/RGBA) groups; `chunks_exact(4)` is the clearest form.
#![allow(clippy::chunks_exact_to_as_chunks)]

pub mod animation;
pub mod appearance;
pub mod appearance_store;
pub mod application;
pub mod config;
pub mod dock;
pub mod error;
pub mod platform;
pub mod services;
pub mod utils;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod ui;

/// Product name used in UI strings, registry values and directory names.
pub const APP_NAME: &str = "GlassDock";
/// Crate version, shown in the settings window and the log header.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Runs the application and returns the process exit code.
///
/// On non-Windows hosts this prints an explanatory message: the GUI shell is Windows-only.
pub fn run() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        app::run()
    }
    #[cfg(not(windows))]
    {
        eprintln!(
            "{APP_NAME} {APP_VERSION}: the GlassDock GUI only runs on Windows 10/11 (x86_64). \
             This host can build and test the platform-independent core only."
        );
        std::process::ExitCode::from(2)
    }
}
