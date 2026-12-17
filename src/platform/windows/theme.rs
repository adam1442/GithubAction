//! System appearance query (Windows only).
//!
//! One registry value (`AppsUseLightTheme`) decides whether `AppearanceMode::Auto` resolves to a
//! light or a dark dock surface. Nothing about the graphics stack is probed: no GPU, driver,
//! DirectComposition or blur capability check exists anywhere in GlassDock.

/// `true` when Windows is set to dark app mode. Defaults to dark when the value is missing.
pub fn system_prefers_dark() -> bool {
    crate::platform::windows::startup::system_prefers_dark()
}
