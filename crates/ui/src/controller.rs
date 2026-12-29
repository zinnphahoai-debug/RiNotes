use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rinotes_core::autohide::{
    AUTO_REVEAL_DELAY_MS, AutoHideTracker, DockRevealTracker, is_note_area_clear,
};
use rinotes_core::debounce::{DEFAULT_SAVE_DELAY_MS, SaveDebouncer};
use rinotes_core::geometry::{
    BUBBLE_SIZE_DIP, CASCADE_STEP_DIP, DEFAULT_SCREEN_MARGIN_DIP, MonitorRect,
    ROLLED_UP_HEIGHT_DIP, clamp_rect_to_monitors,
};
use rinotes_core::model::{Note, NoteId, NoteRect, NotesFile, Visibility};
use rinotes_core::settings::AppSettings;
use rinotes_core::store::NoteCollection;
use rinotes_platform::monitors::{enumerate_blocking_window_rects, enumerate_monitor_work_areas};
use rinotes_platform::startup::set_launch_on_startup;
use rinotes_platform::storage::{DataStore, LoadOutcome};
use rinotes_platform::tray::{TrayIcon, TrayMenuCommand};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, IsWindow, KillTimer, MB_ICONWARNING, MB_OK,
    MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, SetTimer, SetWindowLongPtrW,
    TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_LBUTTONUP,
    WM_NCCREATE, WM_NCDESTROY, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::dock_win::{DockEventSink, DockUiEvent, DockWindow};
use crate::mgr_win::{ManagerEventSink, ManagerUiEvent, ManagerWindow};
use crate::note_win::{NoteEventSink, NoteUiEvent, NoteWindow};
use crate::theme::scale_dip;
use crate::to_wide_null;

const TRAY_OWNER_CLASS: PCWSTR = w!("RiNotesTrayOwner");
const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_SHOW_WARNINGS: u32 = WM_APP + 2;
const SAVE_TIMER_ID: usize = 1;
const SAVE_TIMER_INTERVAL_MS: u32 = 100;
const AUTO_HIDE_CHECK_INTERVAL_MS: u64 = 1000;
const AUTO_REVEAL_CHECK_INTERVAL_MS: u64 = 300;

static OWNER_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

#[derive(Debug, Clone)]
enum AppEvent {
    Note(NoteUiEvent),
    Dock(DockUiEvent),
    Manager(ManagerUiEvent),
    TrayLeftClick,
    TrayContextMenu,
    TimerTick,
    DisplayChanged,
    Wakeup,
    ShowWarnings,
}

struct ControllerState {
    store: DataStore,
    settings: AppSettings,
    collection: NoteCollection,
    debouncer: SaveDebouncer,
    auto_hide: AutoHideTracker,
    reveal_tracker: DockRevealTracker,
    last_autohide_check_ms: u64,
    last_reveal_check_ms: u64,
    monitors: Vec<MonitorRect>,
    note_windows: HashMap<NoteId, NoteWindow>,
    dock: Option<DockWindow>,
    manager: Option<ManagerWindow>,
    tray: Option<TrayIcon>,
    owner_hwnd: HWND,
    started_at: Instant,
    id_seq: u64,
    search_query: String,
    deferred_warnings: Vec<String>,
}

struct Dispatcher {
    state: RefCell<ControllerState>,
    queue: RefCell<VecDeque<AppEvent>>,
    draining: Cell<bool>,
    quitting: Cell<bool>,
}

struct DrainGuard<'a>(&'a Cell<bool>);

impl Drop for DrainGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

struct OwnerWindowState {
    dispatcher: Weak<Dispatcher>,
    wakeup_msg: u32,
}

struct CreateParams {
    state: *mut OwnerWindowState,
    attached: bool,
}

/// Coordinates floating notes, Manager & Settings window, system tray icon, monitors, and storage.
pub struct AppController {
    dispatcher: Rc<Dispatcher>,
}

impl AppController {
    /// Initializes storage, tray icon, manager window, and restores or creates sticky notes.
    pub fn start(store: DataStore, wakeup_msg: u32) -> windows::core::Result<Self> {
        ensure_owner_class_registered()?;

        let mut deferred_warnings = Vec::new();
        let settings = match store.load_settings() {
            Ok(LoadOutcome::Loaded(s)) => s.validated(),
            Ok(LoadOutcome::Missing) => AppSettings::default(),
            Ok(LoadOutcome::RecoveredCorrupt { backup_path }) => {
                deferred_warnings.push(format!(
                    "Tệp settings.json bị lỗi và đã được sao lưu tại:\n{}\n\nRiNotes đã khôi phục cài đặt mặc định.",
                    backup_path.display()
                ));
                AppSettings::default()
            }
            Err(err) => {
                deferred_warnings.push(format!(
                    "Không thể đọc settings.json ({err}). RiNotes tạm dùng cài đặt mặc định."
                ));
                AppSettings::default()
            }
        };

        let collection = match store.load_notes() {
            Ok(LoadOutcome::Loaded(file)) => NoteCollection::from_file(file),
            Ok(LoadOutcome::Missing) => NoteCollection::default(),
            Ok(LoadOutcome::RecoveredCorrupt { backup_path }) => {
                deferred_warnings.push(format!(
                    "Tệp notes.json bị lỗi và đã được sao lưu tại:\n{}\n\nRiNotes đã khởi tạo danh sách ghi chú mới.",
                    backup_path.display()
                ));
                NoteCollection::default()
            }
            Err(err) => {
                return Err(windows::core::Error::new(
                    E_FAIL,
                    format!("Không thể đọc notes.json: {err}"),
                ));
            }
        };

        if let Err(err) = set_launch_on_startup(settings.launch_on_startup) {
            deferred_warnings.push(format!(
                "Không thể cập nhật thiết lập khởi động cùng Windows ({err})."
            ));
        }

        let monitors = enumerate_monitor_work_areas();
        let primary_monitor = primary_monitor_or_fallback(&monitors);
        let dispatcher = Rc::new(Dispatcher {
            state: RefCell::new(ControllerState {
                store,
                settings: settings.clone(),
                collection,
                debouncer: SaveDebouncer::new(DEFAULT_SAVE_DELAY_MS),
                auto_hide: AutoHideTracker::default(),
                reveal_tracker: DockRevealTracker::default(),
                last_autohide_check_ms: 0,
                last_reveal_check_ms: 0,
                monitors,
                note_windows: HashMap::new(),
                dock: None,
                manager: None,
                tray: None,
                owner_hwnd: HWND::default(),
                started_at: Instant::now(),
                id_seq: 0,
                search_query: String::new(),
                deferred_warnings,
            }),
            queue: RefCell::new(VecDeque::new()),
            draining: Cell::new(false),
            quitting: Cell::new(false),
        });

        let owner_hwnd = create_owner_window(&dispatcher, wakeup_msg)?;
        dispatcher.state.borrow_mut().owner_hwnd = owner_hwnd;

        // SAFETY: `owner_hwnd` is a valid hidden window owned by this controller; timer fires
        // every 100 ms to flush debounced edits without busy-waiting.
        let timer_ok = unsafe { SetTimer(Some(owner_hwnd), SAVE_TIMER_ID, SAVE_TIMER_INTERVAL_MS, None) };
        if timer_ok == 0 {
            let err = windows::core::Error::from_thread();
            // SAFETY: Destroying `owner_hwnd` triggers `WM_NCDESTROY`, freeing `OwnerWindowState`.
            unsafe {
                let _ = DestroyWindow(owner_hwnd);
            }
            return Err(err);
        }

        let controller = Self { dispatcher };

        let tray = TrayIcon::new(owner_hwnd, WM_APP_TRAY, "RiNotes — Ghi chú nổi")?;
        controller.dispatcher.state.borrow_mut().tray = Some(tray);

        let dock_sink = make_dock_sink(&controller.dispatcher);
        let dock = DockWindow::create(primary_monitor, dock_sink)?;
        controller.dispatcher.state.borrow_mut().dock = Some(dock);

        let manager_sink = make_manager_sink(&controller.dispatcher);
        let data_dir = controller
            .dispatcher
            .state
            .borrow()
            .store
            .dir()
            .display()
            .to_string();
        let manager = ManagerWindow::create(&settings, data_dir, manager_sink)?;
        controller.dispatcher.state.borrow_mut().manager = Some(manager);

        let is_first_launch = controller.dispatcher.state.borrow().collection.all().is_empty();
        if is_first_launch {
            create_and_show_note(&controller.dispatcher, None);
        } else {
            restore_existing_notes(&controller.dispatcher);
        }

        {
            let mut state = controller.dispatcher.state.borrow_mut();
            let now = monotonic_ms(&state);
            let visible_ids: Vec<NoteId> = state
                .collection
                .all()
                .iter()
                .filter(|n| matches!(n.visibility, Visibility::Expanded | Visibility::RolledUp))
                .map(|n| n.id.clone())
                .collect();
            for id in visible_ids {
                state.auto_hide.touch(&id, now);
            }
            state.last_autohide_check_ms = now;
            state.last_reveal_check_ms = now;
        }

        sync_dock_badge(&controller.dispatcher);
        refresh_manager_list(&controller.dispatcher);

        let has_warnings = !controller
            .dispatcher
            .state
            .borrow()
            .deferred_warnings
            .is_empty();
        if has_warnings {
            // SAFETY: Posts a deferred warning message so `start` returns without blocking before
            // the message loop starts.
            unsafe {
                let _ = PostMessageW(Some(owner_hwnd), WM_APP_SHOW_WARNINGS, WPARAM(0), LPARAM(0));
            }
        }

        Ok(controller)
    }

