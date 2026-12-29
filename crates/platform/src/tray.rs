use std::ptr;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, GetCursorPos, GetSystemMetrics, HICON,
    ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, MF_SEPARATOR, MF_STRING, PostMessageW,
    SM_CXSMICON, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, WM_NULL,
};
use windows::core::PCWSTR;

use crate::raii::{OwnedHBitmap, OwnedHIcon, OwnedHMenu};
use crate::to_wide_null;

/// Win32 resource ID for the embedded RiNotes application icon (`RT_GROUP_ICON`).
pub const APP_ICON_RESOURCE_ID: u16 = 1;

const TRAY_ICON_UID: u32 = 1;
const ICON_SIZE: i32 = 32;

const CMD_NEW_NOTE: usize = 1;
const CMD_OPEN_MANAGER: usize = 2;
const CMD_SHOW_ALL: usize = 3;
const CMD_HIDE_ALL: usize = 4;
const CMD_EXIT: usize = 5;

/// Commands returned by the system tray context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayMenuCommand {
    NewNote,
    OpenManager,
    ShowAll,
    HideAll,
    Exit,
}

/// Manages a classic `Shell_NotifyIconW` system tray icon.
///
/// The callback message receives mouse messages (`WM_LBUTTONUP`, `WM_RBUTTONUP`,
/// `WM_CONTEXTMENU`, etc.) directly in `lParam`.
pub struct TrayIcon {
    owner_hwnd: HWND,
    uid: u32,
    _icon: OwnedHIcon,
}

impl TrayIcon {
    pub fn new(
        owner_hwnd: HWND,
        callback_msg: u32,
        tooltip: &str,
    ) -> windows::core::Result<Self> {
        // SAFETY: `GetSystemMetrics` takes an integer metric constant and reads system state only.
        let small_icon_px = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        let icon = load_app_icon(small_icon_px)?;

        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner_hwnd,
            uID: TRAY_ICON_UID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: callback_msg,
            hIcon: icon.get(),
            ..Default::default()
        };
        write_truncated_utf16(&mut nid.szTip, tooltip);

        // SAFETY: `nid` is fully initialized with `cbSize = size_of::<NOTIFYICONDATAW>()` and
        // references a valid `HICON` kept alive by `icon` for the lifetime of `TrayIcon`.
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
        if !added.as_bool() {
            return Err(windows::core::Error::from_thread());
        }

