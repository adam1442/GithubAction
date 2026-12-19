//! Native message boxes (before any webview exists).

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// WebView2 runtime missing: explain and offer the Microsoft download page.
#[cfg(windows)]
pub fn webview2_missing(detail: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONERROR, MB_YESNO};
    const URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
    let text = wide(&format!(
        "Kekenik Terminal needs the Microsoft Edge WebView2 Runtime, which was not found on this PC.\n\n\
         It is a free component from Microsoft (already included in Windows 11 and in most up-to-date Windows 10 installations).\n\n\
         Open the download page now?\n{URL}\n\nDetails: {detail}"
    ));
    let title = wide("Kekenik Terminal");
    let answer = unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR | MB_YESNO) };
    if answer == IDYES {
        let mut cmd = std::process::Command::new("rundll32");
        cmd.args(["url.dll,FileProtocolHandler", URL]);
        kekenik_core::winproc::no_window(&mut cmd);
        let _ = cmd.spawn();
    }
}

/// No writable data folder at all.
#[cfg(windows)]
pub fn fatal(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let text = wide(message);
    let title = wide("Kekenik Terminal");
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR | MB_OK);
    }
}

#[cfg(not(windows))]
pub fn fatal(message: &str) {
    eprintln!("{message}");
}
