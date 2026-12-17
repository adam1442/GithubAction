//! Window backdrop integration (Windows only) - **deliberately minimal**.
//!
//! GlassDock uses GPUI's `WindowBackgroundAppearance::Transparent`, which makes GPUI create a
//! per-pixel-alpha swap chain through DirectComposition. The dock therefore floats over the
//! desktop with a genuinely transparent window background; the glass itself is drawn by GPUI on
//! top of it.
//!
//! What is **not** used here:
//!
//! * No `DwmSetWindowAttribute` (no `DWMWA_SYSTEMBACKDROP_TYPE`, no Mica, no Acrylic).
//! * No `SetWindowCompositionAttribute` blur-behind.
//! * No `Windows.UI.Composition` backdrop brush.
//!
//! That is on purpose: a DWM backdrop is rectangular and cannot follow the rounded, translucent
//! panel that the Liquid Glass engine draws, so mixing the two would produce square blurred
//! corners behind a rounded panel. The honest description of what the dock renders is:
//! **translucent colour + stacked frost layers + soft highlight/reflection; no live background
//! sampling** (see `docs/rendering.md`). Agent 03B may add a real backdrop later, but it must
//! then be documented as a genuine blur.

/// Describes the backdrop strategy so the settings window and the docs can print it verbatim.
pub const BACKDROP_MODE: &str =
    "Per-pixel-alpha window (DirectComposition) + simulated frost; no live backdrop blur";

/// Number of times a native backdrop API was called. Always `0` in Part 1 - kept so a future
/// implementation can prove it actually did something.
pub const NATIVE_BLUR_CALLS: u32 = 0;