        Ok(Self {
            owner_hwnd,
            uid: TRAY_ICON_UID,
            _icon: icon,
        })
    }

    pub fn show_context_menu(&self, owner_hwnd: HWND) -> Option<TrayMenuCommand> {
        // SAFETY: Creating a new popup menu takes no pointers; ownership is immediately transferred
        // to `OwnedHMenu`.
        let menu = OwnedHMenu::new(unsafe { CreatePopupMenu() }.ok()?);

        append_item(menu.get(), CMD_NEW_NOTE, "Tạo ghi chú mới")?;
        append_item(menu.get(), CMD_OPEN_MANAGER, "Mở quản lý RiNotes")?;
        append_separator(menu.get())?;
        append_item(menu.get(), CMD_SHOW_ALL, "Hiện tất cả ghi chú")?;
        append_item(menu.get(), CMD_HIDE_ALL, "Ẩn tất cả ghi chú")?;
        append_separator(menu.get())?;
        append_item(menu.get(), CMD_EXIT, "Thoát")?;

        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid writable `POINT` on the stack.
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return None;
        }

        // SAFETY: `owner_hwnd` is the tray owner window; focusing it before `TrackPopupMenu`
        // ensures clicking outside dismisses the menu per Win32 tray guidelines.
        unsafe {
            let _ = SetForegroundWindow(owner_hwnd);
        }

        // SAFETY: `menu.get()` is a valid popup menu owned by this scope and `owner_hwnd` is a
        // valid window handle for the duration of this call.
        let selected = unsafe {
            TrackPopupMenu(
                menu.get(),
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.x,
                pt.y,
                None,
                owner_hwnd,
                None,
            )
        };

        // SAFETY: Posting `WM_NULL` completes the standard Win32 task-switch dismissal handshake.
        unsafe {
            let _ = PostMessageW(Some(owner_hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        }

        match selected.0 as usize {
            CMD_NEW_NOTE => Some(TrayMenuCommand::NewNote),
            CMD_OPEN_MANAGER => Some(TrayMenuCommand::OpenManager),
            CMD_SHOW_ALL => Some(TrayMenuCommand::ShowAll),
            CMD_HIDE_ALL => Some(TrayMenuCommand::HideAll),
            CMD_EXIT => Some(TrayMenuCommand::Exit),
            _ => None,
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        let nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.owner_hwnd,
            uID: self.uid,
            ..Default::default()
        };
        // SAFETY: `nid` is initialized with the owner HWND and UID registered during `TrayIcon::new`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}

fn append_item(menu: windows::Win32::UI::WindowsAndMessaging::HMENU, id: usize, label: &str) -> Option<()> {
    let wide = to_wide_null(label);
    // SAFETY: `menu` is a valid menu handle and `wide` is a NUL-terminated UTF-16 buffer alive
    // for the duration of `AppendMenuW`.
    unsafe { AppendMenuW(menu, MF_STRING, id, PCWSTR(wide.as_ptr())) }.ok()
}

fn append_separator(menu: windows::Win32::UI::WindowsAndMessaging::HMENU) -> Option<()> {
    // SAFETY: `menu` is a valid menu handle; `MF_SEPARATOR` ignores the text pointer.
    unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }.ok()
}

fn write_truncated_utf16(dst: &mut [u16], text: &str) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }

    let max_units = dst.len() - 1;
    let mut pos = 0;
    for ch in text.chars() {
        let needed = ch.len_utf16();
        if pos + needed > max_units {
            break;
        }
        ch.encode_utf16(&mut dst[pos..pos + needed]);
        pos += needed;
    }
}

const fn bgra(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// Loads the embedded application icon resource at `size_px`, falling back to the
/// procedurally painted sticky-note icon when the resource is absent (e.g. unit test binaries).
pub fn load_app_icon(size_px: i32) -> windows::core::Result<OwnedHIcon> {
    let size = size_px.max(16);
    // SAFETY: Passing `None` queries the current process executable module handle.
    let hmodule = unsafe { GetModuleHandleW(None)? };
    // SAFETY: `APP_ICON_RESOURCE_ID` is passed as an integer resource identifier (`MAKEINTRESOURCEW`)
    // matching `RT_GROUP_ICON` ID 1. Omitting `LR_SHARED` returns a dedicated handle owned by `OwnedHIcon`.
    let loaded = unsafe {
        LoadImageW(
            Some(hmodule.into()),
            PCWSTR(APP_ICON_RESOURCE_ID as usize as *const u16),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    };
    if let Ok(handle) = loaded
        && !handle.is_invalid()
        && !handle.0.is_null()
    {
        return Ok(OwnedHIcon::new(HICON(handle.0)));
    }
    create_sticky_note_icon()
}

fn create_sticky_note_icon() -> windows::core::Result<OwnedHIcon> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON_SIZE,
            biHeight: -ICON_SIZE, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut core::ffi::c_void = ptr::null_mut();
    // SAFETY: `bmi` is a valid 32-bpp top-down BITMAPINFOHEADER and `bits_ptr` receives the
    // pointer to the allocated `ICON_SIZE * ICON_SIZE * 4` byte pixel buffer owned by `color_bmp`.
    let color_bmp = OwnedHBitmap(unsafe {
        CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)?
    });
    if bits_ptr.is_null() {
        return Err(windows::core::Error::from_thread());
    }

    let pixel_count = (ICON_SIZE * ICON_SIZE) as usize;
    // SAFETY: `CreateDIBSection` allocated `ICON_SIZE * ICON_SIZE` 32-bit pixels (4 bytes each),
    // which remain valid until `color_bmp` is dropped after `CreateIconIndirect`.
    let pixels = unsafe { std::slice::from_raw_parts_mut(bits_ptr.cast::<u32>(), pixel_count) };
    paint_sticky_note_pixels(pixels, ICON_SIZE as usize);

    let mask_bytes = [0u8; (ICON_SIZE * ICON_SIZE / 8) as usize];
    // SAFETY: `mask_bytes` contains `ICON_SIZE * ICON_SIZE` zero bits (1 bpp monochrome mask).
    let mask_bmp = OwnedHBitmap(unsafe {
        CreateBitmap(ICON_SIZE, ICON_SIZE, 1, 1, Some(mask_bytes.as_ptr().cast()))
    });
    if mask_bmp.0.0.is_null() {
        return Err(windows::core::Error::from_thread());
    }

    let icon_info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp.0,
        hbmColor: color_bmp.0,
    };

    // SAFETY: Both `hbmMask` and `hbmColor` are valid bitmaps alive during `CreateIconIndirect`.
    // Windows copies bitmap data into the returned `HICON`, wrapped immediately in `OwnedHIcon`.
    let icon = unsafe { CreateIconIndirect(&icon_info)? };
    Ok(OwnedHIcon::new(icon))
}

