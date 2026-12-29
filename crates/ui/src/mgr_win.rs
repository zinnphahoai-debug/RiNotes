use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;

use rinotes_core::model::{Note, NoteId};
use rinotes_core::store::{DEFAULT_TITLE_MAX_CHARS, derive_title};
use rinotes_core::settings::AppSettings;
use rinotes_platform::monitors::enumerate_monitor_work_areas;
use rinotes_platform::raii::{OwnedHBrush, OwnedHFont};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, EndPaint, HBRUSH, HDC, InvalidateRect, OPAQUE, PAINTSTRUCT,
    ScreenToClient, SetBkColor, SetBkMode, SetTextColor,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, EN_CHANGE,
    EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC, GetClientRect,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, HMENU, HTCLIENT, IDC_ARROW, IDC_HAND,
    IDC_IBEAM, IDYES, IsIconic, IsWindow, IsWindowVisible, KillTimer, LoadCursorW, MB_DEFBUTTON2,
    MB_ICONWARNING, MB_YESNO, MINMAXINFO, MessageBoxW, MoveWindow, PostMessageW, RegisterClassExW,
    SW_HIDE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR,
    WM_SETFONT, WM_SIZE, WM_TIMER, WNDCLASSEXW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{PCWSTR, w};

use crate::mgr_layout::{
    LayoutMode, ManagerHit, ManagerTab, NotesViewLayout, RectF, SettingsViewLayout,
    VisibilityFilter, compute_notes_view, compute_settings_view, hit_test_notes, hit_test_settings,
};
use crate::mgr_paint::{D2dManagerRenderer, NotesRenderState, SettingsRenderState};
use crate::theme::{create_ui_font, rgb_colorref, scale_dip};
use crate::to_wide_null;

const MANAGER_WINDOW_CLASS: PCWSTR = w!("RiNotesManagerWindow");
const EDIT_FONT_PT: i32 = 9;
const EDIT_HEIGHT_DIP: f32 = 20.0;

const INITIAL_WIDTH_DIP: i32 = 580;
const INITIAL_HEIGHT_DIP: i32 = 680;
const MIN_WIDTH_DIP: i32 = 400;
const MIN_HEIGHT_DIP: i32 = 500;

const SETTING_DIM_STEP: i32 = 20;
const SCROLL_STEP_DIP: f32 = 48.0;

const ID_SEARCH_EDIT: usize = 201;
const ID_QUICK_EDIT: usize = 202;

const WM_APP_QUICK_SUBMIT: u32 = WM_APP + 10;
const WM_APP_FOCUS_SEARCH: u32 = WM_APP + 11;
const WM_APP_FOCUS_QUICK: u32 = WM_APP + 12;
const SAVED_BADGE_TIMER_ID: usize = 10;
const SAVED_BADGE_DURATION_MS: u32 = 2000;

const DWMWA_USE_IMMERSIVE_DARK_MODE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(20);
const DWMWA_CAPTION_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(35);
const DWMWA_TEXT_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(36);
const COLOR_WHITE: COLORREF = COLORREF(0x00FF_FFFF);
const COLOR_CAPTION_TEXT: COLORREF = COLORREF(0x0024_2120); // #202124
const COLOR_SEARCH_BG: COLORREF = rgb_colorref(0xF1, 0xF3, 0xF4);
const COLOR_TEXT_PRIMARY: COLORREF = rgb_colorref(0x20, 0x21, 0x24);

static MANAGER_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// Events emitted by the dedicated [`ManagerWindow`] to the application controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerUiEvent {
    SearchChanged(String),
    NewNote,
    CreateNoteWithContent(String),
    OpenNote(NoteId),
    ToggleNoteVisibility(NoteId),
    CycleNoteTheme(NoteId),
    DeleteNote(NoteId),
    ShowAll,
    HideAll,
    SaveSettings(AppSettings),
}

/// Callback sink invoked synchronously on the UI thread for manager window actions.
pub type ManagerEventSink = Rc<dyn Fn(ManagerUiEvent)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Search,
    Quick,
}

struct EditSubclassState {
    original_proc: WNDPROC,
    parent: HWND,
    kind: EditKind,
}

