use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use rinotes_core::model::{Note, NoteId, Visibility};
use rinotes_core::settings::{
    AppSettings, MAX_AUTO_HIDE_MINUTES, MIN_AUTO_HIDE_MINUTES, step_opacity,
};
use rinotes_core::store::{DEFAULT_TITLE_MAX_CHARS, derive_title};
use rinotes_platform::monitors::enumerate_monitor_work_areas;
use rinotes_platform::raii::{OwnedHBrush, OwnedHFont, OwnedHIcon, OwnedHMenu};
use rinotes_platform::tray::load_app_icon;
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateSolidBrush, EndPaint, HBRUSH, HDC, InvalidateRect, OPAQUE,
    PAINTSTRUCT, ScreenToClient, SetBkColor, SetBkMode, SetTextColor,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CS_DBLCLKS, CallWindowProcW, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyWindow, EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL,
    GWLP_USERDATA, GWLP_WNDPROC, GetClientRect, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, HMENU, HTCLIENT, ICON_BIG, ICON_SMALL, IDC_ARROW,
    IDC_HAND, IDC_IBEAM, IDYES, IsIconic, IsWindow, IsWindowVisible, KillTimer, LoadCursorW,
    MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MF_SEPARATOR, MF_STRING, MINMAXINFO, MessageBoxW,
    MoveWindow, PostMessageW, RegisterClassExW, SM_CXICON, SM_CXSMICON, SW_HIDE, SW_RESTORE,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CAPTURECHANGED,
    WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_NCDESTROY, WM_NULL, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFONT,
    WM_SETICON, WM_SIZE, WM_TIMER, WNDCLASSEXW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_APPWINDOW, WS_MAXIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_THICKFRAME,
};
use windows::core::{PCWSTR, w};

use crate::mgr_layout::{
    ManagerHit, ManagerTab, NotesViewLayout, RectF, SettingsViewLayout, VisibilityFilter,
    compute_notes_view, compute_settings_view, hit_test_notes, hit_test_settings,
    opacity_from_vertical_slider,
};
use crate::mgr_paint::{D2dManagerRenderer, NotesRenderState, SettingsRenderState};
use crate::theme::{create_ui_font, rgb_colorref, scale_dip};
use crate::to_wide_null;

const MANAGER_WINDOW_CLASS: PCWSTR = w!("RiNotesManagerWindow");
const EDIT_FONT_PT: i32 = 9;
const EDIT_HEIGHT_DIP: f32 = 20.0;

const INITIAL_WIDTH_DIP: i32 = 400;
const INITIAL_HEIGHT_DIP: i32 = 640;

const MANAGER_WINDOW_STYLE: WINDOW_STYLE = WINDOW_STYLE(
    (WS_OVERLAPPEDWINDOW.0 & !WS_MAXIMIZEBOX.0 & !WS_THICKFRAME.0) | WS_CLIPCHILDREN.0,
);

const SETTING_DIM_STEP: i32 = 20;
const SCROLL_STEP_DIP: f32 = 48.0;

const ID_SEARCH_EDIT: usize = 201;

const WM_APP_FOCUS_SEARCH: u32 = WM_APP + 11;
const WM_APP_NEW_NOTE: u32 = WM_APP + 12;
const SAVED_BADGE_TIMER_ID: usize = 10;
const SAVED_BADGE_DURATION_MS: u32 = 2000;

const DWMWA_USE_IMMERSIVE_DARK_MODE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(20);
const DWMWA_CAPTION_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(35);
const DWMWA_TEXT_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(36);
const COLOR_WHITE: COLORREF = COLORREF(0x00FF_FFFF);
const COLOR_CAPTION_TEXT: COLORREF = COLORREF(0x0024_2120); // #202124
const COLOR_SEARCH_BG: COLORREF = rgb_colorref(0xF1, 0xF3, 0xF5);
const COLOR_TEXT_PRIMARY: COLORREF = rgb_colorref(0x20, 0x21, 0x24);

const CMD_OPEN: usize = 1;
const CMD_COLLAPSE_BUBBLE: usize = 2;
const CMD_DELETE: usize = 20;

static MANAGER_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// Events emitted by the dedicated [`ManagerWindow`] to the application controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerUiEvent {
    SearchChanged(String),
    NewNote,
    OpenNote(NoteId),
    CollapseToBubble(NoteId),
    HideNote(NoteId),
    CycleNoteTheme(NoteId),
    DeleteNote(NoteId),
    ShowAll,
    HideAll,
    SaveSettings(AppSettings),
}

/// Callback sink invoked synchronously on the UI thread for manager window actions.
pub type ManagerEventSink = Rc<dyn Fn(ManagerUiEvent)>;

struct EditSubclassState {
    original_proc: WNDPROC,
    parent: HWND,
}

struct ManagerInner {
    renderer: D2dManagerRenderer,
    search_edit: HWND,
    edit_font: OwnedHFont,
    white_brush: OwnedHBrush,
    search_bg_brush: OwnedHBrush,
    dpi: u32,
    tab: ManagerTab,
    filter: VisibilityFilter,
    notes_scroll_y: f32,
    settings_scroll_y: f32,
    notes: Vec<Note>,
    any_visible_notes: bool,
    selected_note_id: Option<NoteId>,
    settings: AppSettings,
    data_dir: String,
    search_focused: bool,
    has_search_text: bool,
    hovered: ManagerHit,
    pressed: ManagerHit,
    dragging_scrollbar: bool,
    scrollbar_grab_offset_dip: f32,
    dragging_opacity_slider: bool,
    opacity_drag_initial: Option<u8>,
    tracking_mouse: bool,
    show_saved_badge: bool,
}

struct ManagerWindowState {
    event_sink: ManagerEventSink,
    inner: RefCell<ManagerInner>,
}

