//! Event bus connecting the Win32 integration layer (tray, later: hotkeys, display changes) to
//! the GPUI application model.
//!
//! The bus is an unbounded MPSC channel. The sender is `Clone + Send` and its `send` is
//! synchronous and never blocks, so it can be called from inside a `WndProc`. The receiver is
//! awaited by one GPUI foreground task, which GPUI wakes through its own dispatcher: there is
//! **no polling and no extra thread**.

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

/// Application-level commands.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AppEvent {
    ShowDock,
    HideDock,
    ToggleDock,
    OpenSettings,
    /// Graceful shutdown.
    Exit,
    /// Launch the dock item with this id (used by future hotkeys / jump lists).
    LaunchItem(u64),
    /// Show the quick-search window, or close it when it is already open.
    ToggleSearch,
    /// Lock or unlock the dock (tray menu).
    ToggleLock,
    /// Activate the profile with this id.
    SwitchProfile(u32),
    /// Launch the n-th recent application (0 = newest).
    LaunchRecent(usize),
    /// Monitors were added/removed/reconfigured or the work area changed (Taskbar moved).
    DisplayChanged,
}

/// Cloneable sending half.
#[derive(Clone, Debug)]
pub struct EventSender {
    inner: UnboundedSender<AppEvent>,
}

impl EventSender {
    /// Queues an event. Returns `false` if the receiver is gone (application shutting down).
    pub fn send(&self, event: AppEvent) -> bool {
        self.inner.unbounded_send(event).is_ok()
    }
}

/// Receiving half; owned by the single consumer task.
#[derive(Debug)]
pub struct EventReceiver {
    inner: UnboundedReceiver<AppEvent>,
}

impl EventReceiver {
    /// Waits for the next event; `None` once every sender has been dropped.
    pub async fn recv(&mut self) -> Option<AppEvent> {
        self.inner.next().await
    }

    /// Returns a queued event without waiting.
    pub fn try_recv(&mut self) -> Option<AppEvent> {
        self.inner.try_recv().ok()
    }
}

/// Creates a connected sender/receiver pair.
pub fn channel() -> (EventSender, EventReceiver) {
    let (tx, rx) = unbounded();
    (EventSender { inner: tx }, EventReceiver { inner: rx })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_arrive_in_order() {
        let (tx, mut rx) = channel();
        assert!(tx.send(AppEvent::ShowDock));
        assert!(tx.clone().send(AppEvent::Exit));
        assert_eq!(rx.try_recv(), Some(AppEvent::ShowDock));
        assert_eq!(rx.try_recv(), Some(AppEvent::Exit));
        assert_eq!(rx.try_recv(), None);
    }

    #[test]
    fn send_reports_a_closed_receiver() {
        let (tx, rx) = channel();
        drop(rx);
        assert!(!tx.send(AppEvent::ToggleDock));
    }
}
