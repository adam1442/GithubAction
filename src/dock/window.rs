//! GPUI window configuration for the dock (Windows only).

use gpui::{
    Bounds, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, point, px, size,
};

/// Options for the borderless, transparent, always-on-top dock window.
///
/// * `WindowKind::PopUp` makes GPUI create the window with `WS_EX_TOOLWINDOW | WS_EX_TOPMOST`
///   and no frame: no Taskbar button, no Alt+Tab entry, above normal windows.
/// * `WindowBackgroundAppearance::Transparent` requests a per-pixel-alpha swap chain
///   (DirectComposition) so the rounded glass panel floats over the desktop. Whether this works
///   on a given GPU/driver must be confirmed on real hardware; see HANDOFF.md.
/// * `focus: false` keeps keyboard focus in whatever app the user was using.
pub fn dock_window_options(origin: (f32, f32), window_size: (f32, f32)) -> WindowOptions {
    let bounds = Bounds {
        origin: point(px(origin.0), px(origin.1)),
        size: size(px(window_size.0), px(window_size.1)),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        // Shown by `AppModel` once it has been positioned exactly (no flash at a wrong place).
        show: false,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("GlassDock".into()),
        ..Default::default()
    }
}
