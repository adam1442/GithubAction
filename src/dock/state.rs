//! Dock visibility state machine. Pure and synchronous so it can be tested without a GUI.

/// A request to change dock visibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockCommand {
    Show,
    Hide,
    Toggle,
}

/// Whether the dock is currently visible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DockState {
    pub visible: bool,
}

impl DockState {
    /// Applies `command` and returns `true` if the visibility actually changed.
    /// Callers use the return value to skip redundant window operations and repaints.
    pub fn apply(&mut self, command: DockCommand) -> bool {
        let target = match command {
            DockCommand::Show => true,
            DockCommand::Hide => false,
            DockCommand::Toggle => !self.visible,
        };
        let changed = target != self.visible;
        self.visible = target;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_report_changes() {
        let mut s = DockState::default();
        assert!(!s.apply(DockCommand::Hide), "already hidden");
        assert!(s.apply(DockCommand::Show));
        assert!(!s.apply(DockCommand::Show), "already visible");
        assert!(s.apply(DockCommand::Toggle));
        assert!(!s.visible);
    }
}