    /// Runs the main Win32 message loop until `WM_QUIT`, flushing pending saves before exit.
    pub fn run_message_loop(&self) -> i32 {
        let mut msg = MSG::default();
        let exit_code = loop {
            // SAFETY: `msg` is valid writable stack storage; `None` retrieves messages for all
            // windows belonging to the current UI thread.
            let status = unsafe { GetMessageW(&mut msg, None, 0, 0) };
            if status.0 <= 0 {
                if status.0 == 0 {
                    break msg.wParam.0 as i32;
                } else {
                    break 1;
                }
            }
            // SAFETY: Standard Win32 translation/dispatch for a message retrieved by `GetMessageW`.
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        };

        if !self.dispatcher.quitting.get() {
            flush_pending_saves_inner(&self.dispatcher, false);
        }
        exit_code
    }

    /// Synchronously persists `notes.json` if there are unsaved debounced changes.
    pub fn flush_pending_saves(&self) {
        flush_pending_saves_inner(&self.dispatcher, false);
    }
}

impl Drop for AppController {
    fn drop(&mut self) {
        // Best-effort silent flush only: never open a modal `MessageBoxW` inside `Drop`.
        flush_pending_saves_inner(&self.dispatcher, true);

        let (owner_hwnd, tray, dock, manager, note_windows) = {
            let mut state = self.dispatcher.state.borrow_mut();
            (
                std::mem::take(&mut state.owner_hwnd),
                state.tray.take(),
                state.dock.take(),
                state.manager.take(),
                std::mem::take(&mut state.note_windows),
            )
        };

        if !owner_hwnd.0.is_null() {
            // SAFETY: Checking `IsWindow` before `KillTimer` ensures the handle is still live.
            unsafe {
                if IsWindow(Some(owner_hwnd)).as_bool() {
                    let _ = KillTimer(Some(owner_hwnd), SAVE_TIMER_ID);
                }
            }
        }

        // Remove tray icon and child windows before destroying the owner HWND.
        drop(tray);
        drop(dock);
        drop(note_windows);
        drop(manager);

        if !owner_hwnd.0.is_null() {
            // SAFETY: Destroying `owner_hwnd` runs `WM_NCDESTROY`, which frees `OwnerWindowState`.
            unsafe {
                if IsWindow(Some(owner_hwnd)).as_bool() {
                    let _ = DestroyWindow(owner_hwnd);
                }
            }
        }
    }
}

/// Formats a unique note ID combining a Unix millisecond timestamp and monotonic sequence counter.
pub(crate) fn format_note_id(now_ms: u128, seq: u64) -> NoteId {
    format!("{now_ms:x}-{seq:x}")
}