struct ManagerInner {
    renderer: D2dManagerRenderer,
    search_edit: HWND,
    quick_edit: HWND,
    edit_font: OwnedHFont,
    white_brush: OwnedHBrush,
    search_bg_brush: OwnedHBrush,
    dpi: u32,
    tab: ManagerTab,
    filter: VisibilityFilter,
    layout_mode: LayoutMode,
    scroll_y: f32,
    notes: Vec<Note>,
    settings: AppSettings,
    data_dir: String,
    search_focused: bool,
    has_search_text: bool,
    quick_focused: bool,
    has_quick_text: bool,
    hovered: ManagerHit,
    pressed: ManagerHit,
    dragging_scrollbar: bool,
    scrollbar_grab_offset_dip: f32,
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

/// Dedicated Google Keep–inspired Direct2D Manager & Settings window.
pub struct ManagerWindow {
    hwnd: HWND,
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

        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let initial_dpi = system_dpi();
        let win_w = scale_dip(INITIAL_WIDTH_DIP, initial_dpi);
        let win_h = scale_dip(INITIAL_HEIGHT_DIP, initial_dpi);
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
                quick_edit: HWND::default(),
                edit_font,
                white_brush,
                search_bg_brush,
                dpi: initial_dpi,
                tab: ManagerTab::Notes,
                filter: VisibilityFilter::All,
                layout_mode: LayoutMode::Grid,
                scroll_y: 0.0,
                notes: Vec::new(),
                settings: validated_settings,
                data_dir,
                search_focused: false,
                has_search_text: false,
                quick_focused: false,
                has_quick_text: false,
                hovered: ManagerHit::None,
                pressed: ManagerHit::None,
                dragging_scrollbar: false,
                scrollbar_grab_offset_dip: 0.0,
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
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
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

        let actual_dpi = window_dpi(hwnd, initial_dpi);
        let (search_edit, quick_edit) = match create_child_edits(hwnd, hinstance.into()) {
            Ok(pair) => pair,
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
            inner.quick_edit = quick_edit;
            inner.edit_font.0
        });

        if let Some(font) = hfont {
            apply_font_to_edits(search_edit, quick_edit, font);
        }

