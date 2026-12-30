use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::core::{PCSTR, PCWSTR, w};

use crate::to_wide_null;

const PERSONALIZE_SUBKEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const APPS_USE_LIGHT_THEME_VALUE: &str = "AppsUseLightTheme";
const UXTHEME_ORDINAL_SET_PREFERRED_APP_MODE: usize = 135;
const UXTHEME_ORDINAL_FLUSH_MENU_THEMES: usize = 136;
const PREFERRED_APP_MODE_FORCE_DARK: i32 = 2;
const PREFERRED_APP_MODE_FORCE_LIGHT: i32 = 1;

struct OwnedHKey(HKEY);

impl Drop for OwnedHKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is exclusively owned by this guard and checked valid/non-null.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// Parses a registry `AppsUseLightTheme` value (`REG_DWORD`: `0` = dark, non-zero = light).
pub(crate) fn parse_apps_use_light_theme(value_type: REG_VALUE_TYPE, data: &[u8]) -> Option<bool> {
    if value_type != REG_DWORD || data.len() < size_of::<u32>() {
        return None;
    }
    let val = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    Some(val == 0)
}

/// Synchronizes native Win32 popup menus (tray icon & floating note menus) with Light/Dark mode
/// via Windows 10 1903+ / Windows 11 `uxtheme.dll` ordinals 135 and 136.
pub fn apply_preferred_app_theme(is_dark: bool) {
    // SAFETY: `uxtheme.dll` is a standard Windows system DLL; `GetModuleHandleW` returns a
    // borrowed handle without incrementing refcount, and `LoadLibraryW` loads it for the process
    // lifetime if absent.
    let module = unsafe {
        GetModuleHandleW(w!("uxtheme.dll")).or_else(|_| LoadLibraryW(w!("uxtheme.dll")))
    };
    let Ok(hmod) = module else {
        return;
    };

    type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemesFn = unsafe extern "system" fn();

    // SAFETY: Ordinals 135 (`SetPreferredAppMode`) and 136 (`FlushMenuThemes`) match the documented
    // Win10 1903+ / Win11 `uxtheme.dll` ABI; `PCSTR` carries an integer ordinal (MAKEINTRESOURCEA).
    unsafe {
        if let Some(proc) = GetProcAddress(
            hmod,
            PCSTR(UXTHEME_ORDINAL_SET_PREFERRED_APP_MODE as *const u8),
        ) {
            let set_mode: SetPreferredAppModeFn = std::mem::transmute(proc);
            let mode = if is_dark {
                PREFERRED_APP_MODE_FORCE_DARK
            } else {
                PREFERRED_APP_MODE_FORCE_LIGHT
            };
            let _ = set_mode(mode);
        }
        if let Some(proc) =
            GetProcAddress(hmod, PCSTR(UXTHEME_ORDINAL_FLUSH_MENU_THEMES as *const u8))
        {
            let flush: FlushMenuThemesFn = std::mem::transmute(proc);
            flush();
        }
    }
}

/// Returns `true` when Windows user preferences specify Dark Mode for apps.
/// Defaults to `false` (Light Mode) if the registry key or value is unavailable.
pub fn is_system_dark_mode() -> bool {
    let subkey = to_wide_null(PERSONALIZE_SUBKEY);
    let value_name = to_wide_null(APPS_USE_LIGHT_THEME_VALUE);
    let mut raw_key = HKEY::default();
    // SAFETY: `subkey` is NUL-terminated UTF-16 and `raw_key` is a valid out-pointer;
    // ownership transfers immediately to `OwnedHKey`.
    let open_status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE,
            &mut raw_key,
        )
    };
    if open_status.is_err() {
        return false;
    }
    let key = OwnedHKey(raw_key);

    let mut value_type = REG_VALUE_TYPE::default();
    let mut buf = [0u8; 4];
    let mut len = buf.len() as u32;
    // SAFETY: `key.0` is open with `KEY_QUERY_VALUE`, `value_name` is NUL-terminated UTF-16,
    // and `buf` holds `len` writable bytes on the stack.
    let query_status = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    if query_status.is_err() {
        return false;
    }

    parse_apps_use_light_theme(value_type, &buf[..len as usize]).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::REG_SZ;

    use super::*;

    #[test]
    fn parse_apps_use_light_theme_handles_dark_light_and_invalid_values() {
        assert_eq!(
            parse_apps_use_light_theme(REG_DWORD, &0u32.to_le_bytes()),
            Some(true)
        );
        assert_eq!(
            parse_apps_use_light_theme(REG_DWORD, &1u32.to_le_bytes()),
            Some(false)
        );
        assert_eq!(
            parse_apps_use_light_theme(REG_SZ, &0u32.to_le_bytes()),
            None
        );
        assert_eq!(parse_apps_use_light_theme(REG_DWORD, &[0, 0]), None);
    }
}