fn paint_sticky_note_pixels(pixels: &mut [u32], size: usize) {
    let transparent = bgra(0, 0, 0, 0);
    let body = bgra(0xFF, 0xF6, 0xCC, 0xFF); // pastel yellow #FFF6CC
    let border = bgra(0x3A, 0x3A, 0x3A, 0xFF); // dark charcoal #3A3A3A
    let line = bgra(0xDD, 0xCE, 0x92, 0xFF); // subtle warm rule line
    let pin_fill = bgra(0xE0, 0x62, 0x4A, 0xFF); // coral-gold pin dot
    let pin_highlight = bgra(0xFF, 0xB8, 0x9E, 0xFF);

    pixels.fill(transparent);

    let left = 3isize;
    let right = size as isize - 4;
    let top = 5isize;
    let bottom = size as isize - 3;

    for y in top..=bottom {
        for x in left..=right {
            let corner_tl = x == left && y == top;
            let corner_tr = x == right && y == top;
            let corner_bl = x == left && y == bottom;
            let corner_br = x == right && y == bottom;
            if corner_tl || corner_tr || corner_bl || corner_br {
                continue;
            }

            let is_border = x == left
                || x == right
                || y == top
                || y == bottom
                || (x == left + 1 && y == top + 1)
                || (x == right - 1 && y == top + 1)
                || (x == left + 1 && y == bottom - 1)
                || (x == right - 1 && y == bottom - 1);

            let idx = y as usize * size + x as usize;
            pixels[idx] = if is_border { border } else { body };
        }
    }

    // Subtle horizontal note lines for clarity at 16x16 tray scale.
    for &line_y in &[14usize, 19usize, 24usize] {
        for x in 8..(size - 8) {
            pixels[line_y * size + x] = line;
        }
    }

    // Push-pin dot centered near top edge.
    let cx = (size as isize) / 2;
    let cy = 5isize;
    for dy in -3..=3isize {
        for dx in -3..=3isize {
            let dist2 = dx * dx + dy * dy;
            if dist2 > 10 {
                continue;
            }
            let px = cx + dx;
            let py = cy + dy;
            if px < 0 || py < 0 || px >= size as isize || py >= size as isize {
                continue;
            }
            let idx = py as usize * size + px as usize;
            pixels[idx] = if dist2 >= 7 {
                border
            } else if dx == -1 && dy == -1 {
                pin_highlight
            } else {
                pin_fill
            };
        }
    }
}
