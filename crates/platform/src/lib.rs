use std::io;

pub mod appearance;
pub mod instance;
pub mod monitors;
pub mod raii;
pub mod startup;
pub mod storage;
pub mod tray;
pub mod updater;

const FACILITY_WIN32_MASK: u32 = 0xFFFF_0000;
const FACILITY_WIN32_PREFIX: u32 = 0x8007_0000;

pub(crate) fn to_wide_null(text: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    wide
}

pub(crate) fn extract_win32_error(err: &windows::core::Error) -> Option<u32> {
    let raw = err.code().0 as u32;
    if (raw & FACILITY_WIN32_MASK) == FACILITY_WIN32_PREFIX {
        Some(raw & 0xFFFF)
    } else {
        None
    }
}

pub(crate) fn win32_io_error(err: windows::core::Error) -> io::Error {
    match extract_win32_error(&err) {
        Some(code) => io::Error::from_raw_os_error(code as i32),
        None => io::Error::other(err),
    }
}

#[cfg(test)]
mod tests {
    use windows::core::HRESULT;

    use super::*;

    #[test]
    fn extract_win32_error_and_io_error_unwrap_only_facility_win32() {
        let access_denied = windows::core::Error::from_hresult(HRESULT(0x8007_0005u32 as i32));
        assert_eq!(extract_win32_error(&access_denied), Some(5));
        assert_eq!(
            win32_io_error(access_denied).kind(),
            io::ErrorKind::PermissionDenied
        );

        let non_win32_low_80 = windows::core::Error::from_hresult(HRESULT(0x8000_0050u32 as i32));
        assert_eq!(extract_win32_error(&non_win32_low_80), None);

        let e_fail = windows::core::Error::from_hresult(HRESULT(0x8000_4005u32 as i32));
        assert_eq!(extract_win32_error(&e_fail), None);
        assert_eq!(win32_io_error(e_fail).kind(), io::ErrorKind::Other);
    }
}
