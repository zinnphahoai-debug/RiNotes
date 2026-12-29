use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;

use rinotes_core::geometry::MonitorRect;
use rinotes_platform::raii::{OwnedHBitmap, OwnedHBrush, OwnedHMenu, OwnedHPen};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DrawTextW, Ellipse, EndPaint,
    FillRect, GetStockObject, HDC, InvalidateRect, LineTo, MoveToEx, NULL_PEN, PAINTSTRUCT,
    PS_INSIDEFRAME, PS_SOLID, RoundRect, SRCCOPY, ScreenToClient, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GWLP_USERDATA, GetClientRect, GetCursorPos, GetWindowLongPtrW, GetWindowRect, HTCLIENT,
    HTTRANSPARENT, IDC_ARROW, IDC_HAND, IsWindow, KillTimer, LWA_COLORKEY, LoadCursorW,
    MF_SEPARATOR, MF_STRING, PostMessageW, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetCursor, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_CAPTURECHANGED,
    WM_DPICHANGED, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE,
    WM_NCDESTROY, WM_NCHITTEST, WM_NULL, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::theme::{
    COLOR_OUTLINE, COLOR_TEXT, COLORKEY_TRANSPARENT, SelectedGdiObject, create_ui_font,
    rgb_colorref, scale_dip,
};
use crate::to_wide_null;

const DOCK_WINDOW_CLASS: PCWSTR = w!("RiNotesGlowingDockWindow");
const DOCK_WIDTH_DIP: i32 = 68;
const DOCK_HEIGHT_DIP: i32 = 46;
const DOCK_MARGIN_RIGHT_DIP: i32 = 12;
const DOCK_MARGIN_TOP_DIP: i32 = 16;

const PULSE_TIMER_ID: usize = 1;
const PULSE_TIMER_MS: u32 = 75;
const PULSE_STEPS: u8 = 24;
const DRAG_THRESHOLD_PX: i32 = 5;

const CMD_RESTORE_ALL: usize = 1;
const CMD_OPEN_MANAGER: usize = 2;
const CMD_NEW_NOTE: usize = 3;
const CMD_HIDE_ALL: usize = 4;

static DOCK_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// User actions emitted by the glowing corner [`DockWindow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockUiEvent {
    RestoreAllDocked,
    OpenManager,
    NewNote,
    HideAll,
}

/// Callback sink invoked synchronously on the UI thread for corner dock interactions.
pub type DockEventSink = Rc<dyn Fn(DockUiEvent)>;

#[derive(Debug, Clone, Copy)]
struct DockDragState {
    press_screen_x: i32,
    press_screen_y: i32,
    win_x: i32,
    win_y: i32,
    moved: bool,
}

struct DockInner {
    count: usize,
    dpi: u32,
    pulse_phase: u8,
    timer_active: bool,
    visible: bool,
    hovered: bool,
    tracking_client: bool,
    drag: Option<DockDragState>,
}

struct DockWindowState {
    sink: DockEventSink,
    inner: RefCell<DockInner>,
}

struct CreateParams {
    state: *mut DockWindowState,
    attached: bool,
}

struct OwnedMemDc(HDC);

