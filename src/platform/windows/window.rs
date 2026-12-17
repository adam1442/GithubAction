//! Native control over a GPUI window through its `HWND`.
//!
//! GPUI's `WindowKind::PopUp` already creates the window with `WS_EX_TOOLWINDOW | WS_EX_TOPMOST`:
//! a tool window never gets a Taskbar button or an Alt+Tab entry, which is exactly what a dock
//! needs. This module adds the operations GPUI does not expose: hide/show without destroying the
//! window, toggling always-on-top, and exact DPI-aware moves.
//!
//! Investigated but intentionally **not** applied yet: `WS_EX_NOACTIVATE` (keeps the dock from
//! stealing focus). It changes how GPUI delivers keyboard/focus events and needs runtime testing
//! on a real Windows 10 machine first; see HANDOFF.md.

use std::ffi::c_void;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible,
    SPI_GETWORKAREA, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, SystemParametersInfoW, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use super::win_err;
use crate::dock::layout::Rect;
use crate::error::PlatformError;

/// A copyable handle to a native window. Only valid on the thread that owns the window.
#[derive(Clone, Copy, Debug)]
pub struct NativeWindow {
    hwnd: HWND,
}

impl NativeWindow {
    /// Extracts the `HWND` from a GPUI window.
    pub fn from_gpui(window: &gpui::Window) -> Option<Self> {
        // Fully qualified: `gpui::Window` also has an inherent `window_handle()` that returns
        // GPUI's own `AnyWindowHandle`, not the raw-window-handle trait method.
        let handle = HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(h) => Some(Self {
                hwnd: HWND(h.hwnd.get() as *mut c_void),
            }),
            _ => None,
        }
    }

    /// The raw `HWND` (for native menus).
    pub fn raw(&self) -> HWND {
        self.hwnd
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    /// Shows the window without activating it, so the dock never steals keyboard focus.
    pub fn show_no_activate(&self) {
        // The return value is the previous visibility state, not an error indicator.
        let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// Enables or disables "always on top" without moving, resizing or activating the window.
    pub fn set_topmost(&self, topmost: bool) -> Result<(), PlatformError> {
        let order = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(order),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| win_err("SetWindowPos(topmost)", e))
    }

    /// Guarantees the window is a tool window (no Taskbar button, no Alt+Tab entry). GPUI's
    /// `PopUp` windows already are; this is a safety net should that ever change.
    pub fn ensure_tool_window(&self) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let wanted = (style | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
            if wanted != style {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, wanted as isize);
                // Required for the style change to take effect on a live window.
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    /// DPI scale of the monitor the window is on (1.0 = 96 DPI).
    pub fn scale_factor(&self) -> f32 {
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
    }

    /// Moves/resizes the window to the given **logical** rectangle.
    ///
    /// Must be called outside a GPUI entity update (see the module docs of `platform::windows`).
    pub fn set_bounds_logical(
        &self,
        origin: (f32, f32),
        size: (f32, f32),
    ) -> Result<(), PlatformError> {
        let s = self.scale_factor();
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                (origin.0 * s).round() as i32,
                (origin.1 * s).round() as i32,
                (size.0 * s).round() as i32,
                (size.1 * s).round() as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| win_err("SetWindowPos(bounds)", e))
    }
}

/// `true` while the left or right mouse button is physically held down.
pub fn primary_button_down() -> bool {
    unsafe {
        GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0
            || GetAsyncKeyState(i32::from(VK_RBUTTON.0)) < 0
    }
}

impl NativeWindow {
    /// Moves/resizes the window to a rectangle in **physical** virtual-screen pixels (what
    /// `SetWindowPos` expects and what [`crate::platform::windows::monitor::enumerate`]
    /// reports). Must be called outside a GPUI entity update.
    pub fn set_bounds_physical(&self, rect: Rect) -> Result<(), PlatformError> {
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                rect.x.round() as i32,
                rect.y.round() as i32,
                rect.w.round().max(1.0) as i32,
                rect.h.round().max(1.0) as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| win_err("SetWindowPos(bounds)", e))
    }

    /// Current window rectangle in physical pixels.
    pub fn bounds_physical(&self) -> Option<Rect> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut r) }.ok()?;
        Some(Rect::new(
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
        ))
    }
}

/// Work area (monitor minus Taskbar) of the **primary** monitor in logical pixels.
///
/// Uses the system DPI, which equals the primary monitor's DPI for a per-monitor-aware process.
/// Multi-monitor placement (per-monitor work areas) is future work.
pub fn primary_work_area_logical() -> Option<Rect> {
    let mut rect = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .ok()?;
    }
    let dpi = unsafe { GetDpiForSystem() };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    Some(Rect {
        x: rect.left as f32 / scale,
        y: rect.top as f32 / scale,
        w: (rect.right - rect.left) as f32 / scale,
        h: (rect.bottom - rect.top) as f32 / scale,
    })
}

/// Current pointer position in physical screen pixels (used to anchor pop-ups to a click).
pub fn cursor_position() -> Option<(f32, f32)> {
    let mut point = windows::Win32::Foundation::POINT::default();
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point) }
        .ok()
        .map(|()| (point.x as f32, point.y as f32))
}
