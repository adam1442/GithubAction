//! "Launch at Windows startup" via the per-user `Run` registry key.
//!
//! * Uses `HKEY_CURRENT_USER`, so **no administrator rights** are required.
//! * Enabling also clears the matching `StartupApproved\Run` value. Windows writes that value
//!   when the user disables an entry in Task Manager > Startup; leaving it would make our own
//!   setting silently ineffective.
//! * In portable mode the registered path is the portable executable's current location. If the
//!   folder is moved the entry becomes stale; the setting is re-applied on the next launch.

use std::ffi::OsStr;
use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

use super::win_err;
use crate::error::PlatformError;
use crate::utils::to_wide;

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED_KEY: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE_NAME: PCWSTR = w!("GlassDock");

/// Command stored in the registry: the quoted executable path.
pub fn startup_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

struct Key(HKEY);
impl Key {
    fn open(
        subkey: PCWSTR,
        access: windows::Win32::System::Registry::REG_SAM_FLAGS,
    ) -> Result<Option<Self>, PlatformError> {
        let mut key = HKEY::default();
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey, None, access, &mut key) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        status.ok().map_err(|e| win_err("RegOpenKeyExW", e))?;
        Ok(Some(Self(key)))
    }
}
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// Returns the registered startup command, if any.
pub fn registered_command() -> Result<Option<String>, PlatformError> {
    let Some(key) = Key::open(RUN_KEY, KEY_QUERY_VALUE)? else {
        return Ok(None);
    };
    let mut len = 0u32;
    let probe = unsafe { RegQueryValueExW(key.0, VALUE_NAME, None, None, None, Some(&mut len)) };
    if probe == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    probe.ok().map_err(|e| win_err("RegQueryValueExW", e))?;
    let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
    let mut byte_len = (buf.len() * 2) as u32;
    unsafe {
        RegQueryValueExW(
            key.0,
            VALUE_NAME,
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut byte_len),
        )
    }
    .ok()
    .map_err(|e| win_err("RegQueryValueExW", e))?;
    Ok(Some(super::from_wide_buf(&buf)))
}

/// True when the Run entry exists and points at `exe`.
pub fn is_enabled_for(exe: &Path) -> Result<bool, PlatformError> {
    Ok(registered_command()?.is_some_and(|c| c.eq_ignore_ascii_case(&startup_command(exe))))
}

/// Registers `exe` to start with Windows.
pub fn enable(exe: &Path) -> Result<(), PlatformError> {
    let key = Key::open(RUN_KEY, KEY_SET_VALUE)?
        .ok_or_else(|| PlatformError::Other("the Run registry key does not exist".into()))?;
    let command = to_wide(OsStr::new(&startup_command(exe)));
    let bytes: Vec<u8> = command.iter().flat_map(|u| u.to_le_bytes()).collect();
    unsafe { RegSetValueExW(key.0, VALUE_NAME, None, REG_SZ, Some(&bytes)) }
        .ok()
        .map_err(|e| win_err("RegSetValueExW", e))?;
    // Clear a Task-Manager "disabled" marker, if present. Absence is fine.
    if let Some(approved) = Key::open(APPROVED_KEY, KEY_SET_VALUE)? {
        let _ = unsafe { RegDeleteValueW(approved.0, VALUE_NAME) };
    }
    Ok(())
}

/// Removes the startup entry. Succeeds if it did not exist.
pub fn disable() -> Result<(), PlatformError> {
    let Some(key) = Key::open(RUN_KEY, KEY_SET_VALUE)? else {
        return Ok(());
    };
    let status = unsafe { RegDeleteValueW(key.0, VALUE_NAME) };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_SUCCESS {
        return Ok(());
    }
    status.ok().map_err(|e| win_err("RegDeleteValueW", e))
}

/// Makes the registry match `enabled` for `exe`, touching it only when needed.
pub fn apply(enabled: bool, exe: &Path) -> Result<(), PlatformError> {
    let current = is_enabled_for(exe)?;
    match (enabled, current) {
        (true, false) => enable(exe),
        (false, _) if registered_command()?.is_some() => disable(),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_quoted_so_spaces_are_safe() {
        assert_eq!(
            startup_command(Path::new(r"C:\Program Files\GlassDock\glassdock.exe")),
            r#""C:\Program Files\GlassDock\glassdock.exe""#
        );
    }
}

/// Reads a `DWORD` value from `HKEY_CURRENT_USER\<subkey>`.
///
/// Used for `AppsUseLightTheme` under `...\Themes\Personalize` to resolve the `Auto` appearance
/// mode. Returns `None` when the key or value is absent (never fails loudly: the caller falls
/// back to its default).
pub(crate) fn read_hkcu_dword(subkey: PCWSTR, value_name: PCWSTR) -> Option<u32> {
    let key = Key::open(subkey, KEY_QUERY_VALUE).ok().flatten()?;
    let mut data = 0u32;
    let mut len = 4u32;
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            value_name,
            None,
            None,
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut len),
        )
    };
    (status == ERROR_SUCCESS && len == 4).then_some(data)
}

/// `true` when Windows is configured for dark app mode (`AppsUseLightTheme == 0`).
///
/// Honest note: this is the only "capability probe" in GlassDock. It reads one registry value -
/// no GPU, driver, composition or blur capability is probed anywhere.
pub fn system_prefers_dark() -> bool {
    const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    const APPS_USE_LIGHT: PCWSTR = w!("AppsUseLightTheme");
    matches!(read_hkcu_dword(PERSONALIZE, APPS_USE_LIGHT), Some(0))
}