struct CreateParams {
    state: *mut ManagerWindowState,
    attached: bool,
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

/// Dedicated Windows Sticky Notes–style Direct2D Manager & Settings window.
pub struct ManagerWindow {
    hwnd: HWND,
    // Keep icons alive strictly longer than `hwnd` (dropped after `DestroyWindow`).
    _big_icon: OwnedHIcon,
    _small_icon: OwnedHIcon,
    _not_send_sync: PhantomData<Rc<()>>,
}

impl ManagerWindow {
    /// Creates the Manager & Settings window (initially hidden; call `show_and_focus` to show).
    pub fn create(
        settings: &AppSettings,
        data_dir: String,
        event_sink: ManagerEventSink,
    ) -> windows::core::Result<Self> {
        ensure_manager_class_registered()?;
        let renderer = D2dManagerRenderer::new()?;

        // SAFETY: `GetSystemMetrics` takes an integer metric constant and reads system state only.
        let big_icon_px = unsafe { GetSystemMetrics(SM_CXICON) }.max(32);
        // SAFETY: `GetSystemMetrics` takes an integer metric constant and reads system state only.
        let small_icon_px = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        let big_icon = load_app_icon(big_icon_px)?;
        let small_icon = load_app_icon(small_icon_px)?;

        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let initial_dpi = system_dpi();
        let (win_w, win_h) = manager_outer_size_px(initial_dpi);
        let (x, y) = centered_origin_on_primary(win_w, win_h);

        let validated_settings = settings.clone().validated();
        let edit_font = create_ui_font(initial_dpi, EDIT_FONT_PT, false);
        // SAFETY: `CreateSolidBrush` takes a plain `COLORREF`; ownership transfers to RAII.
        let white_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLOR_WHITE) });
        // SAFETY: `CreateSolidBrush` takes a plain `COLORREF`; ownership transfers to RAII.
        let search_bg_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLOR_SEARCH_BG) });

        let state = Box::new(ManagerWindowState {
            event_sink,
            inner: RefCell::new(ManagerInner {
                renderer,
                search_edit: HWND::default(),
                edit_font,
                white_brush,
                search_bg_brush,
                dpi: initial_dpi,
                tab: ManagerTab::Notes,
                filter: VisibilityFilter::All,
                notes_scroll_y: 0.0,
                settings_scroll_y: 0.0,
                notes: Vec::new(),
                any_visible_notes: false,
                selected_note_id: None,
                settings: validated_settings,
                data_dir,
                search_focused: false,
                has_search_text: false,
                hovered: ManagerHit::None,
                pressed: ManagerHit::None,
                dragging_scrollbar: false,
                scrollbar_grab_offset_dip: 0.0,
                dragging_opacity_slider: false,
                opacity_drag_initial: None,
                tracking_mouse: false,
                show_saved_badge: false,
            }),
        });

        let mut create_params = CreateParams {
            state: Box::into_raw(state),
            attached: false,
        };

        // SAFETY: `MANAGER_WINDOW_CLASS` is registered; `create_params` stays alive on the stack
        // for the synchronous duration of `CreateWindowExW`.
        let hwnd = match unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                MANAGER_WINDOW_CLASS,
                w!("RiNotes"),
                MANAGER_WINDOW_STYLE,
                x,
                y,
                win_w,
                win_h,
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

        apply_dwm_titlebar_style(hwnd);
        // SAFETY: `hwnd` is valid; `big_icon` and `small_icon` are stored on the returned
        // `ManagerWindow` and remain alive until after `DestroyWindow` finishes in `Drop`.
        unsafe {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(big_icon.get().0 as isize)),
            );
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(small_icon.get().0 as isize)),
            );
        }

        let actual_dpi = window_dpi(hwnd, initial_dpi);
        let search_edit = match create_borderless_search_edit(hwnd, hinstance.into()) {
            Ok(edit) => edit,
            Err(err) => {
                // SAFETY: Destroying `hwnd` invokes `WM_NCDESTROY`, which frees state.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(err);
            }
        };

        let hfont = window_state(hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.dpi = actual_dpi;
            if actual_dpi != initial_dpi {
                inner.edit_font = create_ui_font(actual_dpi, EDIT_FONT_PT, false);
            }
            inner.search_edit = search_edit;
            inner.edit_font.0
        });

        if let Some(font) = hfont {
            apply_font_to_edit(search_edit, font);
        }

        if actual_dpi != initial_dpi {
            let (scaled_w, scaled_h) = manager_outer_size_px(actual_dpi);
            let (sx, sy) = centered_origin_on_primary(scaled_w, scaled_h);
            // SAFETY: `hwnd` is valid and owned by this `ManagerWindow`.
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    sx,
                    sy,
                    scaled_w,
                    scaled_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }

        sync_search_edit(hwnd);

        Ok(Self {
            hwnd,
            _big_icon: big_icon,
            _small_icon: small_icon,
            _not_send_sync: PhantomData,
        })
    }

    pub fn show_and_focus(&self) {
        // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
        invalidate(self.hwnd);
    }

    pub fn hide(&self) {
        // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn is_visible(&self) -> bool {
        // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
        unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    pub fn refresh_notes(&self, notes: &[&Note], any_visible_notes: bool) {
        let cloned: Vec<Note> = notes.iter().map(|n| (*n).clone()).collect();
        let client_dip = client_size_dip(self.hwnd);
        if let Some(state) = window_state(self.hwnd) {
            let mut inner = state.inner.borrow_mut();
            inner.notes = cloned;
            inner.any_visible_notes = any_visible_notes;
            if let Some(sel) = &inner.selected_note_id
                && !inner.notes.iter().any(|n| &n.id == sel)
            {
                inner.selected_note_id = None;
            }
            if let Some((w, h)) = client_dip {
                let layout = compute_notes_view(
                    w,
                    h,
                    &inner.notes,
                    inner.filter,
                    inner.has_search_text,
                    inner.notes_scroll_y,
                    inner.any_visible_notes,
                );
                inner.notes_scroll_y = layout.scroll_y;
            }
        }
        sync_search_edit(self.hwnd);
        invalidate(self.hwnd);
    }

    pub fn sync_settings(&self, settings: &AppSettings) {
        let validated = settings.clone().validated();
        if let Some(state) = window_state(self.hwnd) {
            state.inner.borrow_mut().settings = validated;
        }
        invalidate(self.hwnd);
    }

    /// Displays the `"Đã lưu ✓"` badge in the Settings header for 2 seconds after persistence succeeds.
    pub fn notify_settings_saved(&self) {
        let repaint = window_state(self.hwnd).is_some_and(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.show_saved_badge = true;
            inner.tab == ManagerTab::Settings
        });
        // SAFETY: `self.hwnd` is valid; arms/resets the 2-second saved badge timer.
        unsafe {
            let _ = SetTimer(
                Some(self.hwnd),
                SAVED_BADGE_TIMER_ID,
                SAVED_BADGE_DURATION_MS,
                None,
            );
        }
        if repaint {
            invalidate(self.hwnd);
        }
    }

    /// Hides the `"Đã lưu"` badge and cancels its auto-dismiss timer when saving fails.
    pub fn clear_saved_badge(&self) {
        // SAFETY: `self.hwnd` is valid; stopping an unarmed timer is a safe no-op.
        unsafe {
            if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                let _ = KillTimer(Some(self.hwnd), SAVED_BADGE_TIMER_ID);
            }
        }
        let repaint = window_state(self.hwnd).is_some_and(|state| {
            let mut inner = state.inner.borrow_mut();
            let was_shown = std::mem::replace(&mut inner.show_saved_badge, false);
            was_shown && inner.tab == ManagerTab::Settings
        });
        if repaint {
            invalidate(self.hwnd);
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for ManagerWindow {
    fn drop(&mut self) {
        // SAFETY: Checking `IsWindow` prevents double-destroy; `WM_NCDESTROY` frees state.
        // `_big_icon` and `_small_icon` drop strictly after `hwnd` is destroyed.
        unsafe {
            if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

pub(crate) fn px_to_dip(px: i32, dpi: u32) -> f32 {
    let safe_dpi = dpi.max(96) as f32;
    px as f32 * 96.0 / safe_dpi
}

pub(crate) fn dip_to_px(dip: f32, dpi: u32) -> i32 {
    let safe_dpi = dpi.max(96) as f32;
    (dip * safe_dpi / 96.0).round() as i32
}

pub(crate) const fn should_show_edit(tab: ManagerTab, focused: bool, has_text: bool) -> bool {
    matches!(tab, ManagerTab::Notes) && (focused || has_text)
}

pub(crate) fn hovered_card_id(hit: &ManagerHit) -> Option<&str> {
    match hit {
        ManagerHit::CardBody(id)
        | ManagerHit::CardMore(id)
        | ManagerHit::CardColor(id)
        | ManagerHit::CardToggleVisibility(id) => Some(id.as_str()),
        _ => None,
    }
}

pub(crate) fn adjust_setting_dimension(current: i32, delta: i32, is_width: bool) -> i32 {
    let mut dummy = AppSettings::default();
    if is_width {
        dummy.default_width = current.saturating_add(delta);
    } else {
        dummy.default_height = current.saturating_add(delta);
    }
    let validated = dummy.validated();
    if is_width {
        validated.default_width
    } else {
        validated.default_height
    }
}

/// Adjusts auto-hide timeout minutes (`±1` below `15` min, `±5` at or above `15` min),
/// clamping cleanly to `MIN_AUTO_HIDE_MINUTES..=MAX_AUTO_HIDE_MINUTES`.
pub(crate) fn adjust_auto_hide_minutes(current: u32, is_plus: bool) -> u32 {
    let next = if is_plus {
        if current < 15 {
            current.saturating_add(1)
        } else {
            current.saturating_add(5)
        }
    } else if current <= 15 {
        current.saturating_sub(1)
    } else {
        current.saturating_sub(5)
    };
    next.clamp(MIN_AUTO_HIDE_MINUTES, MAX_AUTO_HIDE_MINUTES)
}

pub(crate) fn scrollbar_scroll_from_thumb_top(
    desired_thumb_top: f32,
    track: RectF,
    thumb_height: f32,
    max_scroll: f32,
) -> f32 {
    let scrollable = track.height() - thumb_height;
    if scrollable <= 0.5 || max_scroll <= 0.0 {
        return 0.0;
    }
    let ratio = ((desired_thumb_top - track.top) / scrollable).clamp(0.0, 1.0);
    ratio * max_scroll
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn system_dpi() -> u32 {
    // SAFETY: `GetDpiForSystem` takes no pointers.
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 { 96 } else { dpi }
}

fn window_dpi(hwnd: HWND, fallback: u32) -> u32 {
    // SAFETY: `GetDpiForWindow` accepts a valid `HWND`.
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => fallback.max(96),
        dpi => dpi,
    }
}

fn manager_outer_size_px(dpi: u32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: scale_dip(INITIAL_WIDTH_DIP, dpi),
        bottom: scale_dip(INITIAL_HEIGHT_DIP, dpi),
    };
    // SAFETY: `rect` is valid writable stack storage; falls back to client size
    // if `AdjustWindowRectExForDpi` fails.
    let _ = unsafe {
        AdjustWindowRectExForDpi(
            &mut rect,
            MANAGER_WINDOW_STYLE,
            false,
            WS_EX_APPWINDOW,
            dpi,
        )
    };
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn centered_origin_on_primary(win_w: i32, win_h: i32) -> (i32, i32) {
    let Some(primary) = enumerate_monitor_work_areas().into_iter().next() else {
        return (100, 100);
    };
    let x = primary.left + (primary.width() - win_w).max(0) / 2;
    let y = primary.top + (primary.height() - win_h).max(0) / 2;
    (x, y)
}

fn apply_dwm_titlebar_style(hwnd: HWND) {
    let dark_mode: i32 = 0;
    let caption_color: COLORREF = COLOR_WHITE;
    let text_color: COLORREF = COLOR_CAPTION_TEXT;
    // SAFETY: Each attribute value is a stack primitive matching the exact DWM attribute size;
    // errors are ignored on older Windows 10 builds that do not support caption/text colors.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_mode as *const i32).cast::<c_void>(),
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            (&caption_color as *const COLORREF).cast::<c_void>(),
            size_of::<COLORREF>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            (&text_color as *const COLORREF).cast::<c_void>(),
            size_of::<COLORREF>() as u32,
        );
    }
}

fn ensure_manager_class_registered() -> windows::core::Result<()> {
    let result = MANAGER_CLASS_INIT.get_or_init(|| {
        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = match unsafe { GetModuleHandleW(None) } {
            Ok(h) => h,
            Err(err) => return Err(err.to_string()),
        };
        // SAFETY: Loading standard system arrow cursor takes no untrusted pointer.
        let cursor = match unsafe { LoadCursorW(None, IDC_ARROW) } {
            Ok(c) => c,
            Err(err) => return Err(err.to_string()),
        };

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(manager_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            hbrBackground: HBRUSH::default(),
            lpszClassName: MANAGER_WINDOW_CLASS,
            ..Default::default()
        };

        // SAFETY: `wc` is fully initialized with static class name `MANAGER_WINDOW_CLASS`.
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

fn create_borderless_search_edit(
    parent: HWND,
    hinstance: windows::Win32::Foundation::HINSTANCE,
) -> windows::core::Result<HWND> {
    // SAFETY: `parent` is a valid parent window, `EDIT` is a standard Win32 class, and
    // `ID_SEARCH_EDIT` is unique within `parent`. No `WS_BORDER` for a crisp flat search box.
    let edit = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            10,
            10,
            Some(parent),
            Some(HMENU(ID_SEARCH_EDIT as *mut c_void)),
            Some(hinstance),
            None,
        )?
    };

    // SAFETY: Populate `EditSubclassState` and store it in `GWLP_USERDATA` before replacing
    // `GWLP_WNDPROC` so `edit_subclass_proc` never observes uninitialized user data.
    // `edit_subclass_proc` restores the original `WNDPROC` and frees the state in `WM_NCDESTROY`.
    unsafe {
        let original_raw = GetWindowLongPtrW(edit, GWLP_WNDPROC);
        let original_proc: WNDPROC = if original_raw == 0 {
            None
        } else {
            Some(std::mem::transmute::<
                usize,
                unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            >(original_raw as usize))
        };
        let state = Box::new(EditSubclassState {
            original_proc,
            parent,
        });
        SetWindowLongPtrW(edit, GWLP_USERDATA, Box::into_raw(state) as isize);
        SetWindowLongPtrW(
            edit,
            GWLP_WNDPROC,
            edit_subclass_proc as *const () as usize as isize,
        );
    }

    Ok(edit)
}

/// Subclassed window procedure for the borderless `search_edit` control.
///
/// # Safety
/// Invoked by Win32 with valid window message arguments matching `msg`.
unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: `GWLP_USERDATA` holds either `0` or a valid `EditSubclassState` pointer freed once
    // in `WM_NCDESTROY` below.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        // SAFETY: No subclass state remains; forward to default window proc.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: Non-zero `ptr` points to a live `EditSubclassState` owned by this child `EDIT`.
    let (original_proc, parent) = unsafe {
        let state = &*(ptr as *const EditSubclassState);
        (state.original_proc, state.parent)
    };

    match msg {
        WM_NCDESTROY => {
            // SAFETY: Clear `GWLP_USERDATA`, restore original `WNDPROC`, and free subclass state.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                if let Some(orig) = original_proc {
                    SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig as usize as isize);
                }
                drop(Box::from_raw(ptr as *mut EditSubclassState));
                CallWindowProcW(original_proc, hwnd, msg, wparam, lparam)
            }
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            // SAFETY: `GetKeyState` takes a virtual key code integer.
            let ctrl_down = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            if ctrl_down && (vk == b'F' as u16 || vk == b'N' as u16) {
                let app_msg = if vk == b'F' as u16 {
                    WM_APP_FOCUS_SEARCH
                } else {
                    WM_APP_NEW_NOTE
                };
                // SAFETY: `parent` is the owning `ManagerWindow` alive while child exists.
                unsafe {
                    let _ = PostMessageW(Some(parent), app_msg, WPARAM(0), LPARAM(0));
                }
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                // SAFETY: Clears text (triggering `EN_CHANGE`) and returns focus to parent.
                unsafe {
                    let _ = SetWindowTextW(hwnd, w!(""));
                    let _ = SetFocus(Some(parent));
                }
                return LRESULT(0);
            }
            // SAFETY: Forward other keys to original `EDIT` window proc.
            unsafe { CallWindowProcW(original_proc, hwnd, msg, wparam, lparam) }
        }
        WM_CHAR => {
            // Swallow Ctrl+F (0x06), LF (0x0A), CR (0x0D), Ctrl+N (0x0E), and Esc (0x1B)
            // so single-line `EDIT` never emits a system beep or inserts control glyphs.
            if matches!(wparam.0, 0x06 | 0x0A | 0x0D | 0x0E | 0x1B) {
                return LRESULT(0);
            }
            // SAFETY: Forward all other characters to original `EDIT` window proc.
            unsafe { CallWindowProcW(original_proc, hwnd, msg, wparam, lparam) }
        }
        // SAFETY: Forward all other messages to original `EDIT` window proc.
        _ => unsafe { CallWindowProcW(original_proc, hwnd, msg, wparam, lparam) },
    }
}

