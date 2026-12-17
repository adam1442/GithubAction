//! Native System Tray (notification area) icon with a context menu.
//!
//! # Design
//!
//! * A hidden, never-shown top-level window receives the tray callback messages. It is a normal
//!   top-level window (not `HWND_MESSAGE`) because only top-level windows receive the broadcast
//!   `TaskbarCreated` message that tells us Explorer restarted and the icon must be re-added.
//! * The window is created on GPUI's UI thread, so GPUI's `GetMessageW` loop dispatches to it.
//! * The icon uses `NOTIFYICON_VERSION_4` semantics: the low word of `lParam` is the event
//!   (`WM_CONTEXTMENU`, `WM_LBUTTONDBLCLK`, `NIN_KEYSELECT`, ...), which also makes the icon
//!   keyboard accessible.
//! * Events are forwarded to the application through the [`EventSender`]; the window procedure
//!   never touches GPUI state directly.
//! * The tray window is not a Taskbar button: it is never visible and is a `WS_EX_TOOLWINDOW`.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFY_ICON_INFOTIP_FLAGS, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, GWLP_USERDATA, GetCursorPos, GetSystemMetrics,
    GetWindowLongPtrW, HICON, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    PostMessageW, RegisterClassExW, RegisterWindowMessageW, SM_CXSMICON, SPI_SETWORKAREA,
    SetForegroundWindow, SetWindowLongPtrW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx,
    WM_APP, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_LBUTTONDBLCLK, WM_NCCREATE, WM_NCDESTROY, WM_NULL,
    WM_SETTINGCHANGE, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::win_err;
use crate::config::features::TrayAction;
use crate::error::PlatformError;
use crate::platform::icon_raster::render_icon_bgra;
use crate::services::event_bus::{AppEvent, EventSender};
use crate::utils::hotkey::{Hotkey, MOD_NOREPEAT};
use crate::utils::{fixed_wide, to_wide};

/// Private callback message registered with the notification icon.
const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
/// Identifier of our single icon within the tray window.
const TRAY_ICON_ID: u32 = 1;
/// `NIN_KEYSELECT`: icon activated with Enter/Space (`NIN_SELECT | NINF_KEY`).
const NIN_KEYSELECT: u32 = 0x401;

const CMD_SHOW: usize = 1001;
const CMD_HIDE: usize = 1002;
const CMD_SETTINGS: usize = 1003;
const CMD_EXIT: usize = 1004;
const CMD_SEARCH: usize = 1005;
const CMD_LOCK: usize = 1006;
/// Profile commands are `CMD_PROFILE_BASE + index`, recent commands `CMD_RECENT_BASE + index`.
const CMD_PROFILE_BASE: usize = 2000;
const CMD_RECENT_BASE: usize = 3000;
/// `WM_HOTKEY` and the identifier of the single hot key we register.
const WM_HOTKEY_MSG: u32 = 0x0312;
const HOTKEY_ID: i32 = 1;

/// Everything the tray menu needs to know, pushed by the application model whenever it changes
/// (the menu itself is built lazily when the user right-clicks, so an idle tray costs nothing).
#[derive(Clone, Debug, Default)]
pub struct TrayState {
    pub dock_visible: bool,
    pub locked: bool,
    pub search_enabled: bool,
    pub double_click: TrayAction,
    /// `(id, name)` of every profile.
    pub profiles: Vec<(u32, String)>,
    pub active_profile: u32,
    /// Labels of the recent applications (empty when the feature is off).
    pub recents: Vec<String>,
}

/// Severity shown on a balloon notification.
#[derive(Clone, Copy, Debug)]
pub enum BalloonKind {
    Info,
    Warning,
    Error,
}

/// State shared with the window procedure through `GWLP_USERDATA`.
struct TrayShared {
    events: EventSender,
    state: RefCell<TrayState>,
    taskbar_created_msg: u32,
    icon: HICON,
    tooltip: String,
    /// Time of the last left-button release, for the double-click fallback.
    last_click: Cell<Option<std::time::Instant>>,
}

/// The tray icon. Dropping it removes the icon and destroys the hidden window.
pub struct Tray {
    hwnd: HWND,
    shared: *mut TrayShared,
}

impl Tray {
    /// Creates the hidden window and adds the icon. Must be called on the UI thread.
    pub fn new(events: EventSender, tooltip: &str) -> Result<Self, PlatformError> {
        let icon = create_icon()?;
        let shared = Box::into_raw(Box::new(TrayShared {
            events,
            state: RefCell::new(TrayState::default()),
            taskbar_created_msg: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            icon,
            tooltip: tooltip.to_owned(),
            last_click: Cell::new(None),
        }));

        let result = unsafe { create_window(shared) };
        let hwnd = match result {
            Ok(hwnd) => hwnd,
            Err(err) => {
                // Reclaim the allocation: the window never took ownership.
                let shared = unsafe { Box::from_raw(shared) };
                unsafe {
                    let _ = DestroyIcon(shared.icon);
                }
                return Err(err);
            }
        };
        let tray = Self { hwnd, shared };
        unsafe { add_icon(hwnd, &*shared) }?;
        Ok(tray)
    }

