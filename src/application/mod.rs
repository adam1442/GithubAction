//! Application launching: requests, `.lnk` shortcuts and the orchestration between them.

pub mod folder_stack;
pub mod item;
pub mod launcher;
pub mod search;
pub mod shortcut;

pub use launcher::{
    LaunchBackend, LaunchKind, LaunchMethod, LaunchOutcome, LaunchRequest, Launcher, SystemBackend,
    build_command_line, classify, system_launcher,
};
pub use shortcut::{RawShortcut, ShortcutInfo, is_shortcut_path};
