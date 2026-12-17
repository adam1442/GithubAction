//! Colour constants (RGBA, `0xRRGGBBAA`) for the settings window and shared accents.
//!
//! `ThemeMode` (System/Light/Dark) is stored in settings but not applied yet; the settings
//! window is dark-only for now. A real theme system is part of the appearance milestone.

pub const BACKGROUND: u32 = 0x15171cff;
pub const SURFACE: u32 = 0x1f222aff;
pub const SURFACE_HIGH: u32 = 0x2a2e39ff;
pub const BORDER: u32 = 0x343947ff;
pub const TEXT: u32 = 0xe9ebf1ff;
pub const MUTED: u32 = 0x8f96a8ff;
pub const ACCENT: u32 = 0x4c8dffff;
pub const DANGER: u32 = 0xd9484eff;
pub const TRACK: u32 = 0x3a3f4dff;
pub const WHITE: u32 = 0xffffffff;
