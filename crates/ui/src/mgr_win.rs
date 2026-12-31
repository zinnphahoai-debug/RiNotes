use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use rinotes_core::model::{Note, NoteId, Visibility};
use rinotes_core::settings::{
    AppSettings, MAX_AUTO_HIDE_MINUTES, MIN_AUTO_HIDE_MINUTES, NOTE_SIZE_PRESETS, step_opacity,
};
use rinotes_core::store::{DEFAULT_TITLE_MAX_CHARS, derive_title};
use rinotes_core::theme::next_theme;
use rinotes_platform::appearance::is_system_dark_mode;
use rinotes_platform::monitors::enumerate_monitor_work_areas;
use rinotes_platform::raii::{OwnedHBrush, OwnedHFont, OwnedHIcon};
use rinotes_platform::tray::load_app_icon;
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
    TrackMouseEvent, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_OEM_COMMA, VK_RETURN,
    VK_RIGHT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_DBLCLKS, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC,
    GetClientRect, GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
    HMENU, HTCLIENT, ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_HAND, IDC_IBEAM, IsIconic, IsWindow,
    IsWindowVisible, KillTimer, LoadCursorW, MINMAXINFO, MoveWindow, PostMessageW,
    RegisterClassExW, SM_CXICON, SM_CXSMICON, SW_HIDE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOZORDER, SendMessageW, SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
    WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DPICHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR,
    WM_SETFONT, WM_SETICON, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WNDCLASSEXW, WNDPROC, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{PCWSTR, w};

use crate::mgr_layout::{
    DEFAULT_MANAGER_HEIGHT_DIP, DEFAULT_MANAGER_WIDTH_DIP, GridKeyDir, MIN_MANAGER_HEIGHT_DIP,
    MIN_MANAGER_WIDTH_DIP, ManagerHit, ManagerTab, NotesViewLayout, RectF, StudioSection,
    StudioViewLayout, VisibilityFilter, compute_confirm_modal_layout, compute_context_menu_layout,
    compute_filter_counts, compute_notes_view, compute_scroll_into_view, compute_studio_view,
    compute_toast_layout, estimate_modal_body_lines, hit_test_confirm_modal, hit_test_context_menu,
    hit_test_notes, hit_test_studio, hit_test_toast, next_grid_selection_index,
    opacity_from_horizontal_slider, opacity_from_vertical_slider,
};
use crate::mgr_paint::{
    ConfirmModalRenderState, ContextMenuIcon, ContextMenuItemRender, ContextMenuRenderState,
    D2dManagerRenderer, NotesRenderState, OverlayRenderState, StudioRenderState, ToastRenderState,
};
pub use crate::mgr_paint::ToastKind;
use crate::theme::{create_ui_font, rgb_colorref, scale_dip};
use crate::to_wide_null;

const MANAGER_WINDOW_CLASS: PCWSTR = w!("RiNotesManagerWindow");
const EDIT_FONT_PT: i32 = 9;
const EDIT_HEIGHT_DIP: f32 = 20.0;

const MANAGER_WINDOW_STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0 | WS_CLIPCHILDREN.0);

const SETTING_DIM_STEP: i32 = 20;
const SCROLL_STEP_DIP: f32 = 48.0;

const ID_SEARCH_EDIT: usize = 201;

const WM_APP_FOCUS_SEARCH: u32 = WM_APP + 11;
const WM_APP_NEW_NOTE: u32 = WM_APP + 12;
const WM_APP_OPEN_STUDIO: u32 = WM_APP + 13;
const WM_APP_ESCAPE: u32 = WM_APP + 14;
const SAVED_BADGE_TIMER_ID: usize = 10;
const SAVED_BADGE_DURATION_MS: u32 = 2000;
const TOAST_TIMER_ID: usize = 11;
const MAX_QUEUED_TOASTS: usize = 6;

const DWMWA_USE_IMMERSIVE_DARK_MODE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(20);
const DWMWA_CAPTION_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(35);
const DWMWA_TEXT_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(36);

const COLOR_LIGHT_CAPTION: COLORREF = rgb_colorref(0xF5, 0xF5, 0xF7);
const COLOR_LIGHT_CAPTION_TEXT: COLORREF = rgb_colorref(0x1D, 0x1D, 0x1F);
const COLOR_LIGHT_SEARCH_BG: COLORREF = rgb_colorref(0xE0, 0xE0, 0xE6);
const COLOR_LIGHT_TEXT: COLORREF = rgb_colorref(0x1D, 0x1D, 0x1F);

const COLOR_DARK_CAPTION: COLORREF = rgb_colorref(0x1E, 0x1E, 0x1E);
const COLOR_DARK_CAPTION_TEXT: COLORREF = rgb_colorref(0xF5, 0xF5, 0xF7);
const COLOR_DARK_SEARCH_BG: COLORREF = rgb_colorref(0x36, 0x36, 0x3A);
const COLOR_DARK_TEXT: COLORREF = rgb_colorref(0xF5, 0xF5, 0xF7);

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
    ApplyOpacityToAllNotes(u8),
    ResetDefaultSettings,
    OpenDataFolder,
}

/// Callback sink invoked synchronously on the UI thread for manager window actions.
pub type ManagerEventSink = Rc<dyn Fn(ManagerUiEvent)>;

struct EditSubclassState {
    original_proc: WNDPROC,
    parent: HWND,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContextMenuAction {
    Open,
    CollapseBubble,
    Delete,
}

struct ContextMenuEntry {
    action: ContextMenuAction,
    label: &'static str,
    icon: ContextMenuIcon,
    destructive: bool,
}

struct ContextMenuState {
    note_id: NoteId,
    anchor_x: f32,
    anchor_y: f32,
    entries: Vec<ContextMenuEntry>,
    separator_before: Option<usize>,
}

enum ConfirmAction {
    DeleteNote(NoteId),
    ResetDefaultSettings,
}

struct ConfirmModalState {
    action: ConfirmAction,
    title: String,
    message: String,
    confirm_label: &'static str,
    is_destructive: bool,
    confirm_focused: bool,
}

struct ToastItem {
    kind: ToastKind,
    message: String,
    duration_ms: u32,
}

struct ManagerInner {
    renderer: D2dManagerRenderer,
    search_edit: HWND,
    edit_font: OwnedHFont,
    light_search_brush: OwnedHBrush,
    dark_search_brush: OwnedHBrush,
    dpi: u32,
    system_is_dark: bool,
    tab: ManagerTab,
    filter: VisibilityFilter,
    studio_section: StudioSection,
    sidebar_override: Option<bool>,
    notes_scroll_y: f32,
    studio_scroll_y: f32,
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
    dragging_preview_opacity_slider: bool,
    opacity_drag_initial: Option<u8>,
    tracking_mouse: bool,
    show_saved_badge: bool,
    context_menu: Option<ContextMenuState>,
    confirm_modal: Option<ConfirmModalState>,
    active_toast: Option<ToastItem>,
    toast_queue: VecDeque<ToastItem>,
}

impl ManagerInner {
    fn is_dark(&self) -> bool {
        self.settings.appearance.resolve_dark(self.system_is_dark)
    }

    fn filter_counts(&self) -> [usize; 4] {
        compute_filter_counts(&self.notes)
    }

    fn notes_layout(&self, w: f32, h: f32) -> NotesViewLayout {
        compute_notes_view(
            w,
            h,
            &self.notes,
            self.filter,
            self.has_search_text,
            self.notes_scroll_y,
            self.any_visible_notes,
            self.sidebar_override,
        )
    }

