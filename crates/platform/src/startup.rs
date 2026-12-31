use std::io;
use std::path::Path;

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows::core::PCWSTR;

use crate::to_wide_null;

/// Standard per-user Windows Run registry subkey under `HKCU` (requires no elevation).
pub const STARTUP_RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Registry value name for RiNotes under [`STARTUP_RUN_KEY`].
pub const STARTUP_VALUE_NAME: &str = "RiNotes";

/// RAII wrapper for a Win32 registry `HKEY` closed via `RegCloseKey`.
struct OwnedHKey(HKEY);

impl Drop for OwnedHKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is exclusively owned by this `OwnedHKey` and verified valid/non-null.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// Quotes `exe_path` so paths containing spaces or Unicode characters launch reliably.
pub fn format_startup_command(exe_path: &Path) -> String {
    format!("\"{}\"", exe_path.to_string_lossy())
}

/// Enables or disables launching the current executable on Windows user sign-in.
pub fn set_launch_on_startup(enabled: bool) -> io::Result<()> {
    if enabled {
        let exe_path = std::env::current_exe()?;
        let command = format_startup_command(&exe_path);
        set_run_entry(STARTUP_RUN_KEY, STARTUP_VALUE_NAME, Some(&command))
    } else {
        set_run_entry(STARTUP_RUN_KEY, STARTUP_VALUE_NAME, None)
    }
}

/// Returns `true` when the RiNotes startup entry is present as a non-empty `REG_SZ` value.
pub fn is_launch_on_startup_enabled() -> io::Result<bool> {
    has_run_entry(STARTUP_RUN_KEY, STARTUP_VALUE_NAME)
}

/// Returns `true` when the current executable lives inside `%LOCALAPPDATA%\Programs\RiNotes`.
pub fn is_running_from_installed_dir() -> bool {
    let Ok(exe_path) = std::env::current_exe() else {
        return false;
    };
    let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    let expected_dir = Path::new(&local_app_data).join("Programs").join("RiNotes");
    is_path_inside_dir(&exe_path, &expected_dir)
}

fn is_path_inside_dir(exe_path: &Path, dir: &Path) -> bool {
    let Some(parent) = exe_path.parent() else {
        return false;
    };
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    norm(parent) == norm(dir)
}

fn set_run_entry(subkey: &str, value_name: &str, command: Option<&str>) -> io::Result<()> {
    let wide_subkey = to_wide_null(subkey);
    let wide_name = to_wide_null(value_name);

    match command {
        Some(cmd) => {
            let mut raw_key = HKEY::default();
            // SAFETY: `wide_subkey` is a NUL-terminated UTF-16 string and `raw_key` is a valid
            // out-pointer; the returned handle is immediately wrapped in `OwnedHKey`.
            let err = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(wide_subkey.as_ptr()),
                    None,
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    None,
                    &mut raw_key,
                    None,
                )
            };
            if err.is_err() {
                return Err(io::Error::from_raw_os_error(err.0 as i32));
            }
            let key = OwnedHKey(raw_key);

            let wide_cmd = to_wide_null(cmd);
            let mut bytes = Vec::with_capacity(wide_cmd.len() * 2);
            for unit in wide_cmd {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }

            // SAFETY: `key.0` is a valid open handle with `KEY_SET_VALUE`, `wide_name` is
            // NUL-terminated UTF-16, and `bytes` is a NUL-terminated UTF-16LE buffer for `REG_SZ`.
            let err = unsafe {
                RegSetValueExW(
                    key.0,
                    PCWSTR(wide_name.as_ptr()),
                    None,
                    REG_SZ,
                    Some(&bytes),
                )
            };
            if err.is_err() {
                return Err(io::Error::from_raw_os_error(err.0 as i32));
            }
            Ok(())
        }
        None => {
            let mut raw_key = HKEY::default();
            // SAFETY: `wide_subkey` is a NUL-terminated UTF-16 string and `raw_key` is a valid
            // out-pointer; on success it is immediately wrapped in `OwnedHKey`.
            let err = unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(wide_subkey.as_ptr()),
                    Some(0),
                    KEY_SET_VALUE,
                    &mut raw_key,
                )
            };
            if err == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            if err.is_err() {
                return Err(io::Error::from_raw_os_error(err.0 as i32));
            }
            let key = OwnedHKey(raw_key);

            // SAFETY: `key.0` is a valid open handle with `KEY_SET_VALUE` and `wide_name` is
            // NUL-terminated UTF-16.
            let err = unsafe { RegDeleteValueW(key.0, PCWSTR(wide_name.as_ptr())) };
            if err.is_ok() || err == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(io::Error::from_raw_os_error(err.0 as i32))
            }
        }
    }
}