/// Returns the primary monitor work area, or a safe `1280 × 720` fallback when none are reported.
pub(crate) fn primary_monitor_or_fallback(monitors: &[MonitorRect]) -> MonitorRect {
    monitors.first().copied().unwrap_or(MonitorRect {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 720,
    })
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn now_unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn monotonic_ms(state: &ControllerState) -> u64 {
    state.started_at.elapsed().as_millis() as u64
}

fn next_note_id(state: &mut ControllerState) -> NoteId {
    state.id_seq = state.id_seq.wrapping_add(1);
    format_note_id(now_unix_millis(), state.id_seq)
}

fn make_note_sink(dispatcher: &Rc<Dispatcher>) -> NoteEventSink {
    let weak = Rc::downgrade(dispatcher);
    Rc::new(move |event| {
        if let Some(d) = weak.upgrade() {
            post_event(&d, AppEvent::Note(event));
        }
    })
}

fn make_dock_sink(dispatcher: &Rc<Dispatcher>) -> DockEventSink {
    let weak = Rc::downgrade(dispatcher);
    Rc::new(move |event| {
        if let Some(d) = weak.upgrade() {
            post_event(&d, AppEvent::Dock(event));
        }
    })
}

fn make_manager_sink(dispatcher: &Rc<Dispatcher>) -> ManagerEventSink {
    let weak = Rc::downgrade(dispatcher);
    Rc::new(move |event| {
        if let Some(d) = weak.upgrade() {
            post_event(&d, AppEvent::Manager(event));
        }
    })
}

fn post_event(dispatcher: &Rc<Dispatcher>, event: AppEvent) {
    if dispatcher.quitting.get() {
        return;
    }
    dispatcher.queue.borrow_mut().push_back(event);
    if dispatcher.draining.get() {
        return;
    }

    dispatcher.draining.set(true);
    let _guard = DrainGuard(&dispatcher.draining);

    loop {
        if dispatcher.quitting.get() {
            break;
        }
        let next = dispatcher.queue.borrow_mut().pop_front();
        let Some(event) = next else {
            break;
        };
        handle_event(dispatcher, event);
    }
}

fn handle_event(dispatcher: &Rc<Dispatcher>, event: AppEvent) {
    match event {
        AppEvent::Note(note_event) => handle_note_event(dispatcher, note_event),
        AppEvent::Dock(dock_event) => handle_dock_event(dispatcher, dock_event),
        AppEvent::Manager(mgr_event) => handle_manager_event(dispatcher, mgr_event),
        AppEvent::TrayLeftClick => handle_tray_left_click(dispatcher),
        AppEvent::TrayContextMenu => handle_tray_context_menu(dispatcher),
        AppEvent::TimerTick => handle_timer_tick(dispatcher),
        AppEvent::DisplayChanged => handle_display_changed(dispatcher),
        AppEvent::Wakeup => show_manager_and_refresh(dispatcher),
        AppEvent::ShowWarnings => show_deferred_warnings(dispatcher),
    }
}

/// Returns active visible note IDs (expanded or rolled up, excluding bubbles and hidden notes)
/// whose idle time meets the auto-hide timeout.
pub(crate) fn collect_expired_visible_ids(
    collection: &NoteCollection,
    tracker: &AutoHideTracker,
    now_ms: u64,
    settings: &AppSettings,
) -> Vec<NoteId> {
    let visible_ids: Vec<NoteId> = collection
        .all()
        .iter()
        .filter(|n| matches!(n.visibility, Visibility::Expanded | Visibility::RolledUp))
        .map(|n| n.id.clone())
        .collect();
    tracker.collect_expired(
        &visible_ids,
        now_ms,
        settings.auto_hide_enabled,
        settings.auto_hide_minutes,
    )
}

fn touch_auto_hide_if_visible(state: &mut ControllerState, id: &str, now_ms: u64) {
    if state.collection.get(id).is_some_and(|n| {
        matches!(n.visibility, Visibility::Expanded | Visibility::RolledUp)
    }) {
        state.auto_hide.touch(id, now_ms);
    }
}

fn toggle_roll_up_note(dispatcher: &Rc<Dispatcher>, id: NoteId) {
    flush_pending_saves_inner(dispatcher, false);
    let transition = {
        let mut state = dispatcher.state.borrow_mut();
        let Some(next) = state.collection.toggle_roll_up(&id) else {
            return;
        };
        let Some(rect) = state.collection.get(&id).map(|n| n.rect) else {
            return;
        };
        let target_rect = if next == Visibility::Expanded {
            let clamped = clamp_rect_to_monitors(rect, &state.monitors);
            state.collection.update_rect(&id, clamped);
            clamped
        } else {
            rect
        };
        if next != Visibility::Hidden {
            let now = monotonic_ms(&state);
            state.auto_hide.touch(&id, now);
        }
        state.reveal_tracker.remove(&id);
        Some((next, target_rect))
    };
    if let Some((next, target_rect)) = transition {
        save_notes_now(dispatcher);
        {
            let state = dispatcher.state.borrow();
            if let Some(win) = state.note_windows.get(&id) {
                win.set_visibility(next, target_rect);
            }
        }
        sync_dock_badge(dispatcher);
    }
    if is_manager_visible(dispatcher) {
        refresh_manager_list(dispatcher);
    }
}

fn hide_single_note(dispatcher: &Rc<Dispatcher>, id: NoteId, always_refresh: bool) {
    flush_pending_saves_inner(dispatcher, false);
    let hid = {
        let mut state = dispatcher.state.borrow_mut();
        let hid = state.collection.hide_note(&id);
        state.auto_hide.remove(&id);
        state.reveal_tracker.remove(&id);
        hid
    };
    if hid {
        // Keep the HWND alive and simply hide it so we never self-destroy while this
        // note's `WM_LBUTTONUP` or `TrackPopupMenu` handler is still on the call stack.
        {
            let state = dispatcher.state.borrow();
            if let Some(win) = state.note_windows.get(&id) {
                win.hide();
            }
        }
        save_notes_now(dispatcher);
        sync_dock_badge(dispatcher);
        if always_refresh || is_manager_visible(dispatcher) {
            refresh_manager_list(dispatcher);
        }
    }
}

fn handle_note_event(dispatcher: &Rc<Dispatcher>, event: NoteUiEvent) {
    match event {
        NoteUiEvent::ContentChanged { id, content } => {
            let changed = {
                let mut state = dispatcher.state.borrow_mut();
                let now = monotonic_ms(&state);
                touch_auto_hide_if_visible(&mut state, &id, now);
                let updated = state
                    .collection
                    .update_content(&id, content, now_unix_secs());
                if updated {
                    state.debouncer.mark_dirty(now);
                }
                updated
            };
            if changed && is_manager_visible(dispatcher) {
                refresh_manager_list(dispatcher);
            }
        }
        NoteUiEvent::RectChanged { id, rect } => {
            let mut state = dispatcher.state.borrow_mut();
            let now = monotonic_ms(&state);
            if state.collection.update_rect(&id, rect) {
                touch_auto_hide_if_visible(&mut state, &id, now);
                state.debouncer.mark_dirty(now);
            }
        }
        NoteUiEvent::Activity { id } => {
            let mut state = dispatcher.state.borrow_mut();
            let now = monotonic_ms(&state);
            touch_auto_hide_if_visible(&mut state, &id, now);
        }
        NoteUiEvent::FocusLost { id: _ } => {
            flush_pending_saves_inner(dispatcher, false);
        }
        NoteUiEvent::ToggleRollUp { id } => {
            toggle_roll_up_note(dispatcher, id);
        }
        NoteUiEvent::ExpandFromBubble { id } => {
            flush_pending_saves_inner(dispatcher, false);
            let target = {
                let mut state = dispatcher.state.borrow_mut();
                if !state.collection.expand_from_bubble(&id) {
                    return;
                }
                let Some(rect) = state.collection.get(&id).map(|n| n.rect) else {
                    return;
                };
                let clamped = clamp_rect_to_monitors(rect, &state.monitors);
                state.collection.update_rect(&id, clamped);
                let now = monotonic_ms(&state);
                state.auto_hide.touch(&id, now);
                state.reveal_tracker.remove(&id);
                let note_snapshot = state.collection.get(&id).cloned();
                note_snapshot.map(|n| (n, clamped))
            };
            if let Some((note_snapshot, clamped)) = target {
                save_notes_now(dispatcher);
                open_or_focus_note_window(dispatcher, &note_snapshot, clamped, true);
                sync_dock_badge(dispatcher);
                if is_manager_visible(dispatcher) {
                    refresh_manager_list(dispatcher);
                }
            }
        }
        NoteUiEvent::HideRequested { id } => {
            hide_single_note(dispatcher, id, false);
        }
        NoteUiEvent::NewNoteFrom { id } => {
            flush_pending_saves_inner(dispatcher, false);
            let anchor = {
                let state = dispatcher.state.borrow();
                state
                    .collection
                    .get(&id)
                    .map(|n| n.rect)
                    .or_else(|| last_visible_note_rect(&state))
            };
            create_and_show_note(dispatcher, anchor);
        }
        NoteUiEvent::OpenManager => {
            show_manager_and_refresh(dispatcher);
        }
    }
}

fn handle_manager_event(dispatcher: &Rc<Dispatcher>, event: ManagerUiEvent) {
    match event {
        ManagerUiEvent::SearchChanged(query) => {
            dispatcher.state.borrow_mut().search_query = query;
            refresh_manager_list(dispatcher);
        }
        ManagerUiEvent::NewNote => {
            flush_pending_saves_inner(dispatcher, false);
            let anchor = {
                let state = dispatcher.state.borrow();
                last_visible_note_rect(&state)
            };
            create_and_show_note(dispatcher, anchor);
        }
        ManagerUiEvent::RollUpNote(id) => {
            toggle_roll_up_note(dispatcher, id);
        }
        ManagerUiEvent::OpenNote(id) => {
            flush_pending_saves_inner(dispatcher, false);
            let target = {
                let mut state = dispatcher.state.borrow_mut();
                if state.collection.show_note_from_manager(&id).is_none() {
                    return;
                }
                let Some(note) = state.collection.get(&id) else {
                    return;
                };
                let clamped = clamp_rect_to_monitors(note.rect, &state.monitors);
                state.collection.update_rect(&id, clamped);
                let now = monotonic_ms(&state);
                state.auto_hide.touch(&id, now);
                state.reveal_tracker.remove(&id);
                let Some(note_snapshot) = state.collection.get(&id).cloned() else {
                    return;
                };
                Some((note_snapshot, clamped))
            };
            if let Some((note_snapshot, clamped)) = target {
                save_notes_now(dispatcher);
                open_or_focus_note_window(dispatcher, &note_snapshot, clamped, true);
                sync_dock_badge(dispatcher);
                refresh_manager_list(dispatcher);
            }
        }
        ManagerUiEvent::HideNote(id) => {
            hide_single_note(dispatcher, id, true);
        }
        ManagerUiEvent::SetNoteTheme(id, theme) => {
            flush_pending_saves_inner(dispatcher, false);
            let updated = {
                let mut state = dispatcher.state.borrow_mut();
                let updated = state
                    .collection
                    .update_theme(&id, theme.clone(), now_unix_secs());
                if updated {
                    let now = monotonic_ms(&state);
                    touch_auto_hide_if_visible(&mut state, &id, now);
                }
                updated
            };
            if updated {
                {
                    let state = dispatcher.state.borrow();
                    if let Some(win) = state.note_windows.get(&id) {
                        win.set_theme(&theme);
                    }
                }
                save_notes_now(dispatcher);
                refresh_manager_list(dispatcher);
            }
        }
        ManagerUiEvent::ShowAll => show_all_notes(dispatcher),
        ManagerUiEvent::HideAll => hide_all_notes(dispatcher),
        ManagerUiEvent::DeleteNote(id) => {
            flush_pending_saves_inner(dispatcher, false);
            let (deleted, removed_win) = {
                let mut state = dispatcher.state.borrow_mut();
                let deleted = state.collection.delete_note(&id);
                state.auto_hide.remove(&id);
                state.reveal_tracker.remove(&id);
                let removed = state.note_windows.remove(&id);
                (deleted, removed)
            };
            // Drop `NoteWindow` outside `RefCell` borrow so `WM_NCDESTROY` runs cleanly.
            drop(removed_win);
            if deleted {
                save_notes_now(dispatcher);
                sync_dock_badge(dispatcher);
            }
            refresh_manager_list(dispatcher);
        }
        ManagerUiEvent::SaveSettings(new_settings) => {
            flush_pending_saves_inner(dispatcher, false);
            let validated = new_settings.validated();
            let prev_settings = dispatcher.state.borrow().settings.clone();
            let save_err = dispatcher.state.borrow().store.save_settings(&validated).err();
            let startup_err = if save_err.is_none()
                && prev_settings.launch_on_startup != validated.launch_on_startup
            {
                set_launch_on_startup(validated.launch_on_startup).err()
            } else {
                None
            };

            let synced_settings = if save_err.is_none() {
                let mut state = dispatcher.state.borrow_mut();
                state.settings = validated.clone();
                let reset_clock = (!prev_settings.auto_hide_enabled && validated.auto_hide_enabled)
                    || prev_settings.auto_hide_minutes != validated.auto_hide_minutes;
                if reset_clock {
                    let now = monotonic_ms(&state);
                    let visible_ids: Vec<NoteId> = state
                        .collection
                        .all()
                        .iter()
                        .filter(|n| {
                            matches!(n.visibility, Visibility::Expanded | Visibility::RolledUp)
                        })
                        .map(|n| n.id.clone())
                        .collect();
                    state
                        .auto_hide
                        .reset_all(visible_ids.iter().map(String::as_str), now);
                }
                validated
            } else {
                prev_settings
            };

            {
                let state = dispatcher.state.borrow();
                if let Some(manager) = &state.manager {
                    manager.sync_settings(&synced_settings);
                    if save_err.is_none() && startup_err.is_none() {
                        manager.notify_settings_saved();
                    } else {
                        manager.clear_saved_badge();
                    }
                }
            }

            if let Some(err) = save_err {
                show_warning_box(
                    warning_parent(dispatcher),
                    &format!("Không thể lưu cài đặt vào settings.json: {err}"),
                );
            } else if let Some(err) = startup_err {
                show_warning_box(
                    warning_parent(dispatcher),
                    &format!("Đã lưu cài đặt nhưng không thể cập nhật khởi động cùng Windows: {err}"),
                );
            }
        }
    }
}

fn handle_tray_left_click(dispatcher: &Rc<Dispatcher>) {
    if is_manager_visible(dispatcher) {
        let state = dispatcher.state.borrow();
        if let Some(manager) = &state.manager {
            manager.hide();
        }
    } else {
        show_manager_and_refresh(dispatcher);
    }
}

fn handle_tray_context_menu(dispatcher: &Rc<Dispatcher>) {
    let owner_hwnd = dispatcher.state.borrow().owner_hwnd;
    // Note: `TrayIcon::show_context_menu` runs a modal menu loop. Do not hold `RefCell` borrows
    // across it; instead check `owner_hwnd` and call through the raw handle pointer safely via
    // temporarily taking `tray` out of `state` and putting it back afterward.
    let tray = dispatcher.state.borrow_mut().tray.take();
    let command = tray
        .as_ref()
        .and_then(|t| t.show_context_menu(owner_hwnd));
    dispatcher.state.borrow_mut().tray = tray;

    let Some(cmd) = command else {
        return;
    };

    match cmd {
        TrayMenuCommand::NewNote => {
            flush_pending_saves_inner(dispatcher, false);
            let anchor = {
                let state = dispatcher.state.borrow();
                last_visible_note_rect(&state)
            };
            create_and_show_note(dispatcher, anchor);
        }
        TrayMenuCommand::OpenManager => {
            show_manager_and_refresh(dispatcher);
        }
        TrayMenuCommand::ShowAll => show_all_notes(dispatcher),
        TrayMenuCommand::HideAll => hide_all_notes(dispatcher),
        TrayMenuCommand::Exit => {
            dispatcher.quitting.set(true);
            {
                let mut queue = dispatcher.queue.borrow_mut();
                let mut state = dispatcher.state.borrow_mut();
                let now_ms = monotonic_ms(&state);
                let now_secs = now_unix_secs();
                let ControllerState {
                    collection,
                    debouncer,
                    ..
                } = &mut *state;
                apply_pending_data_events(&mut queue, collection, debouncer, now_secs, now_ms);
            }
            flush_pending_saves_inner(dispatcher, false);
            // SAFETY: Requests clean exit from the UI thread's `GetMessageW` loop.
            unsafe {
                PostQuitMessage(0);
            }
        }
    }
}

fn handle_dock_event(dispatcher: &Rc<Dispatcher>, event: DockUiEvent) {
    match event {
        DockUiEvent::RestoreAllDocked => restore_all_docked_notes(dispatcher),
        DockUiEvent::OpenManager => show_manager_and_refresh(dispatcher),
        DockUiEvent::NewNote => {
            flush_pending_saves_inner(dispatcher, false);
            let anchor = {
                let state = dispatcher.state.borrow();
                last_visible_note_rect(&state)
            };
            create_and_show_note(dispatcher, anchor);
        }
        DockUiEvent::HideAll => hide_all_notes(dispatcher),
    }
}

fn sync_dock_badge(dispatcher: &Rc<Dispatcher>) {
    let state = dispatcher.state.borrow();
    if let Some(dock) = &state.dock {
        let docked_count = state
            .collection
            .all()
            .iter()
            .filter(|n| n.visibility == Visibility::Bubble)
            .count();
        dock.update_count(docked_count);
    }
}

fn restore_all_docked_notes(dispatcher: &Rc<Dispatcher>) {
    flush_pending_saves_inner(dispatcher, false);
    let restored = {
        let mut state = dispatcher.state.borrow_mut();
        let now = monotonic_ms(&state);
        let docked_ids: Vec<NoteId> = state
            .collection
            .all()
            .iter()
            .filter(|n| n.visibility == Visibility::Bubble)
            .map(|n| n.id.clone())
            .collect();
        let mut items = Vec::with_capacity(docked_ids.len());
        for id in docked_ids {
            if state.collection.expand_from_bubble(&id)
                && let Some(rect) = state.collection.get(&id).map(|n| n.rect)
            {
                let clamped = clamp_rect_to_monitors(rect, &state.monitors);
                state.collection.update_rect(&id, clamped);
                state.auto_hide.touch(&id, now);
                if let Some(snapshot) = state.collection.get(&id).cloned() {
                    items.push((snapshot, clamped));
                }
            }
        }
        state.reveal_tracker.clear();
        items
    };
    if !restored.is_empty() {
        save_notes_now(dispatcher);
        for (note, clamped) in restored {
            open_or_focus_note_window(dispatcher, &note, clamped, false);
        }
        sync_dock_badge(dispatcher);
        if is_manager_visible(dispatcher) {
            refresh_manager_list(dispatcher);
        }
    } else {
        sync_dock_badge(dispatcher);
    }
}

fn handle_timer_tick(dispatcher: &Rc<Dispatcher>) {
    let maybe_file = {
        let mut state = dispatcher.state.borrow_mut();
        let now = monotonic_ms(&state);
        if state.debouncer.poll_due(now) {
            Some(state.collection.to_file())
        } else {
            None
        }
    };
    if let Some(file) = maybe_file {
        let save_failed = dispatcher.state.borrow().store.save_notes(&file).is_err();
        if save_failed {
            // Re-arm debouncer so transient locks retry after the standard delay without spinning.
            let mut state = dispatcher.state.borrow_mut();
            let now = monotonic_ms(&state);
            state.debouncer.mark_dirty(now);
        }
    }

    let mut blocking_windows_cache: Option<Vec<MonitorRect>> = None;

    // Auto-Reveal check (every >= 300 ms ONLY when at least 1 note is docked).
    let maybe_docked = {
        let mut state = dispatcher.state.borrow_mut();
        let now = monotonic_ms(&state);
        if now.saturating_sub(state.last_reveal_check_ms) >= AUTO_REVEAL_CHECK_INTERVAL_MS {
            state.last_reveal_check_ms = now;
            let docked: Vec<(NoteId, NoteRect)> = state
                .collection
                .all()
                .iter()
                .filter(|n| n.visibility == Visibility::Bubble)
                .map(|n| (n.id.clone(), n.rect))
                .collect();
            if docked.is_empty() {
                state.reveal_tracker.clear();
                None
            } else {
                Some((now, docked))
            }
        } else {
            None
        }
    };
    if let Some((now, docked)) = maybe_docked {
        let blocking_windows = blocking_windows_cache
            .get_or_insert_with(|| enumerate_blocking_window_rects(std::process::id()));
        let ready_ids = dispatcher.state.borrow_mut().reveal_tracker.poll_ready_to_reveal(
            &docked,
            blocking_windows,
            now,
            AUTO_REVEAL_DELAY_MS,
        );
        if !ready_ids.is_empty() {
            flush_pending_saves_inner(dispatcher, false);
            let revealed = {
                let mut state = dispatcher.state.borrow_mut();
                let mut items = Vec::with_capacity(ready_ids.len());
                for id in ready_ids {
                    if state.collection.expand_from_bubble(&id)
                        && let Some(rect) = state.collection.get(&id).map(|n| n.rect)
                    {
                        let clamped = clamp_rect_to_monitors(rect, &state.monitors);
                        state.collection.update_rect(&id, clamped);
                        state.auto_hide.touch(&id, now);
                        if let Some(snapshot) = state.collection.get(&id).cloned() {
                            items.push((snapshot, clamped));
                        }
                    }
                }
                items
            };
            if !revealed.is_empty() {
                save_notes_now(dispatcher);
                for (note, clamped) in revealed {
                    open_or_focus_note_window(dispatcher, &note, clamped, false);
                }
                sync_dock_badge(dispatcher);
                if is_manager_visible(dispatcher) {
                    refresh_manager_list(dispatcher);
                }
            }
        }
    }

    // Auto-Hide check (every >= 1000 ms; only docks notes overlapped by another app window).
    let expired_ids = {
        let mut state = dispatcher.state.borrow_mut();
        let now = monotonic_ms(&state);
        if now.saturating_sub(state.last_autohide_check_ms) >= AUTO_HIDE_CHECK_INTERVAL_MS {
            state.last_autohide_check_ms = now;
            collect_expired_visible_ids(&state.collection, &state.auto_hide, now, &state.settings)
        } else {
            Vec::new()
        }
    };
    if !expired_ids.is_empty() {
        let blocking_windows = blocking_windows_cache
            .get_or_insert_with(|| enumerate_blocking_window_rects(std::process::id()));
        let covered_ids: Vec<NoteId> = {
            let state = dispatcher.state.borrow();
            expired_ids
                .into_iter()
                .filter(|id| {
                    state
                        .collection
                        .get(id)
                        .is_some_and(|note| !is_note_area_clear(note.rect, blocking_windows))
                })
                .collect()
        };
        if !covered_ids.is_empty() {
            flush_pending_saves_inner(dispatcher, false);
            let docked_ids = {
                let mut state = dispatcher.state.borrow_mut();
                let mut ids = Vec::with_capacity(covered_ids.len());
                for id in covered_ids {
                    if state.collection.collapse_to_bubble(&id) {
                        ids.push(id.clone());
                    }
                    state.auto_hide.remove(&id);
                    state.reveal_tracker.remove(&id);
                }
                ids
            };
            if !docked_ids.is_empty() {
                {
                    let state = dispatcher.state.borrow();
                    for id in &docked_ids {
                        if let Some(win) = state.note_windows.get(id) {
                            win.hide();
                        }
                    }
                }
                save_notes_now(dispatcher);
                sync_dock_badge(dispatcher);
                if is_manager_visible(dispatcher) {
                    refresh_manager_list(dispatcher);
                }
            }
        }
    }
}

fn clamp_box_to_monitors(
    x: i32,
    y: i32,
    box_w: i32,
    box_h: i32,
    monitors: &[MonitorRect],
) -> (i32, i32) {
    if monitors.is_empty() {
        return (x, y);
    }
    let r_left = i64::from(x);
    let r_top = i64::from(y);
    let r_right = r_left + i64::from(box_w.max(0));
    let r_bottom = r_top + i64::from(box_h.max(0));
    let rect_cx = r_left + i64::from(box_w.max(0)) / 2;
    let rect_cy = r_top + i64::from(box_h.max(0)) / 2;

    let mon = monitors
        .iter()
        .copied()
        .map(|m| {
            let ix = (r_right.min(i64::from(m.right)) - r_left.max(i64::from(m.left))).max(0);
            let iy = (r_bottom.min(i64::from(m.bottom)) - r_top.max(i64::from(m.top))).max(0);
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
                    let dx = rect_cx - mcx;
                    let dy = rect_cy - mcy;
                    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
                })
                .expect("monitors is non-empty")
        });

    let w = box_w.clamp(0, mon.width());
    let h = box_h.clamp(0, mon.height());
    let max_x = mon.right.saturating_sub(w).max(mon.left);
    let max_y = mon.bottom.saturating_sub(h).max(mon.top);
    (x.clamp(mon.left, max_x), y.clamp(mon.top, max_y))
}

