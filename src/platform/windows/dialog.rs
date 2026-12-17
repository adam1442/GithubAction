//! Minimal native message boxes for situations where GPUI is not (yet) available, such as a
//! fatal start-up error in a GUI-subsystem executable that has no console.

use std::ffi::OsStr;

use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
    MESSAGEBOX_STYLE, MessageBoxW,
};
use windows::core::PCWSTR;

use crate::utils::to_wide;

fn show(title: &str, message: &str, style: MESSAGEBOX_STYLE) -> i32 {
    let title = to_wide(OsStr::new(title));
    let message = to_wide(OsStr::new(message));
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(message.as_ptr()),
            PCWSTR(title.as_ptr()),
            style,
        )
        .0
    }
}

/// Modal Yes/No question; "No" is the default button. Returns `true` for Yes.
/// Runs a nested message loop: call it outside any GPUI entity update.
pub fn confirm(title: &str, message: &str) -> bool {
    show(title, message, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES.0
}

/// Shows a modal error box.
pub fn show_error(title: &str, message: &str) {
    show(title, message, MB_OK | MB_ICONERROR);
}

/// Shows a modal information box.
pub fn show_info(title: &str, message: &str) {
    show(title, message, MB_OK | MB_ICONINFORMATION);
}