    fn studio_layout(&self, w: f32, h: f32) -> StudioViewLayout {
        compute_studio_view(
            w,
            h,
            self.studio_section,
            self.studio_scroll_y,
            self.sidebar_override,
            self.has_search_text,
            self.filter_counts(),
        )
    }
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

/// Resizable macOS Floating Split View Direct2D Manager & Customization Studio window.
pub struct ManagerWindow {
    hwnd: HWND,
    // Keep icons alive strictly longer than `hwnd` (dropped after `DestroyWindow`).
    _big_icon: OwnedHIcon,
    _small_icon: OwnedHIcon,
    _not_send_sync: PhantomData<Rc<()>>,
}

impl ManagerWindow {
    /// Creates the Manager & Studio window (initially hidden; call `show_and_focus` to show).
    pub fn create(
        settings: &AppSettings,
        system_is_dark: bool,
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
        let (win_w, win_h) = outer_size_for_client_dip(
            DEFAULT_MANAGER_WIDTH_DIP,
            DEFAULT_MANAGER_HEIGHT_DIP,
            initial_dpi,
        );
        let (x, y) = centered_origin_on_primary(win_w, win_h);

        let validated_settings = settings.clone().validated();
        let initial_is_dark = validated_settings.appearance.resolve_dark(system_is_dark);
        let edit_font = create_ui_font(initial_dpi, EDIT_FONT_PT, false);
        // SAFETY: `CreateSolidBrush` takes a plain `COLORREF`; ownership transfers to RAII.
        let light_search_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLOR_LIGHT_SEARCH_BG) });
        // SAFETY: `CreateSolidBrush` takes a plain `COLORREF`; ownership transfers to RAII.
        let dark_search_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLOR_DARK_SEARCH_BG) });

        let state = Box::new(ManagerWindowState {
            event_sink,
            inner: RefCell::new(ManagerInner {
                renderer,
                search_edit: HWND::default(),
                edit_font,
                light_search_brush,
                dark_search_brush,
                dpi: initial_dpi,
                system_is_dark,
                tab: ManagerTab::Notes,
                filter: VisibilityFilter::All,
                studio_section: StudioSection::Appearance,
                sidebar_override: None,
                notes_scroll_y: 0.0,
                studio_scroll_y: 0.0,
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
                dragging_preview_opacity_slider: false,
                opacity_drag_initial: None,
                tracking_mouse: false,
                show_saved_badge: false,
                context_menu: None,
                confirm_modal: None,
                active_toast: None,
                toast_queue: VecDeque::new(),
            }),
        });

        let mut create_params = CreateParams {
            state: Box::into_raw(state),
            attached: false,
        };

        // SAFETY: `MANAGER_WINDOW_CLASS` is registered; `create_params` stays alive on the stack
        // for synchronous `CreateWindowExW` execution.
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

        apply_dwm_titlebar_style(hwnd, initial_is_dark);
        // SAFETY: `hwnd` is valid; `_big_icon` and `_small_icon` outlive `hwnd`.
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
            let (scaled_w, scaled_h) = outer_size_for_client_dip(
                DEFAULT_MANAGER_WIDTH_DIP,
                DEFAULT_MANAGER_HEIGHT_DIP,
                actual_dpi,
            );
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
        let pending_toast_dur = window_state(self.hwnd).and_then(|state| {
            let mut inner = state.inner.borrow_mut();
            if inner.active_toast.is_none()
                && let Some(next) = inner.toast_queue.pop_front()
            {
                inner.active_toast = Some(next);
            }
            inner.active_toast.as_ref().map(|t| t.duration_ms)
        });
        if let Some(duration_ms) = pending_toast_dur {
            // SAFETY: `self.hwnd` is valid; arms/resumes the toast timer once visible.
            unsafe {
                if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                    let _ = SetTimer(Some(self.hwnd), TOAST_TIMER_ID, duration_ms, None);
                }
            }
        }
        invalidate(self.hwnd);
    }

    pub fn hide(&self) {
        hide_manager_window(self.hwnd);
    }

    pub fn is_dark_mode(&self) -> bool {
        window_state(self.hwnd).is_some_and(|s| s.inner.borrow().is_dark())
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
                let layout = inner.notes_layout(w, h);
                inner.notes_scroll_y = layout.scroll_y;
            }
        }
        sync_search_edit(self.hwnd);
        invalidate(self.hwnd);
    }

    pub fn sync_settings(&self, settings: &AppSettings) {
        let validated = settings.clone().validated();
        let dark_change = window_state(self.hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            let prev_dark = inner.is_dark();
            inner.settings = validated;
            let next_dark = inner.is_dark();
            (prev_dark != next_dark, next_dark)
        });
        if let Some((changed, is_dark)) = dark_change
            && changed
        {
            apply_dwm_titlebar_style(self.hwnd, is_dark);
        }
        invalidate(self.hwnd);
    }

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

    /// Shows an in-app macOS-style toast banner synchronized with the window's Light/Dark theme.
    pub fn show_toast(&self, kind: ToastKind, message: impl Into<String>) {
        let message = message.into();
        if message.trim().is_empty() {
            return;
        }
        let item = ToastItem {
            kind,
            message,
            duration_ms: toast_duration_ms(kind),
        };
        let arm_duration = window_state(self.hwnd).and_then(|state| {
            let mut inner = state.inner.borrow_mut();
            let replace_now = match &inner.active_toast {
                None => true,
                Some(active) => {
                    matches!(active.kind, ToastKind::Success | ToastKind::Info)
                        && matches!(item.kind, ToastKind::Success | ToastKind::Info)
                }
            };
            if replace_now {
                let dur = item.duration_ms;
                inner.active_toast = Some(item);
                Some(dur)
            } else {
                if inner.toast_queue.len() >= MAX_QUEUED_TOASTS {
                    inner.toast_queue.pop_front();
                }
                inner.toast_queue.push_back(item);
                None
            }
        });
        if let Some(duration_ms) = arm_duration
            && self.is_visible()
        {
            // SAFETY: `self.hwnd` is valid; arms/resets the one-shot toast auto-dismiss timer.
            unsafe {
                if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                    let _ = SetTimer(Some(self.hwnd), TOAST_TIMER_ID, duration_ms, None);
                }
            }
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
    let travel = (track.height() - thumb_height).max(0.0);
    if travel <= 0.0 || max_scroll <= 0.0 {
        return 0.0;
    }
    ((desired_thumb_top - track.top) / travel).clamp(0.0, 1.0) * max_scroll
}

fn system_dpi() -> u32 {
    // SAFETY: `GetDpiForSystem` takes no pointers.
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 { 96 } else { dpi }
}

fn window_dpi(hwnd: HWND, fallback: u32) -> u32 {
    // SAFETY: `GetDpiForWindow` accepts a valid `HWND`.
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => fallback,
        dpi => dpi,
    }
}

fn outer_size_for_client_dip(client_w_dip: i32, client_h_dip: i32, dpi: u32) -> (i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: scale_dip(client_w_dip, dpi),
        bottom: scale_dip(client_h_dip, dpi),
    };
    // SAFETY: `rc` is writable stack storage; computes outer frame size including borders/titlebar.
    let ok = unsafe {
        AdjustWindowRectExForDpi(&mut rc, MANAGER_WINDOW_STYLE, false, WS_EX_APPWINDOW, dpi)
    }
    .is_ok();
    if ok {
        (rc.right - rc.left, rc.bottom - rc.top)
    } else {
        (
            scale_dip(client_w_dip, dpi) + 16,
            scale_dip(client_h_dip, dpi) + 40,
        )
    }
}

fn centered_origin_on_primary(win_w: i32, win_h: i32) -> (i32, i32) {
    let monitors = enumerate_monitor_work_areas();
    if let Some(m) = monitors.first() {
        let x = m.left + (m.width() - win_w) / 2;
        let y = m.top + (m.height() - win_h) / 2;
        (x.max(m.left), y.max(m.top))
    } else {
        (140, 80)
    }
}

fn apply_dwm_titlebar_style(hwnd: HWND, is_dark: bool) {
    rinotes_platform::appearance::apply_preferred_app_theme(is_dark);
    let dark_mode: i32 = i32::from(is_dark);
    let (caption_color, text_color) = if is_dark {
        (COLOR_DARK_CAPTION, COLOR_DARK_CAPTION_TEXT)
    } else {
        (COLOR_LIGHT_CAPTION, COLOR_LIGHT_CAPTION_TEXT)
    };
    // SAFETY: Each attribute value is a stack primitive matching the exact DWM attribute size.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_mode as *const i32).cast::<c_void>(),
            size_of::<i32>() as u32,
        );
    }
    // SAFETY: Same as above; ignored gracefully on older Windows 10 builds.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            (&caption_color as *const COLORREF).cast::<c_void>(),
            size_of::<COLORREF>() as u32,
        );
    }
    // SAFETY: Same as above; ignored gracefully on older Windows 10 builds.
    unsafe {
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
    // SAFETY: `parent` is valid, `EDIT` is a standard Win32 class, and `ID_SEARCH_EDIT` is unique.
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
    // SAFETY: Store `EditSubclassState` in `GWLP_USERDATA` before replacing `GWLP_WNDPROC`.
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
    // SAFETY: `GWLP_USERDATA` holds `0` or a valid `EditSubclassState` pointer freed in `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        // SAFETY: No subclass state remains; forward to default proc.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: Non-zero `ptr` points to a live `EditSubclassState`.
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
            if is_ctrl_down() && vk == b'F' as u16 {
                return LRESULT(0);
            }
            if is_ctrl_down() && vk == b'N' as u16 {
                // SAFETY: `parent` is the owning `ManagerWindow`.
                unsafe {
                    let _ = PostMessageW(Some(parent), WM_APP_NEW_NOTE, WPARAM(0), LPARAM(0));
                }
                return LRESULT(0);
            }
            if is_ctrl_down() && vk == VK_OEM_COMMA.0 {
                // SAFETY: `parent` is the owning `ManagerWindow`.
                unsafe {
                    let _ = PostMessageW(Some(parent), WM_APP_OPEN_STUDIO, WPARAM(0), LPARAM(0));
                }
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                // SAFETY: `parent` is the owning `ManagerWindow`.
                unsafe {
                    let _ = PostMessageW(Some(parent), WM_APP_ESCAPE, WPARAM(0), LPARAM(0));
                }
                return LRESULT(0);
            }
            // SAFETY: Forward remaining keys to the original `EDIT` proc.
            unsafe { CallWindowProcW(original_proc, hwnd, msg, wparam, lparam) }
        }
        WM_CHAR => {
            let ch = wparam.0 as u16;
            // Suppress beep from Ctrl+F / Ctrl+N / Ctrl+, / Esc inside single-line EDIT.
            if ch == 6 || ch == 14 || ch == 27 || (is_ctrl_down() && ch == b',' as u16) {
                return LRESULT(0);
            }
            // SAFETY: Forward printable characters to the original `EDIT` proc.
            unsafe { CallWindowProcW(original_proc, hwnd, msg, wparam, lparam) }
        }
        // SAFETY: Forward all other messages to the original `EDIT` proc.
        _ => unsafe { CallWindowProcW(original_proc, hwnd, msg, wparam, lparam) },
    }
}