pub(crate) fn clamp_note_rect_for_visibility(
    orig: NoteRect,
    vis: Visibility,
    monitors: &[MonitorRect],
    dpi: u32,
) -> NoteRect {
    match vis {
        Visibility::Bubble => {
            let b = scale_dip(BUBBLE_SIZE_DIP, dpi);
            let (x, y) = clamp_box_to_monitors(orig.x, orig.y, b, b, monitors);
            NoteRect {
                x,
                y,
                width: orig.width,
                height: orig.height,
            }
        }
        Visibility::RolledUp => {
            let h = scale_dip(ROLLED_UP_HEIGHT_DIP, dpi);
            let clamped_w = clamp_rect_to_monitors(orig, monitors).width;
            let (x, y) = clamp_box_to_monitors(orig.x, orig.y, clamped_w, h, monitors);
            NoteRect {
                x,
                y,
                width: clamped_w,
                height: orig.height,
            }
        }
        Visibility::Expanded | Visibility::Hidden => clamp_rect_to_monitors(orig, monitors),
    }
}

fn handle_display_changed(dispatcher: &Rc<Dispatcher>) {
    let monitors = enumerate_monitor_work_areas();
    let dpi = system_dpi();
    let (changed, visible_updates) = {
        let mut state = dispatcher.state.borrow_mut();
        state.monitors = monitors;
        let ids: Vec<NoteId> = state.collection.all().iter().map(|n| n.id.clone()).collect();
        let mut any_changed = false;
        let mut updates = Vec::new();
        for id in ids {
            let Some(note) = state.collection.get(&id) else {
                continue;
            };
            let orig = note.rect;
            let vis = note.visibility;
            let clamped = clamp_note_rect_for_visibility(orig, vis, &state.monitors, dpi);
            let geometry_changed = match vis {
                Visibility::RolledUp => {
                    clamped.x != orig.x || clamped.y != orig.y || clamped.width != orig.width
                }
                Visibility::Bubble => clamped.x != orig.x || clamped.y != orig.y,
                Visibility::Expanded | Visibility::Hidden => clamped != orig,
            };
            if geometry_changed {
                state.collection.update_rect(&id, clamped);
                any_changed = true;
                if vis != Visibility::Hidden {
                    updates.push((id, clamped));
                }
            }
        }
        (any_changed, updates)
    };

    if changed {
        save_notes_now(dispatcher);
    }

    let state = dispatcher.state.borrow();
    if let Some(dock) = &state.dock {
        dock.clamp_to_monitors(&state.monitors);
    }
    for (id, rect) in visible_updates {
        if let Some(win) = state.note_windows.get(&id) {
            win.set_rect(rect);
        }
    }
}

