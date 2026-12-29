use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;

use rinotes_core::geometry::ROLLED_UP_HEIGHT_DIP;
use rinotes_core::model::{Note, NoteId, NoteRect, Visibility};
use rinotes_core::settings::{MIN_NOTE_HEIGHT, MIN_NOTE_WIDTH};
use rinotes_core::store::{DEFAULT_TITLE_MAX_CHARS, derive_title};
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
    HTTOP, HTTOPLEFT, HTTOPRIGHT, HTTRANSPARENT, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IsWindow,
    LWA_ALPHA, LWA_COLORKEY, LoadCursorW, MF_SEPARATOR, MF_STRING, MINMAXINFO, MoveWindow,
    PostMessageW, RegisterClassExW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WA_INACTIVE, WM_ACTIVATE,
    WM_CAPTURECHANGED, WM_COMMAND, WM_DPICHANGED, WM_ERASEBKGND, WM_EXITSIZEMOVE,
    WM_GETMINMAXINFO, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
    WM_NCRBUTTONUP,
    WM_NULL, WM_PAINT, WM_RBUTTONUP, WM_SETFONT, WM_SIZE, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE, WS_VSCROLL,
    WindowFromPoint,
};
use windows::core::{PCWSTR, w};

use crate::theme::{
    COLORKEY_TRANSPARENT, HitZone, NoteLayoutMetrics, PaperPalette, SelectedGdiObject,
    compute_note_layout, create_ui_font, hit_test_note, is_hover_reveal_zone, paint_pinned_note,
    scale_dip,
};
use crate::to_wide_null;

const NOTE_WINDOW_CLASS: PCWSTR = w!("RiNotesFloatingNoteWindow");
const EDITOR_FONT_PT: i32 = 10;

// RichEdit message constants declared directly to avoid pulling in `Win32_UI_Controls_RichEdit`.
const EM_SETBKGNDCOLOR: u32 = 0x0443;
const EM_SETEVENTMASK: u32 = 0x0445;
const EM_SETTEXTMODE: u32 = 0x0459;
const TM_PLAINTEXT: usize = 1;
const ENM_CHANGE: isize = 0x0000_0001;
const EN_SETFOCUS: u32 = 0x0100;

const CMD_NEW_NOTE: usize = 1;
const CMD_TOGGLE_ROLL_UP: usize = 2;
const CMD_HIDE_NOTE: usize = 3;
const CMD_OPEN_MANAGER: usize = 4;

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
    ToggleRollUp { id: NoteId },
    HideRequested { id: NoteId },
    NewNoteFrom { id: NoteId },
    OpenManager,
}

/// Callback sink invoked synchronously on the UI thread for floating note interactions.
pub type NoteEventSink = Rc<dyn Fn(NoteUiEvent)>;

