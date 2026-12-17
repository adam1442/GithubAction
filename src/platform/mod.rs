//! Operating-system integration.
//!
//! Everything that touches the Win32 API lives under [`windows`] and is compiled only on
//! Windows. [`icon_raster`] is platform-independent pixel generation so it can be unit-tested
//! anywhere.

pub mod icon_raster;
pub mod png;
#[cfg(windows)]
pub mod windows;