fn has_run_entry(subkey: &str, value_name: &str) -> io::Result<bool> {
    let wide_subkey = to_wide_null(subkey);
    let wide_name = to_wide_null(value_name);

    let mut raw_key = HKEY::default();
    // SAFETY: `wide_subkey` is a NUL-terminated UTF-16 string and `raw_key` is a valid
    // out-pointer; on success it is immediately wrapped in `OwnedHKey`.
    let err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_subkey.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE,
            &mut raw_key,
        )
    };
    if err == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    if err.is_err() {
        return Err(io::Error::from_raw_os_error(err.0 as i32));
    }
    let key = OwnedHKey(raw_key);

    let mut value_type = REG_VALUE_TYPE::default();
    let mut data_len: u32 = 0;
    // SAFETY: `key.0` is valid with `KEY_QUERY_VALUE`, `wide_name` is NUL-terminated UTF-16, and
    // passing `None` for the data buffer queries only the type and byte length into valid stack locals.
    let err = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(wide_name.as_ptr()),
            None,
            Some(&mut value_type),
            None,
            Some(&mut data_len),
        )
    };
    if err == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    if err.is_err() {
        return Err(io::Error::from_raw_os_error(err.0 as i32));
    }

    Ok(value_type == REG_SZ && data_len > size_of::<u16>() as u32)
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::RegDeleteTreeW;

    use super::*;

    struct TestSubkeyGuard {
        subkey: String,
    }

    impl Drop for TestSubkeyGuard {
        fn drop(&mut self) {
            let wide = to_wide_null(&self.subkey);
            // SAFETY: `wide` is a NUL-terminated UTF-16 subkey path exclusively owned by this test.
            unsafe {
                let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr()));
            }
        }
    }

    #[test]
    fn format_startup_command_quotes_spaces_and_vietnamese_paths() {
        let path = Path::new(r"K:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes\rinotes.exe");
        assert_eq!(
            format_startup_command(path),
            r#""K:\CaNhan\02_DuAn\Tối ưu Winddows\RiNotes\rinotes.exe""#
        );
    }

    #[test]
    fn registry_startup_entry_write_read_delete_roundtrip() {
        let subkey = format!("Software\\RiNotes_UnitTest_{}", std::process::id());
        let _guard = TestSubkeyGuard {
            subkey: subkey.clone(),
        };

        assert!(!has_run_entry(&subkey, STARTUP_VALUE_NAME).expect("query missing key"));

        // Deleting when the key doesn't exist is a no-op.
        set_run_entry(&subkey, STARTUP_VALUE_NAME, None).expect("delete missing key");

        let cmd = format_startup_command(Path::new(r"C:\Program Files\RiNotes\rinotes.exe"));
        set_run_entry(&subkey, STARTUP_VALUE_NAME, Some(&cmd)).expect("write startup entry");
        assert!(has_run_entry(&subkey, STARTUP_VALUE_NAME).expect("query written entry"));

        set_run_entry(&subkey, STARTUP_VALUE_NAME, None).expect("delete written entry");
        assert!(!has_run_entry(&subkey, STARTUP_VALUE_NAME).expect("query deleted entry"));

        // Deleting again when the value is already absent stays Ok(()).
        set_run_entry(&subkey, STARTUP_VALUE_NAME, None).expect("delete absent value");
    }

    #[test]
    fn is_path_inside_dir_matches_case_insensitively_and_rejects_portable() {
        let dir = Path::new(r"C:\Users\Test\AppData\Local\Programs\RiNotes");
        assert!(is_path_inside_dir(
            Path::new(r"c:\users\test\appdata\local\programs\rinotes\rinotes.exe"),
            dir
        ));
        assert!(!is_path_inside_dir(
            Path::new(r"C:\Users\Test\Downloads\rinotes.exe"),
            dir
        ));
    }
}