fn window_state<'a>(hwnd: HWND) -> Option<&'a ManagerWindowState> {
    // SAFETY: `GWLP_USERDATA` is only ever set to a valid heap-allocated `ManagerWindowState`
    // in `WM_NCCREATE` and cleared to `0` in `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        None
    } else {
        // SAFETY: Non-zero `ptr` points to a live `ManagerWindowState` on the UI thread until
        // `WM_NCDESTROY`. Callers must drop `RefCell` borrows before Win32 calls or event sinks.
        Some(unsafe { &*(ptr as *const ManagerWindowState) })
    }
}

fn client_size_px(hwnd: HWND) -> Option<(u32, u32)> {
    let mut rc = RECT::default();
    // SAFETY: `hwnd` is valid and `rc` is writable stack storage.
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return None;
    }
    Some((
        (rc.right - rc.left).max(0) as u32,
        (rc.bottom - rc.top).max(0) as u32,
    ))
}

fn client_size_dip(hwnd: HWND) -> Option<(f32, f32)> {
    let (pw, ph) = client_size_px(hwnd)?;
    let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
    Some((px_to_dip(pw as i32, dpi), px_to_dip(ph as i32, dpi)))
}

fn compute_current_notes_layout(hwnd: HWND) -> Option<NotesViewLayout> {
    let (w, h) = client_size_dip(hwnd)?;
    let state = window_state(hwnd)?;
    let inner = state.inner.borrow();
    Some(compute_notes_view(
        w,
        h,
        &inner.notes,
        inner.filter,
        inner.has_search_text,
        inner.notes_scroll_y,
        inner.any_visible_notes,
    ))
}

fn compute_current_settings_layout(hwnd: HWND) -> Option<SettingsViewLayout> {
    let (w, h) = client_size_dip(hwnd)?;
    let state = window_state(hwnd)?;
    let inner = state.inner.borrow();
    Some(compute_settings_view(w, h, inner.settings_scroll_y))
}