        if actual_dpi != initial_dpi {
            let scaled_w = scale_dip(INITIAL_WIDTH_DIP, actual_dpi);
            let scaled_h = scale_dip(INITIAL_HEIGHT_DIP, actual_dpi);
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

        sync_child_edits(hwnd);

        Ok(Self {
            hwnd,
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

    pub fn refresh_notes(&self, notes: &[&Note]) {
        let cloned: Vec<Note> = notes.iter().map(|n| (*n).clone()).collect();
        let client_dip = client_size_dip(self.hwnd);
        if let Some(state) = window_state(self.hwnd) {
            let mut inner = state.inner.borrow_mut();
            inner.notes = cloned;
            if let Some((w, h)) = client_dip {
                let layout = compute_notes_view(
                    w,
                    h,
                    &inner.notes,
                    inner.filter,
                    inner.layout_mode,
                    inner.has_search_text,
                    inner.scroll_y,
                );
                inner.scroll_y = layout.scroll_y;
            }
        }
        sync_child_edits(self.hwnd);
        invalidate(self.hwnd);
    }

    pub fn sync_settings(&self, settings: &AppSettings) {
        let validated = settings.clone().validated();
        if let Some(state) = window_state(self.hwnd) {
            state.inner.borrow_mut().settings = validated;
        }
        invalidate(self.hwnd);
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for ManagerWindow {
    fn drop(&mut self) {
        // SAFETY: Checking `IsWindow` prevents double-destroy; `WM_NCDESTROY` frees state.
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
        | ManagerHit::CardColor(id)
        | ManagerHit::CardToggleVisibility(id)
        | ManagerHit::CardDelete(id) => Some(id.as_str()),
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

fn create_borderless_edit(
    parent: HWND,
    hinstance: windows::Win32::Foundation::HINSTANCE,
    id: usize,
    kind: EditKind,
) -> windows::core::Result<HWND> {
    // SAFETY: `parent` is a valid parent window, `EDIT` is a standard Win32 class, and `id` is
    // unique within `parent`. No `WS_BORDER` or `WS_EX_CLIENTEDGE` for a flat pill look.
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
            Some(HMENU(id as *mut c_void)),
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
            kind,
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

fn create_child_edits(
    parent: HWND,
    hinstance: windows::Win32::Foundation::HINSTANCE,
) -> windows::core::Result<(HWND, HWND)> {
    let search_edit = create_borderless_edit(parent, hinstance, ID_SEARCH_EDIT, EditKind::Search)?;
    let quick_edit = match create_borderless_edit(parent, hinstance, ID_QUICK_EDIT, EditKind::Quick) {
        Ok(hwnd) => hwnd,
        Err(err) => {
            // SAFETY: Destroys `search_edit`, triggering `WM_NCDESTROY` to free its subclass state.
            unsafe {
                let _ = DestroyWindow(search_edit);
            }
            return Err(err);
        }
    };
    Ok((search_edit, quick_edit))
}

/// Subclassed window procedure for the borderless `search_edit` and `quick_edit` controls.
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
    let (original_proc, parent, kind) = unsafe {
        let state = &*(ptr as *const EditSubclassState);
        (state.original_proc, state.parent, state.kind)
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
                let msg = if vk == b'F' as u16 {
                    WM_APP_FOCUS_SEARCH
                } else {
                    WM_APP_FOCUS_QUICK
                };
                // SAFETY: `parent` is the owning `ManagerWindow` alive while child exists.
                unsafe {
                    let _ = PostMessageW(Some(parent), msg, WPARAM(0), LPARAM(0));
                }
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                if kind == EditKind::Quick {
                    // SAFETY: `parent` is the owning `ManagerWindow` alive while child exists.
                    unsafe {
                        let _ = PostMessageW(
                            Some(parent),
                            WM_APP_QUICK_SUBMIT,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                // SAFETY: Clears text (which triggers `EN_CHANGE`) and returns focus to parent.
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
        inner.layout_mode,
        inner.has_search_text,
        inner.scroll_y,
    ))
}

fn compute_current_settings_layout(hwnd: HWND) -> Option<SettingsViewLayout> {
    let (w, h) = client_size_dip(hwnd)?;
    Some(compute_settings_view(w, h))
}

fn apply_font_to_edits(
    search_edit: HWND,
    quick_edit: HWND,
    hfont: windows::Win32::Graphics::Gdi::HFONT,
) {
    for edit in [search_edit, quick_edit] {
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

fn sync_child_edits(hwnd: HWND) {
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
            inner.layout_mode,
            inner.has_search_text,
            inner.scroll_y,
        );
        (
            inner.search_edit,
            inner.quick_edit,
            inner.dpi,
            should_show_edit(inner.tab, inner.search_focused, inner.has_search_text),
            should_show_edit(inner.tab, inner.quick_focused, inner.has_quick_text),
            layout.search_edit_rect,
            layout.quick_edit_rect,
        )
    };
    let (search_edit, quick_edit, dpi, show_search, show_quick, search_rect, quick_rect) = snapshot;
    position_edit_in_rect(search_edit, search_rect, dpi, show_search);
    position_edit_in_rect(quick_edit, quick_rect, dpi, show_quick);
}

fn focus_edit(hwnd: HWND, kind: EditKind) {
    let edit_hwnd = window_state(hwnd).map(|state| {
        let mut inner = state.inner.borrow_mut();
        if inner.tab != ManagerTab::Notes {
            inner.tab = ManagerTab::Notes;
            inner.hovered = ManagerHit::None;
            inner.pressed = ManagerHit::None;
        }
        match kind {
            EditKind::Search => {
                inner.search_focused = true;
                inner.search_edit
            }
            EditKind::Quick => {
                inner.quick_focused = true;
                inner.quick_edit
            }
        }
    });
    sync_child_edits(hwnd);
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

fn update_hover(hwnd: HWND, dip_x: f32, dip_y: f32) -> bool {
    let (tab, notes_layout, settings_layout) = {
        let Some((w, h)) = client_size_dip(hwnd) else {
            return false;
        };
        let Some(state) = window_state(hwnd) else {
            return false;
        };
        let inner = state.inner.borrow();
        match inner.tab {
            ManagerTab::Notes => (
                ManagerTab::Notes,
                Some(compute_notes_view(
                    w,
                    h,
                    &inner.notes,
                    inner.filter,
                    inner.layout_mode,
                    inner.has_search_text,
                    inner.scroll_y,
                )),
                None,
            ),
            ManagerTab::Settings => (ManagerTab::Settings, None, Some(compute_settings_view(w, h))),
        }
    };

    let new_hit = match tab {
        ManagerTab::Notes => notes_layout
            .as_ref()
            .map_or(ManagerHit::None, |l| hit_test_notes(l, dip_x, dip_y)),
        ManagerTab::Settings => settings_layout
            .as_ref()
            .map_or(ManagerHit::None, |l| hit_test_settings(l, dip_x, dip_y)),
    };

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
        inner.show_saved_badge = true;
        validated
    });
    if let Some(validated) = validated {
        // SAFETY: `hwnd` is valid; arms/resets the 2-second saved badge timer.
        unsafe {
            let _ = SetTimer(Some(hwnd), SAVED_BADGE_TIMER_ID, SAVED_BADGE_DURATION_MS, None);
        }
        emit_event(hwnd, ManagerUiEvent::SaveSettings(validated));
        invalidate(hwnd);
    }
}

fn submit_quick_note(hwnd: HWND, from_cta_button: bool) {
    let quick_hwnd = window_state(hwnd).map(|s| s.inner.borrow().quick_edit);
    let Some(quick_edit) = quick_hwnd else {
        return;
    };
    let text = read_window_text(quick_edit);
    if !text.trim().is_empty() {
        // SAFETY: Clears `quick_edit`, moves focus back to parent, and hides it cleanly.
        unsafe {
            let _ = SetWindowTextW(quick_edit, w!(""));
            let _ = SetFocus(Some(hwnd));
            let _ = ShowWindow(quick_edit, SW_HIDE);
        }
        if let Some(state) = window_state(hwnd) {
            let mut inner = state.inner.borrow_mut();
            inner.has_quick_text = false;
            inner.quick_focused = false;
        }
        invalidate(hwnd);
        emit_event(hwnd, ManagerUiEvent::CreateNoteWithContent(text));
    } else if from_cta_button {
        emit_event(hwnd, ManagerUiEvent::NewNote);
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
            .map(|n| derive_title(&n.content, DEFAULT_TITLE_MAX_CHARS))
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

fn dispatch_hit_action(hwnd: HWND, hit: ManagerHit) {
    match hit {
        ManagerHit::None | ManagerHit::ScrollbarTrack | ManagerHit::ScrollbarThumb => {}
        ManagerHit::SearchPill => focus_edit(hwnd, EditKind::Search),
        ManagerHit::QuickPill => focus_edit(hwnd, EditKind::Quick),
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
            sync_child_edits(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::LayoutToggle => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.layout_mode = match inner.layout_mode {
                    LayoutMode::Grid => LayoutMode::List,
                    LayoutMode::List => LayoutMode::Grid,
                };
                inner.scroll_y = 0.0;
            }
            invalidate(hwnd);
        }
        ManagerHit::OpenSettings => {
            let hides = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.tab = ManagerTab::Settings;
                inner.search_focused = false;
                inner.quick_focused = false;
                inner.hovered = ManagerHit::None;
                inner.pressed = ManagerHit::None;
                (inner.search_edit, inner.quick_edit)
            });
            if let Some((s, q)) = hides {
                // SAFETY: Hide both child `EDIT` controls and return focus to parent on Settings tab.
                unsafe {
                    let _ = ShowWindow(s, SW_HIDE);
                    let _ = ShowWindow(q, SW_HIDE);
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
            sync_child_edits(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::FilterChip(filter) => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.filter = filter;
                inner.scroll_y = 0.0;
            }
            invalidate(hwnd);
        }
        ManagerHit::ShowAll => emit_event(hwnd, ManagerUiEvent::ShowAll),
        ManagerHit::HideAll => emit_event(hwnd, ManagerUiEvent::HideAll),
        ManagerHit::QuickNewNote => submit_quick_note(hwnd, true),
        ManagerHit::CardBody(id) => emit_event(hwnd, ManagerUiEvent::OpenNote(id)),
        ManagerHit::CardColor(id) => emit_event(hwnd, ManagerUiEvent::CycleNoteTheme(id)),
        ManagerHit::CardToggleVisibility(id) => {
            emit_event(hwnd, ManagerUiEvent::ToggleNoteVisibility(id));
        }
        ManagerHit::CardDelete(id) => confirm_and_delete_note(hwnd, id),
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
        ManagerHit::SettingToggleAlwaysOnTop => {
            apply_setting_update(hwnd, |s| {
                s.default_always_on_top = !s.default_always_on_top;
            });
        }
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
                inner.layout_mode,
                inner.has_search_text,
                inner.scroll_y,
            );
            inner.scroll_y = layout.scroll_y;
            let total_notes_count = if inner.has_search_text {
                inner.notes.len().max(1)
            } else {
                inner.notes.len()
            };
            let hover = inner.hovered.clone();
            let pressed = inner.pressed.clone();
            let hovered_card = hovered_card_id(&hover).map(str::to_string);
            let render_state = NotesRenderState {
                filter: inner.filter,
                layout_mode: inner.layout_mode,
                search_focused: inner.search_focused,
                has_search_text: inner.has_search_text,
                quick_focused: inner.quick_focused,
                has_quick_text: inner.has_quick_text,
                hover: &hover,
                pressed: &pressed,
                hovered_card: hovered_card.as_deref(),
                total_notes_count,
            };
            let _ = inner
                .renderer
                .paint_notes_view(hwnd, phys_w, phys_h, dpi, &layout, &render_state);
        }
        ManagerTab::Settings => {
            let layout = compute_settings_view(dip_w, dip_h);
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
            sync_child_edits(hwnd);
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
            sync_child_edits(hwnd);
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
                sync_child_edits(hwnd);
                emit_event(hwnd, ManagerUiEvent::SearchChanged(query));
                invalidate(hwnd);
            }
        }
        (ID_QUICK_EDIT, EN_SETFOCUS) => {
            if let Some(state) = window_state(hwnd) {
                state.inner.borrow_mut().quick_focused = true;
            }
            sync_child_edits(hwnd);
            invalidate(hwnd);
        }
        (ID_QUICK_EDIT, EN_KILLFOCUS) => {
            let quick_hwnd = window_state(hwnd).map(|s| s.inner.borrow().quick_edit);
            let has_text = quick_hwnd.is_some_and(|h| !read_window_text(h).is_empty());
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.quick_focused = false;
                inner.has_quick_text = has_text;
            }
            sync_child_edits(hwnd);
            invalidate(hwnd);
        }
        (ID_QUICK_EDIT, EN_CHANGE) => {
            let quick_hwnd = window_state(hwnd).map(|s| s.inner.borrow().quick_edit);
            if let Some(quick_edit) = quick_hwnd {
                let has_text = !read_window_text(quick_edit).is_empty();
                let changed = window_state(hwnd).is_some_and(|state| {
                    let mut inner = state.inner.borrow_mut();
                    if inner.has_quick_text != has_text {
                        inner.has_quick_text = has_text;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    invalidate(hwnd);
                }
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
        } else if ctrl == inner.quick_edit {
            Some((COLOR_WHITE, inner.white_brush.0))
        } else {
            None
        }
    });
    let Some((bg_color, brush)) = style else {
        return LRESULT(0);
    };
    // SAFETY: `hdc` is a valid control DC provided by Win32; `brush` is owned by `ManagerInner`
    // and lives as long as `hwnd` and its child `EDIT` controls.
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

/// Window procedure for the Google Keep–inspired Direct2D Manager & Settings window.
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
                let mut min_rect = RECT {
                    left: 0,
                    top: 0,
                    right: scale_dip(MIN_WIDTH_DIP, dpi),
                    bottom: scale_dip(MIN_HEIGHT_DIP, dpi),
                };
                // SAFETY: `min_rect` is valid writable stack storage; falls back to client size
                // if `AdjustWindowRectExForDpi` fails.
                let _ = unsafe {
                    AdjustWindowRectExForDpi(
                        &mut min_rect,
                        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                        false,
                        WS_EX_APPWINDOW,
                        dpi,
                    )
                };
                // SAFETY: Win32 provides a writable `MINMAXINFO` pointer for this message.
                let mmi = unsafe { &mut *mmi_ptr };
                mmi.ptMinTrackSize.x = min_rect.right - min_rect.left;
                mmi.ptMinTrackSize.y = min_rect.bottom - min_rect.top;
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
            sync_child_edits(hwnd);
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
                // Keep old font alive until after `WM_SETFONT` replaces it on both children.
                let old_font = std::mem::replace(&mut inner.edit_font, new_font);
                (inner.search_edit, inner.quick_edit, hfont, old_font)
            });
            if let Some((search_edit, quick_edit, hfont, _old_font)) = updated {
                apply_font_to_edits(search_edit, quick_edit, hfont);
                let suggested_ptr = lparam.0 as *const RECT;
                if !suggested_ptr.is_null() {
                    // SAFETY: During `WM_DPICHANGED`, `lparam` points to a valid suggested `RECT`.
                    let suggested = unsafe { &*suggested_ptr };
                    // SAFETY: `hwnd` is a valid top-level window owned by this process.
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            suggested.left,
                            suggested.top,
                            suggested.right - suggested.left,
                            suggested.bottom - suggested.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
                if let Some((phys_w, phys_h)) = client_size_px(hwnd)
                    && let Some(state) = window_state(hwnd)
                {
                    state.inner.borrow_mut().renderer.resize(phys_w, phys_h, new_dpi);
                }
                sync_child_edits(hwnd);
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
        WM_APP_QUICK_SUBMIT => {
            submit_quick_note(hwnd, false);
            LRESULT(0)
        }
        WM_APP_FOCUS_SEARCH => {
            focus_edit(hwnd, EditKind::Search);
            LRESULT(0)
        }
        WM_APP_FOCUS_QUICK => {
            focus_edit(hwnd, EditKind::Quick);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            // SAFETY: `GetKeyState` takes a virtual key code integer.
            let ctrl_down = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            if ctrl_down {
                let vk = wparam.0 as u16;
                if vk == b'F' as u16 {
                    focus_edit(hwnd, EditKind::Search);
                    return LRESULT(0);
                }
                if vk == b'N' as u16 {
                    focus_edit(hwnd, EditKind::Quick);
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
            // Only override cursor for the parent client area so child `EDIT` controls keep
            // their native `IDC_IBEAM` cursor.
            if wparam.0 == hwnd.0 as usize && loword(lparam.0 as usize) == HTCLIENT as u16 {
                let hit = window_state(hwnd)
                    .map_or(ManagerHit::None, |s| s.inner.borrow().hovered.clone());
                let cursor_id = match hit {
                    ManagerHit::SearchPill | ManagerHit::QuickPill => IDC_IBEAM,
                    ManagerHit::CardBody(_)
                    | ManagerHit::CardColor(_)
                    | ManagerHit::CardToggleVisibility(_)
                    | ManagerHit::CardDelete(_)
                    | ManagerHit::SearchClear
                    | ManagerHit::LayoutToggle
                    | ManagerHit::OpenSettings
                    | ManagerHit::BackToNotes
                    | ManagerHit::FilterChip(_)
                    | ManagerHit::ShowAll
                    | ManagerHit::HideAll
                    | ManagerHit::QuickNewNote
                    | ManagerHit::SettingWidthMinus
                    | ManagerHit::SettingWidthPlus
                    | ManagerHit::SettingHeightMinus
                    | ManagerHit::SettingHeightPlus
                    | ManagerHit::SettingTheme(_)
                    | ManagerHit::SettingToggleAlwaysOnTop
                    | ManagerHit::ScrollbarThumb => IDC_HAND,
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

            let drag_offset = window_state(hwnd).and_then(|s| {
                let inner = s.inner.borrow();
                inner.dragging_scrollbar.then_some(inner.scrollbar_grab_offset_dip)
            });
            if let Some(grab_offset) = drag_offset {
                if let Some(layout) = compute_current_notes_layout(hwnd)
                    && let (Some(track), Some(thumb)) =
                        (layout.scrollbar_track, layout.scrollbar_thumb)
                {
                    let new_scroll = scrollbar_scroll_from_thumb_top(
                        dip_y - grab_offset,
                        track,
                        thumb.height(),
                        layout.max_scroll,
                    );
                    let changed = window_state(hwnd).is_some_and(|s| {
                        let mut inner = s.inner.borrow_mut();
                        if (inner.scroll_y - new_scroll).abs() > 0.25 {
                            inner.scroll_y = new_scroll;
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
            let on_notes =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().tab == ManagerTab::Notes);
            if on_notes && let Some(layout) = compute_current_notes_layout(hwnd) {
                let wheel_delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
                let delta_dip = -(wheel_delta as f32 / 120.0) * SCROLL_STEP_DIP;
                let next_scroll = (layout.scroll_y + delta_dip).clamp(0.0, layout.max_scroll);
                let scroll_changed = window_state(hwnd).is_some_and(|s| {
                    let mut inner = s.inner.borrow_mut();
                    if (inner.scroll_y - next_scroll).abs() > 0.1 {
                        inner.scroll_y = next_scroll;
                        true
                    } else {
                        false
                    }
                });
                let (sx, sy) = lparam_point_signed(lparam);
                let mut pt = POINT { x: sx, y: sy };
                // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
                let hover_changed = if unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                    let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
                    update_hover(hwnd, px_to_dip(pt.x, dpi), px_to_dip(pt.y, dpi))
                } else {
                    false
                };
                if scroll_changed || hover_changed {
                    sync_child_edits(hwnd);
                    invalidate(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (px_x, px_y) = lparam_point_signed(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let dip_x = px_to_dip(px_x, dpi);
            let dip_y = px_to_dip(px_y, dpi);

            let tab = window_state(hwnd).map_or(ManagerTab::Notes, |s| s.inner.borrow().tab);
            let hit = match tab {
                ManagerTab::Notes => {
                    let Some(layout) = compute_current_notes_layout(hwnd) else {
                        return LRESULT(0);
                    };
                    let hit = hit_test_notes(&layout, dip_x, dip_y);
                    match hit {
                        ManagerHit::ScrollbarThumb => {
                            // SAFETY: Blur any focused child `EDIT` so empty pills show placeholder.
                            unsafe {
                                let _ = SetFocus(Some(hwnd));
                            }
                            if let Some(thumb) = layout.scrollbar_thumb {
                                if let Some(state) = window_state(hwnd) {
                                    let mut inner = state.inner.borrow_mut();
                                    inner.dragging_scrollbar = true;
                                    inner.scrollbar_grab_offset_dip = dip_y - thumb.top;
                                    inner.pressed = ManagerHit::ScrollbarThumb;
                                    inner.hovered = ManagerHit::ScrollbarThumb;
                                }
                                // SAFETY: Captures mouse drag until `WM_LBUTTONUP` / `WM_CAPTURECHANGED`.
                                unsafe {
                                    let _ = SetCapture(hwnd);
                                }
                                invalidate(hwnd);
                            }
                            return LRESULT(0);
                        }
                        ManagerHit::ScrollbarTrack => {
                            // SAFETY: Blur any focused child `EDIT` so empty pills show placeholder.
                            unsafe {
                                let _ = SetFocus(Some(hwnd));
                            }
                            if let (Some(track), Some(thumb)) =
                                (layout.scrollbar_track, layout.scrollbar_thumb)
                            {
                                let new_scroll = scrollbar_scroll_from_thumb_top(
                                    dip_y - thumb.height() * 0.5,
                                    track,
                                    thumb.height(),
                                    layout.max_scroll,
                                );
                                if let Some(state) = window_state(hwnd) {
                                    state.inner.borrow_mut().scroll_y = new_scroll;
                                }
                                invalidate(hwnd);
                            }
                            return LRESULT(0);
                        }
                        ManagerHit::SearchPill => {
                            focus_edit(hwnd, EditKind::Search);
                            return LRESULT(0);
                        }
                        ManagerHit::QuickPill => {
                            focus_edit(hwnd, EditKind::Quick);
                            return LRESULT(0);
                        }
                        ManagerHit::SearchClear => hit,
                        _ => {
                            // SAFETY: Blur any focused child `EDIT` on non-edit clicks.
                            unsafe {
                                let _ = SetFocus(Some(hwnd));
                            }
                            hit
                        }
                    }
                }
                ManagerTab::Settings => compute_current_settings_layout(hwnd)
                    .map_or(ManagerHit::None, |l| hit_test_settings(&l, dip_x, dip_y)),
            };

            if hit != ManagerHit::None {
                if let Some(state) = window_state(hwnd) {
                    let mut inner = state.inner.borrow_mut();
                    inner.hovered = hit.clone();
                    inner.pressed = hit;
                }
                // SAFETY: Captures press so dragging off a control cancels cleanly on release.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                invalidate(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (px_x, px_y) = lparam_point_signed(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let dip_x = px_to_dip(px_x, dpi);
            let dip_y = px_to_dip(px_y, dpi);

            let (was_dragging, pressed) = window_state(hwnd).map_or(
                (false, ManagerHit::None),
                |state| {
                    let mut inner = state.inner.borrow_mut();
                    let was_dragging = inner.dragging_scrollbar;
                    inner.dragging_scrollbar = false;
                    let pressed = std::mem::replace(&mut inner.pressed, ManagerHit::None);
                    (was_dragging, pressed)
                },
            );

            if was_dragging || pressed != ManagerHit::None {
                // SAFETY: Release capture before invoking modal dialogs or event callbacks.
                unsafe {
                    let _ = ReleaseCapture();
                }
            }

            if was_dragging {
                let _ = update_hover(hwnd, dip_x, dip_y);
                invalidate(hwnd);
                return LRESULT(0);
            }

            let tab = window_state(hwnd).map_or(ManagerTab::Notes, |s| s.inner.borrow().tab);
            let release_hit = match tab {
                ManagerTab::Notes => compute_current_notes_layout(hwnd)
                    .map_or(ManagerHit::None, |l| hit_test_notes(&l, dip_x, dip_y)),
                ManagerTab::Settings => compute_current_settings_layout(hwnd)
                    .map_or(ManagerHit::None, |l| hit_test_settings(&l, dip_x, dip_y)),
            };
            if let Some(state) = window_state(hwnd) {
                state.inner.borrow_mut().hovered = release_hit.clone();
            }
            invalidate(hwnd);

            if pressed != ManagerHit::None && pressed == release_hit {
                dispatch_hit_action(hwnd, release_hit);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            let changed = window_state(hwnd).is_some_and(|state| {
                let mut inner = state.inner.borrow_mut();
                let had_state = inner.dragging_scrollbar || inner.pressed != ManagerHit::None;
                inner.dragging_scrollbar = false;
                inner.pressed = ManagerHit::None;
                had_state
            });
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
        assert_eq!(hovered_card_id(&ManagerHit::CardColor("b".into())), Some("b"));
        assert_eq!(
            hovered_card_id(&ManagerHit::CardToggleVisibility("c".into())),
            Some("c")
        );
        assert_eq!(hovered_card_id(&ManagerHit::CardDelete("d".into())), Some("d"));
        assert_eq!(hovered_card_id(&ManagerHit::SearchPill), None);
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
    fn scrollbar_scroll_clamps_to_track_bounds() {
        let track = RectF::from_xywh(500.0, 100.0, 6.0, 200.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(50.0, track, 40.0, 400.0), 0.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(180.0, track, 40.0, 400.0), 200.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(999.0, track, 40.0, 400.0), 400.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(120.0, track, 200.0, 400.0), 0.0);
    }
}
