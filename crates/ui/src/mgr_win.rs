use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::OnceLock;

use rinotes_core::model::{Note, NoteId, Visibility};
use rinotes_core::settings::AppSettings;
use rinotes_core::store::{DEFAULT_TITLE_MAX_CHARS, derive_title};
use rinotes_platform::monitors::enumerate_monitor_work_areas;
use rinotes_platform::raii::OwnedHFont;
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, GetSysColorBrush, HBRUSH, HDC,
    InvalidateRect, OPAQUE, SetBkColor, SetBkMode, SetTextColor,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_GROUPBOX, BS_PUSHBUTTON,
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL,
    ES_NUMBER, GWLP_USERDATA, GetClientRect, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, HMENU, IDC_ARROW, IDYES, IsIconic, IsWindow, IsWindowVisible, LB_ADDSTRING,
    LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL, LBN_DBLCLK, LBS_NOTIFY, LoadCursorW,
    MB_DEFBUTTON2, MB_ICONWARNING, MB_OK, MB_YESNO, MINMAXINFO, MessageBoxW, MoveWindow,
    RegisterClassExW, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC,
    WM_DPICHANGED, WM_GETMINMAXINFO, WM_NCCREATE, WM_NCDESTROY, WM_SETFONT, WM_SETREDRAW, WM_SIZE,
    WNDCLASSEXW, WS_BORDER, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_APPWINDOW,
    WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, w};

use crate::theme::{create_ui_font, scale_dip};
use crate::to_wide_null;

const MANAGER_WINDOW_CLASS: PCWSTR = w!("RiNotesManagerWindow");
const UI_FONT_PT: i32 = 9;

const INITIAL_WIDTH_DIP: i32 = 520;
const INITIAL_HEIGHT_DIP: i32 = 540;
const MIN_WIDTH_DIP: i32 = 420;
const MIN_HEIGHT_DIP: i32 = 440;

const BST_UNCHECKED_VAL: usize = 0;
const BST_CHECKED_VAL: usize = 1;

const ID_LBL_SEARCH: usize = 100;
const ID_SEARCH_EDIT: usize = 101;
const ID_BTN_NEW: usize = 102;
const ID_NOTES_LIST: usize = 103;
const ID_BTN_OPEN: usize = 104;
const ID_BTN_DELETE: usize = 105;
const ID_GROUP_SETTINGS: usize = 106;
const ID_LBL_WIDTH: usize = 107;
const ID_EDIT_WIDTH: usize = 108;
const ID_LBL_HEIGHT: usize = 109;
const ID_EDIT_HEIGHT: usize = 110;
const ID_CHK_TOP: usize = 111;
const ID_BTN_SAVE_SETTINGS: usize = 112;
const ID_LBL_PHASE2: usize = 113;

static MANAGER_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// Events emitted by the dedicated [`ManagerWindow`] to the application controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerUiEvent {
    SearchChanged(String),
    NewNote,
    OpenNote(NoteId),
    DeleteNote(NoteId),
    SaveSettings(AppSettings),
}

/// Callback sink invoked synchronously on the UI thread for manager window actions.
pub type ManagerEventSink = Rc<dyn Fn(ManagerUiEvent)>;

struct ManagerControls {
    lbl_search: HWND,
    search_edit: HWND,
    btn_new: HWND,
    notes_list: HWND,
    btn_open: HWND,
    btn_delete: HWND,
    group_settings: HWND,
    lbl_width: HWND,
    edit_width: HWND,
    lbl_height: HWND,
    edit_height: HWND,
    chk_top: HWND,
    btn_save_settings: HWND,
    lbl_phase2: HWND,
}

impl ManagerControls {
    fn all_handles(&self) -> [HWND; 14] {
        [
            self.lbl_search,
            self.search_edit,
            self.btn_new,
            self.notes_list,
            self.btn_open,
            self.btn_delete,
            self.group_settings,
            self.lbl_width,
            self.edit_width,
            self.lbl_height,
            self.edit_height,
            self.chk_top,
            self.btn_save_settings,
            self.lbl_phase2,
        ]
    }
}

struct ManagerInner {
    controls: Option<ManagerControls>,
    ui_font: OwnedHFont,
    dpi: u32,
    note_ids: Vec<NoteId>,
    note_titles: Vec<String>,
    settings: AppSettings,
    suppress_change: bool,
}

