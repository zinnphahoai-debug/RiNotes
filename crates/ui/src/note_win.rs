use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;

use rinotes_core::geometry::{BUBBLE_SIZE_DIP, ROLLED_UP_HEIGHT_DIP};
use rinotes_core::model::{Note, NoteId, NoteRect, Visibility};
use rinotes_core::settings::{MIN_NOTE_HEIGHT, MIN_NOTE_WIDTH, NoteBorderStyle, NoteFontSize};
use rinotes_core::store::{
    CHECKBOX_UNCHECKED, DEFAULT_TITLE_MAX_CHARS, derive_title, toggle_checklist_in_text,
};
use rinotes_platform::raii::{OwnedHBitmap, OwnedHFont, OwnedHMenu};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, EndPaint, HDC,
    InvalidateRect, PAINTSTRUCT, SRCCOPY, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
    TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CS_DBLCLKS, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyWindow, EN_CHANGE, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GWLP_USERDATA,
    GetClientRect, GetCursorPos, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT,
    HTTOP, HTTOPLEFT, HTTOPRIGHT, HTTRANSPARENT, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW,
    IDC_HAND, IsWindow, LWA_ALPHA, LWA_COLORKEY, LoadCursorW, MF_CHECKED, MF_GRAYED, MF_SEPARATOR,
    MF_STRING, MINMAXINFO, MoveWindow, PostMessageW, RegisterClassExW, SW_HIDE, SW_SHOW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
    SetCursor, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_COMMAND, WM_CONTEXTMENU, WM_COPY, WM_CUT,
    WM_DPICHANGED, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST,
    WM_NCLBUTTONDBLCLK, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NCRBUTTONUP, WM_NULL, WM_PAINT,
    WM_PASTE, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFONT, WM_SIZE, WNDCLASSEXW, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
    WS_VSCROLL, WindowFromPoint,
};
use windows::core::{PCWSTR, w};

use crate::theme::{
    COLORKEY_TRANSPARENT, HitZone, NoteLayoutMetrics, PaperPalette, SelectedGdiObject,
    compute_note_layout, create_ui_font, hit_test_note, is_hover_reveal_zone, paint_bubble_note,
    paint_pinned_note, scale_dip,
};
use crate::to_wide_null;

const NOTE_WINDOW_CLASS: PCWSTR = w!("RiNotesFloatingNoteWindow");

// RichEdit message constants declared directly to avoid pulling in `Win32_UI_Controls_RichEdit`.
const EM_GETSEL: u32 = 0x00B0;
const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_CANUNDO: u32 = 0x00C6;
const EM_UNDO: u32 = 0x00C7;
const EM_SETBKGNDCOLOR: u32 = 0x0443;
const EM_SETEVENTMASK: u32 = 0x0445;
const EM_SETTEXTMODE: u32 = 0x0459;
const TM_PLAINTEXT: usize = 1;
const ENM_CHANGE: isize = 0x0000_0001;
const EN_SETFOCUS: u32 = 0x0100;

const CMD_NEW_NOTE: usize = 1;
const CMD_COLLAPSE_BUBBLE: usize = 2;
const CMD_HIDE_NOTE: usize = 3;
const CMD_OPEN_MANAGER: usize = 4;
const CMD_EXPAND_BUBBLE: usize = 5;
const CMD_OPACITY: usize = 6;
const CMD_CYCLE_THEME: usize = 7;
const CMD_INSERT_CHECKLIST: usize = 8;
const CMD_TOGGLE_CHECKLIST: usize = 9;
const CMD_TOGGLE_TOPMOST: usize = 10;
const CMD_EDIT_UNDO: usize = 11;
const CMD_EDIT_CUT: usize = 12;
const CMD_EDIT_COPY: usize = 13;
const CMD_EDIT_PASTE: usize = 14;
const CMD_EDIT_SELECT_ALL: usize = 15;
const BUBBLE_DRAG_THRESHOLD_PX: i32 = 5;

static RICHEDIT_INIT: OnceLock<Result<(), String>> = OnceLock::new();
static NOTE_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// UI events emitted by a floating [`NoteWindow`] to its controller.
#[derive(Debug, Clone)]
pub enum NoteUiEvent {
    ContentChanged { id: NoteId, content: String },
    /// Emitted on `WM_EXITSIZEMOVE`. When `visibility == Visibility::RolledUp`, `rect.height`
    /// is the compact rolled-up window height; callers (e.g.
    /// `rinotes_core::store::NoteCollection::update_rect`) must preserve the stored expanded height.
    RectChanged { id: NoteId, rect: NoteRect },
    Activity { id: NoteId },
    FocusLost { id: NoteId },
    CollapseToBubble { id: NoteId },
    ExpandFromBubble { id: NoteId },
    CycleTheme { id: NoteId },
    ToggleAlwaysOnTop { id: NoteId },
    OpenOpacityPopup { id: NoteId, anchor_pt: Option<(i32, i32)> },
    HideRequested { id: NoteId },
    NewNoteFrom { id: NoteId },
    OpenManager,
}

/// Callback sink invoked synchronously on the UI thread for floating note interactions.
pub type NoteEventSink = Rc<dyn Fn(NoteUiEvent)>;

#[derive(Debug, Clone, Copy)]
struct BubbleDragState {
    press_screen_x: i32,
    press_screen_y: i32,
    win_x: i32,
    win_y: i32,
    moved: bool,
}

struct NoteInner {
    editor_hwnd: HWND,
    editor_font: OwnedHFont,
    font_size: NoteFontSize,
    always_on_top: bool,
    opacity_popup_open: bool,
    dpi: u32,
    visibility: Visibility,
    theme_name: String,
    border_style: NoteBorderStyle,
    layout: NoteLayoutMetrics,
    title: String,
    show_hover_buttons: bool,
    hovered_zone: HitZone,
    pressed_button: Option<HitZone>,
    bubble_drag: Option<BubbleDragState>,
    bubble_hovered: bool,
    tracking_client: bool,
    tracking_nonclient: bool,
    suppress_change: bool,
}

struct NoteWindowState {
    note_id: NoteId,
    event_sink: NoteEventSink,
    inner: RefCell<NoteInner>,
}