impl Drop for OwnedMemDc {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned memory DC created by `CreateCompatibleDC`.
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

/// Compact, layered, pulsing corner dock pill displaying the count of docked notes.
pub struct DockWindow {
    hwnd: HWND,
    _not_send_sync: PhantomData<Rc<()>>,
}

impl DockWindow {
    /// Creates a hidden glowing dock pill positioned near the top-right corner of `primary`.
    pub fn create(primary: MonitorRect, sink: DockEventSink) -> windows::core::Result<Self> {
        ensure_dock_class_registered()?;

        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        // SAFETY: `GetDpiForSystem` takes no pointers.
        let initial_dpi = match unsafe { GetDpiForSystem() } {
            0 => 96,
            d => d,
        };

        let dock_w = scale_dip(DOCK_WIDTH_DIP, initial_dpi);
        let dock_h = scale_dip(DOCK_HEIGHT_DIP, initial_dpi);
        let x = primary
            .right
            .saturating_sub(dock_w)
            .saturating_sub(scale_dip(DOCK_MARGIN_RIGHT_DIP, initial_dpi))
            .max(primary.left);
        let y = primary
            .top
            .saturating_add(scale_dip(DOCK_MARGIN_TOP_DIP, initial_dpi))
            .min(primary.bottom.saturating_sub(dock_h).max(primary.top));

        let state = Box::new(DockWindowState {
            sink,
            inner: RefCell::new(DockInner {
                count: 0,
                dpi: initial_dpi,
                pulse_phase: 0,
                timer_active: false,
                visible: false,
                hovered: false,
                tracking_client: false,
                drag: None,
            }),
        });

        let mut create_params = CreateParams {
            state: Box::into_raw(state),
            attached: false,
        };

        // SAFETY: Class `DOCK_WINDOW_CLASS` is registered; `create_params` stays alive on the
        // stack throughout synchronous `CreateWindowExW` execution (including `WM_NCCREATE`).
        let hwnd = match unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                DOCK_WINDOW_CLASS,
                w!("RiNotesDock"),
                WS_POPUP,
                x,
                y,
                dock_w,
                dock_h,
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

        // SAFETY: `hwnd` is a valid layered popup window owned by this `DockWindow`.
        if let Err(err) = unsafe {
            SetLayeredWindowAttributes(hwnd, COLORKEY_TRANSPARENT, 255, LWA_COLORKEY)
        } {
            // SAFETY: Destroying `hwnd` invokes `WM_NCDESTROY`, which frees `DockWindowState`.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return Err(err);
        }

        // SAFETY: `GetDpiForWindow` accepts a valid `HWND`.
        let actual_dpi = match unsafe { GetDpiForWindow(hwnd) } {
            0 => initial_dpi,
            d => d,
        };
        if actual_dpi != initial_dpi {
            let new_w = scale_dip(DOCK_WIDTH_DIP, actual_dpi);
            let new_h = scale_dip(DOCK_HEIGHT_DIP, actual_dpi);
            let new_x = primary
                .right
                .saturating_sub(new_w)
                .saturating_sub(scale_dip(DOCK_MARGIN_RIGHT_DIP, actual_dpi))
                .max(primary.left);
            let new_y = primary
                .top
                .saturating_add(scale_dip(DOCK_MARGIN_TOP_DIP, actual_dpi))
                .min(primary.bottom.saturating_sub(new_h).max(primary.top));
            if let Some(st) = window_state(hwnd) {
                st.inner.borrow_mut().dpi = actual_dpi;
            }
            // SAFETY: `hwnd` is valid and owned by this `DockWindow`.
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    new_x,
                    new_y,
                    new_w,
                    new_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }

        Ok(Self {
            hwnd,
            _not_send_sync: PhantomData,
        })
    }

    /// Updates the docked note badge count, showing and pulsing only when `count > 0`.
    pub fn update_count(&self, count: usize) {
        let Some((kill_timer, start_timer, show, hide)) = window_state(self.hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.count = count;
            if count == 0 {
                let kill = std::mem::replace(&mut inner.timer_active, false);
                let hide = std::mem::replace(&mut inner.visible, false);
                inner.hovered = false;
                inner.drag = None;
                inner.pulse_phase = 0;
                (kill, false, false, hide)
            } else {
                let start = !inner.timer_active;
                inner.timer_active = true;
                let show = !inner.visible;
                inner.visible = true;
                (false, start, show, false)
            }
        }) else {
            return;
        };