fn last_visible_note_rect(state: &ControllerState) -> Option<NoteRect> {
    state
        .collection
        .all()
        .iter()
        .rev()
        .find(|n| n.visibility != Visibility::Hidden)
        .map(|n| n.rect)
}

fn system_dpi() -> u32 {
    // SAFETY: `GetDpiForSystem` takes no pointers.
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 { 96 } else { dpi }
}

/// Applies queued data mutations (`ContentChanged`, `RectChanged`) and discards all other events.
fn apply_pending_data_events(
    queue: &mut VecDeque<AppEvent>,
    collection: &mut NoteCollection,
    debouncer: &mut SaveDebouncer,
    now_secs: i64,
    now_ms: u64,
) {
    while let Some(event) = queue.pop_front() {
        match event {
            AppEvent::Note(NoteUiEvent::ContentChanged { id, content }) => {
                if collection.update_content(&id, content, now_secs) {
                    debouncer.mark_dirty(now_ms);
                }
            }
            AppEvent::Note(NoteUiEvent::RectChanged { id, rect }) => {
                if collection.update_rect(&id, rect) {
                    debouncer.mark_dirty(now_ms);
                }
            }
            _ => {}
        }
    }
}

/// Computes a DPI-scaled starter note rect near the top-right corner of `primary`,
/// clamped to `primary`'s physical work area.
fn starter_rect_for_dpi(primary: MonitorRect, settings: &AppSettings, dpi: u32) -> NoteRect {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    let width = scale_dip(settings.default_width, safe_dpi);
    let height = scale_dip(settings.default_height, safe_dpi);
    let margin = scale_dip(DEFAULT_SCREEN_MARGIN_DIP, safe_dpi);
    let raw = NoteRect {
        x: primary.right.saturating_sub(width).saturating_sub(margin),
        y: primary.top.saturating_add(margin),
        width,
        height,
    };
    clamp_rect_to_monitors(raw, &[primary])
}