struct CreateParams {
    state: *mut NoteWindowState,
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

/// Independent layered Win32 floating sticky note window hosting a plain-text `RICHEDIT50W`.
pub struct NoteWindow {
    hwnd: HWND,
    _not_send_sync: PhantomData<Rc<()>>,
}

impl NoteWindow {
    /// Creates a hidden floating note window initialized from `note` (call `show_*` to display).
    pub fn create(
        note: &Note,
        border_style: NoteBorderStyle,
        font_size: NoteFontSize,
        event_sink: NoteEventSink,
    ) -> windows::core::Result<Self> {
        ensure_richedit_loaded()?;
        ensure_note_class_registered()?;

        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let initial_dpi = {
            let mon_dpi = rinotes_platform::monitors::dpi_for_rect(note.rect);
            if mon_dpi == 0 {
                // SAFETY: `GetDpiForSystem` takes no pointers.
                let sys_dpi = unsafe { GetDpiForSystem() };
                if sys_dpi == 0 { 96 } else { sys_dpi }
            } else {
                mon_dpi
            }
        };

        let rolled_up = note.visibility == Visibility::RolledUp;
        let (window_w, window_h) = window_size_for_visibility(note.rect, note.visibility, initial_dpi);

        let mut ex_style = WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        if note.always_on_top {
            ex_style |= WS_EX_TOPMOST;
        }

        let initial_layout =
            compute_note_layout(window_w, window_h, initial_dpi, rolled_up);
        let initial_font = create_ui_font(initial_dpi, font_size.point_size(), false);
        let state = Box::new(NoteWindowState {
            note_id: note.id.clone(),
            event_sink,
            inner: RefCell::new(NoteInner {
                editor_hwnd: HWND::default(),
                editor_font: initial_font,
                font_size,
                always_on_top: note.always_on_top,
                opacity_popup_open: false,
                dpi: initial_dpi,
                visibility: note.visibility,
                theme_name: note.style.theme.clone(),
                border_style,
                layout: initial_layout,
                title: derive_title(&note.content, DEFAULT_TITLE_MAX_CHARS),
                show_hover_buttons: false,
                hovered_zone: HitZone::None,
                pressed_button: None,
                bubble_drag: None,
                bubble_hovered: false,
                tracking_client: false,
                tracking_nonclient: false,
                suppress_change: true,
            }),
        });

        let mut create_params = CreateParams {
            state: Box::into_raw(state),
            attached: false,
        };

        // SAFETY: Class `NOTE_WINDOW_CLASS` is registered; `create_params` lives on the stack
        // throughout synchronous `CreateWindowExW` execution (including `WM_NCCREATE`).
        let hwnd = match unsafe {
            CreateWindowExW(
                ex_style,
                NOTE_WINDOW_CLASS,
                w!("RiNotes"),
                WS_POPUP | WS_CLIPCHILDREN,
                note.rect.x,
                note.rect.y,
                window_w,
                window_h,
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

        // SAFETY: `hwnd` is a valid layered popup window owned by this `NoteWindow`.
        if let Err(err) = unsafe {
            SetLayeredWindowAttributes(
                hwnd,
                COLORKEY_TRANSPARENT,
                note.style.opacity,
                LWA_COLORKEY | LWA_ALPHA,
            )
        } {
            // SAFETY: Destroying `hwnd` invokes `WM_NCDESTROY`, which frees `NoteWindowState`.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return Err(err);
        }

        // SAFETY: `GetDpiForWindow` accepts a valid `HWND`.
        let actual_dpi = match unsafe { GetDpiForWindow(hwnd) } {
            0 => initial_dpi,
            dpi => dpi,
        };

        let mut client = RECT::default();
        // SAFETY: `hwnd` is valid and `client` is writable stack storage.
        unsafe {
            let _ = GetClientRect(hwnd, &mut client);
        }
        let client_w = (client.right - client.left).max(0);
        let client_h = (client.bottom - client.top).max(0);
        let layout = compute_note_layout(client_w, client_h, actual_dpi, rolled_up);
        let editor_style = WS_CHILD
            | WS_CLIPCHILDREN
            | WS_VSCROLL
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            )
            | if note.visibility == Visibility::Expanded {
                WS_VISIBLE
            } else {
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0)
            };

        // SAFETY: `Msftedit.dll` is loaded, `hwnd` is a valid parent window, and `hinstance`
        // is the current process module handle.
        let editor_hwnd = match unsafe {
            CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                w!("RICHEDIT50W"),
                w!(""),
                editor_style,
                layout.editor_rect.left,
                layout.editor_rect.top,
                layout.editor_rect.width(),
                layout.editor_rect.height(),
                Some(hwnd),
                None,
                Some(hinstance.into()),
                None,
            )
        } {
            Ok(child) => child,
            Err(err) => {
                // SAFETY: Destroying `hwnd` invokes `WM_NCDESTROY`, which frees `NoteWindowState`.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(err);
            }
        };

        let font_handle = window_state(hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.editor_hwnd = editor_hwnd;
            inner.dpi = actual_dpi;
            inner.layout = layout;
            inner.suppress_change = true;
            if actual_dpi != initial_dpi {
                inner.editor_font = create_ui_font(actual_dpi, inner.font_size.point_size(), false);
            }
            inner.editor_font.0
        });

