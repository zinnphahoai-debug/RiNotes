pub mod controller;
mod desktop_toast;
mod mgr_layout;
mod mgr_paint;
pub mod mgr_win;
pub mod note_win;
pub mod opacity_popup;
pub mod theme;

pub(crate) fn to_wide_null(text: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    wide
}
