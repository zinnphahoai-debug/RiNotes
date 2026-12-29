pub mod instance;
pub mod monitors;
pub mod raii;
pub mod storage;
pub mod tray;

pub(crate) fn to_wide_null(text: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    wide
}