        // Configure RichEdit in plain-text mode for native Vietnamese IME (UniKey/EVKey) stability.
        let initial_palette = PaperPalette::from_theme(&note.style.theme);
        // SAFETY: `editor_hwnd` is a valid `RICHEDIT50W` window owned by `hwnd`.
        unsafe {
            let _ = SendMessageW(
                editor_hwnd,
                EM_SETTEXTMODE,
                Some(WPARAM(TM_PLAINTEXT)),
                Some(LPARAM(0)),
            );
            let _ = SendMessageW(
                editor_hwnd,
                EM_SETBKGNDCOLOR,
                Some(WPARAM(0)),
                Some(LPARAM(initial_palette.paper_colorref().0 as isize)),
            );
            let _ = SendMessageW(
                editor_hwnd,
                EM_SETEVENTMASK,
                Some(WPARAM(0)),
                Some(LPARAM(ENM_CHANGE)),
            );
            if let Some(hfont) = font_handle {
                let _ = SendMessageW(
                    editor_hwnd,
                    WM_SETFONT,
                    Some(WPARAM(hfont.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
        }

        let wide_content = to_wide_null(&normalize_to_crlf(&note.content));
        // SAFETY: `editor_hwnd` is valid and `wide_content` is a NUL-terminated UTF-16 buffer.
        // `suppress_change` is held true across this call so no bogus `ContentChanged` fires.
        unsafe {
            let _ = SetWindowTextW(editor_hwnd, PCWSTR(wide_content.as_ptr()));
        }

        if let Some(state) = window_state(hwnd) {
            let mut inner = state.inner.borrow_mut();
            inner.suppress_change = false;
        }

        if actual_dpi != initial_dpi
            && matches!(note.visibility, Visibility::RolledUp | Visibility::Bubble)
        {
            let (target_w, target_h) =
                window_size_for_visibility(note.rect, note.visibility, actual_dpi);
            // SAFETY: `hwnd` is a valid window owned by this `NoteWindow`.
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    note.rect.x,
                    note.rect.y,
                    target_w,
                    target_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }

        Ok(Self {
            hwnd,
            _not_send_sync: PhantomData,
        })
    }

    fn sync_visibility_before_show(&self, visibility: Visibility) -> Option<HWND> {
        let editor_hwnd = window_state(self.hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.visibility = visibility;
            inner.editor_hwnd
        });
        recompute_and_position_editor(self.hwnd);
        if let Some(editor) = editor_hwnd
            && !editor.0.is_null()
        {
            let show_cmd = if visibility == Visibility::Expanded {
                SW_SHOW
            } else {
                SW_HIDE
            };
            // SAFETY: `editor` is a valid child window of `self.hwnd`.
            unsafe {
                let _ = ShowWindow(editor, show_cmd);
            }
        }
        // SAFETY: `self.hwnd` is valid; request repaint without erasing background.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        editor_hwnd
    }

    pub fn show_and_focus(&self, visibility: Visibility) {
        if visibility == Visibility::Hidden {
            self.hide();
            return;
        }
        let editor = self.sync_visibility_before_show(visibility);
        // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
        if visibility == Visibility::Expanded
            && let Some(editor_hwnd) = editor
            && !editor_hwnd.0.is_null()
        {
            // SAFETY: `editor_hwnd` is a valid child window of `self.hwnd`.
            unsafe {
                let _ = SetFocus(Some(editor_hwnd));
            }
        }
    }

    pub fn show_no_activate(&self, visibility: Visibility) {
        if visibility == Visibility::Hidden {
            self.hide();
            return;
        }
        let _ = self.sync_visibility_before_show(visibility);
        // SAFETY: `self.hwnd` is valid; `SW_SHOWNOACTIVATE` restores without stealing focus.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn hide(&self) {
        if let Some(state) = window_state(self.hwnd) {
            state.inner.borrow_mut().visibility = Visibility::Hidden;
        }
        // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn set_rect(&self, rect: NoteRect) {
        let (dpi, visibility) = match window_state(self.hwnd) {
            Some(state) => {
                let inner = state.inner.borrow();
                (inner.dpi, inner.visibility)
            }
            None => (96, Visibility::Expanded),
        };
        let (target_w, target_h) = window_size_for_visibility(rect, visibility, dpi);
        // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                rect.x,
                rect.y,
                target_w,
                target_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    pub fn set_visibility(&self, visibility: Visibility, rect: NoteRect) {
        let target_dpi = rinotes_platform::monitors::dpi_for_rect(rect);
        let Some((dpi, editor_hwnd, font_update)) = window_state(self.hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.visibility = visibility;
            inner.bubble_drag = None;
            inner.bubble_hovered = false;
            inner.pressed_button = None;
            inner.show_hover_buttons = false;
            inner.hovered_zone = HitZone::None;
            let font_update = if target_dpi > 0 && inner.dpi != target_dpi {
                inner.dpi = target_dpi;
                let new_font = create_ui_font(target_dpi, inner.font_size.point_size(), false);
                let fh = new_font.0;
                let old_font = std::mem::replace(&mut inner.editor_font, new_font);
                Some((fh, old_font))
            } else {
                None
            };
            (inner.dpi, inner.editor_hwnd, font_update)
        }) else {
            return;
        };

        if let Some((font_handle, _old_font)) = font_update
            && !editor_hwnd.0.is_null()
        {
            // SAFETY: `editor_hwnd` is valid and `font_handle` stays alive in `inner.editor_font`.
            unsafe {
                let _ = SendMessageW(
                    editor_hwnd,
                    WM_SETFONT,
                    Some(WPARAM(font_handle.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
        }

        if visibility == Visibility::Hidden {
            if !editor_hwnd.0.is_null() {
                // SAFETY: `editor_hwnd` is a valid child window of `self.hwnd`.
                unsafe {
                    let _ = ShowWindow(editor_hwnd, SW_HIDE);
                }
            }
            // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            return;
        }

        let (target_w, target_h) = window_size_for_visibility(rect, visibility, dpi);

        // SAFETY: `self.hwnd` is valid; updating geometry dispatches `WM_SIZE`, which recomputes
        // layout and repositions `editor_hwnd` when expanded.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                rect.x,
                rect.y,
                target_w,
                target_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }

        if !editor_hwnd.0.is_null() {
            let show_cmd = if visibility == Visibility::Expanded {
                SW_SHOW
            } else {
                SW_HIDE
            };
            // SAFETY: `editor_hwnd` is a valid child window of `self.hwnd`.
            unsafe {
                let _ = ShowWindow(editor_hwnd, show_cmd);
            }
        }

        recompute_and_position_editor(self.hwnd);
        // SAFETY: `self.hwnd` is valid; request repaint without erasing background.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn set_always_on_top(&self, on_top: bool) {
        if let Some(state) = window_state(self.hwnd) {
            state.inner.borrow_mut().always_on_top = on_top;
        }
        let insert_after = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // SAFETY: `self.hwnd` is valid; `HWND_TOPMOST` / `HWND_NOTOPMOST` are sentinel handles.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(insert_after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn set_opacity_popup_open(&self, open: bool) {
        let should_repaint = window_state(self.hwnd).is_some_and(|state| {
            let mut inner = state.inner.borrow_mut();
            let prev = inner.opacity_popup_open;
            inner.opacity_popup_open = open;
            if open {
                inner.show_hover_buttons = true;
            }
            prev != open
        });
        if should_repaint {
            // SAFETY: `self.hwnd` is valid; repaint hover pill state cleanly.
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn set_opacity(&self, opacity: u8) {
        // SAFETY: `self.hwnd` is a valid layered window created with `WS_EX_LAYERED`.
        unsafe {
            let _ = SetLayeredWindowAttributes(
                self.hwnd,
                COLORKEY_TRANSPARENT,
                opacity,
                LWA_COLORKEY | LWA_ALPHA,
            );
        }
    }

    pub fn set_theme(&self, theme: &str) {
        let Some(editor_hwnd) = window_state(self.hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.theme_name = theme.to_string();
            inner.editor_hwnd
        }) else {
            return;
        };
        let palette = PaperPalette::from_theme(theme);
        if !editor_hwnd.0.is_null() {
            // SAFETY: `editor_hwnd` is a valid `RICHEDIT50W` child window owned by `self.hwnd`.
            unsafe {
                let _ = SendMessageW(
                    editor_hwnd,
                    EM_SETBKGNDCOLOR,
                    Some(WPARAM(0)),
                    Some(LPARAM(palette.paper_colorref().0 as isize)),
                );
            }
        }
        // SAFETY: `self.hwnd` is valid; request repaint without erasing background.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn set_border_style(&self, border_style: NoteBorderStyle) {
        if let Some(state) = window_state(self.hwnd) {
            state.inner.borrow_mut().border_style = border_style;
        }
        // SAFETY: `self.hwnd` is valid; request repaint without erasing background.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn set_font_size(&self, font_size: NoteFontSize) {
        let updated = window_state(self.hwnd).and_then(|state| {
            let mut inner = state.inner.borrow_mut();
            if inner.font_size == font_size {
                return None;
            }
            inner.font_size = font_size;
            let new_font = create_ui_font(inner.dpi, font_size.point_size(), false);
            let font_handle = new_font.0;
            let editor_hwnd = inner.editor_hwnd;
            // Keep previous font alive until after `WM_SETFONT` replaces it.
            let old_font = std::mem::replace(&mut inner.editor_font, new_font);
            Some((editor_hwnd, font_handle, old_font))
        });
        if let Some((editor_hwnd, font_handle, _old_font)) = updated
            && !editor_hwnd.0.is_null()
        {
            // SAFETY: `editor_hwnd` is valid and `font_handle` stays alive in `inner.editor_font`.
            unsafe {
                let _ = SendMessageW(
                    editor_hwnd,
                    WM_SETFONT,
                    Some(WPARAM(font_handle.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
        }
    }

    pub fn current_content(&self) -> String {
        let Some(editor_hwnd) = window_state(self.hwnd).map(|s| s.inner.borrow().editor_hwnd)
        else {
            return String::new();
        };
        read_editor_text(editor_hwnd)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for NoteWindow {
    fn drop(&mut self) {
        // SAFETY: Checking `IsWindow` before `DestroyWindow` ensures double-destroy never occurs
        // if the window was already torn down externally; `WM_NCDESTROY` frees `NoteWindowState`.
        unsafe {
            if !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn ensure_richedit_loaded() -> windows::core::Result<()> {
    let result = RICHEDIT_INIT.get_or_init(|| {
        // SAFETY: Loads Windows system library `Msftedit.dll` strictly from `System32` to avoid
        // DLL hijacking and register the `RICHEDIT50W` class.
        unsafe { LoadLibraryExW(w!("Msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map(|_| ())
            .map_err(|err| err.to_string())
    });
    match result {
        Ok(()) => Ok(()),
        Err(msg) => Err(windows::core::Error::new(E_FAIL, msg.clone())),
    }
}

fn ensure_note_class_registered() -> windows::core::Result<()> {
    let result = NOTE_CLASS_INIT.get_or_init(|| {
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
            style: CS_DBLCLKS,
            lpfnWndProc: Some(note_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: NOTE_WINDOW_CLASS,
            ..Default::default()
        };

        // SAFETY: `wc` is fully initialized with `cbSize` and static class name `NOTE_WINDOW_CLASS`.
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

fn window_state<'a>(hwnd: HWND) -> Option<&'a NoteWindowState> {
    // SAFETY: `GWLP_USERDATA` is only ever set to a valid heap-allocated `NoteWindowState` pointer
    // in `WM_NCCREATE` and cleared to `0` in `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        None
    } else {
        // SAFETY: Non-zero `ptr` points to a live `NoteWindowState` owned by this window on the
        // UI thread until `WM_NCDESTROY`. Callers must not hold `RefCell` borrows across Win32
        // calls that dispatch messages or across `event_sink` invocations.
        Some(unsafe { &*(ptr as *const NoteWindowState) })
    }
}

fn read_editor_text(editor_hwnd: HWND) -> String {
    if editor_hwnd.0.is_null() {
        return String::new();
    }
    // SAFETY: `editor_hwnd` is a valid child window handle.
    let len = unsafe { GetWindowTextLengthW(editor_hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    // SAFETY: `buf` is writable storage of `len + 1` UTF-16 code units.
    let copied = unsafe { GetWindowTextW(editor_hwnd, &mut buf) };
    if copied <= 0 {
        return String::new();
    }
    let count = (copied as usize).min(buf.len());
    normalize_to_lf(&String::from_utf16_lossy(&buf[..count]))
}

fn window_size_for_visibility(rect: NoteRect, visibility: Visibility, dpi: u32) -> (i32, i32) {
    match visibility {
        Visibility::Expanded | Visibility::Hidden => (rect.width, rect.height),
        Visibility::RolledUp => (rect.width, scale_dip(ROLLED_UP_HEIGHT_DIP, dpi)),
        Visibility::Bubble => {
            let size = scale_dip(BUBBLE_SIZE_DIP, dpi);
            (size, size)
        }
    }
}

fn is_point_in_bubble(width: i32, height: i32, x: i32, y: i32) -> bool {
    if width <= 0 || height <= 0 {
        return false;
    }
    let r = i64::from(width.min(height)) / 2;
    let dx = i64::from(x) - i64::from(width) / 2;
    let dy = i64::from(y) - i64::from(height) / 2;
    dx * dx + dy * dy <= r * r
}

fn recompute_and_position_editor(hwnd: HWND) {
    let mut client = RECT::default();
    // SAFETY: `hwnd` is a valid window handle and `client` is writable stack storage.
    if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
        return;
    }
    let client_w = (client.right - client.left).max(0);
    let client_h = (client.bottom - client.top).max(0);

    let move_target = window_state(hwnd).map(|state| {
        let mut inner = state.inner.borrow_mut();
        let rolled_up = inner.visibility == Visibility::RolledUp;
        let layout = compute_note_layout(client_w, client_h, inner.dpi, rolled_up);
        let ed_rect = layout.editor_rect;
        let editor_hwnd = inner.editor_hwnd;
        let expanded = inner.visibility == Visibility::Expanded;
        inner.layout = layout;
        (editor_hwnd, ed_rect, expanded)
    });

    if let Some((editor_hwnd, ed_rect, expanded)) = move_target
        && !editor_hwnd.0.is_null()
        && expanded
    {
        // SAFETY: `editor_hwnd` is a valid child window of `hwnd`.
        unsafe {
            let _ = MoveWindow(
                editor_hwnd,
                ed_rect.left,
                ed_rect.top,
                ed_rect.width(),
                ed_rect.height(),
                true,
            );
        }
    }
}

fn resolve_hover_transition(
    prev_show: bool,
    prev_zone: HitZone,
    next_zone: HitZone,
) -> (bool, HitZone, bool) {
    let show = is_hover_reveal_zone(next_zone);
    let effective_zone = if show { next_zone } else { HitZone::None };
    let changed = prev_show != show || prev_zone != effective_zone;
    (show, effective_zone, changed)
}

fn update_hover_state(hwnd: HWND, client_x: i32, client_y: i32, is_nonclient: bool) {
    let Some((changed, track_nc, track_client)) = window_state(hwnd).map(|state| {
        let mut inner = state.inner.borrow_mut();
        let rolled_up = inner.visibility == Visibility::RolledUp;
        let zone = hit_test_note(&inner.layout, client_x, client_y, rolled_up);
        let (show, effective_zone, changed) =
            resolve_hover_transition(inner.show_hover_buttons, inner.hovered_zone, zone);
        inner.show_hover_buttons = show;
        inner.hovered_zone = effective_zone;

        let mut need_nc = false;
        let mut need_client = false;
        if is_nonclient && !inner.tracking_nonclient {
            inner.tracking_nonclient = true;
            need_nc = true;
        } else if !is_nonclient && !inner.tracking_client {
            inner.tracking_client = true;
            need_client = true;
        }
        (changed, need_nc, need_client)
    }) else {
        return;
    };

    if track_nc || track_client {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: if track_nc {
                TME_LEAVE | TME_NONCLIENT
            } else {
                TME_LEAVE
            },
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: `tme` is fully initialized with `cbSize` and valid `hwndTrack`.
        unsafe {
            let _ = TrackMouseEvent(&mut tme);
        }
    }

    if changed {
        // SAFETY: `hwnd` is a valid window; repaint without erasing background.
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

fn handle_mouse_leave(hwnd: HWND, is_nonclient: bool) {
    let mut pt = POINT::default();
    // SAFETY: `pt` is writable stack storage.
    let have_cursor = unsafe { GetCursorPos(&mut pt) }.is_ok();
    let still_over_hover_zone = if have_cursor {
        // SAFETY: `WindowFromPoint` takes a plain `POINT` value.
        let under_cursor = unsafe { WindowFromPoint(pt) };
        if under_cursor == hwnd {
            let mut client_pt = pt;
            // SAFETY: `hwnd` is valid and `client_pt` is writable stack storage.
            if unsafe { ScreenToClient(hwnd, &mut client_pt) }.as_bool() {
                window_state(hwnd).is_some_and(|state| {
                    let inner = state.inner.borrow();
                    let zone = hit_test_note(
                        &inner.layout,
                        client_pt.x,
                        client_pt.y,
                        inner.visibility == Visibility::RolledUp,
                    );
                    is_hover_reveal_zone(zone)
                })
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };

    let should_invalidate = window_state(hwnd).is_some_and(|state| {
        let mut inner = state.inner.borrow_mut();
        if is_nonclient {
            inner.tracking_nonclient = false;
        } else {
            inner.tracking_client = false;
        }
        if still_over_hover_zone || inner.opacity_popup_open {
            false
        } else {
            let changed = inner.show_hover_buttons || inner.hovered_zone != HitZone::None;
            inner.show_hover_buttons = false;
            inner.hovered_zone = HitZone::None;
            changed
        }
    });

    if should_invalidate {
        // SAFETY: `hwnd` is valid; repaint without erasing background.
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

fn emit_event(hwnd: HWND, build_event: impl FnOnce(NoteId) -> NoteUiEvent) {
    let cloned = window_state(hwnd).map(|state| (state.event_sink.clone(), state.note_id.clone()));
    if let Some((sink, id)) = cloned {
        sink(build_event(id));
    }
}

fn show_context_menu(hwnd: HWND, from_editor: bool, explicit_pt: Option<(i32, i32)>) {
    let Some((visibility, always_on_top, editor_hwnd)) = window_state(hwnd).map(|s| {
        let inner = s.inner.borrow();
        (inner.visibility, inner.always_on_top, inner.editor_hwnd)
    }) else {
        return;
    };

    // SAFETY: `CreatePopupMenu` takes no pointers; ownership transfers immediately to `OwnedHMenu`.
    let Ok(raw_menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    let menu = OwnedHMenu::new(raw_menu);

    if visibility == Visibility::Bubble {
        if !append_menu_item(menu.get(), CMD_EXPAND_BUBBLE, "Mở rộng ghi chú")
            || !append_menu_item(menu.get(), CMD_CYCLE_THEME, "Đổi màu giấy")
            || !append_menu_item(menu.get(), CMD_OPACITY, "Độ trong suốt...")
            || !append_menu_item_checked(
                menu.get(),
                CMD_TOGGLE_TOPMOST,
                "Ghim luôn trên cùng",
                always_on_top,
            )
            || !append_menu_item(menu.get(), CMD_HIDE_NOTE, "Ẩn hẳn")
            || !append_menu_item(menu.get(), CMD_NEW_NOTE, "Tạo ghi chú mới")
        {
            return;
        }
    } else {
        if from_editor && !editor_hwnd.0.is_null() {
            // SAFETY: `EM_CANUNDO` is a safe read-only query on `editor_hwnd`.
            let can_undo = unsafe {
                SendMessageW(editor_hwnd, EM_CANUNDO, Some(WPARAM(0)), Some(LPARAM(0)))
            }
            .0 != 0;
            let mut sel_start: u32 = 0;
            let mut sel_end: u32 = 0;
            // SAFETY: `EM_GETSEL` writes two `u32` offsets onto stack locals.
            unsafe {
                let _ = SendMessageW(
                    editor_hwnd,
                    EM_GETSEL,
                    Some(WPARAM((&mut sel_start as *mut u32) as usize)),
                    Some(LPARAM((&mut sel_end as *mut u32) as isize)),
                );
            }
            let has_sel = sel_end > sel_start;

            if !append_menu_item_enabled(menu.get(), CMD_EDIT_UNDO, "Hoàn tác", can_undo)
                || !append_menu_item_enabled(menu.get(), CMD_EDIT_CUT, "Cắt", has_sel)
                || !append_menu_item_enabled(menu.get(), CMD_EDIT_COPY, "Sao chép", has_sel)
                || !append_menu_item(menu.get(), CMD_EDIT_PASTE, "Dán")
                || !append_menu_item(menu.get(), CMD_EDIT_SELECT_ALL, "Chọn tất cả")
            {
                return;
            }
            // SAFETY: `menu.get()` is valid; `MF_SEPARATOR` ignores the text pointer.
            if unsafe { AppendMenuW(menu.get(), MF_SEPARATOR, 0, PCWSTR::null()) }.is_err() {
                return;
            }
        }

        if !append_menu_item(menu.get(), CMD_INSERT_CHECKLIST, "Chèn mục checklist (☐)")
            || !append_menu_item(menu.get(), CMD_TOGGLE_CHECKLIST, "Đánh dấu / Bỏ tick dòng")
            || !append_menu_item(menu.get(), CMD_CYCLE_THEME, "Đổi màu giấy")
            || !append_menu_item(menu.get(), CMD_OPACITY, "Độ trong suốt...")
            || !append_menu_item_checked(
                menu.get(),
                CMD_TOGGLE_TOPMOST,
                "Ghim luôn trên cùng",
                always_on_top,
            )
            || !append_menu_item(menu.get(), CMD_COLLAPSE_BUBBLE, "Thu thành bong bóng")
            || !append_menu_item(menu.get(), CMD_HIDE_NOTE, "Ẩn ghi chú")
            || !append_menu_item(menu.get(), CMD_NEW_NOTE, "Tạo ghi chú mới")
        {
            return;
        }
    }
    // SAFETY: `menu.get()` is a valid menu handle; `MF_SEPARATOR` ignores the text pointer.
    if unsafe { AppendMenuW(menu.get(), MF_SEPARATOR, 0, PCWSTR::null()) }.is_err() {
        return;
    }
    if !append_menu_item(menu.get(), CMD_OPEN_MANAGER, "Mở RiNotes") {
        return;
    }

    let pt = match explicit_pt {
        Some((x, y)) => POINT { x, y },
        None => {
            let mut p = POINT::default();
            // SAFETY: `p` is writable stack storage.
            if unsafe { GetCursorPos(&mut p) }.is_err() {
                return;
            }
            p
        }
    };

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

    // SAFETY: Posting `WM_NULL` completes the standard Win32 popup-menu dismissal handshake.
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    }

    match cmd.0 as usize {
        CMD_EDIT_UNDO if !editor_hwnd.0.is_null() => {
            // SAFETY: `editor_hwnd` is a valid RichEdit control.
            unsafe {
                let _ = SendMessageW(editor_hwnd, EM_UNDO, Some(WPARAM(0)), Some(LPARAM(0)));
                let _ = SetFocus(Some(editor_hwnd));
            }
        }
        CMD_EDIT_CUT if !editor_hwnd.0.is_null() => {
            // SAFETY: `editor_hwnd` is a valid RichEdit control.
            unsafe {
                let _ = SendMessageW(editor_hwnd, WM_CUT, Some(WPARAM(0)), Some(LPARAM(0)));
                let _ = SetFocus(Some(editor_hwnd));
            }
        }
        CMD_EDIT_COPY if !editor_hwnd.0.is_null() => {
            // SAFETY: `editor_hwnd` is a valid RichEdit control.
            unsafe {
                let _ = SendMessageW(editor_hwnd, WM_COPY, Some(WPARAM(0)), Some(LPARAM(0)));
                let _ = SetFocus(Some(editor_hwnd));
            }
        }
        CMD_EDIT_PASTE if !editor_hwnd.0.is_null() => {
            // SAFETY: `editor_hwnd` is a valid RichEdit control.
            unsafe {
                let _ = SendMessageW(editor_hwnd, WM_PASTE, Some(WPARAM(0)), Some(LPARAM(0)));
                let _ = SetFocus(Some(editor_hwnd));
            }
        }
        CMD_EDIT_SELECT_ALL if !editor_hwnd.0.is_null() => {
            // SAFETY: `editor_hwnd` is a valid RichEdit control; `(0, -1)` selects all text.
            unsafe {
                let _ = SendMessageW(editor_hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                let _ = SetFocus(Some(editor_hwnd));
            }
        }
        CMD_EXPAND_BUBBLE => emit_event(hwnd, |id| NoteUiEvent::ExpandFromBubble { id }),
        CMD_NEW_NOTE => emit_event(hwnd, |id| NoteUiEvent::NewNoteFrom { id }),
        CMD_INSERT_CHECKLIST => insert_checklist_at_caret(hwnd),
        CMD_TOGGLE_CHECKLIST => toggle_checklist_at_caret(hwnd),
        CMD_CYCLE_THEME => emit_event(hwnd, |id| NoteUiEvent::CycleTheme { id }),
        CMD_TOGGLE_TOPMOST => emit_event(hwnd, |id| NoteUiEvent::ToggleAlwaysOnTop { id }),
        CMD_OPACITY => emit_event(hwnd, |id| NoteUiEvent::OpenOpacityPopup {
            id,
            anchor_pt: Some((pt.x, pt.y)),
        }),
        CMD_COLLAPSE_BUBBLE => emit_event(hwnd, |id| NoteUiEvent::CollapseToBubble { id }),
        CMD_HIDE_NOTE => emit_event(hwnd, |id| NoteUiEvent::HideRequested { id }),
        CMD_OPEN_MANAGER => emit_event(hwnd, |_| NoteUiEvent::OpenManager),
        _ => {}
    }
}

fn insert_checklist_at_caret(hwnd: HWND) {
    let Some(editor_hwnd) = window_state(hwnd).map(|s| s.inner.borrow().editor_hwnd) else {
        return;
    };
    if editor_hwnd.0.is_null() {
        return;
    }
    let wide = to_wide_null(CHECKBOX_UNCHECKED);
    // SAFETY: `editor_hwnd` is a valid RichEdit control and `wide` is NUL-terminated UTF-16 alive
    // for the synchronous `EM_REPLACESEL` send; `WPARAM(1)` makes it undoable via Ctrl+Z.
    unsafe {
        let _ = SendMessageW(
            editor_hwnd,
            EM_REPLACESEL,
            Some(WPARAM(1)),
            Some(LPARAM(wide.as_ptr() as isize)),
        );
        let _ = SetFocus(Some(editor_hwnd));
    }
}

fn toggle_checklist_at_caret(hwnd: HWND) {
    let Some(editor_hwnd) = window_state(hwnd).map(|s| s.inner.borrow().editor_hwnd) else {
        return;
    };
    if editor_hwnd.0.is_null() {
        return;
    }
    let mut sel_start: u32 = 0;
    let mut sel_end: u32 = 0;
    // SAFETY: `editor_hwnd` is valid; `EM_GETSEL` writes two `u32` character offsets on the stack.
    unsafe {
        let _ = SendMessageW(
            editor_hwnd,
            EM_GETSEL,
            Some(WPARAM((&mut sel_start as *mut u32) as usize)),
            Some(LPARAM((&mut sel_end as *mut u32) as isize)),
        );
    }

    // `read_editor_text` normalizes `\r\n` / `\r` to single `\n`, matching RichEdit's internal
    // single-UTF-16-code-unit line break offset used by `EM_GETSEL` / `EM_SETSEL`.
    let full_text = read_editor_text(editor_hwnd);
    let (start_u, end_u, toggled, next_caret) =
        toggle_checklist_in_text(&full_text, sel_start as usize);
    let toggled_wide = to_wide_null(&toggled);

    // SAFETY: Selects the exact logical paragraph (immune to visual word-wrap), replaces it with
    // undo support (`WPARAM(1)`), and restores the caret position cleanly.
    unsafe {
        let _ = SendMessageW(
            editor_hwnd,
            EM_SETSEL,
            Some(WPARAM(start_u)),
            Some(LPARAM(end_u as isize)),
        );
        let _ = SendMessageW(
            editor_hwnd,
            EM_REPLACESEL,
            Some(WPARAM(1)),
            Some(LPARAM(toggled_wide.as_ptr() as isize)),
        );
        let _ = SendMessageW(
            editor_hwnd,
            EM_SETSEL,
            Some(WPARAM(next_caret)),
            Some(LPARAM(next_caret as isize)),
        );
        let _ = SetFocus(Some(editor_hwnd));
    }
}

fn append_menu_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    label: &str,
) -> bool {
    append_menu_item_enabled(menu, id, label, true)
}

fn append_menu_item_enabled(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    label: &str,
    enabled: bool,
) -> bool {
    let wide = to_wide_null(label);
    let flags = if enabled {
        MF_STRING
    } else {
        MF_STRING | MF_GRAYED
    };
    // SAFETY: `menu` is valid and `wide` is a NUL-terminated UTF-16 buffer alive during this call.
    unsafe { AppendMenuW(menu, flags, id, PCWSTR(wide.as_ptr())) }.is_ok()
}

fn append_menu_item_checked(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    label: &str,
    checked: bool,
) -> bool {
    let wide = to_wide_null(label);
    let flags = if checked {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    // SAFETY: `menu` is valid and `wide` is a NUL-terminated UTF-16 buffer alive during this call.
    unsafe { AppendMenuW(menu, flags, id, PCWSTR(wide.as_ptr())) }.is_ok()
}

fn paint_double_buffered(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: `hwnd` is receiving `WM_PAINT` and `ps` is writable stack storage.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let _paint_guard = PaintGuard { hwnd, ps: &ps };
    if hdc.0.is_null() {
        return;
    }

    let snapshot = window_state(hwnd).map(|state| {
        let inner = state.inner.borrow();
        (
            inner.layout.clone(),
            inner.title.clone(),
            inner.dpi,
            inner.visibility,
            inner.bubble_hovered,
            inner.show_hover_buttons,
            inner.hovered_zone,
            PaperPalette::from_theme(&inner.theme_name),
            inner.border_style,
        )
    });
    let Some((
        layout,
        title,
        dpi,
        visibility,
        bubble_hovered,
        show_hover_buttons,
        hovered_zone,
        palette,
        border_style,
    )) = snapshot
    else {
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

    let paint_to = |target_dc: HDC| {
        if visibility == Visibility::Bubble {
            paint_bubble_note(
                target_dc,
                width,
                height,
                dpi,
                &palette,
                border_style,
                bubble_hovered,
            );
        } else {
            paint_pinned_note(
                target_dc,
                &layout,
                &title,
                visibility == Visibility::RolledUp,
                show_hover_buttons,
                hovered_zone,
                &palette,
                border_style,
            );
        }
    };

    // SAFETY: `hdc` is a valid screen DC from `BeginPaint`; memory DC is owned by `OwnedMemDc`.
    let mem_dc = OwnedMemDc(unsafe { CreateCompatibleDC(Some(hdc)) });
    if mem_dc.0.0.is_null() {
        paint_to(hdc);
        return;
    }

    // SAFETY: `hdc` is valid and `width`/`height` are strictly positive.
    let bitmap = OwnedHBitmap(unsafe { CreateCompatibleBitmap(hdc, width, height) });
    if bitmap.0.0.is_null() {
        paint_to(hdc);
        return;
    }

    // Drop order ensures `_bmp_guard` restores the previous bitmap before `bitmap` drops,
    // followed by `mem_dc` and `_paint_guard`.
    let _bmp_guard = SelectedGdiObject::select(mem_dc.0, bitmap.0.into());
    paint_to(mem_dc.0);
    // SAFETY: Both `hdc` and `mem_dc.0` are valid DCs with matching dimensions.
    unsafe {
        let _ = BitBlt(hdc, 0, 0, width, height, Some(mem_dc.0), 0, 0, SRCCOPY);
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

fn hiword(value: usize) -> u16 {
    ((value >> 16) & 0xFFFF) as u16
}

fn normalize_to_lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn normalize_to_crlf(text: &str) -> String {
    normalize_to_lf(text).replace('\n', "\r\n")
}

fn hit_zone_to_ht(zone: HitZone) -> isize {
    match zone {
        HitZone::None => HTTRANSPARENT as isize,
        HitZone::Interior
        | HitZone::ColorButton
        | HitZone::OpacityButton
        | HitZone::RollUpButton
        | HitZone::HideButton => HTCLIENT as isize,
        HitZone::Drag => HTCAPTION as isize,
        HitZone::ResizeLeft => HTLEFT as isize,
        HitZone::ResizeRight => HTRIGHT as isize,
        HitZone::ResizeTop => HTTOP as isize,
        HitZone::ResizeBottom => HTBOTTOM as isize,
        HitZone::ResizeTopLeft => HTTOPLEFT as isize,
        HitZone::ResizeTopRight => HTTOPRIGHT as isize,
        HitZone::ResizeBottomLeft => HTBOTTOMLEFT as isize,
        HitZone::ResizeBottomRight => HTBOTTOMRIGHT as isize,
    }
}

/// Window procedure for floating pinned sticky notes.
///
/// # Safety
/// Invoked by Win32 with valid window message arguments matching `msg`.
unsafe extern "system" fn note_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            let cs_ptr = lparam.0 as *const CREATESTRUCTW;
            if !cs_ptr.is_null() {
                // SAFETY: During `WM_NCCREATE`, Win32 provides a valid `CREATESTRUCTW` whose
                // `lpCreateParams` points to our stack-local `CreateParams`.
                let cs = unsafe { &*cs_ptr };
                if !cs.lpCreateParams.is_null() {
                    // SAFETY: `CreateParams` is alive on the stack in `NoteWindow::create`.
                    let params = unsafe { &mut *cs.lpCreateParams.cast::<CreateParams>() };
                    // SAFETY: Transfers ownership of `params.state` to `GWLP_USERDATA`; freed
                    // exactly once in `WM_NCDESTROY`.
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
            // SAFETY: Atomically swap `GWLP_USERDATA` to `0` so any re-entrant call sees `None`.
            let ptr = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            if ptr != 0 {
                // SAFETY: `ptr` was allocated with `Box::into_raw` in `NoteWindow::create` and
                // child windows (including `RICHEDIT50W`) are already destroyed before `WM_NCDESTROY`.
                unsafe {
                    drop(Box::from_raw(ptr as *mut NoteWindowState));
                }
            }
            // SAFETY: Delegate final teardown to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_double_buffered(hwnd);
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let (sx, sy) = extract_signed_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
            if !unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                return LRESULT(HTCLIENT as isize);
            }
            let ht = window_state(hwnd).map_or(HTTRANSPARENT as isize, |state| {
                let inner = state.inner.borrow();
                if inner.visibility == Visibility::Bubble {
                    if is_point_in_bubble(
                        inner.layout.client_width,
                        inner.layout.client_height,
                        pt.x,
                        pt.y,
                    ) {
                        HTCLIENT as isize
                    } else {
                        HTTRANSPARENT as isize
                    }
                } else {
                    let zone = hit_test_note(
                        &inner.layout,
                        pt.x,
                        pt.y,
                        inner.visibility == Visibility::RolledUp,
                    );
                    hit_zone_to_ht(zone)
                }
            });
            LRESULT(ht)
        }
        WM_SETCURSOR => {
            let is_bubble =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().visibility == Visibility::Bubble);
            if is_bubble && loword(lparam.0 as usize) == HTCLIENT as u16 {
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
        WM_NCMOUSEMOVE => {
            let (sx, sy) = extract_signed_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
            if unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                update_hover_state(hwnd, pt.x, pt.y, true);
            }
            // SAFETY: Forward to default non-client mouse handling.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            let (x, y) = extract_signed_coords(lparam);
            let is_bubble =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().visibility == Visibility::Bubble);
            if is_bubble {
                let active_drag = window_state(hwnd).and_then(|s| s.inner.borrow().bubble_drag);
                if let Some(drag) = active_drag {
                    let mut cursor = POINT::default();
                    // SAFETY: `cursor` is valid writable stack storage.
                    if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
                        let dx = cursor.x.saturating_sub(drag.press_screen_x);
                        let dy = cursor.y.saturating_sub(drag.press_screen_y);
                        if drag.moved
                            || dx.abs() >= BUBBLE_DRAG_THRESHOLD_PX
                            || dy.abs() >= BUBBLE_DRAG_THRESHOLD_PX
                        {
                            if let Some(state) = window_state(hwnd)
                                && let Some(d) = state.inner.borrow_mut().bubble_drag.as_mut()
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
                        let hovered = is_point_in_bubble(
                            inner.layout.client_width,
                            inner.layout.client_height,
                            x,
                            y,
                        );
                        let changed = inner.bubble_hovered != hovered;
                        inner.bubble_hovered = hovered;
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
                            // SAFETY: `hwnd` is valid; repaint bubble hover highlight cleanly.
                            unsafe {
                                let _ = InvalidateRect(Some(hwnd), None, false);
                            }
                        }
                    }
                }
            } else {
                update_hover_state(hwnd, x, y, false);
            }
            LRESULT(0)
        }
        WM_NCMOUSELEAVE => {
            handle_mouse_leave(hwnd, true);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let is_bubble =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().visibility == Visibility::Bubble);
            if is_bubble {
                let changed = window_state(hwnd).is_some_and(|state| {
                    let mut inner = state.inner.borrow_mut();
                    inner.tracking_client = false;
                    std::mem::replace(&mut inner.bubble_hovered, false)
                });
                if changed {
                    // SAFETY: `hwnd` is valid; clear bubble hover fill cleanly.
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            } else {
                handle_mouse_leave(hwnd, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let is_bubble =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().visibility == Visibility::Bubble);
            if is_bubble {
                let mut cursor = POINT::default();
                let mut wr = RECT::default();
                // SAFETY: `cursor` is valid writable stack storage.
                let got_cursor = unsafe { GetCursorPos(&mut cursor) }.is_ok();
                // SAFETY: `hwnd` is valid and `wr` is writable stack storage.
                let got_rect = unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok();
                if got_cursor && got_rect {
                    if let Some(state) = window_state(hwnd) {
                        state.inner.borrow_mut().bubble_drag = Some(BubbleDragState {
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
                return LRESULT(0);
            }

            let (x, y) = extract_signed_coords(lparam);
            let pressed = window_state(hwnd).and_then(|state| {
                let mut inner = state.inner.borrow_mut();
                let zone = hit_test_note(
                    &inner.layout,
                    x,
                    y,
                    inner.visibility == Visibility::RolledUp,
                );
                if matches!(
                    zone,
                    HitZone::ColorButton
                        | HitZone::OpacityButton
                        | HitZone::RollUpButton
                        | HitZone::HideButton
                ) {
                    inner.pressed_button = Some(zone);
                    Some(zone)
                } else {
                    inner.pressed_button = None;
                    None
                }
            });
            if pressed.is_some() {
                // SAFETY: `hwnd` is valid; captures matching `WM_LBUTTONUP` on button click.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let bubble_drag = window_state(hwnd).and_then(|state| {
                let mut inner = state.inner.borrow_mut();
                if inner.visibility == Visibility::Bubble {
                    inner.bubble_drag.take()
                } else {
                    None
                }
            });
            if let Some(drag) = bubble_drag {
                // SAFETY: Releases capture previously acquired in `WM_LBUTTONDOWN`.
                unsafe {
                    let _ = ReleaseCapture();
                }
                if !drag.moved {
                    emit_event(hwnd, |id| NoteUiEvent::ExpandFromBubble { id });
                } else {
                    let mut rc = RECT::default();
                    // SAFETY: `hwnd` is valid and `rc` is writable stack storage.
                    if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
                        let rect = NoteRect {
                            x: rc.left,
                            y: rc.top,
                            width: rc.right - rc.left,
                            height: rc.bottom - rc.top,
                        };
                        emit_event(hwnd, |id| NoteUiEvent::RectChanged { id, rect });
                    }
                }
                return LRESULT(0);
            }

            let (x, y) = extract_signed_coords(lparam);
            let action = window_state(hwnd).and_then(|state| {
                let mut inner = state.inner.borrow_mut();
                let pressed = inner.pressed_button.take();
                let zone = hit_test_note(
                    &inner.layout,
                    x,
                    y,
                    inner.visibility == Visibility::RolledUp,
                );
                pressed.map(|p| (p, zone))
            });
            if let Some((pressed, released_zone)) = action {
                // SAFETY: Releases capture previously taken in `WM_LBUTTONDOWN`.
                unsafe {
                    let _ = ReleaseCapture();
                }
                if pressed == released_zone {
                    match pressed {
                        HitZone::ColorButton => {
                            emit_event(hwnd, |id| NoteUiEvent::CycleTheme { id });
                        }
                        HitZone::OpacityButton => {
                            emit_event(hwnd, |id| NoteUiEvent::OpenOpacityPopup {
                                id,
                                anchor_pt: None,
                            });
                        }
                        HitZone::HideButton => {
                            emit_event(hwnd, |id| NoteUiEvent::HideRequested { id });
                        }
                        HitZone::RollUpButton => {
                            emit_event(hwnd, |id| NoteUiEvent::CollapseToBubble { id });
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            let moved_bubble = window_state(hwnd).and_then(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.pressed_button = None;
                inner.bubble_drag.take().filter(|drag| drag.moved)
            });
            if moved_bubble.is_some() {
                let mut rc = RECT::default();
                // SAFETY: `hwnd` is valid and `rc` is writable stack storage; `RefCell` borrow is dropped.
                if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
                    let rect = NoteRect {
                        x: rc.left,
                        y: rc.top,
                        width: rc.right - rc.left,
                        height: rc.bottom - rc.top,
                    };
                    emit_event(hwnd, |id| NoteUiEvent::RectChanged { id, rect });
                }
            }
            LRESULT(0)
        }
        WM_NCLBUTTONDBLCLK => {
            let (sx, sy) = extract_signed_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            // SAFETY: `hwnd` is valid and `pt` is writable stack storage.
            let is_drag = unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool()
                && window_state(hwnd).is_some_and(|state| {
                    let inner = state.inner.borrow();
                    inner.visibility != Visibility::Bubble
                        && hit_test_note(
                            &inner.layout,
                            pt.x,
                            pt.y,
                            inner.visibility == Visibility::RolledUp,
                        ) == HitZone::Drag
                });
            if is_drag {
                emit_event(hwnd, |id| NoteUiEvent::CollapseToBubble { id });
                return LRESULT(0);
            }
            // SAFETY: Forward unhandled double-clicks to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDBLCLK => {
            let is_bubble =
                window_state(hwnd).is_some_and(|s| s.inner.borrow().visibility == Visibility::Bubble);
            if is_bubble {
                return LRESULT(0);
            }
            let (x, y) = extract_signed_coords(lparam);
            let is_drag = window_state(hwnd).is_some_and(|state| {
                let inner = state.inner.borrow();
                hit_test_note(
                    &inner.layout,
                    x,
                    y,
                    inner.visibility == Visibility::RolledUp,
                ) == HitZone::Drag
            });
            if is_drag {
                emit_event(hwnd, |id| NoteUiEvent::CollapseToBubble { id });
            }
            LRESULT(0)
        }
        WM_NCRBUTTONUP | WM_RBUTTONUP => {
            show_context_menu(hwnd, false, None);
            LRESULT(0)
        }
        WM_CONTEXTMENU => {
            let source = HWND(wparam.0 as *mut c_void);
            let editor_hwnd = window_state(hwnd)
                .map(|s| s.inner.borrow().editor_hwnd)
                .unwrap_or_default();
            let from_editor = !editor_hwnd.0.is_null() && source == editor_hwnd;
            let (sx, sy) = extract_signed_coords(lparam);
            let explicit_pt = if sx == -1 && sy == -1 {
                if from_editor {
                    let mut rc = RECT::default();
                    // SAFETY: `editor_hwnd` is valid and `rc` is writable stack storage.
                    if unsafe { GetWindowRect(editor_hwnd, &mut rc) }.is_ok() {
                        Some((rc.left + 16, rc.top + 16))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                Some((sx, sy))
            };
            show_context_menu(hwnd, from_editor, explicit_pt);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi_ptr = lparam.0 as *mut MINMAXINFO;
            if !mmi_ptr.is_null()
                && let Some((dpi, visibility)) = window_state(hwnd).map(|state| {
                    let inner = state.inner.borrow();
                    (inner.dpi, inner.visibility)
                })
            {
                // SAFETY: During `WM_GETMINMAXINFO`, Win32 passes a valid writable `MINMAXINFO`.
                let mmi = unsafe { &mut *mmi_ptr };
                match visibility {
                    Visibility::Bubble => {
                        let size = scale_dip(BUBBLE_SIZE_DIP, dpi);
                        mmi.ptMinTrackSize.x = size;
                        mmi.ptMinTrackSize.y = size;
                        mmi.ptMaxTrackSize.x = size;
                        mmi.ptMaxTrackSize.y = size;
                    }
                    Visibility::RolledUp => {
                        mmi.ptMinTrackSize.x = scale_dip(MIN_NOTE_WIDTH, dpi);
                        let rolled_h = scale_dip(ROLLED_UP_HEIGHT_DIP, dpi);
                        mmi.ptMinTrackSize.y = rolled_h;
                        mmi.ptMaxTrackSize.y = rolled_h;
                    }
                    Visibility::Expanded | Visibility::Hidden => {
                        mmi.ptMinTrackSize.x = scale_dip(MIN_NOTE_WIDTH, dpi);
                        mmi.ptMinTrackSize.y = scale_dip(MIN_NOTE_HEIGHT, dpi);
                    }
                }
            }
            LRESULT(0)
        }
        WM_SIZE => {
            recompute_and_position_editor(hwnd);
            // SAFETY: `hwnd` is valid; request repaint without erasing background.
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let notif = hiword(wparam.0);
            let ctrl = HWND(lparam.0 as *mut c_void);
            let action = window_state(hwnd).and_then(|state| {
                let inner = state.inner.borrow();
                if ctrl != inner.editor_hwnd {
                    return None;
                }
                if notif == EN_CHANGE as u16 && !inner.suppress_change {
                    Some((true, inner.editor_hwnd, inner.visibility == Visibility::RolledUp))
                } else if notif == EN_SETFOCUS as u16 {
                    Some((false, inner.editor_hwnd, false))
                } else {
                    None
                }
            });
            if let Some((is_change, editor_hwnd, rolled_up)) = action {
                if is_change {
                    let content = read_editor_text(editor_hwnd);
                    let title = derive_title(&content, DEFAULT_TITLE_MAX_CHARS);
                    if let Some(state) = window_state(hwnd) {
                        state.inner.borrow_mut().title = title;
                    }
                    if rolled_up {
                        // SAFETY: `hwnd` is valid; repaint title text in rolled-up strip.
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                    emit_event(hwnd, |id| NoteUiEvent::ContentChanged { id, content });
                } else {
                    emit_event(hwnd, |id| NoteUiEvent::Activity { id });
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if loword(wparam.0) == WA_INACTIVE as u16 {
                emit_event(hwnd, |id| NoteUiEvent::FocusLost { id });
            } else {
                emit_event(hwnd, |id| NoteUiEvent::Activity { id });
            }
            // SAFETY: Delegate default activation handling to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_EXITSIZEMOVE => {
            let mut rc = RECT::default();
            // SAFETY: `hwnd` is valid and `rc` is writable stack storage.
            if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
                let rect = NoteRect {
                    x: rc.left,
                    y: rc.top,
                    width: rc.right - rc.left,
                    height: rc.bottom - rc.top,
                };
                emit_event(hwnd, |id| NoteUiEvent::RectChanged { id, rect });
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = match hiword(wparam.0) as u32 {
                0 => 96,
                d => d,
            };
            let font_pt = window_state(hwnd)
                .map_or(NoteFontSize::Medium, |s| s.inner.borrow().font_size)
                .point_size();
            let new_font = create_ui_font(new_dpi, font_pt, false);
            let updated = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.dpi = new_dpi;
                let editor_hwnd = inner.editor_hwnd;
                let visibility = inner.visibility;
                let font_handle = new_font.0;
                // Keep the previous `OwnedHFont` alive until after `WM_SETFONT` replaces it.
                let old_font = std::mem::replace(&mut inner.editor_font, new_font);
                (editor_hwnd, font_handle, old_font, visibility)
            });

            if let Some((editor_hwnd, font_handle, _old_font, visibility)) = updated {
                if !editor_hwnd.0.is_null() {
                    // SAFETY: `editor_hwnd` is valid and `font_handle` is kept alive by `inner.editor_font`.
                    unsafe {
                        let _ = SendMessageW(
                            editor_hwnd,
                            WM_SETFONT,
                            Some(WPARAM(font_handle.0 as usize)),
                            Some(LPARAM(1)),
                        );
                    }
                }
                let suggested_ptr = lparam.0 as *const RECT;
                if !suggested_ptr.is_null() {
                    // SAFETY: During `WM_DPICHANGED`, `lparam` points to a valid suggested `RECT`.
                    let suggested = unsafe { &*suggested_ptr };
                    let (target_w, target_h) = match visibility {
                        Visibility::Bubble => {
                            let size = scale_dip(BUBBLE_SIZE_DIP, new_dpi);
                            (size, size)
                        }
                        Visibility::RolledUp => (
                            suggested.right - suggested.left,
                            scale_dip(ROLLED_UP_HEIGHT_DIP, new_dpi),
                        ),
                        Visibility::Expanded | Visibility::Hidden => (
                            suggested.right - suggested.left,
                            suggested.bottom - suggested.top,
                        ),
                    };
                    // SAFETY: `hwnd` is a valid window owned by this process.
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            suggested.left,
                            suggested.top,
                            target_w,
                            target_h,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
                recompute_and_position_editor(hwnd);
                // SAFETY: `hwnd` is valid; repaint at new DPI.
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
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
    fn line_ending_normalization_preserves_lf_and_converts_crlf_without_doubling() {
        assert_eq!(normalize_to_lf("a\r\nb\rc\nd"), "a\nb\nc\nd");
        assert_eq!(normalize_to_crlf("a\r\nb\nc\rd"), "a\r\nb\r\nc\r\nd");
        assert_eq!(normalize_to_crlf(""), "");
    }

    #[test]
    fn extract_signed_coords_handles_negative_multi_monitor_positions() {
        let packed = ((-120i16 as u16) as u32) | (((-45i16 as u16) as u32) << 16);
        assert_eq!(extract_signed_coords(LPARAM(packed as isize)), (-120, -45));

        let positive = (320u32) | (240u32 << 16);
        assert_eq!(extract_signed_coords(LPARAM(positive as isize)), (320, 240));
    }

    #[test]
    fn hover_transition_deduplicates_non_reveal_zones() {
        assert_eq!(
            resolve_hover_transition(false, HitZone::None, HitZone::Interior),
            (false, HitZone::None, false)
        );
        assert_eq!(
            resolve_hover_transition(false, HitZone::None, HitZone::ResizeLeft),
            (false, HitZone::None, false)
        );
        assert_eq!(
            resolve_hover_transition(false, HitZone::None, HitZone::Drag),
            (true, HitZone::Drag, true)
        );
        assert_eq!(
            resolve_hover_transition(true, HitZone::Drag, HitZone::Drag),
            (true, HitZone::Drag, false)
        );
        assert_eq!(
            resolve_hover_transition(true, HitZone::Drag, HitZone::HideButton),
            (true, HitZone::HideButton, true)
        );
        assert_eq!(
            resolve_hover_transition(true, HitZone::HideButton, HitZone::Interior),
            (false, HitZone::None, true)
        );
    }
}
