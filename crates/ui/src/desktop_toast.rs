use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;

use rinotes_core::geometry::MonitorRect;
use rinotes_platform::raii::{OwnedHBitmap, OwnedHBrush, OwnedHFont, OwnedHPen};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    DT_LEFT, DT_NOPREFIX, DT_WORDBREAK, DeleteDC, DrawTextW, Ellipse, EndPaint, FillRect, HDC,
    InvalidateRect, LineTo, MoveToEx, PAINTSTRUCT, PS_INSIDEFRAME, PS_SOLID, RoundRect, SRCCOPY,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetWindowLongPtrW, HTCLIENT, IDC_HAND, IsWindow, KillTimer, LWA_COLORKEY, LoadCursorW,
    RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetCursor,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WINDOW_EX_STYLE, WM_ERASEBKGND, WM_LBUTTONUP, WM_NCCREATE, WM_NCDESTROY, WM_PAINT,
    WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::mgr_paint::ToastKind;
use crate::theme::{
    COLORKEY_TRANSPARENT, RectI, SelectedGdiObject, create_ui_font, rgb_colorref, scale_dip,
};

const TOAST_CLASS: PCWSTR = w!("RiNotesDesktopToast");
const TOAST_TIMER_ID: usize = 42;
const TOAST_WIDTH_DIP: i32 = 340;
const TOAST_MIN_HEIGHT_DIP: i32 = 64;
const TOAST_MAX_HEIGHT_DIP: i32 = 112;
const TOAST_MARGIN_DIP: i32 = 16;

static TOAST_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// Events emitted by the floating non-activating [`DesktopToastWindow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopToastEvent {
    Clicked,
    Dismissed,
}

pub type DesktopToastSink = Rc<dyn Fn(DesktopToastEvent)>;

struct OwnedMemDc(HDC);

impl Drop for OwnedMemDc {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: `self.0` is exclusively owned by this guard and created via `CreateCompatibleDC`.
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct PaintGuard<'a> {
    hwnd: HWND,
    ps: &'a PAINTSTRUCT,
}

impl Drop for PaintGuard<'_> {
    fn drop(&mut self) {
        // SAFETY: `self.ps` was initialized by `BeginPaint` for `self.hwnd`.
        unsafe {
            let _ = EndPaint(self.hwnd, self.ps);
        }
    }
}

struct ToastInner {
    kind: ToastKind,
    message: String,
    is_dark: bool,
    dpi: u32,
    width: i32,
    height: i32,
    close_rect: RectI,
    font: OwnedHFont,
}

struct ToastWindowState {
    event_sink: DesktopToastSink,
    inner: RefCell<ToastInner>,
}

struct CreateParams {
    state: *mut ToastWindowState,
    attached: bool,
}

/// Lightweight non-activating floating desktop toast shown at the bottom-right corner of the
/// primary monitor when `ManagerWindow` is hidden, ensuring startup/save warnings are never missed.
pub struct DesktopToastWindow {
    hwnd: HWND,
    _not_send_sync: PhantomData<Rc<()>>,
}

impl DesktopToastWindow {
    pub fn create(event_sink: DesktopToastSink) -> windows::core::Result<Self> {
        ensure_toast_class_registered()?;
        // SAFETY: Passing `None` queries the current process module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let dpi = system_dpi();
        let w = scale_dip(TOAST_WIDTH_DIP, dpi);
        let h = scale_dip(TOAST_MIN_HEIGHT_DIP, dpi);

        let state = Box::new(ToastWindowState {
            event_sink,
            inner: RefCell::new(ToastInner {
                kind: ToastKind::Warning,
                message: String::new(),
                is_dark: false,
                dpi,
                width: w,
                height: h,
                close_rect: compute_close_rect(w, dpi),
                font: create_ui_font(dpi, 9, false),
            }),
        });

        let mut create_params = CreateParams {
            state: Box::into_raw(state),
            attached: false,
        };

        let ex_style: WINDOW_EX_STYLE =
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        // SAFETY: Class `TOAST_CLASS` is registered and `create_params` stays alive on the stack
        // throughout synchronous `CreateWindowExW` execution.
        let hwnd = match unsafe {
            CreateWindowExW(
                ex_style,
                TOAST_CLASS,
                w!("RiNotesToast"),
                WS_POPUP,
                0,
                0,
                w,
                h,
                None,
                None,
                Some(hinstance.into()),
                Some((&mut create_params as *mut CreateParams).cast::<c_void>()),
            )
        } {
            Ok(hwnd) => hwnd,
            Err(err) => {
                if !create_params.attached {
                    // SAFETY: `WM_NCCREATE` never took ownership of `create_params.state`.
                    unsafe {
                        drop(Box::from_raw(create_params.state));
                    }
                }
                return Err(err);
            }
        };

        // SAFETY: `hwnd` is a valid layered popup window owned by this struct.
        if let Err(err) = unsafe {
            SetLayeredWindowAttributes(hwnd, COLORKEY_TRANSPARENT, u8::MAX, LWA_COLORKEY)
        } {
            // SAFETY: Destroying `hwnd` triggers `WM_NCDESTROY`, freeing `ToastWindowState`.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return Err(err);
        }

        Ok(Self {
            hwnd,
            _not_send_sync: PhantomData,
        })
    }

