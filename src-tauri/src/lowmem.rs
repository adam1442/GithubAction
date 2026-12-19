//! Optional (cargo feature `webview2-low-memory`): lower WebView2's memory target while the window is hidden.
//! `ICoreWebView2_19::SetMemoryUsageTargetLevel` is documented by Microsoft; this path is untested on real hardware.

#[cfg(all(windows, feature = "webview2-low-memory"))]
pub fn set_low(window: &tauri::WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows::core::Interface;
    let _ = window.with_webview(move |webview| unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
                let _ = core19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

#[cfg(not(all(windows, feature = "webview2-low-memory")))]
pub fn set_low(_window: &tauri::WebviewWindow, _low: bool) {}