fn apply_font_to_edit(edit: HWND, hfont: windows::Win32::Graphics::Gdi::HFONT) {
    if !edit.0.is_null() {
        // SAFETY: `edit` is a valid child control and `hfont` outlives this call.
        unsafe {
            let _ = SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(hfont.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }
}

fn position_edit_in_rect(edit: HWND, rect: RectF, dpi: u32, visible: bool) {
    if edit.0.is_null() {
        return;
    }
    let width_px = dip_to_px(rect.width(), dpi);
    let can_show = visible && width_px > 4;
    if can_show {
        let edit_h_dip = EDIT_HEIGHT_DIP.min(rect.height()).max(14.0);
        let top_dip = rect.center_y() - edit_h_dip * 0.5;
        let x = dip_to_px(rect.left, dpi);
        let y = dip_to_px(top_dip, dpi);
        let h = dip_to_px(edit_h_dip, dpi).max(1);
        // SAFETY: `edit` is a valid child `EDIT` owned by `ManagerWindow`.
        unsafe {
            let _ = MoveWindow(edit, x, y, width_px, h, true);
            let _ = ShowWindow(edit, SW_SHOW);
        }
    } else {
        // SAFETY: `edit` is a valid child `EDIT` owned by `ManagerWindow`.
        unsafe {
            let _ = ShowWindow(edit, SW_HIDE);
        }
    }
}

fn sync_search_edit(hwnd: HWND) {
    let snapshot = {
        let Some((w, h)) = client_size_dip(hwnd) else {
            return;
        };
        let Some(state) = window_state(hwnd) else {
            return;
        };
        let inner = state.inner.borrow();
        let layout = compute_notes_view(
            w,
            h,
            &inner.notes,
            inner.filter,
            inner.has_search_text,
            inner.notes_scroll_y,
            inner.any_visible_notes,
        );
        (
            inner.search_edit,
            inner.dpi,
            should_show_edit(inner.tab, inner.search_focused, inner.has_search_text),
            layout.search_edit_rect,
        )
    };
    let (search_edit, dpi, show_search, search_rect) = snapshot;
    position_edit_in_rect(search_edit, search_rect, dpi, show_search);
}

fn focus_search(hwnd: HWND) {
    let edit_hwnd = window_state(hwnd).map(|state| {
        let mut inner = state.inner.borrow_mut();
        if inner.tab != ManagerTab::Notes {
            inner.tab = ManagerTab::Notes;
            inner.hovered = ManagerHit::None;
            inner.pressed = ManagerHit::None;
        }
        inner.search_focused = true;
        inner.search_edit
    });
    sync_search_edit(hwnd);
    if let Some(edit) = edit_hwnd
        && !edit.0.is_null()
    {
        // SAFETY: `edit` is a valid visible child `EDIT` owned by `hwnd`.
        unsafe {
            let _ = SetFocus(Some(edit));
        }
    }
    invalidate(hwnd);
}

fn read_window_text(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    // SAFETY: `hwnd` is a valid window handle.
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    // SAFETY: `buf` is writable storage of `len + 1` UTF-16 code units.
    let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if copied <= 0 {
        return String::new();
    }
    let count = (copied as usize).min(buf.len());
    String::from_utf16_lossy(&buf[..count])
}

fn invalidate(hwnd: HWND) {
    // SAFETY: `hwnd` is valid; Direct2D paints the entire client area so skip erase.
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn emit_event(hwnd: HWND, event: ManagerUiEvent) {
    let sink = window_state(hwnd).map(|state| state.event_sink.clone());
    if let Some(sink) = sink {
        sink(event);
    }
}

fn hit_test_active_tab(hwnd: HWND, dip_x: f32, dip_y: f32) -> ManagerHit {
    let tab = window_state(hwnd).map_or(ManagerTab::Notes, |s| s.inner.borrow().tab);
    match tab {
        ManagerTab::Notes => compute_current_notes_layout(hwnd)
            .map_or(ManagerHit::None, |l| hit_test_notes(&l, dip_x, dip_y)),
        ManagerTab::Settings => compute_current_settings_layout(hwnd)
            .map_or(ManagerHit::None, |l| hit_test_settings(&l, dip_x, dip_y)),
    }
}

fn active_scrollbar_metrics(hwnd: HWND) -> Option<(ManagerTab, RectF, RectF, f32)> {
    let tab = window_state(hwnd).map_or(ManagerTab::Notes, |s| s.inner.borrow().tab);
    match tab {
        ManagerTab::Notes => {
            let l = compute_current_notes_layout(hwnd)?;
            Some((tab, l.scrollbar_track?, l.scrollbar_thumb?, l.max_scroll))
        }
        ManagerTab::Settings => {
            let l = compute_current_settings_layout(hwnd)?;
            Some((tab, l.scrollbar_track?, l.scrollbar_thumb?, l.max_scroll))
        }
    }
}

fn update_hover(hwnd: HWND, dip_x: f32, dip_y: f32) -> bool {
    let new_hit = hit_test_active_tab(hwnd, dip_x, dip_y);
    window_state(hwnd).is_some_and(|state| {
        let mut inner = state.inner.borrow_mut();
        if inner.hovered != new_hit {
            inner.hovered = new_hit;
            true
        } else {
            false
        }
    })
}

fn request_mouse_leave(hwnd: HWND) {
    let already_tracking = window_state(hwnd).is_some_and(|state| {
        let mut inner = state.inner.borrow_mut();
        if inner.tracking_mouse {
            true
        } else {
            inner.tracking_mouse = true;
            false
        }
    });
    if already_tracking {
        return;
    }
    let mut tme = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: `hwnd` is valid and `tme` is a properly sized initialized stack struct.
    if unsafe { TrackMouseEvent(&mut tme) }.is_err()
        && let Some(state) = window_state(hwnd)
    {
        state.inner.borrow_mut().tracking_mouse = false;
    }
}

fn apply_setting_update(hwnd: HWND, mutate: impl FnOnce(&mut AppSettings)) {
    let validated = window_state(hwnd).map(|state| {
        let mut inner = state.inner.borrow_mut();
        let mut next = inner.settings.clone();
        mutate(&mut next);
        let validated = next.validated();
        inner.settings = validated.clone();
        validated
    });
    if let Some(validated) = validated {
        emit_event(hwnd, ManagerUiEvent::SaveSettings(validated));
        invalidate(hwnd);
    }
}

fn confirm_and_delete_note(hwnd: HWND, note_id: NoteId) {
    let title = window_state(hwnd).and_then(|state| {
        state
            .inner
            .borrow()
            .notes
            .iter()
            .find(|n| n.id == note_id)
            .map(|n| {
                if n.content.trim().is_empty() {
                    "Ghi chú trống".to_string()
                } else {
                    derive_title(&n.content, DEFAULT_TITLE_MAX_CHARS)
                }
            })
    });
    let display_title = title.unwrap_or_else(|| note_id.clone());
    let prompt = format!("Bạn có chắc chắn muốn xóa vĩnh viễn ghi chú \"{display_title}\"?");
    let prompt_wide = to_wide_null(&prompt);

    // SAFETY: `hwnd` is valid, `prompt_wide` is NUL-terminated UTF-16, and no `RefCell` borrow
    // is held across the modal `MessageBoxW` loop.
    let answer = unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(prompt_wide.as_ptr()),
            w!("Xác nhận xóa ghi chú"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    };
    if answer == IDYES {
        emit_event(hwnd, ManagerUiEvent::DeleteNote(note_id));
    }
}

fn append_menu_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    label: &str,
) -> Option<()> {
    let wide = to_wide_null(label);
    // SAFETY: `menu` is a valid popup menu handle and `wide` is NUL-terminated UTF-16 alive
    // during `AppendMenuW`.
    unsafe { AppendMenuW(menu, MF_STRING, id, PCWSTR(wide.as_ptr())) }.ok()
}

fn append_menu_separator(menu: windows::Win32::UI::WindowsAndMessaging::HMENU) -> Option<()> {
    // SAFETY: `menu` is a valid popup menu handle; `MF_SEPARATOR` ignores the text pointer.
    unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }.ok()
}

fn can_collapse_to_bubble(visibility: Visibility) -> bool {
    matches!(visibility, Visibility::Expanded | Visibility::RolledUp)
}

fn show_card_context_menu(hwnd: HWND, note_id: NoteId, screen_pt: POINT) {
    let visibility = window_state(hwnd).and_then(|state| {
        let mut inner = state.inner.borrow_mut();
        inner.selected_note_id = Some(note_id.clone());
        inner
            .notes
            .iter()
            .find(|n| n.id == note_id)
            .map(|n| n.visibility)
    });
    let Some(visibility) = visibility else {
        return;
    };
    invalidate(hwnd);

    // SAFETY: Creating a new popup menu takes no pointers; ownership transfers to `OwnedHMenu`.
    let Some(menu) = unsafe { CreatePopupMenu() }.ok().map(OwnedHMenu::new) else {
        return;
    };

    if append_menu_item(menu.get(), CMD_OPEN, "Mở / Đưa lên trước").is_none() {
        return;
    }
    if can_collapse_to_bubble(visibility)
        && append_menu_item(menu.get(), CMD_COLLAPSE_BUBBLE, "Thu thành bong bóng").is_none()
    {
        return;
    }
    if append_menu_separator(menu.get()).is_none()
        || append_menu_item(menu.get(), CMD_DELETE, "Xóa ghi chú...").is_none()
    {
        return;
    }

    // SAFETY: Focusing `hwnd` before `TrackPopupMenu` ensures clicking outside dismisses cleanly.
    // No `RefCell` borrow is held across this modal menu loop.
    let selected = unsafe {
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu.get(),
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            screen_pt.x,
            screen_pt.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        cmd.0 as usize
    };

    match selected {
        CMD_OPEN => emit_event(hwnd, ManagerUiEvent::OpenNote(note_id)),
        CMD_COLLAPSE_BUBBLE => emit_event(hwnd, ManagerUiEvent::CollapseToBubble(note_id)),
        CMD_DELETE => confirm_and_delete_note(hwnd, note_id),
        _ => {}
    }
}

fn dispatch_hit_action(hwnd: HWND, hit: ManagerHit) {
    match hit {
        ManagerHit::None
        | ManagerHit::ScrollbarTrack
        | ManagerHit::ScrollbarThumb
        | ManagerHit::SearchBox
        | ManagerHit::CardBody(_) => {}
        ManagerHit::NewNote => emit_event(hwnd, ManagerUiEvent::NewNote),
        ManagerHit::SearchClear => {
            let search_hwnd = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.hovered = ManagerHit::None;
                inner.search_edit
            });
            if let Some(search_edit) = search_hwnd {
                // SAFETY: `search_edit` is a valid child `EDIT`; triggers `EN_CHANGE` cleanly.
                unsafe {
                    let _ = SetWindowTextW(search_edit, w!(""));
                }
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::OpenSettings => {
            let search_hwnd = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.tab = ManagerTab::Settings;
                inner.search_focused = false;
                inner.hovered = ManagerHit::None;
                inner.pressed = ManagerHit::None;
                inner.search_edit
            });
            if let Some(s) = search_hwnd {
                // SAFETY: Hide child `EDIT` and return focus to parent on Settings tab.
                unsafe {
                    let _ = ShowWindow(s, SW_HIDE);
                    let _ = SetFocus(Some(hwnd));
                }
            }
            invalidate(hwnd);
        }
        ManagerHit::BackToNotes => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.tab = ManagerTab::Notes;
                inner.hovered = ManagerHit::None;
                inner.pressed = ManagerHit::None;
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::FilterChip(filter) => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.filter = filter;
                inner.notes_scroll_y = 0.0;
            }
            invalidate(hwnd);
        }
        ManagerHit::ToggleAllVisibility => {
            let any_visible =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().any_visible_notes);
            let event = if any_visible {
                ManagerUiEvent::HideAll
            } else {
                ManagerUiEvent::ShowAll
            };
            emit_event(hwnd, event);
        }
        ManagerHit::CardMore(id) => {
            let anchor = compute_current_notes_layout(hwnd).and_then(|layout| {
                layout
                    .cards
                    .iter()
                    .find(|c| c.note_id == id)
                    .map(|c| (c.more_btn.left, c.more_btn.bottom))
            });
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let mut pt = match anchor {
                Some((ax, ay)) => POINT {
                    x: dip_to_px(ax, dpi),
                    y: dip_to_px(ay + 2.0, dpi),
                },
                None => POINT { x: 0, y: 0 },
            };
            // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
            unsafe {
                let _ = ClientToScreen(hwnd, &mut pt);
            }
            show_card_context_menu(hwnd, id, pt);
        }
        ManagerHit::CardColor(id) => {
            emit_event(hwnd, ManagerUiEvent::CycleNoteTheme(id));
        }
        ManagerHit::CardToggleVisibility(id) => {
            let visibility = window_state(hwnd).and_then(|state| {
                state
                    .inner
                    .borrow()
                    .notes
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| n.visibility)
            });
            if let Some(vis) = visibility {
                let event = if vis == Visibility::Hidden {
                    ManagerUiEvent::OpenNote(id)
                } else {
                    ManagerUiEvent::HideNote(id)
                };
                emit_event(hwnd, event);
            }
        }
        ManagerHit::SettingStartupToggle => {
            apply_setting_update(hwnd, |s| {
                s.launch_on_startup = !s.launch_on_startup;
            });
        }
        ManagerHit::SettingAutoHideToggle => {
            apply_setting_update(hwnd, |s| {
                s.auto_hide_enabled = !s.auto_hide_enabled;
            });
        }
        ManagerHit::SettingAutoHidePreset(mins) => {
            apply_setting_update(hwnd, |s| {
                s.auto_hide_enabled = true;
                s.auto_hide_minutes = mins;
            });
        }
        ManagerHit::SettingAutoHideMinus => {
            apply_setting_update(hwnd, |s| {
                s.auto_hide_enabled = true;
                s.auto_hide_minutes = adjust_auto_hide_minutes(s.auto_hide_minutes, false);
            });
        }
        ManagerHit::SettingAutoHidePlus => {
            apply_setting_update(hwnd, |s| {
                s.auto_hide_enabled = true;
                s.auto_hide_minutes = adjust_auto_hide_minutes(s.auto_hide_minutes, true);
            });
        }
        ManagerHit::SettingAlwaysOnTopToggle => {
            apply_setting_update(hwnd, |s| {
                s.default_always_on_top = !s.default_always_on_top;
            });
        }
        ManagerHit::SettingWidthMinus => {
            apply_setting_update(hwnd, |s| {
                s.default_width = adjust_setting_dimension(s.default_width, -SETTING_DIM_STEP, true);
            });
        }
        ManagerHit::SettingWidthPlus => {
            apply_setting_update(hwnd, |s| {
                s.default_width = adjust_setting_dimension(s.default_width, SETTING_DIM_STEP, true);
            });
        }
        ManagerHit::SettingHeightMinus => {
            apply_setting_update(hwnd, |s| {
                s.default_height =
                    adjust_setting_dimension(s.default_height, -SETTING_DIM_STEP, false);
            });
        }
        ManagerHit::SettingHeightPlus => {
            apply_setting_update(hwnd, |s| {
                s.default_height =
                    adjust_setting_dimension(s.default_height, SETTING_DIM_STEP, false);
            });
        }
        ManagerHit::SettingTheme(theme) => {
            apply_setting_update(hwnd, |s| {
                s.default_style.theme = theme;
            });
        }
        ManagerHit::SettingOpacitySlider => {}
    }
}