    /// Replaces the state used to build the context menu and to pick the double-click action.
    pub fn set_state(&self, state: TrayState) {
        *unsafe { &*self.shared }.state.borrow_mut() = state;
    }

    /// Registers (or, with `None`, releases) the global quick-search shortcut on the tray window.
    /// The shortcut is delivered as a window message, so it costs no polling and no extra thread.
    /// Returns an error when another program already owns the combination.
    pub fn set_hotkey(&self, hotkey: Option<Hotkey>) -> Result<(), PlatformError> {
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ID);
            if let Some(hk) = hotkey {
                RegisterHotKey(
                    Some(self.hwnd),
                    HOTKEY_ID,
                    HOT_KEY_MODIFIERS(hk.modifiers() | MOD_NOREPEAT),
                    hk.vk,
                )
                .map_err(|e| win_err("RegisterHotKey", e))?;
            }
        }
        Ok(())
    }

    /// Shows a native balloon/toast notification anchored to the tray icon.
    pub fn notify(&self, title: &str, message: &str, kind: BalloonKind) {
        let mut data = base_data(self.hwnd);
        data.uFlags = NIF_INFO;
        data.szInfoTitle = fixed_wide(title);
        data.szInfo = fixed_wide(message);
        data.dwInfoFlags = match kind {
            BalloonKind::Info => NIIF_INFO,
            BalloonKind::Warning => NIIF_WARNING,
            BalloonKind::Error => NIIF_ERROR,
        } as NOTIFY_ICON_INFOTIP_FLAGS;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ID);
            let data = base_data(self.hwnd);
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = DestroyWindow(self.hwnd);
            let shared = Box::from_raw(self.shared);
            let _ = DestroyIcon(shared.icon);
        }
    }
}

fn base_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    }
}

/// Renders the procedural icon at the system's small-icon size and wraps it in an `HICON`.
fn create_icon() -> Result<HICON, PlatformError> {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
    let xor = render_icon_bgra(size as u32);
    // The AND mask is ignored for 32-bit icons that carry an alpha channel, but must be present.
    let and = vec![0u8; (size as usize).div_ceil(16) * 2 * size as usize];
    unsafe { CreateIcon(None, size, size, 1, 32, and.as_ptr(), xor.as_ptr()) }
        .map_err(|e| win_err("CreateIcon", e))
}

unsafe fn create_window(shared: *mut TrayShared) -> Result<HWND, PlatformError> {
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| win_err("GetModuleHandleW", e))?;
        let class_name = w!("GlassDock.TrayWindow");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(tray_wndproc),
            hInstance: instance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        // Returns 0 on failure; "class already exists" is harmless if we are re-created.
        RegisterClassExW(&class);
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name,
            w!("GlassDock Tray"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            Some(shared as *const c_void),
        )
        .map_err(|e| win_err("CreateWindowExW(tray)", e))
    }
}