        if kill_timer {
            // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), PULSE_TIMER_ID);
            }
        }
        if hide {
            // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            return;
        }
        if start_timer {
            // SAFETY: `self.hwnd` is valid; timer runs only while dock pill is visible.
            let ok = unsafe { SetTimer(Some(self.hwnd), PULSE_TIMER_ID, PULSE_TIMER_MS, None) };
            if ok == 0
                && let Some(state) = window_state(self.hwnd)
            {
                state.inner.borrow_mut().timer_active = false;
            }
        }
        if show {
            // SAFETY: `self.hwnd` is valid; `SW_SHOWNOACTIVATE` displays without stealing focus.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        // SAFETY: `self.hwnd` is valid; repaint updated badge count immediately.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Clamps the dock pill position onto the nearest or most-overlapping active monitor work area.
    pub fn clamp_to_monitors(&self, monitors: &[MonitorRect]) {
        if monitors.is_empty() {
            return;
        }
        let mut wr = RECT::default();
        // SAFETY: `self.hwnd` is valid and `wr` is writable stack storage.
        if unsafe { GetWindowRect(self.hwnd, &mut wr) }.is_err() {
            return;
        }
        let w = (wr.right - wr.left).max(0);
        let h = (wr.bottom - wr.top).max(0);
        let cx = i64::from(wr.left) + i64::from(w) / 2;
        let cy = i64::from(wr.top) + i64::from(h) / 2;

        let mon = monitors
            .iter()
            .copied()
            .map(|m| {
                let ix = (i64::from(wr.right).min(i64::from(m.right))
                    - i64::from(wr.left).max(i64::from(m.left)))
                .max(0);
                let iy = (i64::from(wr.bottom).min(i64::from(m.bottom))
                    - i64::from(wr.top).max(i64::from(m.top)))
                .max(0);
                (m, ix * iy)
            })
            .filter(|(_, area)| *area > 0)
            .max_by_key(|(_, area)| *area)
            .map(|(m, _)| m)
            .unwrap_or_else(|| {
                monitors
                    .iter()
                    .copied()
                    .min_by_key(|m| {
                        let (mcx, mcy) = m.center();
                        let dx = cx - mcx;
                        let dy = cy - mcy;
                        dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
                    })
                    .expect("monitors is non-empty")
            });

        let max_x = mon.right.saturating_sub(w.min(mon.width())).max(mon.left);
        let max_y = mon.bottom.saturating_sub(h.min(mon.height())).max(mon.top);
        let nx = wr.left.clamp(mon.left, max_x);
        let ny = wr.top.clamp(mon.top, max_y);
        if nx != wr.left || ny != wr.top {
            // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

impl Drop for DockWindow {
    fn drop(&mut self) {
        // SAFETY: Checking `IsWindow` ensures `KillTimer` and `DestroyWindow` only run on a live
        // handle; `WM_NCDESTROY` frees `DockWindowState`.
        unsafe {
            if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                let _ = KillTimer(Some(self.hwnd), PULSE_TIMER_ID);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn ensure_dock_class_registered() -> windows::core::Result<()> {
    let result = DOCK_CLASS_INIT.get_or_init(|| {
        // SAFETY: Passing `None` returns the current executable module handle.
        let hinstance = match unsafe { GetModuleHandleW(None) } {
            Ok(h) => h,
            Err(err) => return Err(err.to_string()),
        };
        // SAFETY: Loading the standard system arrow cursor takes no untrusted pointer.
        let cursor = match unsafe { LoadCursorW(None, IDC_ARROW) } {
            Ok(c) => c,
            Err(err) => return Err(err.to_string()),
        };

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(dock_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: DOCK_WINDOW_CLASS,
            ..Default::default()
        };

        // SAFETY: `wc` is fully initialized with `cbSize` and static class name `DOCK_WINDOW_CLASS`.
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

fn window_state<'a>(hwnd: HWND) -> Option<&'a DockWindowState> {
    // SAFETY: `GWLP_USERDATA` holds either `0` or a valid `DockWindowState` pointer cleared in
    // `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        None
    } else {
        // SAFETY: Non-zero `ptr` points to a live `DockWindowState` owned by this window on the
        // UI thread until `WM_NCDESTROY`.
        Some(unsafe { &*(ptr as *const DockWindowState) })
    }
}

fn emit_event(hwnd: HWND, event: DockUiEvent) {
    let sink = window_state(hwnd).map(|s| s.sink.clone());
    if let Some(sink) = sink {
        sink(event);
    }
}

fn lerp_u8(a: u8, b: u8, wave: u8, max_wave: u8) -> u8 {
    let inv = u32::from(max_wave.saturating_sub(wave));
    let w = u32::from(wave);
    let m = u32::from(max_wave.max(1));
    ((u32::from(a) * inv + u32::from(b) * w + m / 2) / m) as u8
}

fn lerp_color(a: (u8, u8, u8), b: (u8, u8, u8), wave: u8, max_wave: u8) -> COLORREF {
    rgb_colorref(
        lerp_u8(a.0, b.0, wave, max_wave),
        lerp_u8(a.1, b.1, wave, max_wave),
        lerp_u8(a.2, b.2, wave, max_wave),
    )
}

fn pulse_wave(phase: u8) -> u8 {
    let half = PULSE_STEPS / 2;
    let p = phase % PULSE_STEPS;
    if p <= half { p } else { PULSE_STEPS - p }
}

fn is_point_in_pill(width: i32, height: i32, x: i32, y: i32) -> bool {
    if width <= 0 || height <= 0 || x < 0 || y < 0 || x >= width || y >= height {
        return false;
    }
    let r = height / 2;
    if x >= r && x < width - r {
        return true;
    }
    let cx = if x < r { r } else { width - r - 1 };
    let cy = r;
    let dx = i64::from(x - cx);
    let dy = i64::from(y - cy);
    let rr = i64::from(r);
    dx * dx + dy * dy <= rr * rr
}

fn paint_dock_double_buffered(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: `hwnd` is receiving `WM_PAINT` and `ps` is writable stack storage.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let _paint_guard = PaintGuard { hwnd, ps: &ps };
    if hdc.0.is_null() {
        return;
    }

    let snapshot = window_state(hwnd).map(|state| {
        let inner = state.inner.borrow();
        (inner.count, inner.dpi, inner.pulse_phase, inner.hovered)
    });
    let Some((count, dpi, phase, hovered)) = snapshot else {
        return;
    };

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

    // SAFETY: `hdc` is a valid DC from `BeginPaint`; memory DC is owned by `OwnedMemDc`.
    let mem_dc = OwnedMemDc(unsafe { CreateCompatibleDC(Some(hdc)) });
    if mem_dc.0.0.is_null() {
        paint_dock_pill(hdc, width, height, dpi, count, phase, hovered);
        return;
    }
    // SAFETY: `hdc` is valid and dimensions are strictly positive.
    let bitmap = OwnedHBitmap(unsafe { CreateCompatibleBitmap(hdc, width, height) });
    if bitmap.0.0.is_null() {
        paint_dock_pill(hdc, width, height, dpi, count, phase, hovered);
        return;
    }
    let _bmp_guard = SelectedGdiObject::select(mem_dc.0, bitmap.0.into());
    paint_dock_pill(mem_dc.0, width, height, dpi, count, phase, hovered);
    // SAFETY: Both `hdc` and `mem_dc.0` are valid DCs with matching dimensions.
    unsafe {
        let _ = BitBlt(hdc, 0, 0, width, height, Some(mem_dc.0), 0, 0, SRCCOPY);
    }
}

fn paint_dock_pill(
    hdc: HDC,
    width: i32,
    height: i32,
    dpi: u32,
    count: usize,
    phase: u8,
    hovered: bool,
) {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    let max_wave = PULSE_STEPS / 2;
    let wave = pulse_wave(phase);

    // SAFETY: Solid brush constructor takes a value `COLORREF`; ownership transfers to RAII.
    let colorkey_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLORKEY_TRANSPARENT) });
    let full_rc = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    // SAFETY: `hdc`, `full_rc`, and `colorkey_brush.0` are valid for this call.
    unsafe {
        let _ = FillRect(hdc, &full_rc, colorkey_brush.0);
    }

    // SAFETY: `GetStockObject(NULL_PEN)` returns a permanent stock object.
    let null_pen = unsafe { GetStockObject(NULL_PEN) };

    // 2-layer breathing outer glow ring interpolated between soft cream and vivid warm gold.
    let outer_color = lerp_color((0xFF, 0xF0, 0xB3), (0xFF, 0xCC, 0x00), wave, max_wave);
    let mid_color = lerp_color((0xFF, 0xDF, 0x70), (0xFB, 0xBC, 0x04), wave, max_wave);
    let outer_pad = scale_dip(1, safe_dpi).max(0);
    let mid_pad = scale_dip(3, safe_dpi).max(1);
    let pill_pad = scale_dip(5, safe_dpi).max(2);

    // SAFETY: Brush creation takes a value `COLORREF`; ownership transfers to RAII.
    let outer_brush = OwnedHBrush(unsafe { CreateSolidBrush(outer_color) });
    {
        let _b = SelectedGdiObject::select(hdc, outer_brush.0.into());
        let _p = SelectedGdiObject::select(hdc, null_pen);
        let d = (height - outer_pad * 2).max(1);
        // SAFETY: `hdc` is valid with `outer_brush` and `null_pen` selected.
        unsafe {
            let _ = RoundRect(
                hdc,
                outer_pad,
                outer_pad,
                (width - outer_pad).max(outer_pad + 1),
                (height - outer_pad).max(outer_pad + 1),
                d,
                d,
            );
        }
    }

    // SAFETY: Brush creation takes a value `COLORREF`; ownership transfers to RAII.
    let mid_brush = OwnedHBrush(unsafe { CreateSolidBrush(mid_color) });
    {
        let _b = SelectedGdiObject::select(hdc, mid_brush.0.into());
        let _p = SelectedGdiObject::select(hdc, null_pen);
        let d = (height - mid_pad * 2).max(1);
        // SAFETY: `hdc` is valid with `mid_brush` and `null_pen` selected.
        unsafe {
            let _ = RoundRect(
                hdc,
                mid_pad,
                mid_pad,
                (width - mid_pad).max(mid_pad + 1),
                (height - mid_pad).max(mid_pad + 1),
                d,
                d,
            );
        }
    }

    // Inner rounded pill surface.
    let pill_left = pill_pad;
    let pill_top = pill_pad;
    let pill_right = (width - pill_pad).max(pill_left + 1);
    let pill_bottom = (height - pill_pad).max(pill_top + 1);
    let pill_bg = if hovered {
        rgb_colorref(0xFF, 0xEE, 0xA8)
    } else {
        rgb_colorref(0xFF, 0xF6, 0xCC)
    };
    let border_w = scale_dip(2, safe_dpi).max(1);
    // SAFETY: Solid brush/pen constructors take value parameters; ownership transfers to RAII.
    let pill_brush = OwnedHBrush(unsafe { CreateSolidBrush(pill_bg) });
    // SAFETY: See above.
    let outline_pen = OwnedHPen(unsafe { CreatePen(PS_INSIDEFRAME, border_w, COLOR_OUTLINE) });
    {
        let _b = SelectedGdiObject::select(hdc, pill_brush.0.into());
        let _p = SelectedGdiObject::select(hdc, outline_pen.0.into());
        let d = (pill_bottom - pill_top).max(1);
        // SAFETY: `hdc` is valid with `pill_brush` and `outline_pen` selected.
        unsafe {
            let _ = RoundRect(hdc, pill_left, pill_top, pill_right, pill_bottom, d, d);
        }
    }

    // Mini sticky note icon on the left side of the pill.
    let note_w = scale_dip(14, safe_dpi).max(8);
    let note_h = scale_dip(16, safe_dpi).max(10);
    let note_x = pill_left + scale_dip(11, safe_dpi);
    let note_y = (pill_top + pill_bottom - note_h) / 2 + scale_dip(1, safe_dpi);
    let note_r = scale_dip(3, safe_dpi).max(2);
    let thin_stroke = scale_dip(1, safe_dpi).max(1);
    // SAFETY: Solid brush/pen constructors take value parameters; ownership transfers to RAII.
    let mini_brush = OwnedHBrush(unsafe { CreateSolidBrush(rgb_colorref(0xFF, 0xE2, 0x6A)) });
    // SAFETY: See above.
    let mini_pen = OwnedHPen(unsafe { CreatePen(PS_INSIDEFRAME, thin_stroke, COLOR_OUTLINE) });
    {
        let _b = SelectedGdiObject::select(hdc, mini_brush.0.into());
        let _p = SelectedGdiObject::select(hdc, mini_pen.0.into());
        // SAFETY: `hdc` is valid with `mini_brush` and `mini_pen` selected.
        unsafe {
            let _ = RoundRect(
                hdc,
                note_x,
                note_y,
                note_x + note_w,
                note_y + note_h,
                note_r,
                note_r,
            );
        }
    }
    // Tiny horizontal lines inside mini note.
    // SAFETY: Pen constructor takes value parameters; ownership transfers to RAII.
    let ink_pen =
        OwnedHPen(unsafe { CreatePen(PS_SOLID, thin_stroke, rgb_colorref(0x9E, 0x7E, 0x1F)) });
    {
        let _p = SelectedGdiObject::select(hdc, ink_pen.0.into());
        let lx0 = note_x + scale_dip(3, safe_dpi);
        let lx1 = note_x + note_w - scale_dip(3, safe_dpi);
        for dy in [6, 10] {
            let ly = note_y + scale_dip(dy, safe_dpi);
            if lx1 > lx0 && ly < note_y + note_h - 1 {
                // SAFETY: `hdc` is valid with `ink_pen` selected.
                unsafe {
                    let _ = MoveToEx(hdc, lx0, ly, None);
                    let _ = LineTo(hdc, lx1, ly);
                }
            }
        }
    }
    // Pulsing push-pin dot perched at top-center of mini note icon.
    let pin_color = lerp_color((0xE8, 0x5D, 0x3F), (0xFF, 0xB3, 0x00), wave, max_wave);
    let pin_r = scale_dip(3, safe_dpi).max(2);
    let pin_cx = note_x + note_w / 2;
    let pin_cy = note_y;
    // SAFETY: Solid brush/pen constructors take value parameters; ownership transfers to RAII.
    let pin_brush = OwnedHBrush(unsafe { CreateSolidBrush(pin_color) });
    {
        let _b = SelectedGdiObject::select(hdc, pin_brush.0.into());
        let _p = SelectedGdiObject::select(hdc, mini_pen.0.into());
        // SAFETY: `hdc` is valid with `pin_brush` and `mini_pen` selected.
        unsafe {
            let _ = Ellipse(
                hdc,
                pin_cx - pin_r,
                pin_cy - pin_r,
                pin_cx + pin_r + 1,
                pin_cy + pin_r + 1,
            );
        }
    }

    // Bold active/docked count number on the right side of the pill.
    let label = if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    };
    let pt_size = if label.len() >= 3 {
        9
    } else if label.len() == 2 {
        11
    } else {
        12
    };
    let font = create_ui_font(safe_dpi, pt_size, true);
    let _font_guard = SelectedGdiObject::select(hdc, font.0.into());
    let mut wide: Vec<u16> = label.encode_utf16().collect();
    let mut text_rc = RECT {
        left: note_x + note_w + scale_dip(2, safe_dpi),
        top: pill_top,
        right: pill_right - scale_dip(7, safe_dpi),
        bottom: pill_bottom,
    };
    if !wide.is_empty() && text_rc.right > text_rc.left {
        // SAFETY: `hdc` is valid with `font` selected; `wide` and `text_rc` live during `DrawTextW`.
        unsafe {
            let _ = SetBkMode(hdc, TRANSPARENT);
            let _ = SetTextColor(hdc, COLOR_TEXT);
            let _ = DrawTextW(
                hdc,
                &mut wide,
                &mut text_rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }
}

fn show_dock_menu(hwnd: HWND) {
    // SAFETY: `CreatePopupMenu` takes no pointers; ownership transfers immediately to `OwnedHMenu`.
    let Ok(raw_menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    let menu = OwnedHMenu::new(raw_menu);

    if !append_menu_item(menu.get(), CMD_RESTORE_ALL, "Hiện lại ghi chú")
        || !append_menu_item(menu.get(), CMD_OPEN_MANAGER, "Mở quản lý RiNotes")
        || !append_menu_item(menu.get(), CMD_NEW_NOTE, "Tạo ghi chú mới")
    {
        return;
    }
    // SAFETY: `menu.get()` is valid; `MF_SEPARATOR` ignores the text pointer.
    if unsafe { AppendMenuW(menu.get(), MF_SEPARATOR, 0, PCWSTR::null()) }.is_err() {
        return;
    }
    if !append_menu_item(menu.get(), CMD_HIDE_ALL, "Ẩn hẳn tất cả") {
        return;
    }

    let mut pt = POINT::default();
    // SAFETY: `pt` is writable stack storage.
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return;
    }
    // SAFETY: Focusing `hwnd` before `TrackPopupMenu` ensures clicking outside dismisses it.
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    // SAFETY: `menu.get()` and `hwnd` are valid for the duration of `TrackPopupMenu`.
    let cmd = unsafe {
        TrackPopupMenu(
            menu.get(),
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        )
    };
    // SAFETY: Standard Win32 popup-menu dismissal handshake.
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    }

    match cmd.0 as usize {
        CMD_RESTORE_ALL => emit_event(hwnd, DockUiEvent::RestoreAllDocked),
        CMD_OPEN_MANAGER => emit_event(hwnd, DockUiEvent::OpenManager),
        CMD_NEW_NOTE => emit_event(hwnd, DockUiEvent::NewNote),
        CMD_HIDE_ALL => emit_event(hwnd, DockUiEvent::HideAll),
        _ => {}
    }
}

fn append_menu_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    label: &str,
) -> bool {
    let wide = to_wide_null(label);
    // SAFETY: `menu` is valid and `wide` is a NUL-terminated UTF-16 buffer alive during this call.
    unsafe { AppendMenuW(menu, MF_STRING, id, PCWSTR(wide.as_ptr())) }.is_ok()
}

fn extract_signed_coords(lparam: LPARAM) -> (i32, i32) {
    let raw = lparam.0 as u32;
    let x = (raw & 0xFFFF) as u16 as i16 as i32;
    let y = ((raw >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

fn loword(value: usize) -> u16 {
    (value & 0xFFFF) as u16
}

/// Window procedure for the glowing pulsing corner dock pill.
///
/// # Safety
/// Invoked by Win32 with valid window message arguments matching `msg`.
unsafe extern "system" fn dock_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            let cs_ptr = lparam.0 as *const CREATESTRUCTW;
            if !cs_ptr.is_null() {
                // SAFETY: During `WM_NCCREATE`, Win32 provides a valid `CREATESTRUCTW`.
                let cs = unsafe { &*cs_ptr };
                if !cs.lpCreateParams.is_null() {
                    // SAFETY: `CreateParams` lives on the stack in `DockWindow::create`.
                    let params = unsafe { &mut *cs.lpCreateParams.cast::<CreateParams>() };
                    // SAFETY: Transfers ownership of `params.state` to `GWLP_USERDATA`; freed in
                    // `WM_NCDESTROY`.
                    unsafe {
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, params.state as isize);
                    }
                    params.attached = true;
                }
            }
            // SAFETY: Delegate default non-client creation behavior to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_NCDESTROY => {
            // SAFETY: Atomically clear `GWLP_USERDATA` to prevent re-entrant access.
            let ptr = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            if ptr != 0 {
                // SAFETY: `ptr` was allocated via `Box::into_raw` in `DockWindow::create`.
                unsafe {
                    drop(Box::from_raw(ptr as *mut DockWindowState));
                }
            }
            // SAFETY: Delegate final teardown to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_dock_double_buffered(hwnd);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == PULSE_TIMER_ID {
                let should_repaint = window_state(hwnd).is_some_and(|state| {
                    let mut inner = state.inner.borrow_mut();
                    if inner.visible && inner.count > 0 {
                        inner.pulse_phase = (inner.pulse_phase + 1) % PULSE_STEPS;
                        true
                    } else {
                        false
                    }
                });
                if should_repaint {
                    // SAFETY: `hwnd` is valid; animate next pulse frame without erasing background.
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let (sx, sy) = extract_signed_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
            if !unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let mut client = RECT::default();
            // SAFETY: `hwnd` is valid and `client` is writable stack storage.
            if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let w = client.right - client.left;
            let h = client.bottom - client.top;
            let ht = if is_point_in_pill(w, h, pt.x, pt.y) {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            };
            LRESULT(ht)
        }
        WM_SETCURSOR => {
            if loword(lparam.0 as usize) == HTCLIENT as u16 {
                // SAFETY: Loads the shared standard hand cursor and applies it during `WM_SETCURSOR`.
                if let Ok(cursor) = unsafe { LoadCursorW(None, IDC_HAND) } {
                    // SAFETY: `cursor` is a valid shared system cursor handle.
                    unsafe {
                        SetCursor(Some(cursor));
                    }
                    return LRESULT(1);
                }
            }
            // SAFETY: Forward cursor handling to default Win32 procedure.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            let active_drag = window_state(hwnd).and_then(|s| s.inner.borrow().drag);
            if let Some(drag) = active_drag {
                let mut cursor = POINT::default();
                // SAFETY: `cursor` is writable stack storage.
                if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
                    let dx = cursor.x.saturating_sub(drag.press_screen_x);
                    let dy = cursor.y.saturating_sub(drag.press_screen_y);
                    if drag.moved
                        || dx.abs() >= DRAG_THRESHOLD_PX
                        || dy.abs() >= DRAG_THRESHOLD_PX
                    {
                        if let Some(state) = window_state(hwnd)
                            && let Some(d) = state.inner.borrow_mut().drag.as_mut()
                        {
                            d.moved = true;
                        }
                        // SAFETY: `hwnd` is a valid top-level window; `RefCell` borrow is dropped.
                        unsafe {
                            let _ = SetWindowPos(
                                hwnd,
                                None,
                                drag.win_x.saturating_add(dx),
                                drag.win_y.saturating_add(dy),
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                    }
                }
            } else {
                let hover_update = window_state(hwnd).map(|state| {
                    let mut inner = state.inner.borrow_mut();
                    let changed = !inner.hovered;
                    inner.hovered = true;
                    let need_track = !inner.tracking_client;
                    if need_track {
                        inner.tracking_client = true;
                    }
                    (changed, need_track)
                });
                if let Some((changed, need_track)) = hover_update {
                    if need_track {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        // SAFETY: `tme` is fully initialized with `cbSize` and valid `hwndTrack`.
                        unsafe {
                            let _ = TrackMouseEvent(&mut tme);
                        }
                    }
                    if changed {
                        // SAFETY: `hwnd` is valid; repaint hover state cleanly.
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let changed = window_state(hwnd).is_some_and(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.tracking_client = false;
                std::mem::replace(&mut inner.hovered, false)
            });
            if changed {
                // SAFETY: `hwnd` is valid; clear hover state cleanly.
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut cursor = POINT::default();
            let mut wr = RECT::default();
            // SAFETY: `cursor` is writable stack storage.
            let got_cursor = unsafe { GetCursorPos(&mut cursor) }.is_ok();
            // SAFETY: `hwnd` is valid and `wr` is writable stack storage.
            let got_rect = unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok();
            if got_cursor && got_rect {
                if let Some(state) = window_state(hwnd) {
                    state.inner.borrow_mut().drag = Some(DockDragState {
                        press_screen_x: cursor.x,
                        press_screen_y: cursor.y,
                        win_x: wr.left,
                        win_y: wr.top,
                        moved: false,
                    });
                }
                // SAFETY: `hwnd` is valid; captures matching `WM_MOUSEMOVE` / `WM_LBUTTONUP`.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let drag = window_state(hwnd).and_then(|s| s.inner.borrow_mut().drag.take());
            if let Some(drag) = drag {
                // SAFETY: Releases capture previously acquired in `WM_LBUTTONDOWN`.
                unsafe {
                    let _ = ReleaseCapture();
                }
                if !drag.moved {
                    emit_event(hwnd, DockUiEvent::RestoreAllDocked);
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if let Some(state) = window_state(hwnd) {
                state.inner.borrow_mut().drag = None;
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            show_dock_menu(hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let safe_dpi = if new_dpi == 0 { 96 } else { new_dpi };
            if let Some(state) = window_state(hwnd) {
                state.inner.borrow_mut().dpi = safe_dpi;
            }
            let suggested_ptr = lparam.0 as *const RECT;
            let (nx, ny) = if !suggested_ptr.is_null() {
                // SAFETY: During `WM_DPICHANGED`, Win32 provides a valid suggested `RECT`.
                let rc = unsafe { &*suggested_ptr };
                (rc.left, rc.top)
            } else {
                let mut rc = RECT::default();
                // SAFETY: `hwnd` is valid and `rc` is writable stack storage.
                let _ = unsafe { GetWindowRect(hwnd, &mut rc) };
                (rc.left, rc.top)
            };
            let new_w = scale_dip(DOCK_WIDTH_DIP, safe_dpi);
            let new_h = scale_dip(DOCK_HEIGHT_DIP, safe_dpi);
            // SAFETY: `hwnd` is valid; resize dock pill cleanly to new monitor DPI.
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    nx,
                    ny,
                    new_w,
                    new_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        _ => {
            // SAFETY: Forward all other messages to default Win32 handling.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse_wave_forms_symmetric_triangle_cycle() {
        assert_eq!(pulse_wave(0), 0);
        assert_eq!(pulse_wave(6), 6);
        assert_eq!(pulse_wave(12), 12);
        assert_eq!(pulse_wave(18), 6);
        assert_eq!(pulse_wave(23), 1);
        assert_eq!(pulse_wave(24), 0);
    }

    #[test]
    fn is_point_in_pill_accepts_center_and_rejects_outer_corners() {
        assert!(is_point_in_pill(68, 46, 34, 23));
        assert!(is_point_in_pill(68, 46, 10, 23));
        assert!(!is_point_in_pill(68, 46, 0, 0));
        assert!(!is_point_in_pill(68, 46, 67, 45));
    }
}