fn handle_paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: `hwnd` is valid; `BeginPaint` is always paired with `EndPaint` via `PaintGuard`.
    let _hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let _guard = PaintGuard { hwnd, ps: &ps };

    let Some((phys_w, phys_h)) = client_size_px(hwnd) else {
        return;
    };
    if phys_w == 0 || phys_h == 0 {
        return;
    }

    let Some(state) = window_state(hwnd) else {
        return;
    };
    let mut inner = state.inner.borrow_mut();
    let dpi = inner.dpi;
    let dip_w = px_to_dip(phys_w as i32, dpi);
    let dip_h = px_to_dip(phys_h as i32, dpi);

    match inner.tab {
        ManagerTab::Notes => {
            let layout = compute_notes_view(
                dip_w,
                dip_h,
                &inner.notes,
                inner.filter,
                inner.has_search_text,
                inner.notes_scroll_y,
                inner.any_visible_notes,
            );
            inner.notes_scroll_y = layout.scroll_y;
            let total_notes_count = if inner.has_search_text {
                inner.notes.len().max(1)
            } else {
                inner.notes.len()
            };
            let hover = inner.hovered.clone();
            let pressed = inner.pressed.clone();
            let hovered_card = hovered_card_id(&hover).map(str::to_string);
            let selected_card = inner.selected_note_id.clone();
            let render_state = NotesRenderState {
                filter: inner.filter,
                search_focused: inner.search_focused,
                has_search_text: inner.has_search_text,
                hover: &hover,
                pressed: &pressed,
                hovered_card: hovered_card.as_deref(),
                selected_card: selected_card.as_deref(),
                total_notes_count,
                now_secs: now_unix_secs(),
            };
            let _ = inner
                .renderer
                .paint_notes_view(hwnd, phys_w, phys_h, dpi, &layout, &render_state);
        }
        ManagerTab::Settings => {
            let layout = compute_settings_view(dip_w, dip_h, inner.settings_scroll_y);
            inner.settings_scroll_y = layout.scroll_y;
            let settings = inner.settings.clone();
            let data_dir = inner.data_dir.clone();
            let saved_badge_visible = inner.show_saved_badge;
            let hover = inner.hovered.clone();
            let pressed = inner.pressed.clone();
            let render_state = SettingsRenderState {
                settings: &settings,
                data_dir_display: &data_dir,
                saved_badge_visible,
                hover: &hover,
                pressed: &pressed,
            };
            let _ = inner
                .renderer
                .paint_settings_view(hwnd, phys_w, phys_h, dpi, &layout, &render_state);
        }
    }
}

