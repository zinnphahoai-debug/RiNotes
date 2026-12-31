use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;

use rinotes_core::geometry::MonitorRect;
use rinotes_core::model::{NoteId, NoteRect};
use rinotes_core::settings::{
    MIN_OPACITY, NoteBorderStyle, opacity_from_ratio, opacity_to_percent, opacity_to_ratio,
    step_opacity,
};
use rinotes_platform::raii::{OwnedHBitmap, OwnedHBrush, OwnedHFont, OwnedHPen};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateRoundRectRgn,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, Ellipse, EndPaint, FillRect, GetStockObject, HDC, HRGN, InvalidateRect,
    NULL_BRUSH, NULL_PEN, PAINTSTRUCT, PS_INSIDEFRAME, RoundRect, SRCCOPY, SelectClipRgn,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, VK_DOWN, VK_ESCAPE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetWindowLongPtrW, HTCLIENT, IDC_HAND, IsWindow, LWA_COLORKEY, LoadCursorW,
    RegisterClassExW, SW_HIDE, SW_SHOW, SWP_NOZORDER, SetCursor, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE,
    WINDOW_EX_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::theme::{
    COLORKEY_TRANSPARENT, COLOR_TEXT, PaperPalette, RectI, SelectedGdiObject,
    create_ui_font, rgb_colorref, scale_dip,
};

const POPUP_CLASS: PCWSTR = w!("RiNotesOpacityPopup");
pub const POPUP_WIDTH_DIP: i32 = 46;
pub const POPUP_HEIGHT_DIP: i32 = 176;
const POPUP_GAP_DIP: i32 = 6;
const COLOR_BADGE_BG: COLORREF = rgb_colorref(0xFF, 0xFF, 0xFF);
const COLOR_TRACK_BG: COLORREF = rgb_colorref(0xEA, 0xED, 0xF2);
const COLOR_HANDLE_HIGHLIGHT: COLORREF = rgb_colorref(0xFF, 0xFF, 0xFF);
const COLOR_SUN_DOT: COLORREF = rgb_colorref(0x3A, 0x3A, 0x3C);

static POPUP_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// Events emitted by the floating vertical [`OpacityPopupWindow`] slider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpacityPopupEvent {
    Preview { id: NoteId, opacity: u8 },
    Commit { id: NoteId, opacity: u8 },
    Dismissed { id: NoteId, deactivated: bool },
}

/// Callback sink invoked synchronously on the UI thread for opacity slider interactions.
pub type OpacityPopupSink = Rc<dyn Fn(OpacityPopupEvent)>;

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

struct OwnedHRgn(HRGN);