/// Adds the icon and switches it to version-4 callback semantics.
unsafe fn add_icon(hwnd: HWND, shared: &TrayShared) -> Result<(), PlatformError> {
    let mut data = base_data(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_TRAY_CALLBACK;
    data.hIcon = shared.icon;
    data.szTip = fixed_wide(&shared.tooltip);
    unsafe {
        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            return Err(PlatformError::Other(
                "Shell_NotifyIconW(NIM_ADD) failed; the notification area may be unavailable"
                    .into(),
            ));
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
    Ok(())
}

unsafe extern "system" fn tray_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let shared = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrayShared;
        if shared.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let shared = &*shared;
        match msg {
            WM_TRAY_CALLBACK => {
                match (lparam.0 as u32) & 0xFFFF {
                    WM_CONTEXTMENU => show_menu(hwnd, shared),
                    // Double-click toggles the dock; keyboard activation does the same.
                    windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP => {
                        // Fallback: some shells do not deliver WM_LBUTTONDBLCLK to version-4
                        // icons, so also detect two quick left clicks ourselves.
                        if is_double_click(&shared.last_click) {
                            shared.events.send(double_click_event(shared));
                        }
                    }
                    WM_LBUTTONDBLCLK | NIN_KEYSELECT => {
                        shared.last_click.set(None);
                        shared.events.send(double_click_event(shared));
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_HOTKEY_MSG => {
                shared.events.send(AppEvent::ToggleSearch);
                LRESULT(0)
            }
            // Display configuration or work area (Taskbar moved/resized) changed. Broadcast to
            // top-level windows only, which is why the tray window is not message-only.
            WM_DISPLAYCHANGE => {
                shared.events.send(AppEvent::DisplayChanged);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SETTINGCHANGE if wparam.0 as u32 == SPI_SETWORKAREA.0 => {
                shared.events.send(AppEvent::DisplayChanged);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            m if m == shared.taskbar_created_msg && m != 0 => {
                // Explorer restarted: the notification area was recreated empty.
                let _ = add_icon(hwnd, shared);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Builds and runs the context menu, then forwards the chosen command.
unsafe fn show_menu(hwnd: HWND, shared: &TrayShared) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let state = shared.state.borrow().clone();
        let visible = state.dock_visible;
        let add = |menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
                   id: usize,
                   label: &str,
                   enabled: bool,
                   checked: bool| {
            let text = to_wide(std::ffi::OsStr::new(label));
            let mut flags = MF_STRING;
            if !enabled {
                flags |= MF_GRAYED;
            }
            if checked {
                flags |= MF_CHECKED;
            }
            let _ = AppendMenuW(menu, flags, id, PCWSTR(text.as_ptr()));
        };
        let item = |id: usize, label: &str, enabled: bool| add(menu, id, label, enabled, false);
        let separator = || {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        };
        let submenu =
            |title: &str, build: &dyn Fn(windows::Win32::UI::WindowsAndMessaging::HMENU)| {
                if let Ok(sub) = CreatePopupMenu() {
                    build(sub);
                    let text = to_wide(std::ffi::OsStr::new(title));
                    let _ = AppendMenuW(
                        menu,
                        MF_POPUP | MF_STRING,
                        sub.0 as usize,
                        PCWSTR(text.as_ptr()),
                    );
                }
            };
        item(CMD_SHOW, "Show Dock", !visible);
        item(CMD_HIDE, "Hide Dock", visible);
        add(
            menu,
            CMD_LOCK,
            if state.locked {
                "Unlock Dock"
            } else {
                "Lock Dock"
            },
            true,
            false,
        );
        if state.search_enabled {
            item(CMD_SEARCH, "Quick Search", true);
        }
        separator();
        if state.profiles.len() > 1 {
            submenu("Profile", &|sub| {
                for (index, (id, name)) in state.profiles.iter().enumerate() {
                    add(
                        sub,
                        CMD_PROFILE_BASE + index,
                        name,
                        true,
                        *id == state.active_profile,
                    );
                }
            });
        }
        if !state.recents.is_empty() {
            submenu("Recent applications", &|sub| {
                for (index, label) in state.recents.iter().enumerate() {
                    add(sub, CMD_RECENT_BASE + index, label, true, false);
                }
            });
        }
        if state.profiles.len() > 1 || !state.recents.is_empty() {
            separator();
        }
        item(CMD_SETTINGS, "Open Settings", true);
        separator();
        item(CMD_EXIT, "Exit", true);

        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        // Documented requirement: without SetForegroundWindow the menu does not dismiss when the
        // user clicks elsewhere. The WM_NULL posted afterwards is the documented companion fix.
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
            point.x,
            point.y,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);

        let event = match chosen.0 as usize {
            CMD_SHOW => Some(AppEvent::ShowDock),
            CMD_HIDE => Some(AppEvent::HideDock),
            CMD_SETTINGS => Some(AppEvent::OpenSettings),
            CMD_EXIT => Some(AppEvent::Exit),
            CMD_SEARCH => Some(AppEvent::ToggleSearch),
            CMD_LOCK => Some(AppEvent::ToggleLock),
            id if (CMD_PROFILE_BASE..CMD_RECENT_BASE).contains(&id) => state
                .profiles
                .get(id - CMD_PROFILE_BASE)
                .map(|(pid, _)| AppEvent::SwitchProfile(*pid)),
            id if id >= CMD_RECENT_BASE => Some(AppEvent::LaunchRecent(id - CMD_RECENT_BASE)),
            _ => None,
        };
        if let Some(event) = event {
            shared.events.send(event);
        }
    }
}

/// The event a tray double-click maps to, per the user's setting.
fn double_click_event(shared: &TrayShared) -> AppEvent {
    match shared.state.borrow().double_click {
        TrayAction::ToggleDock => AppEvent::ToggleDock,
        TrayAction::OpenSettings => AppEvent::OpenSettings,
        TrayAction::QuickSearch => AppEvent::ToggleSearch,
    }
}

/// Returns `true` when this click follows the previous one within the double-click window.
/// (500 ms is the Windows default; reading `GetDoubleClickTime` is not worth another API feature.)
fn is_double_click(last: &Cell<Option<std::time::Instant>>) -> bool {
    let now = std::time::Instant::now();
    match last.get() {
        Some(previous) if now.duration_since(previous) <= std::time::Duration::from_millis(500) => {
            last.set(None);
            true
        }
        _ => {
            last.set(Some(now));
            false
        }
    }
}