/// Computes a DPI-scaled cascaded note rect offset from `anchor`, clamped to `monitors`.
fn cascade_rect_for_dpi(
    anchor: NoteRect,
    monitors: &[MonitorRect],
    settings: &AppSettings,
    dpi: u32,
) -> NoteRect {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    let width = scale_dip(settings.default_width, safe_dpi);
    let height = scale_dip(settings.default_height, safe_dpi);
    let step = scale_dip(CASCADE_STEP_DIP, safe_dpi);
    let raw = NoteRect {
        x: anchor.x.saturating_add(step),
        y: anchor.y.saturating_add(step),
        width,
        height,
    };
    clamp_rect_to_monitors(raw, monitors)
}

fn show_all_notes(dispatcher: &Rc<Dispatcher>) {
    flush_pending_saves_inner(dispatcher, false);
    let restored = {
        let mut state = dispatcher.state.borrow_mut();
        let now = monotonic_ms(&state);
        let ids = state.collection.show_all();
        let mut items = Vec::with_capacity(ids.len());
        for id in ids {
            state.auto_hide.touch(&id, now);
            if let Some(note) = state.collection.get(&id) {
                let clamped = clamp_rect_to_monitors(note.rect, &state.monitors);
                state.collection.update_rect(&id, clamped);
                if let Some(updated) = state.collection.get(&id) {
                    items.push((updated.clone(), clamped));
                }
            }
        }
        items
    };
    if !restored.is_empty() {
        save_notes_now(dispatcher);
        for (note, clamped) in restored {
            open_or_focus_note_window(dispatcher, &note, clamped, false);
        }
        if is_manager_visible(dispatcher) {
            refresh_manager_list(dispatcher);
        }
    }
}

fn hide_all_notes(dispatcher: &Rc<Dispatcher>) {
    flush_pending_saves_inner(dispatcher, false);
    let hidden_ids = {
        let mut state = dispatcher.state.borrow_mut();
        let ids = state.collection.hide_all();
        for id in &ids {
            state.auto_hide.remove(id);
        }
        state.reveal_tracker.clear();
        ids
    };
    if !hidden_ids.is_empty() {
        {
            let state = dispatcher.state.borrow();
            for id in &hidden_ids {
                if let Some(win) = state.note_windows.get(id) {
                    win.hide();
                }
            }
        }
        save_notes_now(dispatcher);
        sync_dock_badge(dispatcher);
        if is_manager_visible(dispatcher) {
            refresh_manager_list(dispatcher);
        }
    }
}

fn create_and_show_note(dispatcher: &Rc<Dispatcher>, anchor: Option<NoteRect>) {
    create_and_show_note_with_content(dispatcher, anchor, None);
}

fn create_and_show_note_with_content(
    dispatcher: &Rc<Dispatcher>,
    anchor: Option<NoteRect>,
    initial_content: Option<String>,
) {
    let note = {
        let mut state = dispatcher.state.borrow_mut();
        let dpi = system_dpi();
        let rect = match anchor {
            Some(anchor_rect) => {
                cascade_rect_for_dpi(anchor_rect, &state.monitors, &state.settings, dpi)
            }
            None => {
                let primary = primary_monitor_or_fallback(&state.monitors);
                starter_rect_for_dpi(primary, &state.settings, dpi)
            }
        };
        let id = next_note_id(&mut state);
        let settings = state.settings.clone();
        let now = now_unix_secs();
        state
            .collection
            .create_note(id.clone(), rect, now, &settings);
        if let Some(content) = initial_content {
            state.collection.update_content(&id, content, now);
        }
        let mono_now = monotonic_ms(&state);
        state.auto_hide.touch(&id, mono_now);
        state
            .collection
            .get(&id)
            .expect("newly created note must exist")
            .clone()
    };

    save_notes_now(dispatcher);
    let sink = make_note_sink(dispatcher);
    match NoteWindow::create(&note, sink) {
        Ok(win) => {
            win.show_and_focus(Visibility::Expanded);
            dispatcher
                .state
                .borrow_mut()
                .note_windows
                .insert(note.id.clone(), win);
        }
        Err(err) => {
            show_warning_box(
                warning_parent(dispatcher),
                &format!("Không thể tạo cửa sổ ghi chú mới: {err}"),
            );
        }
    }

    if is_manager_visible(dispatcher) {
        refresh_manager_list(dispatcher);
    }
}

