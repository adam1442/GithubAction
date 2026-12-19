//! Small platform-independent helpers of the desktop host (pure functions, unit-tested here, used by `src-tauri`).

/// What wry itself passes by default (`wry/src/webview2/mod.rs`); passing our own string REPLACES it, so it is always included.
pub const WRY_DEFAULT_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

/// WebView2 command line. With `keep_rendering_active` Chromium neither throttles timers nor pauses rendering of a window that is
/// covered / in the background (a terminal that is working must not be slowed down; the data path does not depend on it anyway).
pub fn browser_args(keep_rendering_active: bool) -> String {
    if !keep_rendering_active {
        return WRY_DEFAULT_ARGS.to_string();
    }
    format!("{WRY_DEFAULT_ARGS},CalculateNativeWinOcclusion --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows")
}

/// RGBA pixels of a filled, anti-aliased circle (taskbar overlay badge).
pub fn dot_rgba(size: u32, rgb: (u8, u8, u8)) -> Vec<u8> {
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    let c = size as f32 / 2.0;
    let r = c - 0.5;
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d = (dx * dx + dy * dy).sqrt();
            let cover = (r - d + 0.5).clamp(0.0, 1.0);
            px.extend_from_slice(&[rgb.0, rgb.1, rgb.2, (cover * 255.0) as u8]);
        }
    }
    px
}

/// A restored window never exceeds the work area (taskbar excluded) and keeps its title bar reachable: `area` = (x, y, width, height).
pub fn clamp_to_area(x: i32, y: i32, w: u32, h: u32, area: (i32, i32, u32, u32)) -> (i32, i32, u32, u32) {
    let (ax, ay, aw, ah) = area;
    let (w, h) = (w.min(aw), h.min(ah));
    (x.max(ax).min(ax + (aw - w) as i32), y.max(ay).min(ay + (ah - h) as i32), w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_args_merge_with_the_wry_defaults() {
        assert_eq!(browser_args(false), WRY_DEFAULT_ARGS);
        let on = browser_args(true);
        assert!(on.starts_with(WRY_DEFAULT_ARGS));
        assert_eq!(on.matches("--disable-features=").count(), 1, "one --disable-features list only");
        for flag in ["CalculateNativeWinOcclusion", "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows"] {
            assert!(on.contains(flag), "{flag}");
        }
    }

    #[test]
    fn dot_is_opaque_in_the_centre_and_transparent_in_the_corner() {
        let px = dot_rgba(16, (10, 200, 30));
        assert_eq!(px.len(), 16 * 16 * 4);
        let at = |x: usize, y: usize| &px[(y * 16 + x) * 4..(y * 16 + x) * 4 + 4];
        assert_eq!(at(8, 8), &[10, 200, 30, 255]);
        assert_eq!(at(0, 0)[3], 0);
    }

    #[test]
    fn restored_windows_stay_inside_the_work_area() {
        let area = (0, 0, 1920, 1040);
        assert_eq!(clamp_to_area(100, 50, 800, 600, area), (100, 50, 800, 600));
        assert_eq!(clamp_to_area(-300, -40, 2400, 1200, area), (0, 0, 1920, 1040));
        assert_eq!(clamp_to_area(1800, 900, 800, 600, area), (1120, 440, 800, 600));
        let second = (-1920, 0, 1920, 1080);
        assert_eq!(clamp_to_area(-2100, 10, 1000, 700, second), (-1920, 10, 1000, 700));
    }
}