fn handle_command(hwnd: HWND, wparam: WPARAM) {
    let id = loword(wparam.0) as usize;
    let notif = hiword(wparam.0) as u32;

    match (id, notif) {
        (ID_SEARCH_EDIT, EN_SETFOCUS) => {
            let search_hwnd = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.search_focused = true;
                inner.search_edit
            });
            sync_search_edit(hwnd);
            if let Some(search_edit) = search_hwnd
                && !search_edit.0.is_null()
            {
                // SAFETY: `search_edit` is a valid child `EDIT`; repaint background immediately.
                unsafe {
                    let _ = InvalidateRect(Some(search_edit), None, true);
                }
            }
            invalidate(hwnd);
        }
        (ID_SEARCH_EDIT, EN_KILLFOCUS) => {
            let search_hwnd = window_state(hwnd).map(|s| s.inner.borrow().search_edit);
            let has_text = search_hwnd.is_some_and(|h| !read_window_text(h).is_empty());
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.search_focused = false;
                inner.has_search_text = has_text;
            }
            sync_search_edit(hwnd);
            if let Some(search_edit) = search_hwnd
                && !search_edit.0.is_null()
            {
                // SAFETY: `search_edit` is a valid child `EDIT`; repaint background immediately.
                unsafe {
                    let _ = InvalidateRect(Some(search_edit), None, true);
                }
            }
            invalidate(hwnd);
        }
        (ID_SEARCH_EDIT, EN_CHANGE) => {
            let search_hwnd = window_state(hwnd).map(|s| s.inner.borrow().search_edit);
            if let Some(search_edit) = search_hwnd {
                let query = read_window_text(search_edit);
                let has_text = !query.is_empty();
                if let Some(state) = window_state(hwnd) {
                    state.inner.borrow_mut().has_search_text = has_text;
                }
                sync_search_edit(hwnd);
                emit_event(hwnd, ManagerUiEvent::SearchChanged(query));
                invalidate(hwnd);
            }
        }
        _ => {}
    }
}

fn handle_ctlcolor_edit(hwnd: HWND, hdc: HDC, ctrl: HWND) -> LRESULT {
    let style = window_state(hwnd).and_then(|state| {
        let inner = state.inner.borrow();
        if ctrl == inner.search_edit {
            if inner.search_focused {
                Some((COLOR_WHITE, inner.white_brush.0))
            } else {
                Some((COLOR_SEARCH_BG, inner.search_bg_brush.0))
            }
        } else {
            None
        }
    });
    let Some((bg_color, brush)) = style else {
        return LRESULT(0);
    };
    // SAFETY: `hdc` is a valid control DC provided by Win32; `brush` is owned by `ManagerInner`
    // and lives as long as `hwnd` and its child `EDIT` control.
    unsafe {
        let _ = SetBkColor(hdc, bg_color);
        let _ = SetBkMode(hdc, OPAQUE);
        let _ = SetTextColor(hdc, COLOR_TEXT_PRIMARY);
    }
    LRESULT(brush.0 as isize)
}

fn loword(value: usize) -> u16 {
    (value & 0xFFFF) as u16
}

fn hiword(value: usize) -> u16 {
    ((value >> 16) & 0xFFFF) as u16
}