fn is_ctrl_down() -> bool {
    // SAFETY: `GetKeyState` queries the thread keyboard state with a virtual key constant.
    unsafe { (GetKeyState(i32::from(VK_CONTROL.0)) as u16 & 0x8000) != 0 }
}

fn window_state<'a>(hwnd: HWND) -> Option<&'a ManagerWindowState> {
    // SAFETY: `GWLP_USERDATA` holds `0` or a valid `ManagerWindowState` freed in `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        None
    } else {
        // SAFETY: Non-zero `ptr` points to a live `ManagerWindowState` on the UI thread.
        Some(unsafe { &*(ptr as *const ManagerWindowState) })
    }
}

fn emit_event(hwnd: HWND, event: ManagerUiEvent) {
    let sink = window_state(hwnd).map(|s| s.event_sink.clone());
    if let Some(sink) = sink {
        sink(event);
    }
}

fn invalidate(hwnd: HWND) {
    // SAFETY: `hwnd` is a valid window owned by this process.
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn client_size_px(hwnd: HWND) -> Option<(i32, i32)> {
    let mut rc = RECT::default();
    // SAFETY: `hwnd` is valid and `rc` is writable stack storage.
    unsafe { GetClientRect(hwnd, &mut rc) }.ok()?;
    Some(((rc.right - rc.left).max(0), (rc.bottom - rc.top).max(0)))
}

fn client_size_dip(hwnd: HWND) -> Option<(f32, f32)> {
    let dpi = window_state(hwnd)?.inner.borrow().dpi;
    let (pw, ph) = client_size_px(hwnd)?;
    Some((px_to_dip(pw, dpi), px_to_dip(ph, dpi)))
}

fn apply_font_to_edit(edit: HWND, font: windows::Win32::Graphics::Gdi::HFONT) {
    // SAFETY: `edit` is a valid child `EDIT` window and `font` is kept alive by `ManagerInner`.
    unsafe {
        let _ = SendMessageW(
            edit,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
    }
}

fn read_search_text(edit: HWND) -> String {
    if edit.0.is_null() {
        return String::new();
    }
    // SAFETY: `edit` is a valid child `EDIT` window.
    let len = unsafe { GetWindowTextLengthW(edit) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    // SAFETY: `buf` holds `len + 1` writable UTF-16 code units.
    let copied = unsafe { GetWindowTextW(edit, &mut buf) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..(copied as usize).min(buf.len())])
}

fn set_search_text(edit: HWND, text: &str) {
    let wide = to_wide_null(text);
    // SAFETY: `edit` is valid and `wide` is NUL-terminated UTF-16.
    unsafe {
        let _ = SetWindowTextW(edit, PCWSTR(wide.as_ptr()));
    }
}

fn sync_search_edit(hwnd: HWND) {
    let client_dip = client_size_dip(hwnd);
    let payload = window_state(hwnd).and_then(|state| {
        let inner = state.inner.borrow();
        if inner.search_edit.0.is_null() {
            return None;
        }
        if inner.confirm_modal.is_some() || inner.context_menu.is_some() {
            return Some((inner.search_edit, inner.dpi, None));
        }
        let (w, h) = client_dip?;
        let edit_rect = match inner.tab {
            ManagerTab::Notes => {
                let layout = inner.notes_layout(w, h);
                (inner.search_focused || inner.has_search_text).then_some(layout.search_edit_rect)
            }
            ManagerTab::Settings => {
                let layout = inner.studio_layout(w, h);
                (inner.search_focused || inner.has_search_text)
                    .then(|| layout.shell.sidebar.as_ref().map(|sb| sb.search_edit_rect))
                    .flatten()
            }
        };
        Some((inner.search_edit, inner.dpi, edit_rect))
    });

    let Some((edit, dpi, maybe_rect)) = payload else {
        return;
    };
    if let Some(er) = maybe_rect {
        let h_px = dip_to_px(EDIT_HEIGHT_DIP, dpi);
        let y_px = dip_to_px(er.center_y() - EDIT_HEIGHT_DIP * 0.5, dpi);
        let x_px = dip_to_px(er.left, dpi);
        let w_px = dip_to_px(er.width().max(16.0), dpi);
        // SAFETY: `edit` is a valid child `EDIT` window owned by `hwnd`.
        unsafe {
            let _ = MoveWindow(edit, x_px, y_px, w_px, h_px, true);
            let _ = ShowWindow(edit, SW_SHOW);
        }
    } else {
        // SAFETY: `edit` is a valid child `EDIT` window owned by `hwnd`.
        unsafe {
            let _ = ShowWindow(edit, SW_HIDE);
        }
    }
}

fn focus_search_edit(hwnd: HWND) {
    let edit_opt = window_state(hwnd).map(|state| {
        let mut inner = state.inner.borrow_mut();
        if inner.tab == ManagerTab::Settings {
            inner.tab = ManagerTab::Notes;
        }
        inner.search_focused = true;
        inner.search_edit
    });
    sync_search_edit(hwnd);
    if let Some(edit) = edit_opt
        && !edit.0.is_null()
    {
        // SAFETY: `edit` is a valid child `EDIT` window; focus enables typing immediately.
        unsafe {
            let _ = SetFocus(Some(edit));
        }
    }
    invalidate(hwnd);
}

fn handle_escape_action(hwnd: HWND) {
    let action = window_state(hwnd).map(|state| {
        let mut inner = state.inner.borrow_mut();
        if inner.context_menu.take().is_some() {
            inner.hovered = ManagerHit::None;
            inner.pressed = ManagerHit::None;
            return (3u8, false, HWND::default());
        }
        if inner.confirm_modal.take().is_some() {
            inner.hovered = ManagerHit::None;
            inner.pressed = ManagerHit::None;
            return (3u8, false, HWND::default());
        }
        if inner.search_focused || inner.has_search_text {
            let had_text = inner.has_search_text;
            inner.has_search_text = false;
            inner.search_focused = false;
            let edit = inner.search_edit;
            return (1u8, had_text, edit);
        }
        if inner.tab == ManagerTab::Settings {
            inner.tab = ManagerTab::Notes;
            return (2u8, false, HWND::default());
        }
        (0u8, false, HWND::default())
    });

    if let Some((kind, had_text, edit)) = action {
        match kind {
            1 => {
                if !edit.0.is_null() {
                    set_search_text(edit, "");
                }
                // SAFETY: Return keyboard focus to the manager window.
                unsafe {
                    let _ = SetFocus(Some(hwnd));
                }
                sync_search_edit(hwnd);
                if had_text {
                    emit_event(hwnd, ManagerUiEvent::SearchChanged(String::new()));
                }
                invalidate(hwnd);
            }
            2 | 3 => {
                sync_search_edit(hwnd);
                invalidate(hwnd);
            }
            _ => {}
        }
    }
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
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

fn hiword(value: usize) -> u16 {
    ((value >> 16) & 0xFFFF) as u16
}

fn hit_test_current(hwnd: HWND, x_dip: f32, y_dip: f32) -> ManagerHit {
    let Some((w, h)) = client_size_dip(hwnd) else {
        return ManagerHit::None;
    };
    window_state(hwnd).map_or(ManagerHit::None, |state| {
        let inner = state.inner.borrow();
        if let Some(modal) = &inner.confirm_modal {
            let modal_layout =
                compute_confirm_modal_layout(w, h, estimate_modal_body_lines(&modal.message));
            return hit_test_confirm_modal(&modal_layout, x_dip, y_dip);
        }
        if let Some(menu) = &inner.context_menu {
            let menu_layout = compute_context_menu_layout(
                w,
                h,
                menu.anchor_x,
                menu.anchor_y,
                menu.entries.len(),
                menu.separator_before,
            );
            return hit_test_context_menu(&menu_layout, x_dip, y_dip);
        }
        if let Some(toast) = &inner.active_toast {
            let toast_layout = compute_toast_layout(w, h, &toast.message);
            if let Some(hit) = hit_test_toast(&toast_layout, x_dip, y_dip) {
                return hit;
            }
        }
        match inner.tab {
            ManagerTab::Notes => {
                let layout = inner.notes_layout(w, h);
                hit_test_notes(&layout, x_dip, y_dip)
            }
            ManagerTab::Settings => {
                let layout = inner.studio_layout(w, h);
                hit_test_studio(&layout, x_dip, y_dip)
            }
        }
    })
}

fn toast_duration_ms(kind: ToastKind) -> u32 {
    match kind {
        ToastKind::Success => 3000,
        ToastKind::Info => 3500,
        ToastKind::Warning => 6000,
        ToastKind::Error => 7000,
    }
}

fn advance_toast(hwnd: HWND) {
    let next_dur = window_state(hwnd).and_then(|state| {
        let mut inner = state.inner.borrow_mut();
        if let Some(next) = inner.toast_queue.pop_front() {
            let dur = next.duration_ms;
            inner.active_toast = Some(next);
            Some(dur)
        } else {
            inner.active_toast = None;
            None
        }
    });
    // SAFETY: `hwnd` is valid; either kill or re-arm the one-shot toast timer.
    unsafe {
        if let Some(dur) = next_dur {
            let _ = SetTimer(Some(hwnd), TOAST_TIMER_ID, dur, None);
        } else {
            let _ = KillTimer(Some(hwnd), TOAST_TIMER_ID);
        }
    }
    invalidate(hwnd);
}

fn hide_manager_window(hwnd: HWND) {
    if let Some(state) = window_state(hwnd) {
        let mut inner = state.inner.borrow_mut();
        inner.context_menu = None;
        inner.confirm_modal = None;
        inner.hovered = ManagerHit::None;
        inner.pressed = ManagerHit::None;
        inner.dragging_scrollbar = false;
        inner.dragging_opacity_slider = false;
        inner.dragging_preview_opacity_slider = false;
        inner.opacity_drag_initial = None;
    }
    // SAFETY: `hwnd` is valid; pause toast timer while hidden so alerts are not missed.
    unsafe {
        if !hwnd.0.is_null() && IsWindow(Some(hwnd)).as_bool() {
            let _ = KillTimer(Some(hwnd), TOAST_TIMER_ID);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn close_confirm_modal(hwnd: HWND) -> Option<ConfirmAction> {
    let action = window_state(hwnd).and_then(|state| {
        let mut inner = state.inner.borrow_mut();
        inner.hovered = ManagerHit::None;
        inner.pressed = ManagerHit::None;
        inner.confirm_modal.take().map(|m| m.action)
    });
    sync_search_edit(hwnd);
    invalidate(hwnd);
    action
}

fn dispatch_confirm_action(hwnd: HWND, action: ConfirmAction) {
    match action {
        ConfirmAction::DeleteNote(note_id) => {
            emit_event(hwnd, ManagerUiEvent::DeleteNote(note_id));
        }
        ConfirmAction::ResetDefaultSettings => {
            emit_event(hwnd, ManagerUiEvent::ResetDefaultSettings);
        }
    }
}

fn paint_manager(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: `hwnd` is handling `WM_PAINT` and `ps` is writable stack storage.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let _paint_guard = PaintGuard { hwnd, ps: &ps };
    if hdc.0.is_null() {
        return;
    }
    let Some((pw, ph)) = client_size_px(hwnd) else {
        return;
    };
    if pw <= 0 || ph <= 0 {
        return;
    }

    if let Some(state) = window_state(hwnd) {
        let mut inner_guard = state.inner.borrow_mut();
        let inner = &mut *inner_guard;
        let dpi = inner.dpi;
        let w = px_to_dip(pw, dpi);
        let h = px_to_dip(ph, dpi);
        let is_dark = inner.is_dark();

        let menu_layout = inner.context_menu.as_ref().map(|menu| {
            compute_context_menu_layout(
                w,
                h,
                menu.anchor_x,
                menu.anchor_y,
                menu.entries.len(),
                menu.separator_before,
            )
        });
        let menu_items: Vec<ContextMenuItemRender<'_>> = inner
            .context_menu
            .as_ref()
            .map(|menu| {
                menu.entries
                    .iter()
                    .map(|e| ContextMenuItemRender {
                        label: e.label,
                        icon: e.icon,
                        destructive: e.destructive,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let context_menu_state = menu_layout.as_ref().map(|layout| ContextMenuRenderState {
            items: &menu_items,
            layout,
        });
        let modal_layout = inner.confirm_modal.as_ref().map(|m| {
            compute_confirm_modal_layout(w, h, estimate_modal_body_lines(&m.message))
        });
        let toast_layout = inner
            .active_toast
            .as_ref()
            .map(|t| compute_toast_layout(w, h, &t.message));

        let confirm_state = match (&inner.confirm_modal, &modal_layout) {
            (Some(m), Some(layout)) => Some(ConfirmModalRenderState {
                title: &m.title,
                message: &m.message,
                cancel_label: "Hủy",
                confirm_label: m.confirm_label,
                confirm_focused: m.confirm_focused,
                is_destructive: m.is_destructive,
                layout,
            }),
            _ => None,
        };
        let toast_state = match (&inner.active_toast, &toast_layout) {
            (Some(t), Some(layout)) => Some(ToastRenderState {
                kind: t.kind,
                message: &t.message,
                layout,
            }),
            _ => None,
        };
        let overlay = OverlayRenderState {
            context_menu: context_menu_state,
            confirm_modal: confirm_state,
            toast: toast_state,
        };

        match inner.tab {
            ManagerTab::Notes => {
                let layout = inner.notes_layout(w, h);
                let scroll_y = layout.scroll_y;
                let hovered_card = hovered_card_id(&inner.hovered).map(str::to_string);
                let selected_card = inner.selected_note_id.clone();
                let total_notes_count = inner.notes.len();
                let rstate = NotesRenderState {
                    is_dark,
                    filter: inner.filter,
                    search_focused: inner.search_focused,
                    has_search_text: inner.has_search_text,
                    hover: &inner.hovered,
                    pressed: &inner.pressed,
                    hovered_card: hovered_card.as_deref(),
                    selected_card: selected_card.as_deref(),
                    total_notes_count,
                    now_secs: now_unix_secs(),
                };
                let _ = inner.renderer.render_notes(
                    hwnd,
                    pw as u32,
                    ph as u32,
                    dpi,
                    &layout,
                    &rstate,
                    &overlay,
                );
                inner.notes_scroll_y = scroll_y;
            }
            ManagerTab::Settings => {
                let layout = inner.studio_layout(w, h);
                let scroll_y = layout.scroll_y;
                let settings_clone = inner.settings.clone();
                let data_dir = inner.data_dir.clone();
                let saved_badge = inner.show_saved_badge;
                let has_search_text = inner.has_search_text;
                let rstate = StudioRenderState {
                    is_dark,
                    settings: &settings_clone,
                    data_dir_display: &data_dir,
                    saved_badge_visible: saved_badge,
                    has_search_text,
                    hover: &inner.hovered,
                    pressed: &inner.pressed,
                };
                let _ = inner.renderer.render_studio(
                    hwnd,
                    pw as u32,
                    ph as u32,
                    dpi,
                    &layout,
                    &rstate,
                    &overlay,
                );
                inner.studio_scroll_y = scroll_y;
            }
        }
    }
}

fn show_card_context_menu(hwnd: HWND, note_id: &str, client_x: i32, client_y: i32) {
    let changed = window_state(hwnd).is_some_and(|state| {
        let mut inner = state.inner.borrow_mut();
        let Some(vis) = inner
            .notes
            .iter()
            .find(|n| n.id == note_id)
            .map(|n| n.visibility)
        else {
            return false;
        };
        let mut entries = vec![ContextMenuEntry {
            action: ContextMenuAction::Open,
            label: "Mở ghi chú",
            icon: ContextMenuIcon::Open,
            destructive: false,
        }];
        if matches!(vis, Visibility::Expanded | Visibility::RolledUp) {
            entries.push(ContextMenuEntry {
                action: ContextMenuAction::CollapseBubble,
                label: "Thu thành bong bóng",
                icon: ContextMenuIcon::Bubble,
                destructive: false,
            });
        }
        let sep_idx = entries.len();
        entries.push(ContextMenuEntry {
            action: ContextMenuAction::Delete,
            label: "Xóa ghi chú",
            icon: ContextMenuIcon::Delete,
            destructive: true,
        });
        let dpi = inner.dpi;
        inner.context_menu = Some(ContextMenuState {
            note_id: note_id.to_string(),
            anchor_x: px_to_dip(client_x, dpi),
            anchor_y: px_to_dip(client_y, dpi),
            entries,
            separator_before: Some(sep_idx),
        });
        inner.hovered = ManagerHit::None;
        inner.pressed = ManagerHit::None;
        true
    });
    if changed {
        sync_search_edit(hwnd);
        invalidate(hwnd);
    }
}

fn confirm_and_delete_note(hwnd: HWND, note_id: &str) {
    let changed = window_state(hwnd).is_some_and(|state| {
        let mut inner = state.inner.borrow_mut();
        let label = inner
            .notes
            .iter()
            .find(|n| n.id == note_id)
            .map(|n| derive_title(&n.content, DEFAULT_TITLE_MAX_CHARS))
            .unwrap_or_else(|| "ghi chú này".to_string());
        inner.context_menu = None;
        inner.confirm_modal = Some(ConfirmModalState {
            action: ConfirmAction::DeleteNote(note_id.to_string()),
            title: "Xóa ghi chú?".to_string(),
            message: format!(
                "Bạn có chắc chắn muốn xóa vĩnh viễn \"{label}\"?\nThao tác này không thể hoàn tác."
            ),
            confirm_label: "Xóa vĩnh viễn",
            is_destructive: true,
            confirm_focused: false,
        });
        inner.hovered = ManagerHit::None;
        inner.pressed = ManagerHit::None;
        true
    });
    if changed {
        sync_search_edit(hwnd);
        invalidate(hwnd);
    }
}

fn confirm_reset_defaults(hwnd: HWND) {
    let changed = window_state(hwnd).is_some_and(|state| {
        let mut inner = state.inner.borrow_mut();
        inner.context_menu = None;
        inner.confirm_modal = Some(ConfirmModalState {
            action: ConfirmAction::ResetDefaultSettings,
            title: "Khôi phục cài đặt mặc định?".to_string(),
            message: "Tất cả tùy chọn giao diện, kích thước và hành vi sẽ trở về mặc định.\nCác ghi chú của bạn không bị xóa."
                .to_string(),
            confirm_label: "Khôi phục",
            is_destructive: false,
            confirm_focused: false,
        });
        inner.hovered = ManagerHit::None;
        inner.pressed = ManagerHit::None;
        true
    });
    if changed {
        sync_search_edit(hwnd);
        invalidate(hwnd);
    }
}

fn apply_opacity_slider_x(hwnd: HWND, x_dip: f32) -> Option<u8> {
    let (w, h) = client_size_dip(hwnd)?;
    let state = window_state(hwnd)?;
    let mut inner = state.inner.borrow_mut();
    if inner.tab != ManagerTab::Settings || inner.studio_section != StudioSection::Appearance {
        return None;
    }
    let layout = inner.studio_layout(w, h);
    let next = opacity_from_horizontal_slider(x_dip, layout.opacity_slider_track);
    if inner.settings.default_style.opacity != next {
        inner.settings.default_style.opacity = next;
        Some(next)
    } else {
        None
    }
}

fn apply_preview_opacity_slider_y(hwnd: HWND, y_dip: f32) -> Option<u8> {
    let (w, h) = client_size_dip(hwnd)?;
    let state = window_state(hwnd)?;
    let mut inner = state.inner.borrow_mut();
    if inner.tab != ManagerTab::Settings || inner.studio_section != StudioSection::Appearance {
        return None;
    }
    let layout = inner.studio_layout(w, h);
    let next = opacity_from_vertical_slider(y_dip, layout.preview_opacity_track);
    if inner.settings.default_style.opacity != next {
        inner.settings.default_style.opacity = next;
        Some(next)
    } else {
        None
    }
}

fn move_card_selection(hwnd: HWND, dir: GridKeyDir) {
    let Some((w, h)) = client_size_dip(hwnd) else {
        return;
    };
    let changed = window_state(hwnd).is_some_and(|state| {
        let mut inner = state.inner.borrow_mut();
        if inner.tab != ManagerTab::Notes {
            return false;
        }
        let layout = inner.notes_layout(w, h);
        let cards = &layout.cards;
        if cards.is_empty() {
            inner.selected_note_id = None;
            return false;
        }
        let current_idx = inner
            .selected_note_id
            .as_deref()
            .and_then(|sel| cards.iter().position(|c| c.note_id == sel));
        let Some(next_idx) = next_grid_selection_index(current_idx, cards.len(), layout.columns, dir)
        else {
            return false;
        };
        let target = &cards[next_idx];
        let next_id = Some(target.note_id.clone());
        let next_scroll = compute_scroll_into_view(
            inner.notes_scroll_y,
            layout.viewport_rect.top,
            layout.viewport_rect.bottom,
            target.rect.top,
            target.rect.bottom,
            layout.max_scroll,
        );
        let diff = inner.selected_note_id != next_id || (inner.notes_scroll_y - next_scroll).abs() > 0.5;
        inner.selected_note_id = next_id;
        inner.notes_scroll_y = next_scroll;
        diff
    });
    if changed {
        invalidate(hwnd);
    }
}

fn handle_click_hit(hwnd: HWND, hit: ManagerHit, px: i32, py: i32) {
    match hit {
        ManagerHit::ContextMenuBackdrop => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.context_menu = None;
                inner.hovered = ManagerHit::None;
                inner.pressed = ManagerHit::None;
            }
            invalidate(hwnd);
        }
        ManagerHit::ContextMenuItem(idx) => {
            let picked = window_state(hwnd).and_then(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.hovered = ManagerHit::None;
                inner.pressed = ManagerHit::None;
                let menu = inner.context_menu.take()?;
                let entry = menu.entries.get(idx)?;
                Some((entry.action, menu.note_id))
            });
            invalidate(hwnd);
            if let Some((action, note_id)) = picked {
                match action {
                    ContextMenuAction::Open => {
                        emit_event(hwnd, ManagerUiEvent::OpenNote(note_id));
                    }
                    ContextMenuAction::CollapseBubble => {
                        emit_event(hwnd, ManagerUiEvent::CollapseToBubble(note_id));
                    }
                    ContextMenuAction::Delete => {
                        confirm_and_delete_note(hwnd, &note_id);
                    }
                }
            }
        }
        ManagerHit::ModalCancel | ManagerHit::ModalBackdrop => {
            let _ = close_confirm_modal(hwnd);
        }
        ManagerHit::ModalConfirm => {
            if let Some(action) = close_confirm_modal(hwnd) {
                dispatch_confirm_action(hwnd, action);
            }
        }
        ManagerHit::ToastClose | ManagerHit::ToastBody => {
            advance_toast(hwnd);
        }
        ManagerHit::ToggleSidebar => {
            let Some((w, _)) = client_size_dip(hwnd) else {
                return;
            };
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                let current = crate::mgr_layout::resolve_sidebar_visible(w, inner.sidebar_override);
                inner.sidebar_override = Some(!current);
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::SelectFilter(f) => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.tab = ManagerTab::Notes;
                inner.filter = f;
                inner.notes_scroll_y = 0.0;
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::SelectStudioSection(sec) => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.tab = ManagerTab::Settings;
                inner.studio_section = sec;
                inner.studio_scroll_y = 0.0;
                inner.search_focused = false;
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::OpenSettings => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.tab = ManagerTab::Settings;
                inner.studio_scroll_y = 0.0;
                inner.search_focused = false;
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::BackToNotes => {
            if let Some(state) = window_state(hwnd) {
                state.inner.borrow_mut().tab = ManagerTab::Notes;
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
        }
        ManagerHit::SearchBox => focus_search_edit(hwnd),
        ManagerHit::ClearSearch => {
            let edit = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.has_search_text = false;
                inner.search_edit
            });
            if let Some(e) = edit
                && !e.0.is_null()
            {
                set_search_text(e, "");
            }
            sync_search_edit(hwnd);
            emit_event(hwnd, ManagerUiEvent::SearchChanged(String::new()));
            invalidate(hwnd);
        }
        ManagerHit::NewNote | ManagerHit::EmptyStateAction => {
            emit_event(hwnd, ManagerUiEvent::NewNote);
        }
        ManagerHit::ToggleAllNotes => {
            let any_visible = window_state(hwnd).is_some_and(|s| s.inner.borrow().any_visible_notes);
            emit_event(
                hwnd,
                if any_visible {
                    ManagerUiEvent::HideAll
                } else {
                    ManagerUiEvent::ShowAll
                },
            );
        }
        ManagerHit::CardBody(id) => {
            let is_empty = window_state(hwnd).is_some_and(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.selected_note_id = Some(id.clone());
                inner
                    .notes
                    .iter()
                    .find(|n| n.id == id)
                    .is_some_and(|n| n.content.trim().is_empty())
            });
            invalidate(hwnd);
            if is_empty {
                emit_event(hwnd, ManagerUiEvent::OpenNote(id));
            }
        }
        ManagerHit::CardMore(id) => show_card_context_menu(hwnd, &id, px, py),
        ManagerHit::CardColor(id) => emit_event(hwnd, ManagerUiEvent::CycleNoteTheme(id)),
        ManagerHit::CardToggleVisibility(id) => {
            let is_hidden = window_state(hwnd).is_some_and(|state| {
                state
                    .inner
                    .borrow()
                    .notes
                    .iter()
                    .find(|n| n.id == id)
                    .is_some_and(|n| n.visibility == Visibility::Hidden)
            });
            emit_event(
                hwnd,
                if is_hidden {
                    ManagerUiEvent::OpenNote(id)
                } else {
                    ManagerUiEvent::HideNote(id)
                },
            );
        }
        ManagerHit::SettingAppearance(mode) => {
            update_and_save_settings(hwnd, |s| s.appearance = mode);
        }
        ManagerHit::SettingTheme(theme) => {
            update_and_save_settings(hwnd, |s| s.default_style.theme = theme);
        }
        ManagerHit::PreviewNoteCard => {
            update_and_save_settings(hwnd, |s| {
                s.default_style.theme = next_theme(&s.default_style.theme).to_string();
            });
        }
        ManagerHit::SettingBorderStyle(style) => {
            update_and_save_settings(hwnd, |s| s.note_border_style = style);
        }
        ManagerHit::SettingFontSize(font_size) => {
            update_and_save_settings(hwnd, |s| s.default_font_size = font_size);
        }
        ManagerHit::SettingSizePreset(idx) => {
            if let Some(&(_, w, h)) = NOTE_SIZE_PRESETS.get(idx) {
                update_and_save_settings(hwnd, |s| {
                    s.default_width = w;
                    s.default_height = h;
                });
            }
        }
        ManagerHit::SettingWidthMinus => {
            update_and_save_settings(hwnd, |s| {
                s.default_width = adjust_setting_dimension(s.default_width, -SETTING_DIM_STEP, true);
            });
        }
        ManagerHit::SettingWidthPlus => {
            update_and_save_settings(hwnd, |s| {
                s.default_width = adjust_setting_dimension(s.default_width, SETTING_DIM_STEP, true);
            });
        }
        ManagerHit::SettingHeightMinus => {
            update_and_save_settings(hwnd, |s| {
                s.default_height =
                    adjust_setting_dimension(s.default_height, -SETTING_DIM_STEP, false);
            });
        }
        ManagerHit::SettingHeightPlus => {
            update_and_save_settings(hwnd, |s| {
                s.default_height =
                    adjust_setting_dimension(s.default_height, SETTING_DIM_STEP, false);
            });
        }
        ManagerHit::SettingStartupToggle => {
            update_and_save_settings(hwnd, |s| s.launch_on_startup = !s.launch_on_startup);
        }
        ManagerHit::SettingTopmostToggle => {
            update_and_save_settings(hwnd, |s| {
                s.default_always_on_top = !s.default_always_on_top;
            });
        }
        ManagerHit::SettingAutoHideToggle => {
            update_and_save_settings(hwnd, |s| s.auto_hide_enabled = !s.auto_hide_enabled);
        }
        ManagerHit::SettingAutoHidePreset(mins) => {
            if window_state(hwnd).is_some_and(|s| s.inner.borrow().settings.auto_hide_enabled) {
                update_and_save_settings(hwnd, |s| s.auto_hide_minutes = mins);
            }
        }
        ManagerHit::SettingAutoHideMinus => {
            if window_state(hwnd).is_some_and(|s| s.inner.borrow().settings.auto_hide_enabled) {
                update_and_save_settings(hwnd, |s| {
                    s.auto_hide_minutes = adjust_auto_hide_minutes(s.auto_hide_minutes, false);
                });
            }
        }
        ManagerHit::SettingAutoHidePlus => {
            if window_state(hwnd).is_some_and(|s| s.inner.borrow().settings.auto_hide_enabled) {
                update_and_save_settings(hwnd, |s| {
                    s.auto_hide_minutes = adjust_auto_hide_minutes(s.auto_hide_minutes, true);
                });
            }
        }
        ManagerHit::OpenDataFolder => {
            emit_event(hwnd, ManagerUiEvent::OpenDataFolder);
        }
        ManagerHit::ResetDefaults => {
            confirm_reset_defaults(hwnd);
        }
        ManagerHit::None
        | ManagerHit::SettingOpacitySlider
        | ManagerHit::PreviewOpacitySlider
        | ManagerHit::ScrollbarThumb
        | ManagerHit::ScrollbarTrack => {}
    }
}

fn update_and_save_settings(hwnd: HWND, mutate: impl FnOnce(&mut AppSettings)) {
    let payload = window_state(hwnd).map(|state| {
        let mut inner = state.inner.borrow_mut();
        let prev_dark = inner.is_dark();
        mutate(&mut inner.settings);
        inner.settings = inner.settings.clone().validated();
        let next_dark = inner.is_dark();
        (inner.settings.clone(), prev_dark != next_dark, next_dark)
    });
    if let Some((settings, dark_changed, is_dark)) = payload {
        if dark_changed {
            apply_dwm_titlebar_style(hwnd, is_dark);
        }
        invalidate(hwnd);
        emit_event(hwnd, ManagerUiEvent::SaveSettings(settings));
    }
}

/// Window procedure for the Manager & Customization Studio window.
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
                // SAFETY: Valid `CREATESTRUCTW` during `WM_NCCREATE`.
                let cs = unsafe { &*cs_ptr };
                if !cs.lpCreateParams.is_null() {
                    // SAFETY: `CreateParams` lives on the stack in `ManagerWindow::create`.
                    let params = unsafe { &mut *cs.lpCreateParams.cast::<CreateParams>() };
                    // SAFETY: Transfers ownership to `GWLP_USERDATA`; freed in `WM_NCDESTROY`.
                    unsafe {
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, params.state as isize);
                    }
                    params.attached = true;
                }
            }
            // SAFETY: Delegate default non-client creation to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_NCDESTROY => {
            // SAFETY: Atomically clear `GWLP_USERDATA` before freeing.
            let ptr = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            if ptr != 0 {
                // SAFETY: Allocated with `Box::into_raw` in `ManagerWindow::create`.
                unsafe {
                    drop(Box::from_raw(ptr as *mut ManagerWindowState));
                }
            }
            // SAFETY: Delegate final teardown to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_manager(hwnd);
            LRESULT(0)
        }
        WM_CLOSE => {
            // Close button hides Manager window to tray rather than terminating the app.
            hide_manager_window(hwnd);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi_ptr = lparam.0 as *mut MINMAXINFO;
            if !mmi_ptr.is_null() {
                let dpi = window_state(hwnd).map_or_else(system_dpi, |s| s.inner.borrow().dpi);
                let (min_w, min_h) = outer_size_for_client_dip(
                    MIN_MANAGER_WIDTH_DIP,
                    MIN_MANAGER_HEIGHT_DIP,
                    dpi,
                );
                // SAFETY: During `WM_GETMINMAXINFO`, `lparam` points to a valid writable struct.
                let mmi = unsafe { &mut *mmi_ptr };
                mmi.ptMinTrackSize.x = min_w;
                mmi.ptMinTrackSize.y = min_h;
            }
            LRESULT(0)
        }
        WM_SIZE => {
            sync_search_edit(hwnd);
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            let sys_dark = is_system_dark_mode();
            let dark_change = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                let prev = inner.is_dark();
                inner.system_is_dark = sys_dark;
                let next = inner.is_dark();
                (prev != next, next)
            });
            if let Some((changed, is_dark)) = dark_change
                && changed
            {
                apply_dwm_titlebar_style(hwnd, is_dark);
                invalidate(hwnd);
            }
            // SAFETY: Forward system notification to default handler.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DPICHANGED => {
            let new_dpi = match hiword(wparam.0) as u32 {
                0 => 96,
                d => d,
            };
            let new_font = create_ui_font(new_dpi, EDIT_FONT_PT, false);
            let font_update = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.dpi = new_dpi;
                let edit = inner.search_edit;
                let fh = new_font.0;
                let old_font = std::mem::replace(&mut inner.edit_font, new_font);
                (edit, fh, old_font)
            });
            if let Some((edit, fh, _old_font)) = font_update
                && !edit.0.is_null()
            {
                apply_font_to_edit(edit, fh);
            }
            let suggested_ptr = lparam.0 as *const RECT;
            if !suggested_ptr.is_null() {
                // SAFETY: During `WM_DPICHANGED`, `lparam` points to a valid suggested `RECT`.
                let s = unsafe { &*suggested_ptr };
                // SAFETY: `hwnd` is valid.
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        s.left,
                        s.top,
                        s.right - s.left,
                        s.bottom - s.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut c_void);
            if let Some(state) = window_state(hwnd) {
                let inner = state.inner.borrow();
                let (bg_col, txt_col, brush_handle) = if inner.is_dark() {
                    (
                        COLOR_DARK_SEARCH_BG,
                        COLOR_DARK_TEXT,
                        inner.dark_search_brush.0.0 as isize,
                    )
                } else {
                    (
                        COLOR_LIGHT_SEARCH_BG,
                        COLOR_LIGHT_TEXT,
                        inner.light_search_brush.0.0 as isize,
                    )
                };
                // SAFETY: `hdc` is a valid control DC supplied by `WM_CTLCOLOREDIT`.
                unsafe {
                    let _ = SetBkMode(hdc, OPAQUE);
                    let _ = SetBkColor(hdc, bg_col);
                    let _ = SetTextColor(hdc, txt_col);
                }
                return LRESULT(brush_handle);
            }
            // SAFETY: Forward fallback color handling.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_SETCURSOR => {
            if loword(lparam.0 as usize) == HTCLIENT as u16 {
                let mut pt = POINT::default();
                // SAFETY: `pt` is writable stack storage.
                let hit = if unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) }
                    .is_ok()
                {
                    // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
                    if unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                        let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
                        hit_test_current(hwnd, px_to_dip(pt.x, dpi), px_to_dip(pt.y, dpi))
                    } else {
                        ManagerHit::None
                    }
                } else {
                    ManagerHit::None
                };
                let cursor_id = match hit {
                    ManagerHit::SearchBox => IDC_IBEAM,
                    ManagerHit::None
                    | ManagerHit::ModalBackdrop
                    | ManagerHit::ContextMenuBackdrop => IDC_ARROW,
                    _ => IDC_HAND,
                };
                // SAFETY: Loads a standard shared system cursor constant.
                if let Ok(cursor) = unsafe { LoadCursorW(None, cursor_id) } {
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
        WM_COMMAND => {
            let id = loword(wparam.0) as usize;
            let notif = hiword(wparam.0);
            if id == ID_SEARCH_EDIT {
                if notif == EN_CHANGE as u16 {
                    let edit = window_state(hwnd).map(|s| s.inner.borrow().search_edit);
                    if let Some(e) = edit {
                        let text = read_search_text(e);
                        let had = !text.is_empty();
                        if let Some(state) = window_state(hwnd) {
                            let mut inner = state.inner.borrow_mut();
                            inner.has_search_text = had;
                            if had && inner.tab == ManagerTab::Settings {
                                inner.tab = ManagerTab::Notes;
                                inner.notes_scroll_y = 0.0;
                            }
                        }
                        sync_search_edit(hwnd);
                        emit_event(hwnd, ManagerUiEvent::SearchChanged(text));
                        invalidate(hwnd);
                    }
                } else if notif == EN_SETFOCUS as u16 {
                    if let Some(state) = window_state(hwnd) {
                        state.inner.borrow_mut().search_focused = true;
                    }
                    invalidate(hwnd);
                } else if notif == EN_KILLFOCUS as u16 {
                    if let Some(state) = window_state(hwnd) {
                        state.inner.borrow_mut().search_focused = false;
                    }
                    sync_search_edit(hwnd);
                    invalidate(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == SAVED_BADGE_TIMER_ID {
                // SAFETY: Stops the one-shot badge timer.
                unsafe {
                    let _ = KillTimer(Some(hwnd), SAVED_BADGE_TIMER_ID);
                }
                if let Some(state) = window_state(hwnd) {
                    state.inner.borrow_mut().show_saved_badge = false;
                }
                invalidate(hwnd);
            } else if wparam.0 == TOAST_TIMER_ID {
                advance_toast(hwnd);
            }
            LRESULT(0)
        }
        WM_APP_FOCUS_SEARCH => {
            focus_search_edit(hwnd);
            LRESULT(0)
        }
        WM_APP_NEW_NOTE => {
            emit_event(hwnd, ManagerUiEvent::NewNote);
            LRESULT(0)
        }
        WM_APP_OPEN_STUDIO => {
            if let Some(state) = window_state(hwnd) {
                let mut inner = state.inner.borrow_mut();
                inner.tab = ManagerTab::Settings;
                inner.studio_scroll_y = 0.0;
                inner.search_focused = false;
            }
            sync_search_edit(hwnd);
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_APP_ESCAPE => {
            handle_escape_action(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let modal_state = window_state(hwnd).and_then(|s| {
                s.inner
                    .borrow()
                    .confirm_modal
                    .as_ref()
                    .map(|m| m.confirm_focused)
            });
            if let Some(confirm_focused) = modal_state {
                if vk == VK_ESCAPE.0 {
                    let _ = close_confirm_modal(hwnd);
                } else if vk == VK_TAB.0 || vk == VK_LEFT.0 || vk == VK_RIGHT.0 {
                    if let Some(state) = window_state(hwnd)
                        && let Some(modal) = state.inner.borrow_mut().confirm_modal.as_mut()
                    {
                        modal.confirm_focused = !modal.confirm_focused;
                    }
                    invalidate(hwnd);
                } else if vk == VK_RETURN.0 {
                    if confirm_focused {
                        if let Some(action) = close_confirm_modal(hwnd) {
                            dispatch_confirm_action(hwnd, action);
                        }
                    } else {
                        let _ = close_confirm_modal(hwnd);
                    }
                }
                return LRESULT(0);
            }
            if is_ctrl_down() && vk == b'F' as u16 {
                focus_search_edit(hwnd);
                return LRESULT(0);
            }
            if is_ctrl_down() && vk == b'N' as u16 {
                emit_event(hwnd, ManagerUiEvent::NewNote);
                return LRESULT(0);
            }
            if is_ctrl_down() && vk == VK_OEM_COMMA.0 {
                if let Some(state) = window_state(hwnd) {
                    let mut inner = state.inner.borrow_mut();
                    inner.tab = ManagerTab::Settings;
                    inner.studio_scroll_y = 0.0;
                }
                sync_search_edit(hwnd);
                invalidate(hwnd);
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                handle_escape_action(hwnd);
                return LRESULT(0);
            }
            if vk == VK_DOWN.0 {
                move_card_selection(hwnd, GridKeyDir::Down);
                return LRESULT(0);
            }
            if vk == VK_UP.0 {
                move_card_selection(hwnd, GridKeyDir::Up);
                return LRESULT(0);
            }
            if vk == VK_RIGHT.0 {
                move_card_selection(hwnd, GridKeyDir::Right);
                return LRESULT(0);
            }
            if vk == VK_LEFT.0 {
                move_card_selection(hwnd, GridKeyDir::Left);
                return LRESULT(0);
            }
            if vk == VK_DELETE.0 {
                let delete_id = window_state(hwnd).and_then(|s| {
                    let inner = s.inner.borrow();
                    (inner.tab == ManagerTab::Notes && !inner.search_focused)
                        .then(|| inner.selected_note_id.clone())
                        .flatten()
                });
                if let Some(id) = delete_id {
                    confirm_and_delete_note(hwnd, &id);
                    return LRESULT(0);
                }
            }
            if vk == VK_RETURN.0 {
                let open_id = window_state(hwnd).and_then(|s| {
                    let inner = s.inner.borrow();
                    (inner.tab == ManagerTab::Notes)
                        .then(|| inner.selected_note_id.clone())
                        .flatten()
                });
                if let Some(id) = open_id {
                    emit_event(hwnd, ManagerUiEvent::OpenNote(id));
                    return LRESULT(0);
                }
            }
            // SAFETY: Forward unhandled keys to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            let (px, py) = extract_signed_coords(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let x_dip = px_to_dip(px, dpi);
            let y_dip = px_to_dip(py, dpi);

            let (drag_sb, drag_op, drag_preview_op, need_track) =
                window_state(hwnd).map_or((false, false, false, false), |s| {
                    let mut inner = s.inner.borrow_mut();
                    let need = !inner.tracking_mouse;
                    if need {
                        inner.tracking_mouse = true;
                    }
                    (
                        inner.dragging_scrollbar,
                        inner.dragging_opacity_slider,
                        inner.dragging_preview_opacity_slider,
                        need,
                    )
                });
            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: `tme` is fully initialized on the stack with valid `hwndTrack`.
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }

            if drag_op {
                if apply_opacity_slider_x(hwnd, x_dip).is_some() {
                    invalidate(hwnd);
                }
                return LRESULT(0);
            }

            if drag_preview_op {
                if apply_preview_opacity_slider_y(hwnd, y_dip).is_some() {
                    invalidate(hwnd);
                }
                return LRESULT(0);
            }

            if drag_sb {
                if let Some((w, h)) = client_size_dip(hwnd)
                    && let Some(state) = window_state(hwnd)
                {
                    let mut inner = state.inner.borrow_mut();
                    let grab = inner.scrollbar_grab_offset_dip;
                    match inner.tab {
                        ManagerTab::Notes => {
                            let layout = inner.notes_layout(w, h);
                            if let (Some(track), Some(thumb)) =
                                (layout.scrollbar_track, layout.scrollbar_thumb)
                            {
                                inner.notes_scroll_y = scrollbar_scroll_from_thumb_top(
                                    y_dip - grab,
                                    track,
                                    thumb.height(),
                                    layout.max_scroll,
                                );
                            }
                        }
                        ManagerTab::Settings => {
                            let layout = inner.studio_layout(w, h);
                            if let (Some(track), Some(thumb)) =
                                (layout.scrollbar_track, layout.scrollbar_thumb)
                            {
                                inner.studio_scroll_y = scrollbar_scroll_from_thumb_top(
                                    y_dip - grab,
                                    track,
                                    thumb.height(),
                                    layout.max_scroll,
                                );
                            }
                        }
                    }
                }
                invalidate(hwnd);
                return LRESULT(0);
            }

            let next_hit = hit_test_current(hwnd, x_dip, y_dip);
            let changed = window_state(hwnd).is_some_and(|s| {
                let mut inner = s.inner.borrow_mut();
                if inner.hovered != next_hit {
                    inner.hovered = next_hit;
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
        WM_MOUSELEAVE => {
            let changed = window_state(hwnd).is_some_and(|s| {
                let mut inner = s.inner.borrow_mut();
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
        WM_LBUTTONDOWN => {
            let (px, py) = extract_signed_coords(lparam);
            let Some((w, h)) = client_size_dip(hwnd) else {
                return LRESULT(0);
            };
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let x_dip = px_to_dip(px, dpi);
            let y_dip = px_to_dip(py, dpi);
            let hit = hit_test_current(hwnd, x_dip, y_dip);

            if hit != ManagerHit::SearchBox {
                // SAFETY: Ensure keyboard events route to manager window when clicking canvas.
                unsafe {
                    let _ = SetFocus(Some(hwnd));
                }
            }

            if hit == ManagerHit::SettingOpacitySlider {
                if let Some(state) = window_state(hwnd) {
                    let mut inner = state.inner.borrow_mut();
                    inner.dragging_opacity_slider = true;
                    inner.opacity_drag_initial = Some(inner.settings.default_style.opacity);
                    inner.pressed = hit;
                }
                // SAFETY: Capture drag events until release or capture loss.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                let _ = apply_opacity_slider_x(hwnd, x_dip);
                invalidate(hwnd);
                return LRESULT(0);
            }

            if hit == ManagerHit::PreviewOpacitySlider {
                if let Some(state) = window_state(hwnd) {
                    let mut inner = state.inner.borrow_mut();
                    inner.dragging_preview_opacity_slider = true;
                    inner.opacity_drag_initial = Some(inner.settings.default_style.opacity);
                    inner.pressed = hit;
                }
                // SAFETY: Capture drag events until release or capture loss.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                let _ = apply_preview_opacity_slider_y(hwnd, y_dip);
                invalidate(hwnd);
                return LRESULT(0);
            }

            if hit == ManagerHit::ScrollbarThumb {
                if let Some(state) = window_state(hwnd) {
                    let mut inner = state.inner.borrow_mut();
                    let thumb_top = match inner.tab {
                        ManagerTab::Notes => inner.notes_layout(w, h).scrollbar_thumb.map(|t| t.top),
                        ManagerTab::Settings => inner.studio_layout(w, h).scrollbar_thumb.map(|t| t.top),
                    };
                    inner.scrollbar_grab_offset_dip = thumb_top.map_or(0.0, |t| y_dip - t);
                    inner.dragging_scrollbar = true;
                    inner.pressed = hit;
                }
                // SAFETY: Capture scrollbar drag until release.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                return LRESULT(0);
            }

            if hit == ManagerHit::ScrollbarTrack {
                if let Some(state) = window_state(hwnd) {
                    let mut inner = state.inner.borrow_mut();
                    match inner.tab {
                        ManagerTab::Notes => {
                            let layout = inner.notes_layout(w, h);
                            if let (Some(track), Some(thumb)) =
                                (layout.scrollbar_track, layout.scrollbar_thumb)
                            {
                                inner.notes_scroll_y = scrollbar_scroll_from_thumb_top(
                                    y_dip - thumb.height() * 0.5,
                                    track,
                                    thumb.height(),
                                    layout.max_scroll,
                                );
                            }
                        }
                        ManagerTab::Settings => {
                            let layout = inner.studio_layout(w, h);
                            if let (Some(track), Some(thumb)) =
                                (layout.scrollbar_track, layout.scrollbar_thumb)
                            {
                                inner.studio_scroll_y = scrollbar_scroll_from_thumb_top(
                                    y_dip - thumb.height() * 0.5,
                                    track,
                                    thumb.height(),
                                    layout.max_scroll,
                                );
                            }
                        }
                    }
                }
                invalidate(hwnd);
                return LRESULT(0);
            }

            if let Some(state) = window_state(hwnd) {
                state.inner.borrow_mut().pressed = hit;
            }
            // SAFETY: Capture matching `WM_LBUTTONUP`.
            unsafe {
                let _ = SetCapture(hwnd);
            }
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (px, py) = extract_signed_coords(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let x_dip = px_to_dip(px, dpi);
            let y_dip = px_to_dip(py, dpi);

            let (was_sb, was_op, was_preview_op, initial_op, pressed) = window_state(hwnd).map_or(
                (false, false, false, None, ManagerHit::None),
                |s| {
                    let mut inner = s.inner.borrow_mut();
                    (
                        std::mem::replace(&mut inner.dragging_scrollbar, false),
                        std::mem::replace(&mut inner.dragging_opacity_slider, false),
                        std::mem::replace(&mut inner.dragging_preview_opacity_slider, false),
                        inner.opacity_drag_initial.take(),
                        std::mem::replace(&mut inner.pressed, ManagerHit::None),
                    )
                },
            );
            // SAFETY: Release capture taken in `WM_LBUTTONDOWN`.
            unsafe {
                let _ = ReleaseCapture();
            }

            if was_op || was_preview_op {
                if was_op {
                    let _ = apply_opacity_slider_x(hwnd, x_dip);
                } else {
                    let _ = apply_preview_opacity_slider_y(hwnd, y_dip);
                }
                let final_settings = window_state(hwnd).map(|s| {
                    let inner = s.inner.borrow();
                    (inner.settings.clone(), inner.settings.default_style.opacity)
                });
                if let Some((settings, cur_op)) = final_settings
                    && initial_op != Some(cur_op)
                {
                    emit_event(hwnd, ManagerUiEvent::SaveSettings(settings));
                }
                invalidate(hwnd);
                return LRESULT(0);
            }
            if was_sb {
                invalidate(hwnd);
                return LRESULT(0);
            }

            let released = hit_test_current(hwnd, x_dip, y_dip);
            if pressed != ManagerHit::None && pressed == released {
                handle_click_hit(hwnd, pressed, px, py);
            }
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            let pending_save = window_state(hwnd).and_then(|s| {
                let mut inner = s.inner.borrow_mut();
                inner.dragging_scrollbar = false;
                let was_op = std::mem::replace(&mut inner.dragging_opacity_slider, false);
                let was_preview_op =
                    std::mem::replace(&mut inner.dragging_preview_opacity_slider, false);
                let init_op = inner.opacity_drag_initial.take();
                inner.pressed = ManagerHit::None;
                if (was_op || was_preview_op)
                    && init_op != Some(inner.settings.default_style.opacity)
                {
                    Some(inner.settings.clone())
                } else {
                    None
                }
            });
            if let Some(settings) = pending_save {
                emit_event(hwnd, ManagerUiEvent::SaveSettings(settings));
            }
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if window_state(hwnd).is_some_and(|s| {
                let inner = s.inner.borrow();
                inner.confirm_modal.is_some() || inner.context_menu.is_some()
            }) {
                return LRESULT(0);
            }
            let (px, py) = extract_signed_coords(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let hit = hit_test_current(hwnd, px_to_dip(px, dpi), px_to_dip(py, dpi));
            if let ManagerHit::CardBody(id) = hit {
                emit_event(hwnd, ManagerUiEvent::OpenNote(id));
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if window_state(hwnd).is_some_and(|s| s.inner.borrow().confirm_modal.is_some()) {
                return LRESULT(0);
            }
            let had_menu = window_state(hwnd).is_some_and(|s| {
                s.inner.borrow_mut().context_menu.take().is_some()
            });
            let (px, py) = extract_signed_coords(lparam);
            let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
            let hit = hit_test_current(hwnd, px_to_dip(px, dpi), px_to_dip(py, dpi));
            if let ManagerHit::CardBody(id) | ManagerHit::CardMore(id) = hit {
                show_card_context_menu(hwnd, &id, px, py);
            } else if had_menu {
                sync_search_edit(hwnd);
                invalidate(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if window_state(hwnd).is_some_and(|s| s.inner.borrow().confirm_modal.is_some()) {
                return LRESULT(0);
            }
            if window_state(hwnd).is_some_and(|s| s.inner.borrow_mut().context_menu.take().is_some()) {
                sync_search_edit(hwnd);
                invalidate(hwnd);
                return LRESULT(0);
            }
            let delta = hiword(wparam.0) as i16;
            if delta == 0 {
                return LRESULT(0);
            }
            let (sx, sy) = extract_signed_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
            let hit = if unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
                hit_test_current(hwnd, px_to_dip(pt.x, dpi), px_to_dip(pt.y, dpi))
            } else {
                ManagerHit::None
            };
            if hit == ManagerHit::SettingOpacitySlider || hit == ManagerHit::PreviewOpacitySlider {
                let step = if delta > 0 { 1 } else { -1 };
                update_and_save_settings(hwnd, |s| {
                    s.default_style.opacity = step_opacity(s.default_style.opacity, step);
                });
                return LRESULT(0);
            }

            let step_y = -(delta as f32 / 120.0) * SCROLL_STEP_DIP;
            if let Some((w, h)) = client_size_dip(hwnd)
                && let Some(state) = window_state(hwnd)
            {
                let mut inner = state.inner.borrow_mut();
                match inner.tab {
                    ManagerTab::Notes => {
                        let layout = inner.notes_layout(w, h);
                        inner.notes_scroll_y = (inner.notes_scroll_y + step_y).clamp(0.0, layout.max_scroll);
                    }
                    ManagerTab::Settings => {
                        let layout = inner.studio_layout(w, h);
                        inner.studio_scroll_y =
                            (inner.studio_scroll_y + step_y).clamp(0.0, layout.max_scroll);
                    }
                }
            }
            invalidate(hwnd);
            LRESULT(0)
        }
        // SAFETY: Forward all other messages to Win32 default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimension_and_auto_hide_adjustments_clamp_properly() {
        assert_eq!(adjust_setting_dimension(200, -40, true), 200);
        assert_eq!(adjust_setting_dimension(280, 20, true), 300);
        assert_eq!(adjust_setting_dimension(150, -20, false), 150);

        assert_eq!(adjust_auto_hide_minutes(15, true), 20);
        assert_eq!(adjust_auto_hide_minutes(15, false), 14);
        assert_eq!(adjust_auto_hide_minutes(1, false), MIN_AUTO_HIDE_MINUTES);
        assert_eq!(adjust_auto_hide_minutes(1440, true), MAX_AUTO_HIDE_MINUTES);
    }

    #[test]
    fn scrollbar_scroll_maps_thumb_position_and_clamps() {
        let track = RectF::new(100.0, 10.0, 106.0, 110.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(10.0, track, 20.0, 200.0), 0.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(90.0, track, 20.0, 200.0), 200.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(50.0, track, 20.0, 200.0), 100.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(-50.0, track, 20.0, 200.0), 0.0);
        assert_eq!(scrollbar_scroll_from_thumb_top(200.0, track, 20.0, 200.0), 200.0);
    }
}
