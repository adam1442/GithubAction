//! Cross-cutting services: the application event bus and logging.

pub mod event_bus;
pub mod icon_cache;
pub mod logging;

pub use event_bus::{AppEvent, EventReceiver, EventSender, channel};