fn restore_existing_notes(dispatcher: &Rc<Dispatcher>) {
    let dpi = system_dpi();
    let (to_restore, clamped_any) = {
        let mut state = dispatcher.state.borrow_mut();
        let ids: Vec<NoteId> = state
            .collection
            .all()
            .iter()
            .filter(|n| n.visibility != Visibility::Hidden)
            .map(|n| n.id.clone())
            .collect();
        let mut items = Vec::with_capacity(ids.len());
        let mut changed = false;
        for id in ids {
            let Some(note) = state.collection.get(&id) else {
                continue;
            };
            let orig = note.rect;
            let vis = note.visibility;
            let clamped = clamp_note_rect_for_visibility(orig, vis, &state.monitors, dpi);
            let geometry_changed = match vis {
                Visibility::RolledUp => {
                    clamped.x != orig.x || clamped.y != orig.y || clamped.width != orig.width
                }
                Visibility::Bubble => clamped.x != orig.x || clamped.y != orig.y,
                Visibility::Expanded | Visibility::Hidden => clamped != orig,
            };
            if geometry_changed {
                state.collection.update_rect(&id, clamped);
                changed = true;
            }
            if let Some(updated) = state.collection.get(&id) {
                items.push(updated.clone());
            }
        }
        (items, changed)
    };

    if clamped_any {
        save_notes_now(dispatcher);
    }

    let sink = make_note_sink(dispatcher);
    for note in to_restore {
        // Docked notes (`Visibility::Bubble`) are represented collectively by the corner dock pill.
        if note.visibility == Visibility::Bubble {
            continue;
        }
        match NoteWindow::create(&note, sink.clone()) {
            Ok(win) => {
                win.show_no_activate(note.visibility);
                dispatcher
                    .state
                    .borrow_mut()
                    .note_windows
                    .insert(note.id.clone(), win);
            }
            Err(err) => {
                dispatcher
                    .state
                    .borrow_mut()
                    .deferred_warnings
                    .push(format!("Không thể khôi phục ghi chú \"{}\": {err}", note.id));
            }
        }
    }
    sync_dock_badge(dispatcher);
}

fn open_or_focus_note_window(
    dispatcher: &Rc<Dispatcher>,
    note: &Note,
    rect: NoteRect,
    focus: bool,
) {
    let exists = dispatcher.state.borrow().note_windows.contains_key(&note.id);
    if exists {
        let state = dispatcher.state.borrow();
        if let Some(win) = state.note_windows.get(&note.id) {
            win.set_visibility(note.visibility, rect);
            if focus {
                win.show_and_focus(note.visibility);
            } else {
                win.show_no_activate(note.visibility);
            }
        }
        return;
    }

    let sink = make_note_sink(dispatcher);
    match NoteWindow::create(note, sink) {
        Ok(win) => {
            if focus {
                win.show_and_focus(note.visibility);
            } else {
                win.show_no_activate(note.visibility);
            }
            dispatcher
                .state
                .borrow_mut()
                .note_windows
                .insert(note.id.clone(), win);
        }
        Err(err) => {
            show_warning_box(
                warning_parent(dispatcher),
                &format!("Không thể mở cửa sổ ghi chú: {err}"),
            );
        }
    }
}

fn is_manager_visible(dispatcher: &Rc<Dispatcher>) -> bool {
    dispatcher
        .state
        .borrow()
        .manager
        .as_ref()
        .is_some_and(ManagerWindow::is_visible)
}

fn refresh_manager_list(dispatcher: &Rc<Dispatcher>) {
    let state = dispatcher.state.borrow();
    if let Some(manager) = &state.manager {
        let any_visible = state
            .collection
            .all()
            .iter()
            .any(|n| n.visibility != Visibility::Hidden);
        let notes = state.collection.search(&state.search_query);
        manager.refresh_notes(&notes, any_visible);
    }
}

fn show_manager_and_refresh(dispatcher: &Rc<Dispatcher>) {
    let settings = dispatcher.state.borrow().settings.clone();
    refresh_manager_list(dispatcher);
    let state = dispatcher.state.borrow();
    if let Some(manager) = &state.manager {
        manager.sync_settings(&settings);
        manager.show_and_focus();
    }
}

fn flush_pending_saves_inner(dispatcher: &Rc<Dispatcher>, silent: bool) {
    let maybe_file = {
        let mut state = dispatcher.state.borrow_mut();
        if state.debouncer.flush_now() {
            Some(state.collection.to_file())
        } else {
            None
        }
    };
    if let Some(file) = maybe_file {
        persist_notes_file(dispatcher, &file, silent);
    }
}

fn save_notes_now(dispatcher: &Rc<Dispatcher>) {
    let file = {
        let mut state = dispatcher.state.borrow_mut();
        // Clear pending dirty flag because we are writing the latest snapshot synchronously now.
        let _ = state.debouncer.flush_now();
        state.collection.to_file()
    };
    persist_notes_file(dispatcher, &file, false);
}

fn persist_notes_file(dispatcher: &Rc<Dispatcher>, file: &NotesFile, silent: bool) {
    let err = dispatcher.state.borrow().store.save_notes(file).err();
    if let Some(err) = err
        && !silent
    {
        let mut state = dispatcher.state.borrow_mut();
        let now = monotonic_ms(&state);
        state.debouncer.mark_dirty(now);
        drop(state);
        show_warning_box(
            warning_parent(dispatcher),
            &format!("Không thể lưu dữ liệu vào notes.json: {err}"),
        );
    }
}

fn show_deferred_warnings(dispatcher: &Rc<Dispatcher>) {
    let warnings = std::mem::take(&mut dispatcher.state.borrow_mut().deferred_warnings);
    let parent = warning_parent(dispatcher);
    for warning in warnings {
        show_warning_box(parent, &warning);
    }
}

fn warning_parent(dispatcher: &Rc<Dispatcher>) -> Option<HWND> {
    let state = dispatcher.state.borrow();
    state
        .manager
        .as_ref()
        .filter(|m| m.is_visible())
        .map(ManagerWindow::hwnd)
}

