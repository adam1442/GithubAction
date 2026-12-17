//! GPUI presentation layer (Windows only).
//!
//! Views never touch Win32 or the file system: they read state from `AppModel` and call its
//! methods. This keeps presentation replaceable and the model testable.

pub mod animation_host;
pub mod components;
pub mod glass;
pub mod icon_service;
pub mod popup;
pub mod root;
pub mod settings_extra;
pub mod settings_view;
pub mod theme;
