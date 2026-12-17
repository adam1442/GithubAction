//! Native context menu for dock items.
//!
//! A real Win32 popup menu is used because the dock window is exactly as large as its panel, so a
//! GPUI-drawn menu would be clipped. It must be shown **outside** any GPUI entity update (it runs
//! a nested message loop); the application model calls it from a plain foreground task.

use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    PostMessageW, SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL,
};
use windows::core::PCWSTR;

use super::window::NativeWindow;
use crate::utils::to_wide;

/// Commands offered by the item menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemCommand {
    Open,
    RunAsAdmin,
    OpenLocation,
    Rename,
    ChangeIcon,
    ResetIcon,
    Remove,
}

/// Which entries make sense for the clicked item.
#[derive(Clone, Copy, Debug, Default)]
pub struct ItemMenuOptions {
    pub can_run_as_admin: bool,
    pub can_open_location: bool,
    pub has_custom_icon: bool,
    /// Locked docks cannot be edited: rename/icon/remove are disabled.
    pub locked: bool,
}

const IDS: [(usize, ItemCommand); 7] = [
    (1, ItemCommand::Open),
    (2, ItemCommand::RunAsAdmin),
    (3, ItemCommand::OpenLocation),
    (4, ItemCommand::Rename),
    (5, ItemCommand::ChangeIcon),
    (6, ItemCommand::ResetIcon),
    (7, ItemCommand::Remove),
];

/// Shows the menu at the cursor and returns the chosen command (`None` if dismissed).
pub fn show_item_menu(owner: &NativeWindow, options: ItemMenuOptions) -> Option<ItemCommand> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let add = |id: usize, label: &str, enabled: bool| {
            let text = to_wide(std::ffi::OsStr::new(label));
            let flags = if enabled {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            };
            let _ = AppendMenuW(menu, flags, id, PCWSTR(text.as_ptr()));
        };
        let separator = || {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        };
        let editable = !options.locked;
        add(1, "Open", true);
        add(2, "Run as administrator", options.can_run_as_admin);
        add(3, "Open file location", options.can_open_location);
        separator();
        add(4, "Rename", editable);
        add(5, "Change icon...", editable);
        if options.has_custom_icon {
            add(6, "Use default icon", editable);
        }
        separator();
        add(7, "Remove from Dock", editable);

        let hwnd = owner.raw();
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
            point.x,
            point.y,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        IDS.iter()
            .find(|(id, _)| *id == chosen.0 as usize)
            .map(|(_, cmd)| *cmd)
    }
}
