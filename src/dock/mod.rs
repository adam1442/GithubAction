//! The dock: visibility state, pure layout maths and (on Windows) native window creation.

pub mod behavior;
pub mod layout;
pub mod magnify;
pub mod monitor;
pub mod state;
#[cfg(windows)]
pub mod window;

pub use layout::{DockLayout, DockMetrics, Rect, anchor_origin, dock_size};
pub use magnify::{MagnifyParams, PointerSample};
pub use state::{DockCommand, DockState};