struct NoteInner {
    editor_hwnd: HWND,
    editor_font: OwnedHFont,
    dpi: u32,
    visibility: Visibility,
    theme_name: String,
    layout: NoteLayoutMetrics,
    title: String,
    show_hover_buttons: bool,
    hovered_zone: HitZone,
    pressed_button: Option<HitZone>,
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
    pub fn create(note: &Note, event_sink: NoteEventSink) -> windows::core::Result<Self> {
        ensure_richedit_loaded()?;
        ensure_note_class_registered()?;

        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let initial_dpi = {
            // SAFETY: `GetDpiForSystem` takes no pointers.
            let sys_dpi = unsafe { GetDpiForSystem() };
            if sys_dpi == 0 { 96 } else { sys_dpi }
        };

        let rolled_up = note.visibility == Visibility::RolledUp;
        let window_height = if rolled_up {
            scale_dip(ROLLED_UP_HEIGHT_DIP, initial_dpi)
        } else {
            note.rect.height
        };

        let mut ex_style = WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        if note.always_on_top {
            ex_style |= WS_EX_TOPMOST;
        }

        let initial_layout =
            compute_note_layout(note.rect.width, window_height, initial_dpi, rolled_up);
        let initial_font = create_ui_font(initial_dpi, EDITOR_FONT_PT, false);
        let state = Box::new(NoteWindowState {
            note_id: note.id.clone(),
            event_sink,
            inner: RefCell::new(NoteInner {
                editor_hwnd: HWND::default(),
                editor_font: initial_font,
                dpi: initial_dpi,
                visibility: note.visibility,
                theme_name: note.style.theme.clone(),
                layout: initial_layout,
                title: derive_title(&note.content, DEFAULT_TITLE_MAX_CHARS),
                show_hover_buttons: false,
                hovered_zone: HitZone::None,
                pressed_button: None,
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
                note.rect.width,
                window_height,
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
                inner.editor_font = create_ui_font(actual_dpi, EDITOR_FONT_PT, false);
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

        if actual_dpi != initial_dpi && rolled_up {
            let target_h = scale_dip(ROLLED_UP_HEIGHT_DIP, actual_dpi);
            // SAFETY: `hwnd` is a valid window owned by this `NoteWindow`.
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    note.rect.x,
                    note.rect.y,
                    note.rect.width,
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
        let (dpi, rolled_up) = match window_state(self.hwnd) {
            Some(state) => {
                let inner = state.inner.borrow();
                (inner.dpi, inner.visibility == Visibility::RolledUp)
            }
            None => (96, false),
        };
        let target_h = if rolled_up {
            scale_dip(ROLLED_UP_HEIGHT_DIP, dpi)
        } else {
            rect.height
        };
        // SAFETY: `self.hwnd` is valid for the lifetime of `self`.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                rect.x,
                rect.y,
                rect.width,
                target_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    pub fn set_visibility(&self, visibility: Visibility, rect: NoteRect) {
        let Some((dpi, editor_hwnd)) = window_state(self.hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.visibility = visibility;
            (inner.dpi, inner.editor_hwnd)
        }) else {
            return;
        };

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

        let rolled_up = visibility == Visibility::RolledUp;
        let target_h = if rolled_up {
            scale_dip(ROLLED_UP_HEIGHT_DIP, dpi)
        } else {
            rect.height
        };

        // SAFETY: `self.hwnd` is valid; updating geometry dispatches `WM_SIZE`, which recomputes
        // layout and repositions `editor_hwnd`.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                rect.x,
                rect.y,
                rect.width,
                target_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }

        if !editor_hwnd.0.is_null() {
            let show_cmd = if rolled_up { SW_HIDE } else { SW_SHOW };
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
        inner.layout = layout;
        (editor_hwnd, ed_rect, rolled_up)
    });

    if let Some((editor_hwnd, ed_rect, rolled_up)) = move_target
        && !editor_hwnd.0.is_null()
        && !rolled_up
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
        if still_over_hover_zone {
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

fn show_context_menu(hwnd: HWND) {
    let Some(rolled_up) =
        window_state(hwnd).map(|s| s.inner.borrow().visibility == Visibility::RolledUp)
    else {
        return;
    };

    // SAFETY: `CreatePopupMenu` takes no pointers; ownership transfers immediately to `OwnedHMenu`.
    let Ok(raw_menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    let menu = OwnedHMenu::new(raw_menu);

    let toggle_label = if rolled_up {
        "Mở rộng"
    } else {
        "Cuộn gọn"
    };
    if !append_menu_item(menu.get(), CMD_NEW_NOTE, "Tạo ghi chú mới")
        || !append_menu_item(menu.get(), CMD_TOGGLE_ROLL_UP, toggle_label)
        || !append_menu_item(menu.get(), CMD_HIDE_NOTE, "Ẩn ghi chú")
    {
        return;
    }
    // SAFETY: `menu.get()` is a valid menu handle; `MF_SEPARATOR` ignores the text pointer.
    if unsafe { AppendMenuW(menu.get(), MF_SEPARATOR, 0, PCWSTR::null()) }.is_err() {
        return;
    }
    if !append_menu_item(menu.get(), CMD_OPEN_MANAGER, "Mở RiNotes") {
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

    // SAFETY: Posting `WM_NULL` completes the standard Win32 popup-menu dismissal handshake.
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    }

    match cmd.0 as usize {
        CMD_NEW_NOTE => emit_event(hwnd, |id| NoteUiEvent::NewNoteFrom { id }),
        CMD_TOGGLE_ROLL_UP => emit_event(hwnd, |id| NoteUiEvent::ToggleRollUp { id }),
        CMD_HIDE_NOTE => emit_event(hwnd, |id| NoteUiEvent::HideRequested { id }),
        CMD_OPEN_MANAGER => emit_event(hwnd, |_| NoteUiEvent::OpenManager),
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
            inner.visibility == Visibility::RolledUp,
            inner.show_hover_buttons,
            inner.hovered_zone,
            PaperPalette::from_theme(&inner.theme_name),
        )
    });
    let Some((layout, title, rolled_up, show_hover_buttons, hovered_zone, palette)) = snapshot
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

    // SAFETY: `hdc` is a valid screen DC from `BeginPaint`; memory DC is owned by `OwnedMemDc`.
    let mem_dc = OwnedMemDc(unsafe { CreateCompatibleDC(Some(hdc)) });
    if mem_dc.0.0.is_null() {
        paint_pinned_note(
            hdc,
            &layout,
            &title,
            rolled_up,
            show_hover_buttons,
            hovered_zone,
            &palette,
        );
        return;
    }

    // SAFETY: `hdc` is valid and `width`/`height` are strictly positive.
    let bitmap = OwnedHBitmap(unsafe { CreateCompatibleBitmap(hdc, width, height) });
    if bitmap.0.0.is_null() {
        paint_pinned_note(
            hdc,
            &layout,
            &title,
            rolled_up,
            show_hover_buttons,
            hovered_zone,
            &palette,
        );
        return;
    }

    // Drop order ensures `_bmp_guard` restores the previous bitmap before `bitmap` drops,
    // followed by `mem_dc` and `_paint_guard`.
    let _bmp_guard = SelectedGdiObject::select(mem_dc.0, bitmap.0.into());
    paint_pinned_note(
        mem_dc.0,
        &layout,
        &title,
        rolled_up,
        show_hover_buttons,
        hovered_zone,
        &palette,
    );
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
        HitZone::Interior | HitZone::RollUpButton | HitZone::HideButton => HTCLIENT as isize,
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
            let zone = window_state(hwnd).map_or(HitZone::None, |state| {
                let inner = state.inner.borrow();
                hit_test_note(
                    &inner.layout,
                    pt.x,
                    pt.y,
                    inner.visibility == Visibility::RolledUp,
                )
            });
            LRESULT(hit_zone_to_ht(zone))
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
            update_hover_state(hwnd, x, y, false);
            LRESULT(0)
        }
        WM_NCMOUSELEAVE => {
            handle_mouse_leave(hwnd, true);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            handle_mouse_leave(hwnd, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = extract_signed_coords(lparam);
            let pressed = window_state(hwnd).and_then(|state| {
                let mut inner = state.inner.borrow_mut();
                let zone = hit_test_note(
                    &inner.layout,
                    x,
                    y,
                    inner.visibility == Visibility::RolledUp,
                );
                if matches!(zone, HitZone::RollUpButton | HitZone::HideButton) {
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
                        HitZone::HideButton => {
                            emit_event(hwnd, |id| NoteUiEvent::HideRequested { id });
                        }
                        HitZone::RollUpButton => {
                            emit_event(hwnd, |id| NoteUiEvent::ToggleRollUp { id });
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if let Some(state) = window_state(hwnd) {
                state.inner.borrow_mut().pressed_button = None;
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
                    hit_test_note(
                        &inner.layout,
                        pt.x,
                        pt.y,
                        inner.visibility == Visibility::RolledUp,
                    ) == HitZone::Drag
                });
            if is_drag {
                emit_event(hwnd, |id| NoteUiEvent::ToggleRollUp { id });
                return LRESULT(0);
            }
            // SAFETY: Forward unhandled double-clicks to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDBLCLK => {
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
                emit_event(hwnd, |id| NoteUiEvent::ToggleRollUp { id });
            }
            LRESULT(0)
        }
        WM_NCRBUTTONUP | WM_RBUTTONUP => {
            show_context_menu(hwnd);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi_ptr = lparam.0 as *mut MINMAXINFO;
            if !mmi_ptr.is_null()
                && let Some((dpi, rolled_up)) = window_state(hwnd).map(|state| {
                    let inner = state.inner.borrow();
                    (inner.dpi, inner.visibility == Visibility::RolledUp)
                })
            {
                // SAFETY: During `WM_GETMINMAXINFO`, Win32 passes a valid writable `MINMAXINFO`.
                let mmi = unsafe { &mut *mmi_ptr };
                mmi.ptMinTrackSize.x = scale_dip(MIN_NOTE_WIDTH, dpi);
                if rolled_up {
                    let rolled_h = scale_dip(ROLLED_UP_HEIGHT_DIP, dpi);
                    mmi.ptMinTrackSize.y = rolled_h;
                    mmi.ptMaxTrackSize.y = rolled_h;
                } else {
                    mmi.ptMinTrackSize.y = scale_dip(MIN_NOTE_HEIGHT, dpi);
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
            let new_font = create_ui_font(new_dpi, EDITOR_FONT_PT, false);
            let updated = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.dpi = new_dpi;
                let editor_hwnd = inner.editor_hwnd;
                let rolled_up = inner.visibility == Visibility::RolledUp;
                let font_handle = new_font.0;
                // Keep the previous `OwnedHFont` alive until after `WM_SETFONT` replaces it.
                let old_font = std::mem::replace(&mut inner.editor_font, new_font);
                (editor_hwnd, font_handle, old_font, rolled_up)
            });

            if let Some((editor_hwnd, font_handle, _old_font, rolled_up)) = updated {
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
                    let target_w = suggested.right - suggested.left;
                    let target_h = if rolled_up {
                        scale_dip(ROLLED_UP_HEIGHT_DIP, new_dpi)
                    } else {
                        suggested.bottom - suggested.top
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