impl Drop for OwnedHRgn {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned GDI region handle.
            unsafe {
                let _ = DeleteObject(self.0.into());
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

#[derive(Debug, Clone, Copy)]
struct PopupLayout {
    width: i32,
    height: i32,
    dpi: u32,
    badge_rect: RectI,
    track_rect: RectI,
}

fn compute_popup_layout(width: i32, height: i32, dpi: u32) -> PopupLayout {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    let w = width.max(0);
    let h = height.max(0);
    let pad = scale_dip(2, safe_dpi).max(1);
    let badge_h = scale_dip(24, safe_dpi).min(h / 3);
    let gap = scale_dip(4, safe_dpi);
    let badge_rect = RectI {
        left: pad,
        top: pad,
        right: (w - pad).max(pad),
        bottom: (pad + badge_h).min(h),
    };
    let track_inset = scale_dip(4, safe_dpi).max(2);
    let track_top = (badge_rect.bottom + gap).min(h);
    let track_rect = RectI {
        left: track_inset.min(w),
        top: track_top,
        right: (w - track_inset).max(track_inset),
        bottom: (h - pad).max(track_top),
    };
    PopupLayout {
        width: w,
        height: h,
        dpi: safe_dpi,
        badge_rect,
        track_rect,
    }
}

/// Maps a client-space vertical coordinate `y` inside the pill track to `MIN_OPACITY..=255`.
/// Top of track maps to `255` (opaque); bottom maps to `MIN_OPACITY`.
pub(crate) fn opacity_from_popup_y(y: i32, track_top: i32, track_bottom: i32) -> u8 {
    if track_bottom <= track_top {
        return u8::MAX;
    }
    let ratio = (track_bottom - y) as f32 / (track_bottom - track_top) as f32;
    opacity_from_ratio(ratio)
}

/// Computes the screen-space rect for the vertical opacity popup next to `anchor` or at
/// `preferred_pt`, flipping left if needed and clamping inside the target monitor work area.
pub(crate) fn compute_popup_rect(
    anchor: NoteRect,
    monitors: &[MonitorRect],
    dpi: u32,
    preferred_pt: Option<(i32, i32)>,
) -> NoteRect {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    let w = scale_dip(POPUP_WIDTH_DIP, safe_dpi);
    let h = scale_dip(POPUP_HEIGHT_DIP, safe_dpi);
    let gap = scale_dip(POPUP_GAP_DIP, safe_dpi);

    let (ref_x, ref_y) = preferred_pt.unwrap_or((anchor.x + anchor.width / 2, anchor.y + h / 2));
    let monitor = monitors
        .iter()
        .copied()
        .find(|m| ref_x >= m.left && ref_x < m.right && ref_y >= m.top && ref_y < m.bottom)
        .or_else(|| {
            monitors.iter().copied().min_by_key(|m| {
                let (mcx, mcy) = m.center();
                let dx = i64::from(ref_x) - mcx;
                let dy = i64::from(ref_y) - mcy;
                dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
            })
        });

    let (mut x, mut y) = match preferred_pt {
        Some((sx, sy)) => (sx.saturating_add(scale_dip(8, safe_dpi)), sy.saturating_sub(h / 2)),
        None => (anchor.x.saturating_add(anchor.width).saturating_add(gap), anchor.y),
    };

    if let Some(mon) = monitor {
        if preferred_pt.is_none() && x.saturating_add(w) > mon.right {
            let flipped = anchor.x.saturating_sub(w).saturating_sub(gap);
            if flipped >= mon.left {
                x = flipped;
            }
        }
        let max_x = mon.right.saturating_sub(w).max(mon.left);
        let max_y = mon.bottom.saturating_sub(h).max(mon.top);
        x = x.clamp(mon.left, max_x);
        y = y.clamp(mon.top, max_y);
    }

    NoteRect {
        x,
        y,
        width: w,
        height: h,
    }
}

struct PopupInner {
    active: bool,
    note_id: NoteId,
    opacity: u8,
    committed_opacity: u8,
    theme_name: String,
    border_style: NoteBorderStyle,
    is_dark: bool,
    dpi: u32,
    layout: PopupLayout,
    badge_font: OwnedHFont,
    dragging: bool,
}

struct PopupWindowState {
    event_sink: OpacityPopupSink,
    inner: RefCell<PopupInner>,
}

struct CreateParams {
    state: *mut PopupWindowState,
    attached: bool,
}

/// Phone-volume-style floating vertical pill slider popover for adjusting a note's opacity.
pub struct OpacityPopupWindow {
    hwnd: HWND,
    _not_send_sync: PhantomData<Rc<()>>,
}

impl OpacityPopupWindow {
    /// Creates a hidden reusable opacity popover window.
    pub fn create(event_sink: OpacityPopupSink) -> windows::core::Result<Self> {
        ensure_popup_class_registered()?;
        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let dpi = system_dpi();
        let w = scale_dip(POPUP_WIDTH_DIP, dpi);
        let h = scale_dip(POPUP_HEIGHT_DIP, dpi);

        let state = Box::new(PopupWindowState {
            event_sink,
            inner: RefCell::new(PopupInner {
                active: false,
                note_id: String::new(),
                opacity: u8::MAX,
                committed_opacity: u8::MAX,
                theme_name: "pastel_yellow".to_string(),
                border_style: NoteBorderStyle::SoftMac,
                is_dark: false,
                dpi,
                layout: compute_popup_layout(w, h, dpi),
                badge_font: create_ui_font(dpi, 9, true),
                dragging: false,
            }),
        });

        let mut create_params = CreateParams {
            state: Box::into_raw(state),
            attached: false,
        };

        let ex_style: WINDOW_EX_STYLE = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        // SAFETY: Class `POPUP_CLASS` is registered; `create_params` stays alive on the stack
        // for synchronous `CreateWindowExW` execution.
        let hwnd = match unsafe {
            CreateWindowExW(
                ex_style,
                POPUP_CLASS,
                w!("RiNotesOpacity"),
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

        // Keep the slider popover fully opaque (alpha = 255) so it remains easy to grab even when
        // the target sticky note is dimmed down to `MIN_OPACITY`.
        // SAFETY: `hwnd` is a valid layered popup window owned by this struct.
        if let Err(err) = unsafe {
            SetLayeredWindowAttributes(hwnd, COLORKEY_TRANSPARENT, u8::MAX, LWA_COLORKEY)
        } {
            // SAFETY: Destroying `hwnd` invokes `WM_NCDESTROY`, freeing `PopupWindowState`.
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

    /// Shows and focuses the vertical opacity slider anchored beside `anchor` (or `preferred_pt`).
    #[allow(clippy::too_many_arguments)]
    pub fn show_for_note(
        &self,
        note_id: NoteId,
        opacity: u8,
        theme_name: &str,
        border_style: NoteBorderStyle,
        is_dark: bool,
        anchor: NoteRect,
        monitors: &[MonitorRect],
        preferred_pt: Option<(i32, i32)>,
    ) {
        let clamped = opacity.clamp(MIN_OPACITY, u8::MAX);
        let dpi = match preferred_pt {
            Some((px, py)) => rinotes_platform::monitors::dpi_for_point(px, py),
            None => rinotes_platform::monitors::dpi_for_rect(anchor),
        };
        let rect = compute_popup_rect(anchor, monitors, dpi, preferred_pt);

        if let Some(state) = window_state(self.hwnd) {
            let mut inner = state.inner.borrow_mut();
            inner.active = true;
            inner.note_id = note_id;
            inner.opacity = clamped;
            inner.committed_opacity = clamped;
            inner.theme_name = theme_name.to_string();
            inner.border_style = border_style;
            inner.is_dark = is_dark;
            inner.dragging = false;
            if inner.dpi != dpi {
                inner.dpi = dpi;
                inner.badge_font = create_ui_font(dpi, 9, true);
            }
            inner.layout = compute_popup_layout(rect.width, rect.height, dpi);
        }

        // SAFETY: `self.hwnd` is valid; reposition, show, and focus so clicking outside dismisses.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                SWP_NOZORDER,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Hides the popup and clears its active target note.
    pub fn hide(&self) {
        if let Some(state) = window_state(self.hwnd) {
            let mut inner = state.inner.borrow_mut();
            inner.active = false;
            inner.dragging = false;
        }
        // SAFETY: `self.hwnd` is a valid window owned by this process.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// Returns the note ID currently targeted while visible, if any.
    pub fn active_note_id(&self) -> Option<NoteId> {
        window_state(self.hwnd).and_then(|state| {
            let inner = state.inner.borrow();
            inner.active.then(|| inner.note_id.clone())
        })
    }
}

impl Drop for OpacityPopupWindow {
    fn drop(&mut self) {
        // SAFETY: Checking `IsWindow` prevents double-destroy; `WM_NCDESTROY` frees state.
        unsafe {
            if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn system_dpi() -> u32 {
    // SAFETY: `GetDpiForSystem` takes no pointers.
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 { 96 } else { dpi }
}

fn ensure_popup_class_registered() -> windows::core::Result<()> {
    let result = POPUP_CLASS_INIT.get_or_init(|| {
        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = match unsafe { GetModuleHandleW(None) } {
            Ok(h) => h,
            Err(err) => return Err(err.to_string()),
        };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: POPUP_CLASS,
            ..Default::default()
        };
        // SAFETY: `wc` is fully initialized with static class name `POPUP_CLASS`.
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

fn window_state<'a>(hwnd: HWND) -> Option<&'a PopupWindowState> {
    // SAFETY: `GWLP_USERDATA` holds `0` or a valid `PopupWindowState` pointer freed in `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        None
    } else {
        // SAFETY: Non-zero `ptr` points to a live `PopupWindowState` on the UI thread.
        Some(unsafe { &*(ptr as *const PopupWindowState) })
    }
}

fn emit_event(hwnd: HWND, event: OpacityPopupEvent) {
    let sink = window_state(hwnd).map(|s| s.event_sink.clone());
    if let Some(sink) = sink {
        sink(event);
    }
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

fn apply_opacity_from_y(hwnd: HWND, y: i32, commit: bool) {
    let payload = window_state(hwnd).and_then(|state| {
        let mut inner = state.inner.borrow_mut();
        if !inner.active {
            return None;
        }
        let next = opacity_from_popup_y(y, inner.layout.track_rect.top, inner.layout.track_rect.bottom);
        let changed = inner.opacity != next;
        inner.opacity = next;
        let should_commit = commit && inner.committed_opacity != next;
        if commit {
            inner.committed_opacity = next;
        }
        Some((inner.note_id.clone(), next, changed, should_commit))
    });
    if let Some((id, opacity, changed, should_commit)) = payload {
        if changed {
            // SAFETY: `hwnd` is valid; repaint updated fill level and percentage badge.
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            if !commit {
                emit_event(hwnd, OpacityPopupEvent::Preview { id: id.clone(), opacity });
            }
        }
        if should_commit {
            emit_event(hwnd, OpacityPopupEvent::Commit { id, opacity });
        }
    }
}

fn step_popup_opacity(hwnd: HWND, delta_steps: i32) {
    let payload = window_state(hwnd).and_then(|state| {
        let mut inner = state.inner.borrow_mut();
        if !inner.active {
            return None;
        }
        let next = step_opacity(inner.opacity, delta_steps);
        if inner.opacity == next && inner.committed_opacity == next {
            return None;
        }
        inner.opacity = next;
        inner.committed_opacity = next;
        Some((inner.note_id.clone(), next))
    });
    if let Some((id, opacity)) = payload {
        // SAFETY: `hwnd` is valid; repaint updated level.
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        emit_event(hwnd, OpacityPopupEvent::Commit { id, opacity });
    }
}

fn paint_popup(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: `hwnd` is receiving `WM_PAINT` and `ps` is writable stack storage.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let _paint_guard = PaintGuard { hwnd, ps: &ps };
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
            inner.layout,
            inner.opacity,
            PaperPalette::from_theme(&inner.theme_name),
            inner.border_style,
            inner.is_dark,
            inner.badge_font.0,
        )
    });
    let Some((layout, opacity, palette, border_style, is_dark, badge_hfont)) = snapshot else {
        return;
    };

    let border_color = palette.border_colorref_for(border_style);
    let border_w = PaperPalette::border_thickness_for(border_style, layout.dpi);
    let (badge_bg, track_bg, text_color, sun_dot_color) = if is_dark {
        (
            rgb_colorref(0x2C, 0x2C, 0x2E),
            rgb_colorref(0x3A, 0x3A, 0x3D),
            rgb_colorref(0xF5, 0xF5, 0xF7),
            rgb_colorref(0xE5, 0xE5, 0xEA),
        )
    } else {
        (COLOR_BADGE_BG, COLOR_TRACK_BG, COLOR_TEXT, COLOR_SUN_DOT)
    };

    let draw_scene = |target: HDC| {
        // SAFETY: Creating solid brushes/pen wrapped in RAII guards.
        let colorkey_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLORKEY_TRANSPARENT) });
        let client_rc = RECT {
            left: 0,
            top: 0,
            right: layout.width,
            bottom: layout.height,
        };
        // SAFETY: `target` is valid and `colorkey_brush` stays alive for `FillRect`.
        unsafe {
            let _ = FillRect(target, &client_rc, colorkey_brush.0);
        }

        // SAFETY: `CreateSolidBrush` takes a plain `COLORREF` value; ownership transfers to RAII.
        let badge_brush = OwnedHBrush(unsafe { CreateSolidBrush(badge_bg) });
        // SAFETY: See above.
        let track_brush = OwnedHBrush(unsafe { CreateSolidBrush(track_bg) });
        // SAFETY: See above.
        let fill_brush = OwnedHBrush(unsafe { CreateSolidBrush(palette.pin_head_colorref()) });
        // SAFETY: See above.
        let handle_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLOR_HANDLE_HIGHLIGHT) });
        // SAFETY: See above.
        let sun_brush = OwnedHBrush(unsafe { CreateSolidBrush(sun_dot_color) });
        // SAFETY: `CreatePen` takes value parameters; ownership transfers to RAII.
        let outline_pen = OwnedHPen(unsafe { CreatePen(PS_INSIDEFRAME, border_w, border_color) });
        // SAFETY: `GetStockObject(NULL_PEN)` returns a permanent stock object (must not be deleted).
        let null_pen = unsafe { GetStockObject(NULL_PEN) };
        // SAFETY: `GetStockObject(NULL_BRUSH)` returns a permanent stock object (must not be deleted).
        let null_brush = unsafe { GetStockObject(NULL_BRUSH) };

        // Top percentage readout mini-pill (e.g. "85%").
        let b = layout.badge_rect;
        if b.width() > 4 && b.height() > 4 {
            let br = b.height();
            {
                let _bg = SelectedGdiObject::select(target, badge_brush.0.into());
                let _pg = SelectedGdiObject::select(target, outline_pen.0.into());
                // SAFETY: `target` is valid with brush and pen selected.
                unsafe {
                    let _ = RoundRect(target, b.left, b.top, b.right, b.bottom, br, br);
                }
            }
            let pct = opacity_to_percent(opacity);
            let label = format!("{pct}%");
            let mut wide: Vec<u16> = label.encode_utf16().collect();
            let mut text_rc = RECT {
                left: b.left,
                top: b.top,
                right: b.right,
                bottom: b.bottom,
            };
            let _fg = SelectedGdiObject::select(target, badge_hfont.into());
            // SAFETY: `target`, `wide`, and `text_rc` are valid for `DrawTextW`.
            unsafe {
                let _ = SetBkMode(target, TRANSPARENT);
                let _ = SetTextColor(target, text_color);
                let _ = DrawTextW(
                    target,
                    &mut wide,
                    &mut text_rc,
                    DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );
            }
        }

        // Main vertical Control-Center capsule slider.
        let t = layout.track_rect;
        if t.width() > 8 && t.height() > 16 {
            let radius = t.width();
            // SAFETY: `rgn` is owned by `OwnedHRgn` and cleared with `SelectClipRgn(None)` before drop.
            let rgn = OwnedHRgn(unsafe {
                CreateRoundRectRgn(t.left, t.top, t.right + 1, t.bottom + 1, radius, radius)
            });
            // SAFETY: Selecting a valid region handle onto `target`.
            unsafe {
                let _ = SelectClipRgn(target, Some(rgn.0));
            }

            let track_rc = RECT {
                left: t.left,
                top: t.top,
                right: t.right,
                bottom: t.bottom,
            };
            // SAFETY: `target` is valid and clipped to `rgn`.
            unsafe {
                let _ = FillRect(target, &track_rc, track_brush.0);
            }

            let ratio = opacity_to_ratio(opacity);
            let fill_h = (t.height() as f32 * ratio).round() as i32;
            let fill_top =
                (t.bottom - fill_h.max(scale_dip(14, layout.dpi))).clamp(t.top, t.bottom);
            let fill_rc = RECT {
                left: t.left,
                top: fill_top,
                right: t.right,
                bottom: t.bottom,
            };
            // SAFETY: `target` is valid and clipped to `rgn`.
            unsafe {
                let _ = FillRect(target, &fill_rc, fill_brush.0);
            }

            // Crisp pill grip notch near the top of the active level.
            let grip_w = (t.width() / 2).max(10);
            let grip_h = scale_dip(3, layout.dpi).max(2);
            let grip_left = t.left + (t.width() - grip_w) / 2;
            let grip_top = (fill_top + scale_dip(5, layout.dpi)).min(t.bottom - grip_h - 14);
            if grip_top > t.top + 4 {
                let _bg = SelectedGdiObject::select(target, handle_brush.0.into());
                let _pg = SelectedGdiObject::select(target, null_pen);
                // SAFETY: `target` is valid with brush and pen selected.
                unsafe {
                    let _ = RoundRect(
                        target,
                        grip_left,
                        grip_top,
                        grip_left + grip_w,
                        grip_top + grip_h,
                        grip_h,
                        grip_h,
                    );
                }
            }

            // Minimal opacity indicator dot near bottom of capsule.
            let cx = (t.left + t.right) / 2;
            let dot_cy = t.bottom - scale_dip(10, layout.dpi);
            let dot_r = scale_dip(3, layout.dpi).max(2);
            {
                let _bg = SelectedGdiObject::select(target, sun_brush.0.into());
                let _pg = SelectedGdiObject::select(target, null_pen);
                // SAFETY: `target` is valid with `sun_brush` and `null_pen` selected.
                unsafe {
                    let _ = Ellipse(target, cx - dot_r, dot_cy - dot_r, cx + dot_r + 1, dot_cy + dot_r + 1);
                }
            }

            // SAFETY: Restore unclipped state before drawing outer border and dropping `rgn`.
            unsafe {
                let _ = SelectClipRgn(target, None);
            }

            let _bg = SelectedGdiObject::select(target, null_brush);
            let _pg = SelectedGdiObject::select(target, outline_pen.0.into());
            // SAFETY: `target` is valid with null brush and `outline_pen` selected.
            unsafe {
                let _ = RoundRect(target, t.left, t.top, t.right, t.bottom, radius, radius);
            }
        }
    };

    // SAFETY: `hdc` is a valid DC from `BeginPaint`.
    let mem_dc = OwnedMemDc(unsafe { CreateCompatibleDC(Some(hdc)) });
    if mem_dc.0.0.is_null() {
        draw_scene(hdc);
        return;
    }
    // SAFETY: `hdc` is valid and `width`/`height` are positive.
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

/// Window procedure for the floating vertical opacity slider popover.
///
/// # Safety
/// Invoked by Win32 with valid window message arguments matching `msg`.
unsafe extern "system" fn popup_wnd_proc(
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
                    // SAFETY: `CreateParams` lives on the stack in `OpacityPopupWindow::create`.
                    let params = unsafe { &mut *cs.lpCreateParams.cast::<CreateParams>() };
                    // SAFETY: Ownership transfers to `GWLP_USERDATA`; freed in `WM_NCDESTROY`.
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
                // SAFETY: Allocated with `Box::into_raw` in `OpacityPopupWindow::create`.
                unsafe {
                    drop(Box::from_raw(ptr as *mut PopupWindowState));
                }
            }
            // SAFETY: Delegate final teardown to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_popup(hwnd);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if loword(lparam.0 as usize) == HTCLIENT as u16 {
                // SAFETY: Shared system hand cursor applied during `WM_SETCURSOR`.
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
        WM_LBUTTONDOWN => {
            let (x, y) = extract_signed_coords(lparam);
            let inside = window_state(hwnd).is_some_and(|state| {
                let mut inner = state.inner.borrow_mut();
                if inner.active && inner.layout.track_rect.contains(x, y) {
                    inner.dragging = true;
                    true
                } else {
                    false
                }
            });
            if inside {
                // SAFETY: Capture vertical drag events until button release or capture loss.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                apply_opacity_from_y(hwnd, y, false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let dragging = window_state(hwnd).is_some_and(|s| s.inner.borrow().dragging);
            if dragging {
                let (_, y) = extract_signed_coords(lparam);
                apply_opacity_from_y(hwnd, y, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let was_dragging = window_state(hwnd).is_some_and(|state| {
                let mut inner = state.inner.borrow_mut();
                std::mem::replace(&mut inner.dragging, false)
            });
            if was_dragging {
                // SAFETY: Releases capture acquired in `WM_LBUTTONDOWN`.
                unsafe {
                    let _ = ReleaseCapture();
                }
                let (_, y) = extract_signed_coords(lparam);
                apply_opacity_from_y(hwnd, y, true);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            let pending_commit = window_state(hwnd).and_then(|state| {
                let mut inner = state.inner.borrow_mut();
                if std::mem::replace(&mut inner.dragging, false)
                    && inner.active
                    && inner.opacity != inner.committed_opacity
                {
                    inner.committed_opacity = inner.opacity;
                    Some((inner.note_id.clone(), inner.opacity))
                } else {
                    None
                }
            });
            if let Some((id, opacity)) = pending_commit {
                emit_event(hwnd, OpacityPopupEvent::Commit { id, opacity });
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
            if delta != 0 {
                step_popup_opacity(hwnd, if delta > 0 { 1 } else { -1 });
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                let id = window_state(hwnd)
                    .map(|s| s.inner.borrow().note_id.clone())
                    .unwrap_or_default();
                emit_event(
                    hwnd,
                    OpacityPopupEvent::Dismissed {
                        id,
                        deactivated: false,
                    },
                );
                return LRESULT(0);
            }
            if vk == VK_UP.0 {
                step_popup_opacity(hwnd, 1);
                return LRESULT(0);
            }
            if vk == VK_DOWN.0 {
                step_popup_opacity(hwnd, -1);
                return LRESULT(0);
            }
            // SAFETY: Forward unhandled keys to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ACTIVATE => {
            if loword(wparam.0) == WA_INACTIVE as u16 {
                let dismiss_id = window_state(hwnd).and_then(|s| {
                    let inner = s.inner.borrow();
                    inner.active.then(|| inner.note_id.clone())
                });
                if let Some(id) = dismiss_id {
                    emit_event(
                        hwnd,
                        OpacityPopupEvent::Dismissed {
                            id,
                            deactivated: true,
                        },
                    );
                }
            }
            // SAFETY: Delegate default activation handling to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        // SAFETY: Forward all other messages to default Win32 handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_from_popup_y_maps_bottom_to_min_and_top_to_opaque() {
        assert_eq!(opacity_from_popup_y(30, 30, 170), u8::MAX);
        assert_eq!(opacity_from_popup_y(0, 30, 170), u8::MAX);
        assert_eq!(opacity_from_popup_y(170, 30, 170), MIN_OPACITY);
        assert_eq!(opacity_from_popup_y(250, 30, 170), MIN_OPACITY);

        let mid = opacity_from_popup_y(100, 30, 170);
        assert!(mid > MIN_OPACITY && mid < u8::MAX);
    }

    #[test]
    fn compute_popup_rect_places_right_flips_left_and_clamps_to_monitor() {
        let monitor = MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let left_note = NoteRect {
            x: 100,
            y: 80,
            width: 280,
            height: 260,
        };
        let right_popup = compute_popup_rect(left_note, &[monitor], 96, None);
        assert_eq!(right_popup.x, 100 + 280 + POPUP_GAP_DIP);
        assert_eq!(right_popup.y, 80);
        assert_eq!(right_popup.width, POPUP_WIDTH_DIP);
        assert_eq!(right_popup.height, POPUP_HEIGHT_DIP);

        let edge_note = NoteRect {
            x: 1620,
            y: 1000,
            width: 280,
            height: 260,
        };
        let flipped = compute_popup_rect(edge_note, &[monitor], 96, None);
        assert_eq!(flipped.x, 1620 - POPUP_WIDTH_DIP - POPUP_GAP_DIP);
        assert_eq!(flipped.y, 1080 - POPUP_HEIGHT_DIP);

        let cursor_popup = compute_popup_rect(edge_note, &[monitor], 96, Some((1910, 50)));
        assert!(cursor_popup.x + cursor_popup.width <= monitor.right);
        assert!(cursor_popup.y >= monitor.top);
    }
}