    /// Displays `message` without stealing focus from the user's active window.
    pub fn show(
        &self,
        kind: ToastKind,
        message: &str,
        is_dark: bool,
        primary: MonitorRect,
        duration_ms: u32,
    ) {
        let dpi = rinotes_platform::monitors::dpi_for_point(
            primary.right.saturating_sub(10),
            primary.bottom.saturating_sub(10),
        );
        let width = scale_dip(TOAST_WIDTH_DIP, dpi);
        let est_lines = estimate_lines(message);
        let height_dip = match est_lines {
            0..=1 => TOAST_MIN_HEIGHT_DIP,
            2 => 76,
            3 => 94,
            _ => TOAST_MAX_HEIGHT_DIP,
        };
        let height = scale_dip(height_dip, dpi);
        let margin = scale_dip(TOAST_MARGIN_DIP, dpi);
        let x = primary.right.saturating_sub(width).saturating_sub(margin).max(primary.left);
        let y = primary.bottom.saturating_sub(height).saturating_sub(margin).max(primary.top);

        if let Some(state) = window_state(self.hwnd) {
            let mut inner = state.inner.borrow_mut();
            inner.kind = kind;
            inner.message = message.to_string();
            inner.is_dark = is_dark;
            inner.width = width;
            inner.height = height;
            inner.close_rect = compute_close_rect(width, dpi);
            if inner.dpi != dpi {
                inner.dpi = dpi;
                inner.font = create_ui_font(dpi, 9, false);
            }
        }

        // SAFETY: `self.hwnd` is valid; position, show without activating, arm dismiss timer, repaint.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = SetTimer(Some(self.hwnd), TOAST_TIMER_ID, duration_ms.max(1500), None);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn hide(&self) {
        // SAFETY: `self.hwnd` is valid; stop timer and hide popup window.
        unsafe {
            if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                let _ = KillTimer(Some(self.hwnd), TOAST_TIMER_ID);
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for DesktopToastWindow {
    fn drop(&mut self) {
        // SAFETY: Checking `IsWindow` prevents double-destroy; `WM_NCDESTROY` frees state.
        unsafe {
            if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                let _ = KillTimer(Some(self.hwnd), TOAST_TIMER_ID);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn compute_close_rect(width: i32, dpi: u32) -> RectI {
    let size = scale_dip(22, dpi);
    let pad = scale_dip(10, dpi);
    RectI {
        left: (width - pad - size).max(0),
        top: pad,
        right: (width - pad).max(0),
        bottom: pad + size,
    }
}

fn estimate_lines(message: &str) -> usize {
    message
        .split('\n')
        .map(|p| p.chars().count().max(1).div_ceil(36))
        .sum::<usize>()
        .clamp(1, 4)
}

fn system_dpi() -> u32 {
    // SAFETY: `GetDpiForSystem` takes no pointers.
    match unsafe { GetDpiForSystem() } {
        0 => 96,
        dpi => dpi,
    }
}

fn ensure_toast_class_registered() -> windows::core::Result<()> {
    let result = TOAST_CLASS_INIT.get_or_init(|| {
        // SAFETY: Passing `None` queries the current executable module handle.
        let hinstance = match unsafe { GetModuleHandleW(None) } {
            Ok(h) => h,
            Err(err) => return Err(err.to_string()),
        };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(toast_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: TOAST_CLASS,
            ..Default::default()
        };
        // SAFETY: `wc` is fully initialized with static class name `TOAST_CLASS`.
        let atom = unsafe { RegisterClassExW(&wc) };
        if atom == 0 {
            Err(windows::core::Error::from_thread().to_string())
        } else {
            Ok(())
        }
    });
    match result {
        Ok(()) => Ok(()),
        Err(msg) => Err(windows::core::Error::new(E_FAIL, msg.clone())),
    }
}

fn window_state<'a>(hwnd: HWND) -> Option<&'a ToastWindowState> {
    // SAFETY: `GWLP_USERDATA` holds `0` or a valid `ToastWindowState` freed in `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        None
    } else {
        // SAFETY: Non-zero `ptr` points to a live `ToastWindowState` on the UI thread.
        Some(unsafe { &*(ptr as *const ToastWindowState) })
    }
}

fn emit_event(hwnd: HWND, event: DesktopToastEvent) {
    let sink = window_state(hwnd).map(|s| s.event_sink.clone());
    if let Some(sink) = sink {
        sink(event);
    }
}

fn toast_colors(kind: ToastKind, is_dark: bool) -> (COLORREF, COLORREF, COLORREF, COLORREF, COLORREF) {
    let (bg, border, icon_bg, icon_fg) = match (kind, is_dark) {
        (ToastKind::Success, true) => (
            rgb_colorref(0x24, 0x2C, 0x26),
            rgb_colorref(0x3D, 0x6E, 0x4A),
            rgb_colorref(0x26, 0x4B, 0x33),
            rgb_colorref(0x4A, 0xDE, 0x80),
        ),
        (ToastKind::Success, false) => (
            rgb_colorref(0xF6, 0xFD, 0xF8),
            rgb_colorref(0xA6, 0xD8, 0xB5),
            rgb_colorref(0xE3, 0xF5, 0xE9),
            rgb_colorref(0x15, 0x7A, 0x34),
        ),
        (ToastKind::Info, true) => (
            rgb_colorref(0x23, 0x29, 0x32),
            rgb_colorref(0x3C, 0x5E, 0x8A),
            rgb_colorref(0x25, 0x3A, 0x56),
            rgb_colorref(0x60, 0xA5, 0xFA),
        ),
        (ToastKind::Info, false) => (
            rgb_colorref(0xF5, 0xF9, 0xFF),
            rgb_colorref(0xB4, 0xCD, 0xF5),
            rgb_colorref(0xE6, 0xF0, 0xFF),
            rgb_colorref(0x25, 0x63, 0xEB),
        ),
        (ToastKind::Warning, true) => (
            rgb_colorref(0x31, 0x2C, 0x21),
            rgb_colorref(0x7A, 0x62, 0x28),
            rgb_colorref(0x4A, 0x3B, 0x1A),
            rgb_colorref(0xFB, 0xBF, 0x24),
        ),
        (ToastKind::Warning, false) => (
            rgb_colorref(0xFF, 0xFB, 0xF0),
            rgb_colorref(0xE8, 0xCA, 0x85),
            rgb_colorref(0xFE, 0xF3, 0xC7),
            rgb_colorref(0xB4, 0x53, 0x09),
        ),
        (ToastKind::Error, true) => (
            rgb_colorref(0x34, 0x24, 0x25),
            rgb_colorref(0x82, 0x3F, 0x3C),
            rgb_colorref(0x4D, 0x26, 0x26),
            rgb_colorref(0xFF, 0x69, 0x61),
        ),
        (ToastKind::Error, false) => (
            rgb_colorref(0xFF, 0xF5, 0xF5),
            rgb_colorref(0xEE, 0xB6, 0xB6),
            rgb_colorref(0xFE, 0xE2, 0xE2),
            rgb_colorref(0xDC, 0x26, 0x26),
        ),
    };
    let text_col = if is_dark {
        rgb_colorref(0xF5, 0xF5, 0xF7)
    } else {
        rgb_colorref(0x1D, 0x1D, 0x1F)
    };
    (bg, border, icon_bg, icon_fg, text_col)
}

fn paint_toast(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: `hwnd` is receiving `WM_PAINT` and `ps` is writable stack storage.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let _guard = PaintGuard { hwnd, ps: &ps };
    if hdc.0.is_null() {
        return;
    }
    let mut client = RECT::default();
    // SAFETY: `hwnd` is valid and `client` is writable stack storage.
    if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
        return;
    }
    let width = client.right - client.left;
    let height = client.bottom - client.top;
    if width <= 0 || height <= 0 {
        return;
    }

    let snapshot = window_state(hwnd).map(|state| {
        let inner = state.inner.borrow();
        (
            inner.kind,
            inner.message.clone(),
            inner.is_dark,
            inner.dpi,
            inner.close_rect,
            inner.font.0,
        )
    });
    let Some((kind, message, is_dark, dpi, close_rect, hfont)) = snapshot else {
        return;
    };

    let draw_scene = |target: HDC| {
        let (bg, border, icon_bg, icon_fg, text_col) = toast_colors(kind, is_dark);
        let radius = scale_dip(22, dpi);
        let stroke = scale_dip(1, dpi).max(1);

        // SAFETY: Solid GDI brushes and pens wrapped immediately in RAII types.
        let key_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLORKEY_TRANSPARENT) });
        // SAFETY: See above.
        let bg_brush = OwnedHBrush(unsafe { CreateSolidBrush(bg) });
        // SAFETY: See above.
        let icon_brush = OwnedHBrush(unsafe { CreateSolidBrush(icon_bg) });
        // SAFETY: See above.
        let border_pen = OwnedHPen(unsafe { CreatePen(PS_INSIDEFRAME, stroke, border) });
        // SAFETY: See above.
        let icon_pen = OwnedHPen(unsafe { CreatePen(PS_SOLID, stroke.max(2), icon_fg) });
        // SAFETY: See above.
        let close_pen = OwnedHPen(unsafe { CreatePen(PS_SOLID, stroke, text_col) });

        let full = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        // SAFETY: `target` is valid and `key_brush` stays alive during `FillRect`.
        unsafe {
            let _ = FillRect(target, &full, key_brush.0);
        }
        {
            let _b = SelectedGdiObject::select(target, bg_brush.0.into());
            let _p = SelectedGdiObject::select(target, border_pen.0.into());
            // SAFETY: `target` is valid with brush and pen selected.
            unsafe {
                let _ = RoundRect(target, 1, 1, width - 1, height - 1, radius, radius);
            }
        }

        // Icon circle badge on the left.
        let icon_r = scale_dip(11, dpi).max(8);
        let icx = scale_dip(24, dpi);
        let icy = height / 2;
        {
            let _b = SelectedGdiObject::select(target, icon_brush.0.into());
            let _p = SelectedGdiObject::select(target, border_pen.0.into());
            // SAFETY: `target` is valid with `icon_brush` and `border_pen` selected.
            unsafe {
                let _ = Ellipse(target, icx - icon_r, icy - icon_r, icx + icon_r, icy + icon_r);
            }
        }
        {
            let _p = SelectedGdiObject::select(target, icon_pen.0.into());
            // SAFETY: `target` is valid with `icon_pen` selected.
            unsafe {
                match kind {
                    ToastKind::Success => {
                        let _ = MoveToEx(target, icx - 4, icy, None);
                        let _ = LineTo(target, icx - 1, icy + 3);
                        let _ = LineTo(target, icx + 5, icy - 4);
                    }
                    ToastKind::Info => {
                        let _ = MoveToEx(target, icx, icy - 4, None);
                        let _ = LineTo(target, icx, icy - 3);
                        let _ = MoveToEx(target, icx, icy - 1, None);
                        let _ = LineTo(target, icx, icy + 5);
                    }
                    ToastKind::Warning | ToastKind::Error => {
                        let _ = MoveToEx(target, icx, icy - 5, None);
                        let _ = LineTo(target, icx, icy + 1);
                        let _ = MoveToEx(target, icx, icy + 4, None);
                        let _ = LineTo(target, icx, icy + 5);
                    }
                }
            }
        }

        // Close X glyph.
        let ccx = (close_rect.left + close_rect.right) / 2;
        let ccy = (close_rect.top + close_rect.bottom) / 2;
        let ch = scale_dip(4, dpi).max(3);
        {
            let _p = SelectedGdiObject::select(target, close_pen.0.into());
            // SAFETY: `target` is valid with `close_pen` selected.
            unsafe {
                let _ = MoveToEx(target, ccx - ch, ccy - ch, None);
                let _ = LineTo(target, ccx + ch + 1, ccy + ch + 1);
                let _ = MoveToEx(target, ccx + ch, ccy - ch, None);
                let _ = LineTo(target, ccx - ch - 1, ccy + ch + 1);
            }
        }

        // Message body text.
        let mut text_rc = RECT {
            left: icx + icon_r + scale_dip(10, dpi),
            top: scale_dip(12, dpi),
            right: close_rect.left - scale_dip(6, dpi),
            bottom: height - scale_dip(12, dpi),
        };
        let mut wide: Vec<u16> = message.encode_utf16().collect();
        if !wide.is_empty() && text_rc.right > text_rc.left {
            let _f = SelectedGdiObject::select(target, hfont.into());
            // SAFETY: `target`, `wide`, and `text_rc` are valid for `DrawTextW`.
            unsafe {
                let _ = SetBkMode(target, TRANSPARENT);
                let _ = SetTextColor(target, text_col);
                let _ = DrawTextW(
                    target,
                    &mut wide,
                    &mut text_rc,
                    DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
                );
            }
        }
    };

    // SAFETY: `hdc` is a valid DC from `BeginPaint`.
    let mem_dc = OwnedMemDc(unsafe { CreateCompatibleDC(Some(hdc)) });
    if mem_dc.0.0.is_null() {
        draw_scene(hdc);
        return;
    }
    // SAFETY: `hdc` is valid and dimensions are positive.
    let bmp = OwnedHBitmap(unsafe { CreateCompatibleBitmap(hdc, width, height) });
    if bmp.0.0.is_null() {
        draw_scene(hdc);
        return;
    }
    let _bmp_guard = SelectedGdiObject::select(mem_dc.0, bmp.0.into());
    draw_scene(mem_dc.0);
    // SAFETY: Matching dimensions between `hdc` and `mem_dc`.
    unsafe {
        let _ = BitBlt(hdc, 0, 0, width, height, Some(mem_dc.0), 0, 0, SRCCOPY);
    }
}

fn loword(value: usize) -> u16 {
    (value & 0xFFFF) as u16
}

fn extract_signed_coords(lparam: LPARAM) -> (i32, i32) {
    let raw = lparam.0 as u32;
    let x = (raw & 0xFFFF) as u16 as i16 as i32;
    let y = ((raw >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

/// Window procedure for the non-activating desktop floating toast.
///
/// # Safety
/// Invoked by Win32 with valid window message arguments matching `msg`.
unsafe extern "system" fn toast_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            let cs_ptr = lparam.0 as *const CREATESTRUCTW;
            if !cs_ptr.is_null() {
                // SAFETY: Valid `CREATESTRUCTW` during `WM_NCCREATE`.
                let cs = unsafe { &*cs_ptr };
                if !cs.lpCreateParams.is_null() {
                    // SAFETY: `CreateParams` lives on the stack in `DesktopToastWindow::create`.
                    let params = unsafe { &mut *cs.lpCreateParams.cast::<CreateParams>() };
                    // SAFETY: Transfers ownership to `GWLP_USERDATA`; freed in `WM_NCDESTROY`.
                    unsafe {
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, params.state as isize);
                    }
                    params.attached = true;
                }
            }
            // SAFETY: Delegate default creation behavior to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_NCDESTROY => {
            // SAFETY: Atomically clear `GWLP_USERDATA` before freeing.
            let ptr = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            if ptr != 0 {
                // SAFETY: Allocated with `Box::into_raw` in `DesktopToastWindow::create`.
                unsafe {
                    drop(Box::from_raw(ptr as *mut ToastWindowState));
                }
            }
            // SAFETY: Delegate teardown to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_toast(hwnd);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if loword(lparam.0 as usize) == HTCLIENT as u16 {
                // SAFETY: Shared system hand cursor.
                if let Ok(cursor) = unsafe { LoadCursorW(None, IDC_HAND) } {
                    // SAFETY: Valid shared cursor handle.
                    unsafe {
                        SetCursor(Some(cursor));
                    }
                    return LRESULT(1);
                }
            }
            // SAFETY: Forward non-client cursor queries.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONUP => {
            let (x, y) = extract_signed_coords(lparam);
            let is_close = window_state(hwnd)
                .is_some_and(|s| s.inner.borrow().close_rect.contains(x, y));
            // SAFETY: Hide toast and stop timer on click.
            unsafe {
                let _ = KillTimer(Some(hwnd), TOAST_TIMER_ID);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            if is_close {
                emit_event(hwnd, DesktopToastEvent::Dismissed);
            } else {
                emit_event(hwnd, DesktopToastEvent::Clicked);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TOAST_TIMER_ID {
                // SAFETY: Stop one-shot timer and hide popup.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TOAST_TIMER_ID);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                emit_event(hwnd, DesktopToastEvent::Dismissed);
            }
            LRESULT(0)
        }
        // SAFETY: Forward all other messages to default Win32 handler.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
