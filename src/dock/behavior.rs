//! Auto-hide state machine. Pure and synchronous: the application model feeds it events (pointer
//! entered/left the dock window, hide timer fired, settings changed) and executes the returned
//! [`Step`]. There is **no polling**: the only timer is armed when the pointer leaves a revealed
//! dock and is cancelled (by generation counting in the model) when it returns.

use std::time::Duration;

/// What the caller must do after feeding an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing to do.
    None,
    /// Expand the dock from its edge strip to the full panel.
    Reveal,
    /// Start (or restart) the hide timer with this delay; call [`AutoHide::timer_fired`] when it
    /// elapses.
    ArmTimer(Duration),
    /// Invalidate any pending hide timer.
    CancelTimer,
    /// Collapse the dock to its edge strip.
    Hide,
}

/// Auto-hide bookkeeping.
#[derive(Clone, Debug)]
pub struct AutoHide {
    enabled: bool,
    delay: Duration,
    revealed: bool,
    pointer_inside: bool,
    /// Something modal is happening (context menu, item drag, file drag): never hide.
    suspended: bool,
}

impl Default for AutoHide {
    fn default() -> Self {
        Self {
            enabled: false,
            delay: Duration::from_millis(600),
            revealed: true,
            pointer_inside: false,
            suspended: false,
        }
    }
}

impl AutoHide {
    /// Whether the dock should currently be drawn in full. Always `true` when auto-hide is off,
    /// so a disabled feature can never leave the dock collapsed.
    pub fn is_revealed(&self) -> bool {
        !self.enabled || self.revealed
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Applies the persisted settings. Disabling reveals immediately; enabling arms the timer so
    /// the dock tucks away after the delay (and the user sees it was activated).
    pub fn configure(&mut self, enabled: bool, delay: Duration) -> Step {
        self.delay = delay;
        if enabled == self.enabled {
            return Step::None;
        }
        self.enabled = enabled;
        if !enabled {
            let was_collapsed = !self.revealed;
            self.revealed = true;
            return if was_collapsed {
                Step::Reveal
            } else {
                Step::CancelTimer
            };
        }
        self.revealed = true;
        self.maybe_arm()
    }

    /// The pointer entered or left the dock window (or the reveal strip).
    pub fn pointer(&mut self, inside: bool) -> Step {
        if self.pointer_inside == inside {
            return Step::None;
        }
        self.pointer_inside = inside;
        if !self.enabled {
            return Step::None;
        }
        if inside {
            if self.revealed {
                Step::CancelTimer
            } else {
                self.revealed = true;
                Step::Reveal
            }
        } else {
            self.maybe_arm()
        }
    }

    /// A modal interaction started (`true`) or ended (`false`).
    pub fn suspend(&mut self, suspended: bool) -> Step {
        if self.suspended == suspended {
            return Step::None;
        }
        self.suspended = suspended;
        if !self.enabled {
            return Step::None;
        }
        if suspended {
            if self.revealed {
                Step::CancelTimer
            } else {
                self.revealed = true;
                Step::Reveal
            }
        } else {
            self.maybe_arm()
        }
    }

    /// The hide timer elapsed. Returns [`Step::Hide`] only if hiding is still appropriate.
    pub fn timer_fired(&mut self) -> Step {
        if self.enabled && self.revealed && !self.pointer_inside && !self.suspended {
            self.revealed = false;
            Step::Hide
        } else {
            Step::None
        }
    }

    /// Forces the dock open (tray "Show Dock", monitor change...) and re-arms the hide timer.
    pub fn force_reveal(&mut self) -> Step {
        if !self.enabled {
            return Step::None;
        }
        if self.revealed {
            return self.maybe_arm();
        }
        self.revealed = true;
        Step::Reveal
    }

    fn maybe_arm(&self) -> Step {
        if self.enabled && self.revealed && !self.pointer_inside && !self.suspended {
            Step::ArmTimer(self.delay)
        } else {
            Step::None
        }
    }
}

/// Easing for the reveal animation (`t` in `0..=1`, ease-out cubic).
///
/// Kept for backwards compatibility and unit-tested, but the live reveal fade now runs through
/// [`crate::animation::Easing`] (the curve configured in the settings window), so this function
/// is reference material only.
#[allow(dead_code)]
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: Duration = Duration::from_millis(600);

    fn on() -> AutoHide {
        let mut a = AutoHide::default();
        a.configure(true, D);
        a
    }

    #[test]
    fn disabled_dock_is_always_revealed_and_ignores_pointer_events() {
        let mut a = AutoHide::default();
        assert!(a.is_revealed());
        assert_eq!(a.pointer(false), Step::None);
        assert_eq!(a.pointer(true), Step::None);
        assert_eq!(a.timer_fired(), Step::None);
        assert!(a.is_revealed());
    }

    #[test]
    fn enabling_arms_the_timer_and_it_hides_after_the_delay() {
        let mut a = AutoHide::default();
        assert_eq!(a.configure(true, D), Step::ArmTimer(D));
        assert!(a.is_revealed());
        assert_eq!(a.timer_fired(), Step::Hide);
        assert!(!a.is_revealed());
    }

    #[test]
    fn pointer_reveals_and_leaving_rearms() {
        let mut a = on();
        a.timer_fired();
        assert_eq!(a.pointer(true), Step::Reveal);
        assert!(a.is_revealed());
        assert_eq!(a.pointer(true), Step::None, "duplicate event");
        assert_eq!(a.pointer(false), Step::ArmTimer(D));
        assert_eq!(a.timer_fired(), Step::Hide);
    }

    #[test]
    fn returning_before_the_timer_fires_keeps_the_dock_open() {
        let mut a = on();
        a.pointer(true);
        a.pointer(false);
        assert_eq!(a.pointer(true), Step::CancelTimer);
        assert_eq!(a.timer_fired(), Step::None, "stale timer is harmless");
        assert!(a.is_revealed());
    }

    #[test]
    fn modal_interactions_block_hiding() {
        let mut a = on();
        assert_eq!(a.suspend(true), Step::CancelTimer);
        assert_eq!(a.timer_fired(), Step::None);
        assert_eq!(a.suspend(false), Step::ArmTimer(D));
        assert_eq!(a.timer_fired(), Step::Hide);
        // A drag that starts while hidden reveals the dock.
        assert_eq!(a.suspend(true), Step::Reveal);
    }

    #[test]
    fn disabling_while_collapsed_reveals_so_the_dock_is_never_stranded() {
        let mut a = on();
        a.timer_fired();
        assert!(!a.is_revealed());
        assert_eq!(a.configure(false, D), Step::Reveal);
        assert!(a.is_revealed());
    }

    #[test]
    fn force_reveal_opens_and_rearms() {
        let mut a = on();
        a.timer_fired();
        assert_eq!(a.force_reveal(), Step::Reveal);
        assert_eq!(a.force_reveal(), Step::ArmTimer(D));
        assert_eq!(AutoHide::default().force_reveal(), Step::None);
    }

    #[test]
    fn easing_is_monotonic_and_bounded() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.3) < ease_out(0.6));
        assert_eq!(ease_out(5.0), 1.0);
    }
}
