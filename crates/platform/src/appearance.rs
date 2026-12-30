use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::core::PCWSTR;

use crate::to_wide_null;

const PERSONALIZE_SUBKEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const APPS_USE_LIGHT_THEME_VALUE: &str = "AppsUseLightTheme";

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