fn lparam_point_signed(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

fn handle_lbutton_down(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let (px_x, px_y) = lparam_point_signed(lparam);
    let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
    let dip_x = px_to_dip(px_x, dpi);
    let dip_y = px_to_dip(px_y, dpi);

    let hit = hit_test_active_tab(hwnd, dip_x, dip_y);
    match hit {
        ManagerHit::SearchBox => {
            focus_search(hwnd);
            return LRESULT(0);
        }
        ManagerHit::ScrollbarThumb => {
            // SAFETY: Blur any focused search edit before dragging scrollbar.
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
            if let Some((_tab, _track, thumb, _max_scroll)) = active_scrollbar_metrics(hwnd) {
                if let Some(state) = window_state(hwnd) {
                    let mut inner = state.inner.borrow_mut();
                    inner.dragging_scrollbar = true;
                    inner.scrollbar_grab_offset_dip = dip_y - thumb.top;
                    inner.pressed = ManagerHit::ScrollbarThumb;
                    inner.hovered = ManagerHit::ScrollbarThumb;
                }
                // SAFETY: Captures drag until `WM_LBUTTONUP` / `WM_CAPTURECHANGED`.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                invalidate(hwnd);
            }
            return LRESULT(0);
        }
        ManagerHit::ScrollbarTrack => {
            // SAFETY: Blur any focused search edit on scrollbar track click.
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
            if let Some((tab, track, thumb, max_scroll)) = active_scrollbar_metrics(hwnd) {
                let new_scroll = scrollbar_scroll_from_thumb_top(
                    dip_y - thumb.height() * 0.5,
                    track,
                    thumb.height(),
                    max_scroll,
                );
                set_active_scroll(hwnd, tab, new_scroll);
                invalidate(hwnd);
            }
            return LRESULT(0);
        }
        ManagerHit::SettingOpacitySlider => {
            // SAFETY: Blur any focused search edit before dragging the opacity slider.
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
            if let Some(layout) = compute_current_settings_layout(hwnd) {
                let next_opacity = opacity_from_vertical_slider(dip_y, layout.opacity_slider_track);
                if let Some(state) = window_state(hwnd) {
                    let mut inner = state.inner.borrow_mut();
                    inner.dragging_opacity_slider = true;
                    inner.opacity_drag_initial = Some(inner.settings.default_style.opacity);
                    inner.settings.default_style.opacity = next_opacity;
                    inner.pressed = ManagerHit::SettingOpacitySlider;
                    inner.hovered = ManagerHit::SettingOpacitySlider;
                }
                // SAFETY: Captures drag until `WM_LBUTTONUP` / `WM_CAPTURECHANGED`.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                invalidate(hwnd);
            }
            return LRESULT(0);
        }
        ManagerHit::SearchClear => {}
        _ => {
            // SAFETY: Blur any focused child `EDIT` on non-edit clicks.
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
    }

    if let Some(state) = window_state(hwnd) {
        let mut inner = state.inner.borrow_mut();
        match &hit {
            ManagerHit::CardBody(id)
            | ManagerHit::CardMore(id)
            | ManagerHit::CardColor(id)
            | ManagerHit::CardToggleVisibility(id) => {
                inner.selected_note_id = Some(id.clone());
            }
            _ => {}
        }
        if hit != ManagerHit::None {
            inner.hovered = hit.clone();
            inner.pressed = hit;
        }
    }
    if window_state(hwnd).is_some_and(|s| s.inner.borrow().pressed != ManagerHit::None) {
        // SAFETY: Captures press so dragging off a control cancels cleanly on release.
        unsafe {
            let _ = SetCapture(hwnd);
        }
    }
    invalidate(hwnd);
    LRESULT(0)
}

fn set_active_scroll(hwnd: HWND, tab: ManagerTab, new_scroll: f32) -> bool {
    window_state(hwnd).is_some_and(|s| {
        let mut inner = s.inner.borrow_mut();
        let target = match tab {
            ManagerTab::Notes => &mut inner.notes_scroll_y,
            ManagerTab::Settings => &mut inner.settings_scroll_y,
        };
        if (*target - new_scroll).abs() > 0.1 {
            *target = new_scroll;
            true
        } else {
            false
        }
    })
}

/// Window procedure for the Windows Sticky Notes–style Direct2D Manager & Settings window.
///
/// # Safety
/// Invoked by Win32 with valid window message arguments matching `msg`.
unsafe extern "system" fn manager_wnd_proc(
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
                    // SAFETY: `CreateParams` lives on the stack in `ManagerWindow::create`.
                    let params = unsafe { &mut *cs.lpCreateParams.cast::<CreateParams>() };
                    // SAFETY: Transfers ownership of `params.state` to `GWLP_USERDATA`; freed
                    // once in `WM_NCDESTROY`.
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
                // SAFETY: `ptr` was allocated with `Box::into_raw` in `ManagerWindow::create`;
                // child controls are already destroyed before `WM_NCDESTROY`.
                unsafe {
                    drop(Box::from_raw(ptr as *mut ManagerWindowState));
                }
            }
            // SAFETY: Delegate final teardown to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_CLOSE => {
            // SAFETY: Hiding keeps the manager alive and never exits RiNotes.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            handle_paint(hwnd);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi_ptr = lparam.0 as *mut MINMAXINFO;
            if !mmi_ptr.is_null() {
                let dpi = window_state(hwnd).map_or_else(system_dpi, |s| s.inner.borrow().dpi);
                let (outer_w, outer_h) = manager_outer_size_px(dpi);
                // SAFETY: Win32 provides a writable `MINMAXINFO` pointer for this message.
                let mmi = unsafe { &mut *mmi_ptr };
                mmi.ptMinTrackSize.x = outer_w;
                mmi.ptMinTrackSize.y = outer_h;
                mmi.ptMaxTrackSize.x = outer_w;
                mmi.ptMaxTrackSize.y = outer_h;
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if let Some((phys_w, phys_h)) = client_size_px(hwnd)
                && let Some(state) = window_state(hwnd)
            {
                let mut inner = state.inner.borrow_mut();
                let dpi = inner.dpi;
                inner.renderer.resize(phys_w, phys_h, dpi);
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = match hiword(wparam.0) as u32 {
                0 => 96,
                d => d,
            };
            let new_font = create_ui_font(new_dpi, EDIT_FONT_PT, false);
            let updated = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.dpi = new_dpi;
                let hfont = new_font.0;
                // Keep old font alive until after `WM_SETFONT` replaces it on the child edit.
                let old_font = std::mem::replace(&mut inner.edit_font, new_font);
                (inner.search_edit, hfont, old_font)
            });
            if let Some((search_edit, hfont, _old_font)) = updated {
                apply_font_to_edit(search_edit, hfont);
                let suggested_ptr = lparam.0 as *const RECT;
                if !suggested_ptr.is_null() {
                    // SAFETY: During `WM_DPICHANGED`, `lparam` points to a valid suggested `RECT`.
                    let suggested = unsafe { &*suggested_ptr };
                    let (outer_w, outer_h) = manager_outer_size_px(new_dpi);
                    // SAFETY: `hwnd` is a valid top-level window owned by this process.
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            suggested.left,
                            suggested.top,
                            outer_w,
                            outer_h,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
                if let Some((phys_w, phys_h)) = client_size_px(hwnd)
                    && let Some(state) = window_state(hwnd)
                {
                    state.inner.borrow_mut().renderer.resize(phys_w, phys_h, new_dpi);
                }
                sync_search_edit(hwnd);
                invalidate(hwnd);
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            handle_ctlcolor_edit(hwnd, HDC(wparam.0 as *mut c_void), HWND(lparam.0 as *mut c_void))
        }
        WM_COMMAND => {
            handle_command(hwnd, wparam);
            LRESULT(0)
        }
        WM_APP_FOCUS_SEARCH => {
            focus_search(hwnd);
            LRESULT(0)
        }
        WM_APP_NEW_NOTE => {
            emit_event(hwnd, ManagerUiEvent::NewNote);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            // SAFETY: `GetKeyState` takes a virtual key code integer.
            let ctrl_down = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            if ctrl_down {
                let vk = wparam.0 as u16;
                if vk == b'F' as u16 {
                    focus_search(hwnd);
                    return LRESULT(0);
                }
                if vk == b'N' as u16 {
                    emit_event(hwnd, ManagerUiEvent::NewNote);
                    return LRESULT(0);
                }
            }
            // SAFETY: Forward other keys to default Win32 handling.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_TIMER => {
            if wparam.0 == SAVED_BADGE_TIMER_ID {
                // SAFETY: `hwnd` is valid; stop the one-shot badge timer.
                unsafe {
                    let _ = KillTimer(Some(hwnd), SAVED_BADGE_TIMER_ID);
                }
                let repaint = window_state(hwnd).is_some_and(|state| {
                    let mut inner = state.inner.borrow_mut();
                    inner.show_saved_badge = false;
                    inner.tab == ManagerTab::Settings
                });
                if repaint {
                    invalidate(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            // Only override cursor for the parent client area so the child `EDIT` keeps its
            // native `IDC_IBEAM` cursor.
            if wparam.0 == hwnd.0 as usize && loword(lparam.0 as usize) == HTCLIENT as u16 {
                let hit = window_state(hwnd)
                    .map_or(ManagerHit::None, |s| s.inner.borrow().hovered.clone());
                let cursor_id = match hit {
                    ManagerHit::SearchBox => IDC_IBEAM,
                    ManagerHit::NewNote
                    | ManagerHit::SearchClear
                    | ManagerHit::OpenSettings
                    | ManagerHit::BackToNotes
                    | ManagerHit::FilterChip(_)
                    | ManagerHit::ToggleAllVisibility
                    | ManagerHit::ScrollbarThumb
                    | ManagerHit::CardBody(_)
                    | ManagerHit::CardMore(_)
                    | ManagerHit::CardColor(_)
                    | ManagerHit::CardToggleVisibility(_)
                    | ManagerHit::SettingStartupToggle
                    | ManagerHit::SettingAutoHideToggle
                    | ManagerHit::SettingAutoHidePreset(_)
                    | ManagerHit::SettingAutoHideMinus
                    | ManagerHit::SettingAutoHidePlus
                    | ManagerHit::SettingAlwaysOnTopToggle
                    | ManagerHit::SettingWidthMinus
                    | ManagerHit::SettingWidthPlus
                    | ManagerHit::SettingHeightMinus
                    | ManagerHit::SettingHeightPlus
                    | ManagerHit::SettingTheme(_)
                    | ManagerHit::SettingOpacitySlider => IDC_HAND,
                    ManagerHit::None | ManagerHit::ScrollbarTrack => IDC_ARROW,
                };
                // SAFETY: Loading a standard system cursor and applying it during `WM_SETCURSOR`.
                if let Ok(cursor) = unsafe { LoadCursorW(None, cursor_id) } {
                    // SAFETY: `cursor` is a shared system cursor handle.
                    unsafe {
                        SetCursor(Some(cursor));
                    }
                    return LRESULT(1);
                }
            }
            // SAFETY: Forward non-client cursor queries to default Win32 handling.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            request_mouse_leave(hwnd);
            let (px_x, px_y) = lparam_point_signed(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let dip_x = px_to_dip(px_x, dpi);
            let dip_y = px_to_dip(px_y, dpi);

            let dragging_opacity =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().dragging_opacity_slider);
            if dragging_opacity {
                if let Some(layout) = compute_current_settings_layout(hwnd) {
                    let next_opacity =
                        opacity_from_vertical_slider(dip_y, layout.opacity_slider_track);
                    let changed = window_state(hwnd).is_some_and(|s| {
                        let mut inner = s.inner.borrow_mut();
                        if inner.settings.default_style.opacity != next_opacity {
                            inner.settings.default_style.opacity = next_opacity;
                            true
                        } else {
                            false
                        }
                    });
                    if changed {
                        invalidate(hwnd);
                    }
                }
                return LRESULT(0);
            }

            let drag_offset = window_state(hwnd).and_then(|s| {
                let inner = s.inner.borrow();
                inner
                    .dragging_scrollbar
                    .then_some(inner.scrollbar_grab_offset_dip)
            });
            if let Some(grab_offset) = drag_offset {
                if let Some((tab, track, thumb, max_scroll)) = active_scrollbar_metrics(hwnd) {
                    let new_scroll = scrollbar_scroll_from_thumb_top(
                        dip_y - grab_offset,
                        track,
                        thumb.height(),
                        max_scroll,
                    );
                    if set_active_scroll(hwnd, tab, new_scroll) {
                        invalidate(hwnd);
                    }
                }
                return LRESULT(0);
            }

            if update_hover(hwnd, dip_x, dip_y) {
                invalidate(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let changed = window_state(hwnd).is_some_and(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.tracking_mouse = false;
                if inner.hovered != ManagerHit::None {
                    inner.hovered = ManagerHit::None;
                    true
                } else {
                    false
                }
            });
            if changed {
                invalidate(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let wheel_delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
            let (sx, sy) = lparam_point_signed(lparam);
            let mut client_pt = POINT { x: sx, y: sy };
            // SAFETY: `hwnd` is valid and `client_pt` is writable stack storage.
            let mapped = unsafe { ScreenToClient(hwnd, &mut client_pt) }.as_bool();
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            if mapped
                && wheel_delta != 0
                && hit_test_active_tab(hwnd, px_to_dip(client_pt.x, dpi), px_to_dip(client_pt.y, dpi))
                    == ManagerHit::SettingOpacitySlider
            {
                let steps = if wheel_delta > 0 { 1 } else { -1 };
                apply_setting_update(hwnd, |s| {
                    s.default_style.opacity = step_opacity(s.default_style.opacity, steps);
                });
                return LRESULT(0);
            }

            let metrics = {
                let tab = window_state(hwnd).map_or(ManagerTab::Notes, |s| s.inner.borrow().tab);
                match tab {
                    ManagerTab::Notes => {
                        compute_current_notes_layout(hwnd).map(|l| (tab, l.scroll_y, l.max_scroll))
                    }
                    ManagerTab::Settings => compute_current_settings_layout(hwnd)
                        .map(|l| (tab, l.scroll_y, l.max_scroll)),
                }
            };
            if let Some((tab, cur_scroll, max_scroll)) = metrics {
                let delta_dip = -(wheel_delta as f32 / 120.0) * SCROLL_STEP_DIP;
                let next_scroll = (cur_scroll + delta_dip).clamp(0.0, max_scroll);
                let scroll_changed = set_active_scroll(hwnd, tab, next_scroll);
                let hover_changed = if mapped {
                    update_hover(hwnd, px_to_dip(client_pt.x, dpi), px_to_dip(client_pt.y, dpi))
                } else {
                    false
                };
                if scroll_changed || hover_changed {
                    invalidate(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => handle_lbutton_down(hwnd, lparam),
        WM_LBUTTONUP => {
            let (px_x, px_y) = lparam_point_signed(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let dip_x = px_to_dip(px_x, dpi);
            let dip_y = px_to_dip(px_y, dpi);

            let (was_dragging_sb, was_dragging_opacity, initial_opacity, pressed) =
                window_state(hwnd).map_or((false, false, None, ManagerHit::None), |state| {
                    let mut inner = state.inner.borrow_mut();
                    let was_dragging_sb = inner.dragging_scrollbar;
                    let was_dragging_opacity = inner.dragging_opacity_slider;
                    let initial_opacity = inner.opacity_drag_initial.take();
                    inner.dragging_scrollbar = false;
                    inner.dragging_opacity_slider = false;
                    let pressed = std::mem::replace(&mut inner.pressed, ManagerHit::None);
                    (was_dragging_sb, was_dragging_opacity, initial_opacity, pressed)
                });

            if was_dragging_sb || was_dragging_opacity || pressed != ManagerHit::None {
                // SAFETY: Release capture before invoking modal dialogs/menus or event callbacks.
                unsafe {
                    let _ = ReleaseCapture();
                }
            }

            if was_dragging_opacity {
                if let Some(layout) = compute_current_settings_layout(hwnd) {
                    let next_opacity =
                        opacity_from_vertical_slider(dip_y, layout.opacity_slider_track);
                    let to_save = window_state(hwnd).and_then(|s| {
                        let mut inner = s.inner.borrow_mut();
                        inner.settings.default_style.opacity = next_opacity;
                        let validated = inner.settings.clone().validated();
                        inner.settings = validated.clone();
                        (initial_opacity != Some(validated.default_style.opacity))
                            .then_some(validated)
                    });
                    if let Some(validated) = to_save {
                        emit_event(hwnd, ManagerUiEvent::SaveSettings(validated));
                    }
                }
                let _ = update_hover(hwnd, dip_x, dip_y);
                invalidate(hwnd);
                return LRESULT(0);
            }

            if was_dragging_sb {
                let _ = update_hover(hwnd, dip_x, dip_y);
                invalidate(hwnd);
                return LRESULT(0);
            }

            let release_hit = hit_test_active_tab(hwnd, dip_x, dip_y);
            if let Some(state) = window_state(hwnd) {
                state.inner.borrow_mut().hovered = release_hit.clone();
            }
            invalidate(hwnd);

            if pressed != ManagerHit::None && pressed == release_hit {
                dispatch_hit_action(hwnd, release_hit);
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let (px_x, px_y) = lparam_point_signed(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let dip_x = px_to_dip(px_x, dpi);
            let dip_y = px_to_dip(px_y, dpi);

            if let ManagerHit::CardBody(id) = hit_test_active_tab(hwnd, dip_x, dip_y) {
                if let Some(state) = window_state(hwnd) {
                    state.inner.borrow_mut().selected_note_id = Some(id.clone());
                }
                invalidate(hwnd);
                emit_event(hwnd, ManagerUiEvent::OpenNote(id));
                LRESULT(0)
            } else {
                handle_lbutton_down(hwnd, lparam)
            }
        }
        WM_RBUTTONUP => {
            let on_notes =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().tab == ManagerTab::Notes);
            if on_notes {
                let (px_x, px_y) = lparam_point_signed(lparam);
                let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
                let hit = hit_test_active_tab(hwnd, px_to_dip(px_x, dpi), px_to_dip(px_y, dpi));
                let card_id = match hit {
                    ManagerHit::CardBody(id)
                    | ManagerHit::CardMore(id)
                    | ManagerHit::CardColor(id)
                    | ManagerHit::CardToggleVisibility(id) => Some(id),
                    _ => None,
                };
                if let Some(id) = card_id {
                    let mut pt = POINT { x: px_x, y: px_y };
                    // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
                    unsafe {
                        let _ = ClientToScreen(hwnd, &mut pt);
                    }
                    show_card_context_menu(hwnd, id, pt);
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            let (changed, save_on_cancel) = window_state(hwnd).map_or((false, None), |state| {
                let mut inner = state.inner.borrow_mut();
                let had_state = inner.dragging_scrollbar
                    || inner.dragging_opacity_slider
                    || inner.pressed != ManagerHit::None;
                let save_on_cancel = if inner.dragging_opacity_slider {
                    let initial = inner.opacity_drag_initial.take();
                    let validated = inner.settings.clone().validated();
                    inner.settings = validated.clone();
                    (initial != Some(validated.default_style.opacity)).then_some(validated)
                } else {
                    inner.opacity_drag_initial = None;
                    None
                };
                inner.dragging_scrollbar = false;
                inner.dragging_opacity_slider = false;
                inner.pressed = ManagerHit::None;
                (had_state, save_on_cancel)
            });
            if let Some(validated) = save_on_cancel {
                emit_event(hwnd, ManagerUiEvent::SaveSettings(validated));
            }
            if changed {
                invalidate(hwnd);
            }
            LRESULT(0)
        }
        // SAFETY: Forward all other messages to default Win32 handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use rinotes_core::settings::{MAX_NOTE_HEIGHT, MAX_NOTE_WIDTH, MIN_NOTE_HEIGHT, MIN_NOTE_WIDTH};

    use super::*;

    #[test]
    fn px_and_dip_conversions_round_accurately_across_dpis() {
        assert_eq!(px_to_dip(100, 96), 100.0);
        assert_eq!(dip_to_px(100.0, 96), 100);
        assert_eq!(dip_to_px(100.0, 144), 150);
        assert!((px_to_dip(150, 144) - 100.0).abs() < 0.01);
        assert_eq!(dip_to_px(20.0, 192), 40);
        assert_eq!(px_to_dip(40, 0), 40.0);
    }

    #[test]
    fn should_show_edit_hides_empty_unfocused_and_settings_tab_edits() {
        assert!(!should_show_edit(ManagerTab::Notes, false, false));
        assert!(should_show_edit(ManagerTab::Notes, true, false));
        assert!(should_show_edit(ManagerTab::Notes, false, true));
        assert!(should_show_edit(ManagerTab::Notes, true, true));
        assert!(!should_show_edit(ManagerTab::Settings, true, true));
    }

    #[test]
    fn hovered_card_id_extracts_id_only_for_card_hits() {
        assert_eq!(hovered_card_id(&ManagerHit::CardBody("a".into())), Some("a"));
        assert_eq!(hovered_card_id(&ManagerHit::CardMore("b".into())), Some("b"));
        assert_eq!(hovered_card_id(&ManagerHit::CardColor("c".into())), Some("c"));
        assert_eq!(
            hovered_card_id(&ManagerHit::CardToggleVisibility("d".into())),
            Some("d")
        );
        assert_eq!(hovered_card_id(&ManagerHit::SearchBox), None);
        assert_eq!(hovered_card_id(&ManagerHit::None), None);
    }

    #[test]
    fn adjust_setting_dimension_clamps_to_valid_bounds() {
        assert_eq!(adjust_setting_dimension(280, 20, true), 300);
        assert_eq!(adjust_setting_dimension(MAX_NOTE_WIDTH, 20, true), MAX_NOTE_WIDTH);
        assert_eq!(adjust_setting_dimension(MIN_NOTE_WIDTH, -20, true), MIN_NOTE_WIDTH);
        assert_eq!(adjust_setting_dimension(MAX_NOTE_HEIGHT, 20, false), MAX_NOTE_HEIGHT);
        assert_eq!(adjust_setting_dimension(MIN_NOTE_HEIGHT, -20, false), MIN_NOTE_HEIGHT);
    }

    #[test]
    fn adjust_auto_hide_minutes_steps_by_1_below_15_and_by_5_at_or_above_15() {
        assert_eq!(adjust_auto_hide_minutes(1, false), 1);
        assert_eq!(adjust_auto_hide_minutes(14, true), 15);
        assert_eq!(adjust_auto_hide_minutes(15, false), 14);
        assert_eq!(adjust_auto_hide_minutes(15, true), 20);
        assert_eq!(adjust_auto_hide_minutes(20, false), 15);
        assert_eq!(adjust_auto_hide_minutes(1440, true), 1440);
    }

    #[test]
    fn scrollbar_scroll_clamps_to_track_bounds() {
        let track = RectF::from_xywh(500.0, 100.0, 6.0, 200.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(50.0, track, 40.0, 400.0), 0.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(180.0, track, 40.0, 400.0), 200.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(999.0, track, 40.0, 400.0), 400.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(120.0, track, 200.0, 400.0), 0.0);
    }

    #[test]
    fn can_collapse_to_bubble_allows_expanded_and_legacy_rolled_up() {
        assert!(can_collapse_to_bubble(Visibility::Expanded));
        assert!(can_collapse_to_bubble(Visibility::RolledUp));
        assert!(!can_collapse_to_bubble(Visibility::Bubble));
        assert!(!can_collapse_to_bubble(Visibility::Hidden));
    }
}
