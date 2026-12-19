//! Window-chrome decisions that need no window handle: Windows build → shape strategy, DWM corner preference, launch size.
//!
//! * Windows 11 (build ≥ 22000): DWM rounds the corners and draws the shadow; the page draws no radius.
//! * Windows 10: DWM never rounds. The window is transparent and the page rounds itself (anti-aliased CSS radius); no native shadow.
//! * `square` = classic look everywhere (no rounding, native shadow on Windows 10).

pub const WINDOWS_11_BUILD: u32 = 22000;
pub const DEFAULT_SIZE: (f64, f64) = (1100.0, 700.0);
pub const MIN_SIZE: (f64, f64) = (480.0, 300.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerStyle {
    Auto,
    Rounded,
    Square,
}

impl CornerStyle {
    pub fn parse(s: &str) -> CornerStyle {
        match s.trim().to_ascii_lowercase().as_str() {
            "rounded" => CornerStyle::Rounded,
            "square" => CornerStyle::Square,
            _ => CornerStyle::Auto,
        }
    }
}

/// What the native side has to do for a given Windows build and corner style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChromePlan {
    pub win11: bool,
    /// Native (DWM) drop shadow.
    pub shadow: bool,
    /// Windows 11 only: ask DWM to round the corners (`false` = `DWMWCP_DONOTROUND`).
    pub native_round: bool,
}

pub fn is_windows_11(build: Option<u32>) -> bool {
    build.map_or(false, |b| b >= WINDOWS_11_BUILD)
}

pub fn os_tag(build: Option<u32>) -> &'static str {
    if is_windows_11(build) {
        "win11"
    } else {
        "win10"
    }
}

pub fn plan(build: Option<u32>, style: CornerStyle) -> ChromePlan {
    if is_windows_11(build) {
        ChromePlan { win11: true, shadow: true, native_round: style != CornerStyle::Square }
    } else {
        ChromePlan { win11: false, shadow: style == CornerStyle::Square, native_round: false }
    }
}

/// Defines `window.__KEKENIK_ENV__` before any page script runs (the page cannot ask Rust synchronously).
pub fn env_script(build: Option<u32>) -> String {
    format!("window.__KEKENIK_ENV__={{os:'{}',build:{}}};", os_tag(build), build.unwrap_or(0))
}

/// Default window size in logical pixels, never larger than 92 % of the work area and never below the minimum.
pub fn clamp_launch_size(work_w: f64, work_h: f64) -> (f64, f64) {
    let fit = |want: f64, avail: f64, min: f64| want.min((avail * 0.92).floor()).max(min);
    (fit(DEFAULT_SIZE.0, work_w, MIN_SIZE.0), fit(DEFAULT_SIZE.1, work_h, MIN_SIZE.1))
}

/// `CurrentBuildNumber` of the running Windows (e.g. 19045, 22631). `None` off Windows or when unreadable.
#[cfg(windows)]
pub fn windows_build() -> Option<u32> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").ok()?;
    let text: String = key.get_value("CurrentBuildNumber").ok()?;
    text.trim().parse().ok()
}

#[cfg(not(windows))]
pub fn windows_build() -> Option<u32> {
    None
}

#[cfg(windows)]
mod ffi {
    use std::ffi::c_void;
    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(hwnd: *mut c_void, attribute: u32, value: *const c_void, size: u32) -> i32;
    }
}

/// Windows 11: `DWMWA_WINDOW_CORNER_PREFERENCE` (33) = round / do-not-round, `DWMWA_BORDER_COLOR` (34) = none
/// (the page draws its own 1 px border). Returns `true` when the corner preference was accepted.
#[cfg(windows)]
pub fn apply_native_frame(hwnd: isize, round: bool) -> bool {
    use std::ffi::c_void;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_DONOTROUND: i32 = 1;
    const DWMWCP_ROUND: i32 = 2;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
    let preference: i32 = if round { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    let border: u32 = DWMWA_COLOR_NONE;
    let handle = hwnd as *mut c_void;
    unsafe {
        let corners = ffi::DwmSetWindowAttribute(handle, DWMWA_WINDOW_CORNER_PREFERENCE, &preference as *const i32 as *const c_void, std::mem::size_of::<i32>() as u32);
        let _ = ffi::DwmSetWindowAttribute(handle, DWMWA_BORDER_COLOR, &border as *const u32 as *const c_void, std::mem::size_of::<u32>() as u32);
        corners >= 0
    }
}

#[cfg(not(windows))]
pub fn apply_native_frame(_hwnd: isize, _round: bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strategy_per_os_and_style() {
        let w10 = plan(Some(19045), CornerStyle::Auto);
        assert_eq!(w10, ChromePlan { win11: false, shadow: false, native_round: false });
        assert!(plan(Some(19045), CornerStyle::Square).shadow);
        assert!(!plan(Some(19045), CornerStyle::Rounded).shadow);
        let w11 = plan(Some(22631), CornerStyle::Auto);
        assert_eq!(w11, ChromePlan { win11: true, shadow: true, native_round: true });
        assert!(!plan(Some(22000), CornerStyle::Square).native_round);
        assert!(!is_windows_11(None) && !is_windows_11(Some(21999)) && is_windows_11(Some(22000)));
        assert_eq!(os_tag(None), "win10");
    }

    #[test]
    fn env_script_and_parse() {
        assert_eq!(env_script(Some(22631)), "window.__KEKENIK_ENV__={os:'win11',build:22631};");
        assert_eq!(env_script(None), "window.__KEKENIK_ENV__={os:'win10',build:0};");
        assert_eq!(CornerStyle::parse(" Square "), CornerStyle::Square);
        assert_eq!(CornerStyle::parse("rounded"), CornerStyle::Rounded);
        assert_eq!(CornerStyle::parse(""), CornerStyle::Auto);
    }

    #[test]
    fn launch_size_is_clamped_to_the_work_area() {
        assert_eq!(clamp_launch_size(1920.0, 1040.0), (1100.0, 700.0));
        assert_eq!(clamp_launch_size(1024.0, 728.0), (942.0, 669.0));
        assert_eq!(clamp_launch_size(300.0, 200.0), (480.0, 300.0));
    }
}
