//! Process launching, `.lnk` resolution and the single-instance guard.

use std::ffi::OsStr;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND};
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    IShellLinkW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{Interface, PCWSTR, w};

use super::{from_wide_buf, win_err};
use crate::application::shortcut::{RawShortcut, ShortcutInfo};
use crate::error::{LaunchError, PlatformError};
use crate::utils::to_wide;

/// Win32 `ERROR_ELEVATION_REQUIRED`: `CreateProcess` refuses `requireAdministrator` binaries.
const ERROR_ELEVATION_REQUIRED: i32 = 740;

/// Per-thread COM initialisation (single-threaded apartment), balanced on drop.
///
/// Launching happens on GPUI background threads, which do not initialise COM themselves.
pub(crate) struct ComGuard(bool);

impl ComGuard {
    pub(crate) fn init() -> Self {
        // S_OK and S_FALSE both require a matching CoUninitialize. RPC_E_CHANGED_MODE (thread
        // already initialised as MTA) is an error: COM is usable but must not be uninitialised.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Holds the process-wide named mutex that makes GlassDock a single-instance application.
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    /// Returns `Ok(Some(guard))` for the first instance and `Ok(None)` if another instance of the
    /// same Windows session already runs. The `Local\` prefix scopes the mutex to the session,
    /// so different users on one machine (Fast User Switching) do not block each other.
    pub fn acquire() -> Result<Option<Self>, PlatformError> {
        let handle = unsafe { CreateMutexW(None, false, w!(r"Local\GlassDock.SingleInstance")) }
            .map_err(|e| win_err("CreateMutexW", e))?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Ok(None);
        }
        Ok(Some(Self(handle)))
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Reads a `.lnk` file through `IShellLinkW`/`IPersistFile`.
pub fn resolve_shortcut(path: &Path) -> Result<ShortcutInfo, LaunchError> {
    let unreadable = |reason: String| LaunchError::ShortcutUnreadable {
        path: path.to_path_buf(),
        reason,
    };
    let _com = ComGuard::init();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| unreadable(e.message()))?;
        let file: IPersistFile = link.cast().map_err(|e| unreadable(e.message()))?;
        let wide = to_wide(path.as_os_str());
        file.Load(PCWSTR(wide.as_ptr()), STGM_READ)
            .map_err(|e| unreadable(e.message()))?;
        // SLR_NO_UI (0x1) | SLR_NOUPDATE (0x8) | SLR_NOSEARCH (0x10): never show UI, never
        // rewrite the file, never run the slow "search for the moved target" heuristic.
        // A failed resolve is not fatal: GetPath still returns the stored path.
        let _ = link.Resolve(HWND::default(), 0x1 | 0x8 | 0x10);

        let mut path_buf = [0u16; 2048];
        let mut find = WIN32_FIND_DATAW::default();
        let _ = link.GetPath(&mut path_buf, &mut find, 0);
        let mut args_buf = [0u16; 4096];
        let _ = link.GetArguments(&mut args_buf);
        let mut dir_buf = [0u16; 2048];
        let _ = link.GetWorkingDirectory(&mut dir_buf);
        let mut desc_buf = [0u16; 1024];
        let _ = link.GetDescription(&mut desc_buf);
        let mut icon_buf = [0u16; 2048];
        let mut icon_index = 0i32;
        let _ = link.GetIconLocation(&mut icon_buf, &mut icon_index);

        Ok(ShortcutInfo::from_raw(
            RawShortcut {
                target: from_wide_buf(&path_buf),
                arguments: from_wide_buf(&args_buf),
                working_dir: from_wide_buf(&dir_buf),
                description: from_wide_buf(&desc_buf),
                icon_path: from_wide_buf(&icon_buf),
                icon_index,
            },
            |name| std::env::var(name).ok(),
        ))
    }
}

/// Starts an executable with `CreateProcessW` (through `std::process::Command`).
///
/// `arguments` is appended with `raw_arg`, i.e. byte-for-byte, because it is already a complete
/// Windows command-line fragment (for example taken from a shortcut). The program path itself is
/// quoted by `std`, and no shell is involved, so there is no injection surface.
pub fn spawn_executable(
    exe: &Path,
    arguments: Option<&str>,
    working_dir: &Path,
) -> Result<Option<u32>, LaunchError> {
    let mut command = Command::new(exe);
    if let Some(arguments) = arguments {
        command.raw_arg(arguments);
    }
    command
        .current_dir(working_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match command.spawn() {
        Ok(child) => {
            let pid = child.id();
            // Dropping `Child` closes our handles without killing the process.
            drop(child);
            Ok(Some(pid))
        }
        Err(err) => Err(match err.raw_os_error() {
            Some(ERROR_ELEVATION_REQUIRED) => LaunchError::ElevationRequired,
            Some(code) => LaunchError::Os {
                operation: "CreateProcessW",
                code,
                message: err.to_string(),
            },
            None => LaunchError::Os {
                operation: "CreateProcessW",
                code: -1,
                message: err.to_string(),
            },
        }),
    }
}

/// Opens `target` with the shell `open` verb (`ShellExecuteExW`). Handles documents, folders and
/// programs that need elevation (the shell shows the UAC prompt).
pub fn shell_open(
    target: &Path,
    arguments: Option<&str>,
    working_dir: Option<&Path>,
) -> Result<(), LaunchError> {
    shell_execute(w!("open"), target, arguments, working_dir)
}

/// Starts `target` elevated (`runas` verb): the shell shows the UAC prompt. Cancelling the
/// prompt is reported as an error with Win32 code 1223 (`ERROR_CANCELLED`).
pub fn run_as_admin(
    target: &Path,
    arguments: Option<&str>,
    working_dir: Option<&Path>,
) -> Result<(), LaunchError> {
    shell_execute(w!("runas"), target, arguments, working_dir)
}

/// Opens Explorer with `path` selected (`explorer.exe /select,"path"`). The path is passed as a
/// single quoted argument; no shell is involved.
pub fn reveal_in_explorer(path: &Path) -> Result<(), LaunchError> {
    let mut command = Command::new("explorer.exe");
    command.raw_arg(format!("/select,\"{}\"", path.display()));
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| LaunchError::Os {
            operation: "explorer.exe",
            code: e.raw_os_error().unwrap_or(-1),
            message: e.to_string(),
        })
}

fn shell_execute(
    verb: PCWSTR,
    target: &Path,
    arguments: Option<&str>,
    working_dir: Option<&Path>,
) -> Result<(), LaunchError> {
    let _com = ComGuard::init();
    let file = to_wide(target.as_os_str());
    let params = arguments.map(|a| to_wide(OsStr::new(a)));
    let dir = working_dir.map(|d| to_wide(d.as_os_str()));
    let ptr = |v: &Option<Vec<u16>>| v.as_ref().map_or(PCWSTR::null(), |b| PCWSTR(b.as_ptr()));

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // NOASYNC: finish before our (pooled) thread's COM apartment goes away.
        // FLAG_NO_UI: report errors to us instead of showing the shell's own error dialogs.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: ptr(&params),
        lpDirectory: ptr(&dir),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| LaunchError::Os {
        operation: "ShellExecuteExW",
        code: e.code().0,
        message: e.message(),
    })
}