fn show_warning_box(parent: Option<HWND>, message: &str) {
    let wide = to_wide_null(message);
    // SAFETY: `wide` is a NUL-terminated UTF-16 string alive during `MessageBoxW`.
    unsafe {
        let _ = MessageBoxW(
            parent,
            PCWSTR(wide.as_ptr()),
            w!("RiNotes"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

fn ensure_owner_class_registered() -> windows::core::Result<()> {
    let result = OWNER_CLASS_INIT.get_or_init(|| {
        // SAFETY: Passing `None` returns the current process executable module handle.
        let hinstance = match unsafe { GetModuleHandleW(None) } {
            Ok(h) => h,
            Err(err) => return Err(err.to_string()),
        };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(owner_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: TRAY_OWNER_CLASS,
            ..Default::default()
        };
        // SAFETY: `wc` is fully initialized with static class name `TRAY_OWNER_CLASS`.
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

fn create_owner_window(
    dispatcher: &Rc<Dispatcher>,
    wakeup_msg: u32,
) -> windows::core::Result<HWND> {
    // SAFETY: Passing `None` returns the current process executable module handle.
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let owner_state = Box::new(OwnerWindowState {
        dispatcher: Rc::downgrade(dispatcher),
        wakeup_msg,
    });
    let mut create_params = CreateParams {
        state: Box::into_raw(owner_state),
        attached: false,
    };

    // SAFETY: Class `TRAY_OWNER_CLASS` is registered; `create_params` stays alive on the stack
    // for the synchronous duration of `CreateWindowExW`.
    match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            TRAY_OWNER_CLASS,
            w!("RiNotesTrayOwner"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            Some((&mut create_params as *mut CreateParams).cast::<c_void>()),
        )
    } {
        Ok(hwnd) => Ok(hwnd),
        Err(err) => {
            if !create_params.attached {
                // SAFETY: `WM_NCCREATE` never took ownership of `create_params.state`.
                unsafe {
                    drop(Box::from_raw(create_params.state));
                }
            }
            Err(err)
        }
    }
}

fn owner_state<'a>(hwnd: HWND) -> Option<&'a OwnerWindowState> {
    // SAFETY: `GWLP_USERDATA` holds either `0` or a valid `OwnerWindowState` pointer cleared in
    // `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr == 0 {
        None
    } else {
        // SAFETY: Non-zero `ptr` points to a live `OwnerWindowState` owned by this window on the
        // UI thread until `WM_NCDESTROY`.
        Some(unsafe { &*(ptr as *const OwnerWindowState) })
    }
}

fn dispatch_from_owner(hwnd: HWND, event: AppEvent) {
    let weak = owner_state(hwnd).map(|s| s.dispatcher.clone());
    if let Some(dispatcher) = weak.and_then(|w| w.upgrade()) {
        post_event(&dispatcher, event);
    }
}

/// Window procedure for the hidden tray/timer/wakeup owner window.
///
/// # Safety
/// Invoked by Win32 with valid window message arguments matching `msg`.
unsafe extern "system" fn owner_wnd_proc(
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
                    // SAFETY: `CreateParams` lives on the stack in `create_owner_window`.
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
                // SAFETY: `ptr` was allocated via `Box::into_raw` in `create_owner_window`.
                unsafe {
                    drop(Box::from_raw(ptr as *mut OwnerWindowState));
                }
            }
            // SAFETY: Delegate final teardown to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_APP_TRAY => {
            // `TrayIcon` uses classic `NIM_ADD` without `NOTIFYICON_VERSION_4`, so right-click
            // delivers `WM_RBUTTONUP` once and keyboard activation (Shift+F10) sends `WM_CONTEXTMENU`.
            let tray_msg = (lparam.0 as u32) & 0xFFFF;
            match tray_msg {
                WM_LBUTTONUP => dispatch_from_owner(hwnd, AppEvent::TrayLeftClick),
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    dispatch_from_owner(hwnd, AppEvent::TrayContextMenu);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == SAVE_TIMER_ID {
                dispatch_from_owner(hwnd, AppEvent::TimerTick);
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            dispatch_from_owner(hwnd, AppEvent::DisplayChanged);
            LRESULT(0)
        }
        WM_APP_SHOW_WARNINGS => {
            dispatch_from_owner(hwnd, AppEvent::ShowWarnings);
            LRESULT(0)
        }
        other => {
            let is_wakeup = owner_state(hwnd)
                .is_some_and(|s| s.wakeup_msg != 0 && other == s.wakeup_msg);
            if is_wakeup {
                dispatch_from_owner(hwnd, AppEvent::Wakeup);
                LRESULT(0)
            } else {
                // SAFETY: Forward all other messages to default Win32 handling.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_note_id_produces_unique_hex_ids_for_same_timestamp() {
        let a = format_note_id(0x1900_0000_0001, 1);
        let b = format_note_id(0x1900_0000_0001, 2);
        assert_eq!(a, "190000000001-1");
        assert_eq!(b, "190000000001-2");
        assert_ne!(a, b);
    }

    #[test]
    fn primary_monitor_or_fallback_returns_first_or_default() {
        let fallback = primary_monitor_or_fallback(&[]);
        assert_eq!(fallback.width(), 1280);
        assert_eq!(fallback.height(), 720);

        let custom = MonitorRect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        assert_eq!(primary_monitor_or_fallback(&[custom]), custom);
    }

    #[test]
    fn apply_pending_data_events_preserves_edits_and_discards_other_events() {
        let mut collection = NoteCollection::default();
        let settings = AppSettings::default();
        let initial_rect = NoteRect {
            x: 10,
            y: 20,
            width: 280,
            height: 260,
        };
        let id = "note-1".to_string();
        collection.create_note(id.clone(), initial_rect, 100, &settings);

        let moved_rect = NoteRect {
            x: 120,
            y: 80,
            width: 320,
            height: 300,
        };
        let mut queue = VecDeque::from([
            AppEvent::TrayContextMenu,
            AppEvent::Note(NoteUiEvent::ContentChanged {
                id: id.clone(),
                content: "Saved on exit".to_string(),
            }),
            AppEvent::Manager(ManagerUiEvent::NewNote),
            AppEvent::Note(NoteUiEvent::RectChanged {
                id: id.clone(),
                rect: moved_rect,
            }),
            AppEvent::Note(NoteUiEvent::OpenManager),
        ]);
        let mut debouncer = SaveDebouncer::new(DEFAULT_SAVE_DELAY_MS);

        apply_pending_data_events(&mut queue, &mut collection, &mut debouncer, 200, 1000);

        assert!(queue.is_empty());
        assert!(debouncer.flush_now());
        let note = collection.get(&id).expect("note should exist");
        assert_eq!(note.content, "Saved on exit");
        assert_eq!(note.rect, moved_rect);
    }

    #[test]
    fn starter_and_cascade_rects_scale_with_dpi_and_clamp_to_monitor() {
        let primary = MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let settings = AppSettings::default();

        let starter_96 = starter_rect_for_dpi(primary, &settings, 96);
        assert_eq!(
            starter_96,
            NoteRect {
                x: 1920 - 280 - 24,
                y: 24,
                width: 280,
                height: 260,
            }
        );

        let starter_144 = starter_rect_for_dpi(primary, &settings, 144);
        assert_eq!(
            starter_144,
            NoteRect {
                x: 1920 - 420 - 36,
                y: 36,
                width: 420,
                height: 390,
            }
        );

        let anchor = NoteRect {
            x: 100,
            y: 120,
            width: 420,
            height: 390,
        };
        let cascaded_144 = cascade_rect_for_dpi(anchor, &[primary], &settings, 144);
        assert_eq!(
            cascaded_144,
            NoteRect {
                x: 136,
                y: 156,
                width: 420,
                height: 390,
            }
        );

        let small = MonitorRect {
            left: 0,
            top: 0,
            right: 360,
            bottom: 300,
        };
        let clamped = starter_rect_for_dpi(small, &settings, 144);
        assert_eq!(
            clamped,
            NoteRect {
                x: 0,
                y: 0,
                width: 360,
                height: 300,
            }
        );
    }

    #[test]
    fn collect_expired_visible_ids_respects_enabled_flag_activity_and_visibility() {
        let mut collection = NoteCollection::default();
        let rect = NoteRect {
            x: 0,
            y: 0,
            width: 280,
            height: 260,
        };
        let mut settings = AppSettings {
            auto_hide_enabled: false,
            auto_hide_minutes: 5,
            ..AppSettings::default()
        };

        collection.create_note("idle_exp".into(), rect, 100, &settings);
        collection.create_note("active_exp".into(), rect, 100, &settings);
        collection.create_note("rolled_idle".into(), rect, 100, &settings);
        collection.toggle_roll_up("rolled_idle");
        collection.create_note("bubble_old".into(), rect, 100, &settings);
        collection.collapse_to_bubble("bubble_old");
        collection.create_note("hidden_old".into(), rect, 100, &settings);
        collection.hide_note("hidden_old");

        let mut tracker = AutoHideTracker::default();
        tracker.touch("idle_exp", 0);
        tracker.touch("rolled_idle", 0);
        tracker.touch("bubble_old", 0);
        tracker.touch("hidden_old", 0);
        tracker.touch("active_exp", 4 * 60_000);

        let now_ms = 5 * 60_000;
        assert!(collect_expired_visible_ids(&collection, &tracker, now_ms, &settings).is_empty());

        settings.auto_hide_enabled = true;
        let expired = collect_expired_visible_ids(&collection, &tracker, now_ms, &settings);
        assert_eq!(expired, vec!["idle_exp".to_string(), "rolled_idle".to_string()]);
    }

    #[test]
    fn clamp_note_rect_for_visibility_keeps_bubble_at_screen_edge() {
        let monitor = MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let bubble = NoteRect {
            x: 1860,
            y: 1020,
            width: 280,
            height: 260,
        };
        assert_eq!(
            clamp_note_rect_for_visibility(bubble, Visibility::Bubble, &[monitor], 96),
            bubble
        );

        let offscreen_bubble = NoteRect {
            x: 2050,
            y: 1200,
            width: 280,
            height: 260,
        };
        assert_eq!(
            clamp_note_rect_for_visibility(offscreen_bubble, Visibility::Bubble, &[monitor], 96),
            NoteRect {
                x: 1920 - BUBBLE_SIZE_DIP,
                y: 1080 - BUBBLE_SIZE_DIP,
                width: 280,
                height: 260,
            }
        );

        let rolled = NoteRect {
            x: 100,
            y: 1025,
            width: 280,
            height: 260,
        };
        assert_eq!(
            clamp_note_rect_for_visibility(rolled, Visibility::RolledUp, &[monitor], 96),
            rolled
        );
    }
}