struct ManagerWindowState {
    event_sink: ManagerEventSink,
    inner: RefCell<ManagerInner>,
}

struct CreateParams {
    state: *mut ManagerWindowState,
    attached: bool,
}

/// Dedicated Manager & Settings window separate from floating pinned sticky notes.
pub struct ManagerWindow {
    hwnd: HWND,
    _not_send_sync: PhantomData<Rc<()>>,
}

impl ManagerWindow {
    /// Creates the Manager & Settings window (initially hidden; call `show_and_focus` to show).
    pub fn create(
        settings: &AppSettings,
        event_sink: ManagerEventSink,
    ) -> windows::core::Result<Self> {
        ensure_manager_class_registered()?;

        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let initial_dpi = {
            // SAFETY: `GetDpiForSystem` takes no pointers.
            let sys_dpi = unsafe { GetDpiForSystem() };
            if sys_dpi == 0 { 96 } else { sys_dpi }
        };

        let win_w = scale_dip(INITIAL_WIDTH_DIP, initial_dpi);
        let win_h = scale_dip(INITIAL_HEIGHT_DIP, initial_dpi);
        let (x, y) = centered_origin_on_primary(win_w, win_h);

        let validated_settings = settings.clone().validated();
        let initial_font = create_ui_font(initial_dpi, UI_FONT_PT, false);
        let state = Box::new(ManagerWindowState {
            event_sink,
            inner: RefCell::new(ManagerInner {
                controls: None,
                ui_font: initial_font,
                dpi: initial_dpi,
                note_ids: Vec::new(),
                note_titles: Vec::new(),
                settings: validated_settings.clone(),
                suppress_change: true,
            }),
        });

        let mut create_params = CreateParams {
            state: Box::into_raw(state),
            attached: false,
        };

        // SAFETY: Class `MANAGER_WINDOW_CLASS` is registered; `create_params` stays alive on
        // the stack for the synchronous duration of `CreateWindowExW`.
        let hwnd = match unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                MANAGER_WINDOW_CLASS,
                w!("RiNotes — Quản lý & Cài đặt"),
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

        // SAFETY: `GetDpiForWindow` accepts a valid `HWND`.
        let actual_dpi = match unsafe { GetDpiForWindow(hwnd) } {
            0 => initial_dpi,
            dpi => dpi,
        };

        let controls = match create_child_controls(hwnd, hinstance.into()) {
            Ok(c) => c,
            Err(err) => {
                // SAFETY: Destroying `hwnd` invokes `WM_NCDESTROY`, which frees `ManagerWindowState`.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(err);
            }
        };

        let font_handle = window_state(hwnd).map(|state| {
            let mut inner = state.inner.borrow_mut();
            inner.dpi = actual_dpi;
            if actual_dpi != initial_dpi {
                inner.ui_font = create_ui_font(actual_dpi, UI_FONT_PT, false);
            }
            let hfont = inner.ui_font.0;
            inner.controls = Some(controls);
            hfont
        });

        if let Some(hfont) = font_handle {
            apply_font_to_all_controls(hwnd, hfont);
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

        layout_controls(hwnd);
        apply_settings_to_controls(hwnd, &validated_settings);

        if let Some(state) = window_state(hwnd) {
            state.inner.borrow_mut().suppress_change = false;
        }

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
        let Some(list_hwnd) = window_state(self.hwnd).and_then(|state| {
            state
                .inner
                .borrow()
                .controls
                .as_ref()
                .map(|c| c.notes_list)
        }) else {
            return;
        };

        // SAFETY: `list_hwnd` is a valid child `LISTBOX` of `self.hwnd`.
        let prev_idx = unsafe { SendMessageW(list_hwnd, LB_GETCURSEL, None, None) }.0;
        let prev_selected_id = window_state(self.hwnd).and_then(|state| {
            let inner = state.inner.borrow();
            if prev_idx >= 0 {
                inner.note_ids.get(prev_idx as usize).cloned()
            } else {
                None
            }
        });

        let rows: Vec<String> = notes.iter().map(|n| format_note_row(n)).collect();
        let new_ids: Vec<NoteId> = notes.iter().map(|n| n.id.clone()).collect();
        let new_titles: Vec<String> = notes
            .iter()
            .map(|n| derive_title(&n.content, DEFAULT_TITLE_MAX_CHARS))
            .collect();
        let restore_idx = prev_selected_id
            .as_deref()
            .and_then(|sel| new_ids.iter().position(|id| id == sel));

        if let Some(state) = window_state(self.hwnd) {
            let mut inner = state.inner.borrow_mut();
            inner.note_ids = new_ids;
            inner.note_titles = new_titles;
        }

        // SAFETY: `list_hwnd` is valid; disabling redraw during bulk update prevents flicker.
        unsafe {
            let _ = SendMessageW(list_hwnd, WM_SETREDRAW, Some(WPARAM(0)), Some(LPARAM(0)));
            let _ = SendMessageW(list_hwnd, LB_RESETCONTENT, None, None);
            for row in &rows {
                let wide = to_wide_null(row);
                let _ = SendMessageW(
                    list_hwnd,
                    LB_ADDSTRING,
                    None,
                    Some(LPARAM(wide.as_ptr() as isize)),
                );
            }
            if let Some(idx) = restore_idx {
                let _ = SendMessageW(list_hwnd, LB_SETCURSEL, Some(WPARAM(idx)), Some(LPARAM(0)));
            }
            let _ = SendMessageW(list_hwnd, WM_SETREDRAW, Some(WPARAM(1)), Some(LPARAM(0)));
            let _ = InvalidateRect(Some(list_hwnd), None, true);
        }
    }

    pub fn sync_settings(&self, settings: &AppSettings) {
        let validated = settings.clone().validated();
        if let Some(state) = window_state(self.hwnd) {
            state.inner.borrow_mut().settings = validated.clone();
        }
        apply_settings_to_controls(self.hwnd, &validated);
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

/// Formats a note entry for the manager `LISTBOX` with its Vietnamese status badge.
pub(crate) fn format_note_row(note: &Note) -> String {
    let badge = match note.visibility {
        Visibility::Expanded => "[Mở]",
        Visibility::RolledUp => "[Cuộn]",
        Visibility::Hidden => "[Ẩn]",
    };
    let title = derive_title(&note.content, DEFAULT_TITLE_MAX_CHARS);
    format!("{badge} {title}")
}

/// Parses raw width/height text inputs as signed 32-bit integers, rejecting blank or invalid text.
pub(crate) fn parse_settings_dimensions(width_text: &str, height_text: &str) -> Option<(i32, i32)> {
    let width = width_text.trim().parse::<i32>().ok()?;
    let height = height_text.trim().parse::<i32>().ok()?;
    Some((width, height))
}

/// Merges parsed settings form values with `base` and clamps via [`AppSettings::validated`].
pub(crate) fn build_validated_settings(
    base: &AppSettings,
    width_text: &str,
    height_text: &str,
    always_on_top: bool,
) -> Option<AppSettings> {
    let (width, height) = parse_settings_dimensions(width_text, height_text)?;
    let mut updated = base.clone();
    updated.default_width = width;
    updated.default_height = height;
    updated.default_always_on_top = always_on_top;
    Some(updated.validated())
}

fn centered_origin_on_primary(win_w: i32, win_h: i32) -> (i32, i32) {
    let Some(primary) = enumerate_monitor_work_areas().into_iter().next() else {
        return (100, 100);
    };
    let x = primary.left + (primary.width() - win_w).max(0) / 2;
    let y = primary.top + (primary.height() - win_h).max(0) / 2;
    (x, y)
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
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut c_void),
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

fn create_control(
    parent: HWND,
    hinstance: windows::Win32::Foundation::HINSTANCE,
    class: PCWSTR,
    text: PCWSTR,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
    id: usize,
) -> windows::core::Result<HWND> {
    // SAFETY: `parent` is a valid parent window, `class` and `text` are static NUL-terminated
    // UTF-16 literals, and `id` is a unique integer child control identifier.
    unsafe {
        CreateWindowExW(
            ex_style,
            class,
            text,
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            10,
            10,
            Some(parent),
            Some(HMENU(id as *mut c_void)),
            Some(hinstance),
            None,
        )
    }
}

fn create_child_controls(
    parent: HWND,
    hinstance: windows::Win32::Foundation::HINSTANCE,
) -> windows::core::Result<ManagerControls> {
    let lbl_search = create_control(
        parent,
        hinstance,
        w!("STATIC"),
        w!("Tìm kiếm:"),
        WINDOW_STYLE(0),
        WINDOW_EX_STYLE(0),
        ID_LBL_SEARCH,
    )?;
    let search_edit = create_control(
        parent,
        hinstance,
        w!("EDIT"),
        w!(""),
        WS_BORDER | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        WINDOW_EX_STYLE(0),
        ID_SEARCH_EDIT,
    )?;
    let btn_new = create_control(
        parent,
        hinstance,
        w!("BUTTON"),
        w!("Tạo ghi chú mới"),
        WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        WINDOW_EX_STYLE(0),
        ID_BTN_NEW,
    )?;
    let notes_list = create_control(
        parent,
        hinstance,
        w!("LISTBOX"),
        w!(""),
        WS_BORDER | WS_VSCROLL | WS_TABSTOP | WINDOW_STYLE(LBS_NOTIFY as u32),
        WINDOW_EX_STYLE(0),
        ID_NOTES_LIST,
    )?;
    let btn_open = create_control(
        parent,
        hinstance,
        w!("BUTTON"),
        w!("Mở / Đưa lên trước"),
        WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        WINDOW_EX_STYLE(0),
        ID_BTN_OPEN,
    )?;
    let btn_delete = create_control(
        parent,
        hinstance,
        w!("BUTTON"),
        w!("Xóa ghi chú"),
        WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        WINDOW_EX_STYLE(0),
        ID_BTN_DELETE,
    )?;
    let lbl_width = create_control(
        parent,
        hinstance,
        w!("STATIC"),
        w!("Chiều rộng mặc định (DIP):"),
        WINDOW_STYLE(0),
        WINDOW_EX_STYLE(0),
        ID_LBL_WIDTH,
    )?;
    let edit_width = create_control(
        parent,
        hinstance,
        w!("EDIT"),
        w!(""),
        WS_BORDER | WS_TABSTOP | WINDOW_STYLE((ES_NUMBER | ES_AUTOHSCROLL) as u32),
        WINDOW_EX_STYLE(0),
        ID_EDIT_WIDTH,
    )?;
    let lbl_height = create_control(
        parent,
        hinstance,
        w!("STATIC"),
        w!("Chiều cao mặc định (DIP):"),
        WINDOW_STYLE(0),
        WINDOW_EX_STYLE(0),
        ID_LBL_HEIGHT,
    )?;
    let edit_height = create_control(
        parent,
        hinstance,
        w!("EDIT"),
        w!(""),
        WS_BORDER | WS_TABSTOP | WINDOW_STYLE((ES_NUMBER | ES_AUTOHSCROLL) as u32),
        WINDOW_EX_STYLE(0),
        ID_EDIT_HEIGHT,
    )?;
    let chk_top = create_control(
        parent,
        hinstance,
        w!("BUTTON"),
        w!("Mặc định luôn nổi trên cùng cho ghi chú mới"),
        WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        WINDOW_EX_STYLE(0),
        ID_CHK_TOP,
    )?;
    let btn_save_settings = create_control(
        parent,
        hinstance,
        w!("BUTTON"),
        w!("Lưu cài đặt"),
        WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        WINDOW_EX_STYLE(0),
        ID_BTN_SAVE_SETTINGS,
    )?;
    let lbl_phase2 = create_control(
        parent,
        hinstance,
        w!("STATIC"),
        w!("Giai đoạn 2: Hình dáng giấy note, bảng màu pastel, độ trong suốt và checklist."),
        WINDOW_STYLE(0),
        WINDOW_EX_STYLE(0),
        ID_LBL_PHASE2,
    )?;
    // Create the groupbox after its interior controls (with `WS_CLIPSIBLINGS`) so it stays
    // behind them in classic Win32 Z-order and never occludes painting or clicks.
    let group_settings = create_control(
        parent,
        hinstance,
        w!("BUTTON"),
        w!("Cài đặt mặc định"),
        WS_CLIPSIBLINGS | WINDOW_STYLE(BS_GROUPBOX as u32),
        WINDOW_EX_STYLE(0),
        ID_GROUP_SETTINGS,
    )?;

    Ok(ManagerControls {
        lbl_search,
        search_edit,
        btn_new,
        notes_list,
        btn_open,
        btn_delete,
        group_settings,
        lbl_width,
        edit_width,
        lbl_height,
        edit_height,
        chk_top,
        btn_save_settings,
        lbl_phase2,
    })
}

fn window_state<'a>(hwnd: HWND) -> Option<&'a ManagerWindowState> {
    // SAFETY: `GWLP_USERDATA` is only ever set to a valid heap-allocated `ManagerWindowState`
    // in `WM_NCCREATE` and cleared to `0` in `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        None
    } else {
        // SAFETY: Non-zero `ptr` points to a live `ManagerWindowState` on the UI thread until
        // `WM_NCDESTROY`. Callers must not hold `RefCell` borrows across Win32 calls or event sinks.
        Some(unsafe { &*(ptr as *const ManagerWindowState) })
    }
}

fn apply_font_to_all_controls(hwnd: HWND, hfont: windows::Win32::Graphics::Gdi::HFONT) {
    let handles = window_state(hwnd).and_then(|state| {
        state
            .inner
            .borrow()
            .controls
            .as_ref()
            .map(ManagerControls::all_handles)
    });
    let Some(handles) = handles else {
        return;
    };
    for ctrl in handles {
        // SAFETY: `ctrl` is a valid child window and `hfont` is owned by `inner.ui_font`.
        unsafe {
            let _ = SendMessageW(
                ctrl,
                WM_SETFONT,
                Some(WPARAM(hfont.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }
}

fn move_ctrl(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    // SAFETY: `hwnd` is a valid child control owned by the manager window.
    unsafe {
        let _ = MoveWindow(hwnd, x, y, w.max(1), h.max(1), true);
    }
}

fn layout_controls(hwnd: HWND) {
    let mut client = RECT::default();
    // SAFETY: `hwnd` is valid and `client` is writable stack storage.
    if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
        return;
    }
    let cw = (client.right - client.left).max(0);
    let ch = (client.bottom - client.top).max(0);

    let snapshot = window_state(hwnd).and_then(|state| {
        let inner = state.inner.borrow();
        let c = inner.controls.as_ref()?;
        Some((inner.dpi, c.all_handles()))
    });
    let Some((dpi, h)) = snapshot else {
        return;
    };

    let [
        lbl_search,
        search_edit,
        btn_new,
        notes_list,
        btn_open,
        btn_delete,
        group_settings,
        lbl_width,
        edit_width,
        lbl_height,
        edit_height,
        chk_top,
        btn_save_settings,
        lbl_phase2,
    ] = h;

    let pad = scale_dip(12, dpi);
    let gap = scale_dip(8, dpi);
    let content_w = (cw - pad * 2).max(1);

    // Top row: search label + edit + new button.
    let top_h = scale_dip(28, dpi);
    let edit_h = scale_dip(24, dpi);
    let lbl_search_w = scale_dip(64, dpi);
    let btn_new_w = scale_dip(132, dpi);
    let search_x = pad + lbl_search_w + scale_dip(4, dpi);
    let btn_new_x = (cw - pad - btn_new_w).max(search_x + gap);
    let search_w = (btn_new_x - gap - search_x).max(40);

    move_ctrl(
        lbl_search,
        pad,
        pad + (top_h - scale_dip(18, dpi)) / 2,
        lbl_search_w,
        scale_dip(20, dpi),
    );
    move_ctrl(
        search_edit,
        search_x,
        pad + (top_h - edit_h) / 2,
        search_w,
        edit_h,
    );
    move_ctrl(btn_new, btn_new_x, pad, btn_new_w, top_h);

    // Settings groupbox anchored to bottom.
    let group_h = scale_dip(192, dpi);
    let group_y = (ch - pad - group_h).max(pad + top_h + gap);
    move_ctrl(group_settings, pad, group_y, content_w, group_h);

    let g_pad = scale_dip(12, dpi);
    let g_x = pad + g_pad;
    let g_w = (content_w - g_pad * 2).max(40);
    let row_h = scale_dip(24, dpi);
    let lbl_dim_w = scale_dip(178, dpi);
    let edit_dim_w = scale_dip(92, dpi);
    let edit_dim_x = g_x + lbl_dim_w + gap;

    let r1_y = group_y + scale_dip(24, dpi);
    move_ctrl(lbl_width, g_x, r1_y + scale_dip(3, dpi), lbl_dim_w, row_h);
    move_ctrl(edit_width, edit_dim_x, r1_y, edit_dim_w, row_h);

    let r2_y = r1_y + row_h + gap;
    move_ctrl(lbl_height, g_x, r2_y + scale_dip(3, dpi), lbl_dim_w, row_h);
    move_ctrl(edit_height, edit_dim_x, r2_y, edit_dim_w, row_h);

    let r3_y = r2_y + row_h + gap;
    move_ctrl(chk_top, g_x, r3_y, g_w, scale_dip(22, dpi));

    let r4_y = r3_y + scale_dip(28, dpi);
    move_ctrl(
        btn_save_settings,
        g_x,
        r4_y,
        scale_dip(124, dpi),
        scale_dip(28, dpi),
    );

    let r5_y = r4_y + scale_dip(34, dpi);
    move_ctrl(lbl_phase2, g_x, r5_y, g_w, scale_dip(34, dpi));

    // Action buttons row directly above the settings groupbox.
    let action_h = scale_dip(28, dpi);
    let action_y = (group_y - scale_dip(10, dpi) - action_h).max(pad + top_h + gap);
    let btn_open_w = scale_dip(148, dpi);
    let btn_del_w = scale_dip(112, dpi);
    move_ctrl(btn_open, pad, action_y, btn_open_w, action_h);
    move_ctrl(btn_delete, pad + btn_open_w + gap, action_y, btn_del_w, action_h);

    // Notes list fills the middle area.
    let list_y = pad + top_h + gap;
    let list_h = (action_y - gap - list_y).max(40);
    move_ctrl(notes_list, pad, list_y, content_w, list_h);
}

fn apply_settings_to_controls(hwnd: HWND, settings: &AppSettings) {
    let ctrls = window_state(hwnd).and_then(|state| {
        let inner = state.inner.borrow();
        let c = inner.controls.as_ref()?;
        Some((c.edit_width, c.edit_height, c.chk_top))
    });
    let Some((edit_width, edit_height, chk_top)) = ctrls else {
        return;
    };

    let width_wide = to_wide_null(&settings.default_width.to_string());
    let height_wide = to_wide_null(&settings.default_height.to_string());
    let check_state = if settings.default_always_on_top {
        BST_CHECKED_VAL
    } else {
        BST_UNCHECKED_VAL
    };

    // SAFETY: Control handles are valid children of `hwnd`; UTF-16 buffers stay alive for calls.
    unsafe {
        let _ = SetWindowTextW(edit_width, PCWSTR(width_wide.as_ptr()));
        let _ = SetWindowTextW(edit_height, PCWSTR(height_wide.as_ptr()));
        let _ = SendMessageW(
            chk_top,
            BM_SETCHECK,
            Some(WPARAM(check_state)),
            Some(LPARAM(0)),
        );
    }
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

fn selected_note_info(hwnd: HWND) -> Option<(NoteId, String)> {
    let list_hwnd = window_state(hwnd)?.inner.borrow().controls.as_ref()?.notes_list;
    // SAFETY: `list_hwnd` is a valid child `LISTBOX`.
    let idx = unsafe { SendMessageW(list_hwnd, LB_GETCURSEL, None, None) }.0;
    if idx < 0 {
        return None;
    }
    let state = window_state(hwnd)?;
    let inner = state.inner.borrow();
    let i = idx as usize;
    let id = inner.note_ids.get(i)?.clone();
    let title = inner
        .note_titles
        .get(i)
        .cloned()
        .unwrap_or_else(|| id.clone());
    Some((id, title))
}

fn emit_event(hwnd: HWND, event: ManagerUiEvent) {
    let sink = window_state(hwnd).map(|state| state.event_sink.clone());
    if let Some(sink) = sink {
        sink(event);
    }
}

fn handle_delete_click(hwnd: HWND) {
    let Some((note_id, title)) = selected_note_info(hwnd) else {
        return;
    };
    let prompt = format!("Bạn có chắc chắn muốn xóa vĩnh viễn ghi chú \"{title}\"?");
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

fn handle_save_settings_click(hwnd: HWND) {
    let snapshot = window_state(hwnd).and_then(|state| {
        let inner = state.inner.borrow();
        let c = inner.controls.as_ref()?;
        Some((
            c.edit_width,
            c.edit_height,
            c.chk_top,
            inner.settings.clone(),
        ))
    });
    let Some((edit_width, edit_height, chk_top, base_settings)) = snapshot else {
        return;
    };

    let width_text = read_window_text(edit_width);
    let height_text = read_window_text(edit_height);
    // SAFETY: `chk_top` is a valid child checkbox control.
    let checked = unsafe { SendMessageW(chk_top, BM_GETCHECK, None, None) }.0 as usize
        == BST_CHECKED_VAL;

    let Some(validated) = build_validated_settings(&base_settings, &width_text, &height_text, checked)
    else {
        let msg = to_wide_null("Chiều rộng và chiều cao mặc định phải là số nguyên hợp lệ.");
        // SAFETY: `hwnd` is valid and no `RefCell` borrow is held across `MessageBoxW`.
        unsafe {
            let _ = MessageBoxW(
                Some(hwnd),
                PCWSTR(msg.as_ptr()),
                w!("Cài đặt không hợp lệ"),
                MB_OK | MB_ICONWARNING,
            );
        }
        return;
    };

    if let Some(state) = window_state(hwnd) {
        state.inner.borrow_mut().settings = validated.clone();
    }
    apply_settings_to_controls(hwnd, &validated);
    emit_event(hwnd, ManagerUiEvent::SaveSettings(validated));
}

fn loword(value: usize) -> u16 {
    (value & 0xFFFF) as u16
}

fn hiword(value: usize) -> u16 {
    ((value >> 16) & 0xFFFF) as u16
}

/// Window procedure for the Manager & Settings window.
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
                // SAFETY: `ptr` was allocated with `Box::into_raw` in `ManagerWindow::create`
                // and child controls are already destroyed before `WM_NCDESTROY`.
                unsafe {
                    drop(Box::from_raw(ptr as *mut ManagerWindowState));
                }
            }
            // SAFETY: Delegate final teardown to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_CLOSE => {
            // Closing the manager hides it rather than destroying it or exiting RiNotes.
            // SAFETY: `hwnd` is valid.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi_ptr = lparam.0 as *mut MINMAXINFO;
            if !mmi_ptr.is_null() {
                let dpi = window_state(hwnd).map_or(96, |s| s.inner.borrow().dpi);
                // SAFETY: Win32 provides a writable `MINMAXINFO` pointer for this message.
                let mmi = unsafe { &mut *mmi_ptr };
                mmi.ptMinTrackSize.x = scale_dip(MIN_WIDTH_DIP, dpi);
                mmi.ptMinTrackSize.y = scale_dip(MIN_HEIGHT_DIP, dpi);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            layout_controls(hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = match hiword(wparam.0) as u32 {
                0 => 96,
                d => d,
            };
            let new_font = create_ui_font(new_dpi, UI_FONT_PT, false);
            let updated = window_state(hwnd).map(|state| {
                let mut inner = state.inner.borrow_mut();
                inner.dpi = new_dpi;
                let hfont = new_font.0;
                // Hold the old font alive until after `WM_SETFONT` replaces it on every child.
                let old_font = std::mem::replace(&mut inner.ui_font, new_font);
                (hfont, old_font)
            });
            if let Some((hfont, _old_font)) = updated {
                apply_font_to_all_controls(hwnd, hfont);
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
                layout_controls(hwnd);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = HDC(wparam.0 as *mut c_void);
            let ctrl = HWND(lparam.0 as *mut c_void);
            let is_phase2_hint = window_state(hwnd).is_some_and(|state| {
                state
                    .inner
                    .borrow()
                    .controls
                    .as_ref()
                    .is_some_and(|c| c.lbl_phase2 == ctrl)
            });
            // SAFETY: `hdc` is a valid control DC provided by Win32; `GetSysColorBrush` returns
            // a permanent system brush that must not be deleted.
            unsafe {
                let bg = GetSysColor(COLOR_WINDOW);
                let fg = if is_phase2_hint {
                    GetSysColor(COLOR_GRAYTEXT)
                } else {
                    GetSysColor(COLOR_WINDOWTEXT)
                };
                let _ = SetBkColor(hdc, COLORREF(bg));
                let _ = SetBkMode(hdc, OPAQUE);
                let _ = SetTextColor(hdc, COLORREF(fg));
                LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
            }
        }
        WM_CTLCOLORBTN => {
            // SAFETY: `GetSysColorBrush` returns a permanent system brush that must not be deleted.
            LRESULT(unsafe { GetSysColorBrush(COLOR_WINDOW) }.0 as isize)
        }
        WM_COMMAND => {
            let id = loword(wparam.0) as usize;
            let notif = hiword(wparam.0) as u32;
            match (id, notif) {
                (ID_SEARCH_EDIT, EN_CHANGE) => {
                    let should_emit = window_state(hwnd).and_then(|state| {
                        let inner = state.inner.borrow();
                        if inner.suppress_change {
                            None
                        } else {
                            inner.controls.as_ref().map(|c| c.search_edit)
                        }
                    });
                    if let Some(search_hwnd) = should_emit {
                        let query = read_window_text(search_hwnd);
                        emit_event(hwnd, ManagerUiEvent::SearchChanged(query));
                    }
                }
                (ID_BTN_NEW, BN_CLICKED) => {
                    emit_event(hwnd, ManagerUiEvent::NewNote);
                }
                (ID_NOTES_LIST, LBN_DBLCLK) | (ID_BTN_OPEN, BN_CLICKED) => {
                    if let Some((note_id, _)) = selected_note_info(hwnd) {
                        emit_event(hwnd, ManagerUiEvent::OpenNote(note_id));
                    }
                }
                (ID_BTN_DELETE, BN_CLICKED) => {
                    handle_delete_click(hwnd);
                }
                (ID_BTN_SAVE_SETTINGS, BN_CLICKED) => {
                    handle_save_settings_click(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        // SAFETY: Forward all other messages to default Win32 handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use rinotes_core::model::{NoteKind, NoteRect, NoteStyle};
    use rinotes_core::settings::{MAX_NOTE_HEIGHT, MAX_NOTE_WIDTH, MIN_NOTE_HEIGHT, MIN_NOTE_WIDTH};

    use super::*;

    fn sample_note(content: &str, visibility: Visibility) -> Note {
        Note {
            id: "id-1".to_string(),
            content: content.to_string(),
            created_at: 1,
            updated_at: 2,
            rect: NoteRect {
                x: 0,
                y: 0,
                width: 280,
                height: 260,
            },
            visibility,
            was_rolled_up: visibility == Visibility::RolledUp,
            always_on_top: true,
            style: NoteStyle::default(),
            kind: NoteKind::PlainText,
            checklist: Vec::new(),
        }
    }

    #[test]
    fn format_note_row_uses_vietnamese_status_badges() {
        assert_eq!(
            format_note_row(&sample_note("Mua cà phê", Visibility::Expanded)),
            "[Mở] Mua cà phê"
        );
        assert_eq!(
            format_note_row(&sample_note("Việc cần làm", Visibility::RolledUp)),
            "[Cuộn] Việc cần làm"
        );
        assert_eq!(
            format_note_row(&sample_note("   \n  ", Visibility::Hidden)),
            "[Ẩn] Untitled Note"
        );
    }

    #[test]
    fn parse_settings_dimensions_rejects_blank_and_non_numeric_and_clamps_valid_range() {
        assert_eq!(parse_settings_dimensions("", "260"), None);
        assert_eq!(parse_settings_dimensions("280", ""), None);
        assert_eq!(parse_settings_dimensions("abc", "260"), None);
        assert_eq!(parse_settings_dimensions("280", "12.5"), None);
        assert_eq!(parse_settings_dimensions("99999999999999", "260"), None);

        assert_eq!(parse_settings_dimensions(" 320 ", " 240 "), Some((320, 240)));
        assert_eq!(parse_settings_dimensions("99999", "10"), Some((99999, 10)));

        let base = AppSettings {
            default_style: NoteStyle {
                theme: "mint".to_string(),
                opacity: 200,
                ..Default::default()
            },
            ..Default::default()
        };
        let clamped = build_validated_settings(&base, "99999", "10", false)
            .expect("numeric out-of-range values should parse and clamp");
        assert_eq!(clamped.default_width, MAX_NOTE_WIDTH);
        assert_eq!(clamped.default_height, MIN_NOTE_HEIGHT);
        assert!(!clamped.default_always_on_top);
        assert_eq!(clamped.default_style.theme, "mint");
        assert_eq!(clamped.default_style.opacity, 200);

        let clamped_other = build_validated_settings(&base, "-20", "99999", true)
            .expect("negative and huge values should clamp");
        assert_eq!(clamped_other.default_width, MIN_NOTE_WIDTH);
        assert_eq!(clamped_other.default_height, MAX_NOTE_HEIGHT);
        assert!(clamped_other.default_always_on_top);
    }
}
