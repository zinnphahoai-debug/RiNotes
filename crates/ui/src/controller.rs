use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rinotes_core::autohide::{
    AUTO_REVEAL_DELAY_MS, AutoHideTracker, DockRevealTracker, is_note_area_clear,
};
use rinotes_core::debounce::{DEFAULT_SAVE_DELAY_MS, SaveDebouncer};
use rinotes_core::geometry::{
    BUBBLE_SIZE_DIP, CASCADE_STEP_DIP, DEFAULT_SCREEN_MARGIN_DIP, MonitorRect,
    ROLLED_UP_HEIGHT_DIP, cascade_offset_or_wrap, clamp_rect_to_monitors,
};
use rinotes_core::model::{Note, NoteId, NoteRect, NotesFile, Visibility};
use rinotes_core::settings::AppSettings;
use rinotes_core::store::NoteCollection;
use rinotes_core::update::{UpdateInfo, UpdateUiStatus};
use rinotes_platform::appearance::is_system_dark_mode;
use rinotes_platform::instance::{graceful_quit_message_id, taskbar_created_message_id};
use rinotes_platform::monitors::{
    dpi_for_point, dpi_for_rect, enumerate_blocking_window_rects, enumerate_monitor_work_areas,
};
use rinotes_platform::startup::{is_running_from_installed_dir, set_launch_on_startup};
use rinotes_platform::storage::{DataStore, LoadOutcome};
use rinotes_platform::tray::{TrayIcon, TrayMenuCommand};
use rinotes_platform::updater::{
    check_latest_release, download_and_prepare_update, launch_prepared_update,
};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, IsWindow, KillTimer, MSG, PostMessageW,
    PostQuitMessage, RegisterClassExW, SetTimer, SetWindowLongPtrW, TranslateMessage,
    WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_ENDSESSION, WM_LBUTTONUP,
    WM_NCCREATE, WM_NCDESTROY, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::desktop_toast::{DesktopToastEvent, DesktopToastSink, DesktopToastWindow};
use crate::mgr_win::{ManagerEventSink, ManagerUiEvent, ManagerWindow, ToastKind};
use crate::note_win::{NoteEventSink, NoteUiEvent, NoteWindow};
use crate::opacity_popup::{OpacityPopupEvent, OpacityPopupSink, OpacityPopupWindow};
use crate::theme::{next_theme, scale_dip};

const TRAY_OWNER_CLASS: PCWSTR = w!("RiNotesTrayOwner");
const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_SHOW_WARNINGS: u32 = WM_APP + 2;
const WM_APP_UPDATE_WORKER: u32 = WM_APP + 3;
const SAVE_TIMER_ID: usize = 1;
const AUTO_HIDE_TIMER_ID: usize = 2;
const AUTO_REVEAL_TIMER_ID: usize = 3;
const UPDATE_STARTUP_TIMER_ID: usize = 4;
const UPDATE_PERIODIC_TIMER_ID: usize = 5;
const SAVE_TIMER_DELAY_MS: u32 = DEFAULT_SAVE_DELAY_MS as u32;
const AUTO_HIDE_TIMER_INTERVAL_MS: u32 = 1000;
const AUTO_REVEAL_TIMER_INTERVAL_MS: u32 = 300;
const UPDATE_STARTUP_DELAY_MS: u32 = 3_000;
const UPDATE_PERIODIC_INTERVAL_MS: u32 = 6 * 60 * 60 * 1000;
const OPACITY_POPUP_REOPEN_DEBOUNCE: Duration = Duration::from_millis(250);
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

static OWNER_CLASS_INIT: OnceLock<Result<(), String>> = OnceLock::new();

#[derive(Debug, Clone)]
enum AppEvent {
    Note(NoteUiEvent),
    Manager(ManagerUiEvent),
    OpacityPopup(OpacityPopupEvent),
    DesktopToast(DesktopToastEvent),
    TrayLeftClick,
    TrayContextMenu,
    SaveTimer,
    AutoHideTimer,
    AutoRevealTimer,
    DisplayChanged,
    Wakeup,
    GracefulQuit,
    TaskbarCreated,
    ShowWarnings,
    FlushSilent,
    UpdateStartupTimer,
    UpdatePeriodicTimer,
    UpdateWorkerReady,
}

enum UpdateWorkerMsg {
    CheckDone {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
    DownloadDone {
        expected_sha256: String,
        result: Result<PathBuf, String>,
    },
}

struct ControllerState {
    store: DataStore,
    settings: AppSettings,
    installed_mode: bool,
    update_status: UpdateUiStatus,
    available_update: Option<UpdateInfo>,
    update_tx: mpsc::Sender<UpdateWorkerMsg>,
    update_rx: mpsc::Receiver<UpdateWorkerMsg>,
    alive: Arc<AtomicBool>,
    collection: NoteCollection,
    debouncer: SaveDebouncer,
    auto_hide: AutoHideTracker,
    reveal_tracker: DockRevealTracker,
    monitors: Vec<MonitorRect>,
    note_windows: HashMap<NoteId, NoteWindow>,
    opacity_popup: Option<OpacityPopupWindow>,
    desktop_toast: Option<DesktopToastWindow>,
    last_opacity_dismiss: Option<(NoteId, Instant)>,
    manager: Option<ManagerWindow>,
    tray: Option<TrayIcon>,
    owner_hwnd: HWND,
    save_timer_armed: bool,
    autohide_timer_armed: bool,
    reveal_timer_armed: bool,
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
    graceful_quit_msg: u32,
    taskbar_created_msg: u32,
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

        let installed_mode = is_running_from_installed_dir();
        let mut deferred_warnings = Vec::new();
        let settings = match store.load_settings() {
            Ok(LoadOutcome::Loaded(s)) => s.validated(),
            Ok(LoadOutcome::Missing) => AppSettings::default_for_install_mode(installed_mode),
            Ok(LoadOutcome::RecoveredCorrupt { backup_path }) => {
                deferred_warnings.push(format!(
                    "Tệp settings.json bị lỗi và đã được sao lưu tại:\n{}\n\nRiNotes đã khôi phục cài đặt mặc định.",
                    backup_path.display()
                ));
                AppSettings::default_for_install_mode(installed_mode)
            }
            Err(err) => {
                deferred_warnings.push(format!(
                    "Không thể đọc settings.json ({err}). RiNotes tạm dùng cài đặt mặc định."
                ));
                AppSettings::default_for_install_mode(installed_mode)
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
        let (update_tx, update_rx) = mpsc::channel();
        let alive = Arc::new(AtomicBool::new(true));
        let dispatcher = Rc::new(Dispatcher {
            state: RefCell::new(ControllerState {
                store,
                settings: settings.clone(),
                installed_mode,
                update_status: UpdateUiStatus::Idle,
                available_update: None,
                update_tx,
                update_rx,
                alive,
                collection,
                debouncer: SaveDebouncer::new(DEFAULT_SAVE_DELAY_MS),
                auto_hide: AutoHideTracker::default(),
                reveal_tracker: DockRevealTracker::default(),
                monitors,
                note_windows: HashMap::new(),
                opacity_popup: None,
                desktop_toast: None,
                last_opacity_dismiss: None,
                manager: None,
                tray: None,
                owner_hwnd: HWND::default(),
                save_timer_armed: false,
                autohide_timer_armed: false,
                reveal_timer_armed: false,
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

        let controller = Self { dispatcher };

        let tray = TrayIcon::new(owner_hwnd, WM_APP_TRAY, "RiNotes — Ghi chú nổi")?;
        controller.dispatcher.state.borrow_mut().tray = Some(tray);

        let manager_sink = make_manager_sink(&controller.dispatcher);
        let data_dir = controller
            .dispatcher
            .state
            .borrow()
            .store
            .dir()
            .display()
            .to_string();
        let manager =
            ManagerWindow::create(&settings, is_system_dark_mode(), data_dir, manager_sink)?;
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
        }

        sync_background_timers(&controller.dispatcher);
        refresh_manager_list(&controller.dispatcher);

        sync_update_timers(&controller.dispatcher, true);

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

        let (owner_hwnd, tray, manager, opacity_popup, desktop_toast, note_windows) = {
            let mut state = self.dispatcher.state.borrow_mut();
            state.alive.store(false, Ordering::Release);
            state.save_timer_armed = false;
            state.autohide_timer_armed = false;
            state.reveal_timer_armed = false;
            (
                std::mem::take(&mut state.owner_hwnd),
                state.tray.take(),
                state.manager.take(),
                state.opacity_popup.take(),
                state.desktop_toast.take(),
                std::mem::take(&mut state.note_windows),
            )
        };

        if !owner_hwnd.0.is_null() {
            // SAFETY: Checking `IsWindow` before `KillTimer` ensures the handle is still live.
            unsafe {
                if IsWindow(Some(owner_hwnd)).as_bool() {
                    let _ = KillTimer(Some(owner_hwnd), SAVE_TIMER_ID);
                    let _ = KillTimer(Some(owner_hwnd), AUTO_HIDE_TIMER_ID);
                    let _ = KillTimer(Some(owner_hwnd), AUTO_REVEAL_TIMER_ID);
                    let _ = KillTimer(Some(owner_hwnd), UPDATE_STARTUP_TIMER_ID);
                    let _ = KillTimer(Some(owner_hwnd), UPDATE_PERIODIC_TIMER_ID);
                }
            }
        }

        // Remove tray icon and child windows before destroying the owner HWND.
        drop(tray);
        drop(desktop_toast);
        drop(opacity_popup);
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

fn make_manager_sink(dispatcher: &Rc<Dispatcher>) -> ManagerEventSink {
    let weak = Rc::downgrade(dispatcher);
    Rc::new(move |event| {
        if let Some(d) = weak.upgrade() {
            post_event(&d, AppEvent::Manager(event));
        }
    })
}

fn make_opacity_popup_sink(dispatcher: &Rc<Dispatcher>) -> OpacityPopupSink {
    let weak = Rc::downgrade(dispatcher);
    Rc::new(move |event| {
        if let Some(d) = weak.upgrade() {
            post_event(&d, AppEvent::OpacityPopup(event));
        }
    })
}

fn make_desktop_toast_sink(dispatcher: &Rc<Dispatcher>) -> DesktopToastSink {
    let weak = Rc::downgrade(dispatcher);
    Rc::new(move |event| {
        if let Some(d) = weak.upgrade() {
            post_event(&d, AppEvent::DesktopToast(event));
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
        AppEvent::Manager(mgr_event) => handle_manager_event(dispatcher, mgr_event),
        AppEvent::OpacityPopup(popup_event) => handle_opacity_popup_event(dispatcher, popup_event),
        AppEvent::DesktopToast(toast_event) => {
            if matches!(toast_event, DesktopToastEvent::Clicked) {
                let open_settings = dispatcher.state.borrow().available_update.is_some();
                show_manager_and_refresh(dispatcher);
                if open_settings
                    && let Some(manager) = &dispatcher.state.borrow().manager
                {
                    manager.open_settings();
                }
            }
        }
        AppEvent::TrayLeftClick => handle_tray_left_click(dispatcher),
        AppEvent::TrayContextMenu => handle_tray_context_menu(dispatcher),
        AppEvent::SaveTimer => handle_save_timer(dispatcher),
        AppEvent::AutoHideTimer => handle_autohide_timer(dispatcher),
        AppEvent::AutoRevealTimer => handle_autoreveal_timer(dispatcher),
        AppEvent::DisplayChanged => handle_display_changed(dispatcher),
        AppEvent::Wakeup => show_manager_and_refresh(dispatcher),
        AppEvent::GracefulQuit => perform_graceful_quit(dispatcher),
        AppEvent::TaskbarCreated => {
            let state = dispatcher.state.borrow();
            if let Some(tray) = &state.tray {
                let _ = tray.re_add();
            }
        }
        AppEvent::ShowWarnings => show_deferred_warnings(dispatcher),
        AppEvent::FlushSilent => flush_pending_saves_silent_with_retry(dispatcher),
        AppEvent::UpdateStartupTimer => {
            let owner_hwnd = dispatcher.state.borrow().owner_hwnd;
            // SAFETY: Stops the one-shot startup update check timer.
            unsafe {
                if !owner_hwnd.0.is_null() && IsWindow(Some(owner_hwnd)).as_bool() {
                    let _ = KillTimer(Some(owner_hwnd), UPDATE_STARTUP_TIMER_ID);
                }
            }
            if dispatcher.state.borrow().settings.auto_check_updates {
                start_update_check(dispatcher, false);
            }
        }
        AppEvent::UpdatePeriodicTimer => {
            if dispatcher.state.borrow().settings.auto_check_updates {
                start_update_check(dispatcher, false);
            }
        }
        AppEvent::UpdateWorkerReady => handle_update_worker_ready(dispatcher),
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

/// Filters `Visibility::Bubble` notes to only those automatically bubbled by idle auto-hide so
/// manually collapsed bubbles stay collapsed until clicked by the user.
pub(crate) fn collect_auto_bubbled_notes(collection: &NoteCollection) -> Vec<(NoteId, NoteRect)> {
    collection
        .all()
        .iter()
        .filter(|n| n.visibility == Visibility::Bubble && n.auto_bubbled)
        .map(|n| (n.id.clone(), n.rect))
        .collect()
}

/// Collapses all eligible notes in `ids` into bubbles in memory, updating tracking state and
/// clamping coordinates to `monitors` at `dpi`. Returns `(snapshot, clamped_rect)` pairs for
/// every note that transitioned.
pub(crate) fn apply_collapse_to_bubble_batch(
    collection: &mut NoteCollection,
    auto_hide: &mut AutoHideTracker,
    reveal_tracker: &mut DockRevealTracker,
    ids: &[NoteId],
    is_auto: bool,
    monitors_and_dpi: (&[MonitorRect], u32),
) -> Vec<(Note, NoteRect)> {
    let (monitors, dpi) = monitors_and_dpi;
    let mut targets = Vec::with_capacity(ids.len());
    for id in ids {
        if !collection.collapse_to_bubble_with_mode(id, is_auto) {
            continue;
        }
        let Some(rect) = collection.get(id).map(|n| n.rect) else {
            continue;
        };
        let clamped = clamp_note_rect_for_visibility(rect, Visibility::Bubble, monitors, dpi);
        collection.update_rect(id, clamped);
        auto_hide.remove(id);
        reveal_tracker.remove(id);
        if let Some(snapshot) = collection.get(id).cloned() {
            targets.push((snapshot, clamped));
        }
    }
    targets
}

fn collapse_notes_to_bubble(dispatcher: &Rc<Dispatcher>, ids: &[NoteId], is_auto: bool) {
    if ids.is_empty() {
        return;
    }
    flush_pending_saves_inner(dispatcher, false);
    let dpi = system_dpi();
    let targets = {
        let mut state = dispatcher.state.borrow_mut();
        let ControllerState {
            collection,
            auto_hide,
            reveal_tracker,
            monitors,
            ..
        } = &mut *state;
        apply_collapse_to_bubble_batch(
            collection,
            auto_hide,
            reveal_tracker,
            ids,
            is_auto,
            (monitors, dpi),
        )
    };
    if !targets.is_empty() {
        for (note_snapshot, _) in &targets {
            hide_opacity_popup_if_targeting(dispatcher, &note_snapshot.id);
        }
        save_notes_now(dispatcher);
        for (note_snapshot, clamped) in targets {
            open_or_focus_note_window(dispatcher, &note_snapshot, clamped, false);
        }
        sync_background_timers(dispatcher);
        if !is_auto || is_manager_visible(dispatcher) {
            refresh_manager_list(dispatcher);
        }
    }
}

fn collapse_note_to_bubble(dispatcher: &Rc<Dispatcher>, id: NoteId, is_auto: bool) {
    collapse_notes_to_bubble(dispatcher, &[id], is_auto);
}

fn hide_opacity_popup_if_targeting(dispatcher: &Rc<Dispatcher>, id: &str) {
    let should_hide = dispatcher
        .state
        .borrow()
        .opacity_popup
        .as_ref()
        .and_then(OpacityPopupWindow::active_note_id)
        .is_some_and(|active_id| active_id == id);
    if should_hide {
        hide_opacity_popup(dispatcher);
    }
}

fn hide_opacity_popup(dispatcher: &Rc<Dispatcher>) {
    let active_id = dispatcher
        .state
        .borrow()
        .opacity_popup
        .as_ref()
        .and_then(OpacityPopupWindow::active_note_id);
    if let Some(popup) = dispatcher.state.borrow().opacity_popup.as_ref() {
        popup.hide();
    }
    if let Some(id) = active_id
        && let Some(win) = dispatcher.state.borrow().note_windows.get(&id)
    {
        win.set_opacity_popup_open(false);
    }
}

fn open_opacity_popup_for_note(
    dispatcher: &Rc<Dispatcher>,
    id: NoteId,
    anchor_pt: Option<(i32, i32)>,
) {
    let info = {
        let state = dispatcher.state.borrow();
        if let Some((dismissed_id, dismissed_at)) = &state.last_opacity_dismiss
            && dismissed_id == &id
            && dismissed_at.elapsed() < OPACITY_POPUP_REOPEN_DEBOUNCE
        {
            return;
        }
        let is_dark = state
            .manager
            .as_ref()
            .map_or_else(is_system_dark_mode, ManagerWindow::is_dark_mode);
        state.collection.get(&id).and_then(|note| {
            if note.visibility == Visibility::Hidden {
                None
            } else {
                Some((
                    note.rect,
                    note.style.opacity,
                    note.style.theme.clone(),
                    state.settings.note_border_style,
                    is_dark,
                    state.monitors.clone(),
                    state.opacity_popup.is_none(),
                ))
            }
        })
    };
    let Some((rect, opacity, theme, border_style, is_dark, monitors, need_create)) = info else {
        return;
    };

    if need_create {
        let sink = make_opacity_popup_sink(dispatcher);
        match OpacityPopupWindow::create(sink) {
            Ok(popup) => {
                dispatcher.state.borrow_mut().opacity_popup = Some(popup);
            }
            Err(err) => {
                notify_toast(
                    dispatcher,
                    ToastKind::Error,
                    format!("Không thể mở thanh chỉnh độ trong suốt: {err}"),
                );
                return;
            }
        }
    }

    let prev_id = dispatcher
        .state
        .borrow()
        .opacity_popup
        .as_ref()
        .and_then(OpacityPopupWindow::active_note_id);
    if let Some(prev) = prev_id
        && prev != id
        && let Some(win) = dispatcher.state.borrow().note_windows.get(&prev)
    {
        win.set_opacity_popup_open(false);
    }

    {
        let state = dispatcher.state.borrow();
        if let Some(win) = state.note_windows.get(&id) {
            win.set_opacity_popup_open(true);
        }
        if let Some(popup) = state.opacity_popup.as_ref() {
            popup.show_for_note(
                id,
                opacity,
                &theme,
                border_style,
                is_dark,
                rect,
                &monitors,
                anchor_pt,
            );
        }
    }
}

fn handle_opacity_popup_event(dispatcher: &Rc<Dispatcher>, event: OpacityPopupEvent) {
    match event {
        OpacityPopupEvent::Preview { id, opacity } => {
            let state = dispatcher.state.borrow();
            if let Some(win) = state.note_windows.get(&id) {
                win.set_opacity(opacity);
            }
        }
        OpacityPopupEvent::Commit { id, opacity } => {
            flush_pending_saves_inner(dispatcher, false);
            let changed = {
                let mut state = dispatcher.state.borrow_mut();
                let updated = state
                    .collection
                    .update_opacity(&id, opacity, now_unix_secs());
                if updated {
                    let now = monotonic_ms(&state);
                    touch_auto_hide_if_visible(&mut state, &id, now);
                }
                if let Some(win) = state.note_windows.get(&id) {
                    win.set_opacity(opacity);
                }
                updated
            };
            if changed {
                save_notes_now(dispatcher);
            }
        }
        OpacityPopupEvent::Dismissed { id, deactivated } => {
            {
                let mut state = dispatcher.state.borrow_mut();
                if deactivated {
                    state.last_opacity_dismiss = Some((id.clone(), Instant::now()));
                }
                if let Some(win) = state.note_windows.get(&id) {
                    win.set_opacity_popup_open(false);
                }
            }
            hide_opacity_popup(dispatcher);
        }
    }
}

fn hide_single_note(dispatcher: &Rc<Dispatcher>, id: NoteId, always_refresh: bool) {
    flush_pending_saves_inner(dispatcher, false);
    hide_opacity_popup_if_targeting(dispatcher, &id);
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
        sync_background_timers(dispatcher);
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
            if changed {
                sync_background_timers(dispatcher);
                if is_manager_visible(dispatcher) {
                    refresh_manager_list(dispatcher);
                }
            }
        }
        NoteUiEvent::RectChanged { id, rect } => {
            let changed = {
                let mut state = dispatcher.state.borrow_mut();
                let now = monotonic_ms(&state);
                if state.collection.update_rect(&id, rect) {
                    touch_auto_hide_if_visible(&mut state, &id, now);
                    state.debouncer.mark_dirty(now);
                    true
                } else {
                    false
                }
            };
            if changed {
                sync_background_timers(dispatcher);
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
        NoteUiEvent::CollapseToBubble { id } => {
            collapse_note_to_bubble(dispatcher, id, false);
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
                sync_background_timers(dispatcher);
                if is_manager_visible(dispatcher) {
                    refresh_manager_list(dispatcher);
                }
            }
        }
        NoteUiEvent::CycleTheme { id } => {
            cycle_note_theme(dispatcher, id);
        }
        NoteUiEvent::OpenOpacityPopup { id, anchor_pt } => {
            open_opacity_popup_for_note(dispatcher, id, anchor_pt);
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

fn cycle_note_theme(dispatcher: &Rc<Dispatcher>, id: NoteId) {
    flush_pending_saves_inner(dispatcher, false);
    let next_theme_id = {
        let mut state = dispatcher.state.borrow_mut();
        let Some(current) = state.collection.get(&id).map(|n| n.style.theme.clone()) else {
            return;
        };
        let next = next_theme(&current).to_string();
        let updated = state
            .collection
            .update_theme(&id, next.clone(), now_unix_secs());
        if updated {
            let now = monotonic_ms(&state);
            touch_auto_hide_if_visible(&mut state, &id, now);
            Some(next)
        } else {
            None
        }
    };
    if let Some(theme) = next_theme_id {
        {
            let state = dispatcher.state.borrow();
            if let Some(win) = state.note_windows.get(&id) {
                win.set_theme(&theme);
            }
        }
        save_notes_now(dispatcher);
        if is_manager_visible(dispatcher) {
            refresh_manager_list(dispatcher);
        }
    }
}

fn apply_and_save_settings(dispatcher: &Rc<Dispatcher>, new_settings: AppSettings, toast_after: Option<&str>) {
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
                .filter(|n| matches!(n.visibility, Visibility::Expanded | Visibility::RolledUp))
                .map(|n| n.id.clone())
                .collect();
            state
                .auto_hide
                .reset_all(visible_ids.iter().map(String::as_str), now);
        }
        validated
    } else {
        prev_settings.clone()
    };

    let topmost_changed_ids = if save_err.is_none()
        && prev_settings.default_always_on_top != synced_settings.default_always_on_top
    {
        let mut state = dispatcher.state.borrow_mut();
        let ids = state
            .collection
            .apply_always_on_top_to_all(synced_settings.default_always_on_top);
        for id in &ids {
            if let Some(win) = state.note_windows.get(id) {
                win.set_always_on_top(synced_settings.default_always_on_top);
            }
        }
        ids
    } else {
        Vec::new()
    };
    if !topmost_changed_ids.is_empty() {
        save_notes_now(dispatcher);
    }

    {
        let state = dispatcher.state.borrow();
        if prev_settings.note_border_style != synced_settings.note_border_style {
            for win in state.note_windows.values() {
                win.set_border_style(synced_settings.note_border_style);
            }
        }
        if prev_settings.default_font_size != synced_settings.default_font_size {
            for win in state.note_windows.values() {
                win.set_font_size(synced_settings.default_font_size);
            }
        }
        if let Some(manager) = &state.manager {
            manager.sync_settings(&synced_settings);
            if save_err.is_none() && startup_err.is_none() {
                manager.notify_settings_saved();
            } else {
                manager.clear_saved_badge();
            }
        }
    }

    sync_background_timers(dispatcher);
    if prev_settings.auto_check_updates != synced_settings.auto_check_updates {
        sync_update_timers(dispatcher, false);
    }
    let encrypt_toggled = save_err.is_none() && prev_settings.encrypt_notes != synced_settings.encrypt_notes;
    if encrypt_toggled {
        save_notes_now(dispatcher);
    }

    if let Some(err) = save_err {
        notify_toast(
            dispatcher,
            ToastKind::Error,
            format!("Không thể lưu cài đặt vào settings.json: {err}"),
        );
    } else if let Some(err) = startup_err {
        notify_toast(
            dispatcher,
            ToastKind::Warning,
            format!("Đã lưu cài đặt nhưng không thể cập nhật khởi động cùng Windows: {err}"),
        );
    } else if encrypt_toggled {
        if synced_settings.encrypt_notes {
            notify_toast(
                dispatcher,
                ToastKind::Info,
                "Đã bật mã hóa DPAPI — ghi chú chỉ giải mã được trên tài khoản Windows này.",
            );
        } else {
            notify_toast(
                dispatcher,
                ToastKind::Success,
                "Đã tắt mã hóa DPAPI — ghi chú đã lưu lại dạng JSON thường.",
            );
        }
    } else if let Some(msg) = toast_after {
        notify_toast(dispatcher, ToastKind::Success, msg.to_string());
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
        ManagerUiEvent::CollapseToBubble(id) => {
            collapse_note_to_bubble(dispatcher, id, false);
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
                sync_background_timers(dispatcher);
                refresh_manager_list(dispatcher);
            }
        }
        ManagerUiEvent::HideNote(id) => {
            hide_single_note(dispatcher, id, true);
        }
        ManagerUiEvent::CycleNoteTheme(id) => {
            cycle_note_theme(dispatcher, id);
        }
        ManagerUiEvent::ShowAll => show_all_notes(dispatcher),
        ManagerUiEvent::HideAll => hide_all_notes(dispatcher),
        ManagerUiEvent::DeleteNote(id) => {
            flush_pending_saves_inner(dispatcher, false);
            hide_opacity_popup_if_targeting(dispatcher, &id);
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
                sync_background_timers(dispatcher);
            }
            refresh_manager_list(dispatcher);
            if deleted {
                notify_toast(dispatcher, ToastKind::Success, "Đã xóa ghi chú vĩnh viễn.");
            }
        }
        ManagerUiEvent::UpdateAction => {
            let maybe_info = dispatcher.state.borrow().available_update.clone();
            if let Some(info) = maybe_info {
                start_update_download(dispatcher, info);
            } else {
                start_update_check(dispatcher, true);
            }
        }
        ManagerUiEvent::OpenDataFolder => {
            let dir = dispatcher.state.borrow().store.dir().to_path_buf();
            if let Err(err) = std::process::Command::new("explorer.exe").arg(&dir).spawn() {
                notify_toast(
                    dispatcher,
                    ToastKind::Error,
                    format!("Không thể mở thư mục dữ liệu ({}): {err}", dir.display()),
                );
            }
        }
        ManagerUiEvent::SaveSettings(new_settings) => {
            apply_and_save_settings(dispatcher, new_settings, None);
        }
        ManagerUiEvent::ResetDefaultSettings => {
            let defaults = AppSettings::default_for_install_mode(is_running_from_installed_dir());
            apply_and_save_settings(
                dispatcher,
                defaults,
                Some("Đã khôi phục cài đặt mặc định."),
            );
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

fn perform_graceful_quit(dispatcher: &Rc<Dispatcher>) {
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
        TrayMenuCommand::Exit => perform_graceful_quit(dispatcher),
    }
}

fn sync_background_timers(dispatcher: &Rc<Dispatcher>) {
    let (owner_hwnd, want_save, want_autohide, want_reveal, cur_save, cur_autohide, cur_reveal) = {
        let mut state = dispatcher.state.borrow_mut();
        let owner = state.owner_hwnd;
        let has_visible = state
            .collection
            .all()
            .iter()
            .any(|n| matches!(n.visibility, Visibility::Expanded | Visibility::RolledUp));
        let has_auto_bubbled = state
            .collection
            .all()
            .iter()
            .any(|n| n.visibility == Visibility::Bubble && n.auto_bubbled);

        let want_save = state.debouncer.is_dirty();
        let want_autohide = state.settings.auto_hide_enabled && has_visible;
        let want_reveal = has_auto_bubbled;

        if !want_reveal {
            state.reveal_tracker.clear();
        }

        let prev = (
            state.save_timer_armed,
            state.autohide_timer_armed,
            state.reveal_timer_armed,
        );
        state.save_timer_armed = want_save;
        state.autohide_timer_armed = want_autohide;
        state.reveal_timer_armed = want_reveal;
        (owner, want_save, want_autohide, want_reveal, prev.0, prev.1, prev.2)
    };

    if owner_hwnd.0.is_null() {
        return;
    }
    // SAFETY: Checks `IsWindow` before arming/disarming Win32 timers on `owner_hwnd`.
    unsafe {
        if !IsWindow(Some(owner_hwnd)).as_bool() {
            return;
        }
        if want_save {
            let _ = SetTimer(Some(owner_hwnd), SAVE_TIMER_ID, SAVE_TIMER_DELAY_MS, None);
        } else if cur_save {
            let _ = KillTimer(Some(owner_hwnd), SAVE_TIMER_ID);
        }

        if want_autohide && !cur_autohide {
            let _ = SetTimer(
                Some(owner_hwnd),
                AUTO_HIDE_TIMER_ID,
                AUTO_HIDE_TIMER_INTERVAL_MS,
                None,
            );
        } else if !want_autohide && cur_autohide {
            let _ = KillTimer(Some(owner_hwnd), AUTO_HIDE_TIMER_ID);
        }

        if want_reveal && !cur_reveal {
            let _ = SetTimer(
                Some(owner_hwnd),
                AUTO_REVEAL_TIMER_ID,
                AUTO_REVEAL_TIMER_INTERVAL_MS,
                None,
            );
        } else if !want_reveal && cur_reveal {
            let _ = KillTimer(Some(owner_hwnd), AUTO_REVEAL_TIMER_ID);
        }
    }
}

fn handle_save_timer(dispatcher: &Rc<Dispatcher>) {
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
        let save_failed = {
            let state = dispatcher.state.borrow();
            state
                .store
                .save_notes_with_encryption(&file, state.settings.encrypt_notes)
                .is_err()
        };
        if save_failed {
            // Re-arm debouncer so transient locks retry after the standard delay without spinning.
            let mut state = dispatcher.state.borrow_mut();
            let now = monotonic_ms(&state);
            state.debouncer.mark_dirty(now);
        }
    }
    sync_background_timers(dispatcher);
}

fn handle_autoreveal_timer(dispatcher: &Rc<Dispatcher>) {
    let maybe_auto_bubbled = {
        let state = dispatcher.state.borrow();
        let now = monotonic_ms(&state);
        let candidates = collect_auto_bubbled_notes(&state.collection);
        if candidates.is_empty() {
            None
        } else {
            Some((now, candidates))
        }
    };
    let Some((now, auto_bubbled)) = maybe_auto_bubbled else {
        sync_background_timers(dispatcher);
        return;
    };

    let blocking_windows = enumerate_blocking_window_rects(std::process::id());
    let ready_ids = dispatcher.state.borrow_mut().reveal_tracker.poll_ready_to_reveal(
        &auto_bubbled,
        &blocking_windows,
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
            if is_manager_visible(dispatcher) {
                refresh_manager_list(dispatcher);
            }
        }
    }
    sync_background_timers(dispatcher);
}

fn handle_autohide_timer(dispatcher: &Rc<Dispatcher>) {
    let expired_ids = {
        let state = dispatcher.state.borrow();
        let now = monotonic_ms(&state);
        collect_expired_visible_ids(&state.collection, &state.auto_hide, now, &state.settings)
    };
    if !expired_ids.is_empty() {
        let blocking_windows = enumerate_blocking_window_rects(std::process::id());
        let covered_ids: Vec<NoteId> = {
            let state = dispatcher.state.borrow();
            expired_ids
                .into_iter()
                .filter(|id| {
                    state
                        .collection
                        .get(id)
                        .is_some_and(|note| !is_note_area_clear(note.rect, &blocking_windows))
                })
                .collect()
        };
        collapse_notes_to_bubble(dispatcher, &covered_ids, true);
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
    apply_data_events_inner(queue, collection, debouncer, now_secs, now_ms, false);
}

/// Applies queued data mutations (`ContentChanged`, `RectChanged`) while keeping non-data events
/// in order so a cancelled `WM_QUERYENDSESSION` does not drop pending UI actions.
fn apply_pending_data_events_preserving_others(
    queue: &mut VecDeque<AppEvent>,
    collection: &mut NoteCollection,
    debouncer: &mut SaveDebouncer,
    now_secs: i64,
    now_ms: u64,
) {
    apply_data_events_inner(queue, collection, debouncer, now_secs, now_ms, true);
}

fn apply_data_events_inner(
    queue: &mut VecDeque<AppEvent>,
    collection: &mut NoteCollection,
    debouncer: &mut SaveDebouncer,
    now_secs: i64,
    now_ms: u64,
    retain_other_events: bool,
) {
    let mut retained = if retain_other_events {
        VecDeque::with_capacity(queue.len())
    } else {
        VecDeque::new()
    };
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
            other => {
                if retain_other_events {
                    retained.push_back(other);
                }
            }
        }
    }
    if retain_other_events {
        *queue = retained;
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

/// Computes a DPI-scaled cascaded note rect offset from `anchor`, wrapping to top-left when
/// corner-clamped on `anchor`'s monitor.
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
    let margin = scale_dip(DEFAULT_SCREEN_MARGIN_DIP, safe_dpi);
    cascade_offset_or_wrap(anchor, width, height, step, margin, monitors)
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
            state.reveal_tracker.remove(&id);
            if let Some(note) = state.collection.get(&id) {
                let note_dpi = dpi_for_rect(note.rect);
                let clamped =
                    clamp_note_rect_for_visibility(note.rect, note.visibility, &state.monitors, note_dpi);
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
        sync_background_timers(dispatcher);
        if is_manager_visible(dispatcher) {
            refresh_manager_list(dispatcher);
        }
    }
}

fn hide_all_notes(dispatcher: &Rc<Dispatcher>) {
    flush_pending_saves_inner(dispatcher, false);
    hide_opacity_popup(dispatcher);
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
        sync_background_timers(dispatcher);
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
        let rect = match anchor {
            Some(anchor_rect) => {
                let dpi = dpi_for_rect(anchor_rect);
                cascade_rect_for_dpi(anchor_rect, &state.monitors, &state.settings, dpi)
            }
            None => {
                let primary = primary_monitor_or_fallback(&state.monitors);
                let dpi = dpi_for_point(
                    primary.left.saturating_add(primary.width() / 2),
                    primary.top.saturating_add(primary.height() / 2),
                );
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
    let (border_style, font_size) = {
        let s = dispatcher.state.borrow();
        (s.settings.note_border_style, s.settings.default_font_size)
    };
    let sink = make_note_sink(dispatcher);
    match NoteWindow::create(&note, border_style, font_size, sink) {
        Ok(win) => {
            win.show_and_focus(Visibility::Expanded);
            dispatcher
                .state
                .borrow_mut()
                .note_windows
                .insert(note.id.clone(), win);
        }
        Err(err) => {
            notify_toast(
                dispatcher,
                ToastKind::Error,
                format!("Không thể tạo cửa sổ ghi chú mới: {err}"),
            );
        }
    }

    sync_background_timers(dispatcher);
    if is_manager_visible(dispatcher) {
        refresh_manager_list(dispatcher);
    }
}

fn restore_existing_notes(dispatcher: &Rc<Dispatcher>) {
    let dpi = system_dpi();
    let (to_restore, clamped_any, border_style, font_size) = {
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
        (
            items,
            changed,
            state.settings.note_border_style,
            state.settings.default_font_size,
        )
    };

    if clamped_any {
        save_notes_now(dispatcher);
    }

    let sink = make_note_sink(dispatcher);
    for note in to_restore {
        match NoteWindow::create(&note, border_style, font_size, sink.clone()) {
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
}

fn open_or_focus_note_window(
    dispatcher: &Rc<Dispatcher>,
    note: &Note,
    rect: NoteRect,
    focus: bool,
) {
    let (exists, border_style, font_size) = {
        let state = dispatcher.state.borrow();
        (
            state.note_windows.contains_key(&note.id),
            state.settings.note_border_style,
            state.settings.default_font_size,
        )
    };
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
    match NoteWindow::create(note, border_style, font_size, sink) {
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
            notify_toast(
                dispatcher,
                ToastKind::Error,
                format!("Không thể mở cửa sổ ghi chú: {err}"),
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
    if let Some(toast) = &state.desktop_toast {
        toast.hide();
    }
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
    let err = {
        let state = dispatcher.state.borrow();
        state
            .store
            .save_notes_with_encryption(file, state.settings.encrypt_notes)
            .err()
    };
    if let Some(err) = err
        && !silent
    {
        let mut state = dispatcher.state.borrow_mut();
        let now = monotonic_ms(&state);
        state.debouncer.mark_dirty(now);
        drop(state);
        sync_background_timers(dispatcher);
        notify_toast(
            dispatcher,
            ToastKind::Error,
            format!("Không thể lưu dữ liệu vào notes.json: {err}"),
        );
    }
}

fn flush_pending_saves_silent_with_retry(dispatcher: &Rc<Dispatcher>) {
    let maybe_file = {
        let mut state = dispatcher.state.borrow_mut();
        if state.debouncer.flush_now() {
            Some(state.collection.to_file())
        } else {
            None
        }
    };
    if let Some(file) = maybe_file {
        let save_failed = {
            let state = dispatcher.state.borrow();
            state
                .store
                .save_notes_with_encryption(&file, state.settings.encrypt_notes)
                .is_err()
        };
        if save_failed && !dispatcher.quitting.get() {
            let mut state = dispatcher.state.borrow_mut();
            let now = monotonic_ms(&state);
            state.debouncer.mark_dirty(now);
            drop(state);
            sync_background_timers(dispatcher);
        }
    }
}

fn is_session_ending(wparam: WPARAM) -> bool {
    wparam.0 != 0
}

fn flush_for_session_end(dispatcher: &Rc<Dispatcher>, ending_session: bool) {
    if ending_session {
        dispatcher.quitting.set(true);
    }

    match (
        dispatcher.queue.try_borrow_mut(),
        dispatcher.state.try_borrow_mut(),
    ) {
        (Ok(mut queue), Ok(mut state)) => {
            let now_ms = monotonic_ms(&state);
            if !queue.is_empty() {
                let now_secs = now_unix_secs();
                let ControllerState {
                    collection,
                    debouncer,
                    ..
                } = &mut *state;
                if ending_session {
                    apply_pending_data_events(&mut queue, collection, debouncer, now_secs, now_ms);
                } else {
                    apply_pending_data_events_preserving_others(
                        &mut queue, collection, debouncer, now_secs, now_ms,
                    );
                }
            }
            if state.debouncer.flush_now() {
                let file = state.collection.to_file();
                let encrypt = state.settings.encrypt_notes;
                if state
                    .store
                    .save_notes_with_encryption(&file, encrypt)
                    .is_err()
                    && !ending_session
                {
                    state.debouncer.mark_dirty(now_ms);
                }
            }
        }
        (Ok(mut queue), Err(_)) if !ending_session => {
            queue.push_back(AppEvent::FlushSilent);
        }
        _ => {}
    }

    if ending_session {
        // SAFETY: Requests clean exit from the UI thread's `GetMessageW` loop as Windows ends
        // the session.
        unsafe {
            PostQuitMessage(0);
        }
    }
}

fn show_deferred_warnings(dispatcher: &Rc<Dispatcher>) {
    let warnings = std::mem::take(&mut dispatcher.state.borrow_mut().deferred_warnings);
    for warning in warnings {
        notify_toast(dispatcher, ToastKind::Warning, warning);
    }
}

fn sync_update_timers(dispatcher: &Rc<Dispatcher>, arm_startup: bool) {
    let (owner_hwnd, enabled) = {
        let state = dispatcher.state.borrow();
        (state.owner_hwnd, state.settings.auto_check_updates)
    };
    if owner_hwnd.0.is_null() {
        return;
    }
    // SAFETY: `owner_hwnd` is checked live before managing update timers.
    unsafe {
        if !IsWindow(Some(owner_hwnd)).as_bool() {
            return;
        }
        if enabled {
            if arm_startup {
                let _ = SetTimer(
                    Some(owner_hwnd),
                    UPDATE_STARTUP_TIMER_ID,
                    UPDATE_STARTUP_DELAY_MS,
                    None,
                );
            }
            let _ = SetTimer(
                Some(owner_hwnd),
                UPDATE_PERIODIC_TIMER_ID,
                UPDATE_PERIODIC_INTERVAL_MS,
                None,
            );
        } else {
            let _ = KillTimer(Some(owner_hwnd), UPDATE_STARTUP_TIMER_ID);
            let _ = KillTimer(Some(owner_hwnd), UPDATE_PERIODIC_TIMER_ID);
        }
    }
}

fn sync_update_status(dispatcher: &Rc<Dispatcher>, status: UpdateUiStatus) {
    let state = dispatcher.state.borrow();
    if let Some(manager) = &state.manager {
        manager.set_update_status(status);
    }
}

fn start_update_check(dispatcher: &Rc<Dispatcher>, manual: bool) {
    let (owner_raw, tx, alive, installed_mode) = {
        let mut state = dispatcher.state.borrow_mut();
        if matches!(
            state.update_status,
            UpdateUiStatus::Checking | UpdateUiStatus::Downloading { .. }
        ) {
            return;
        }
        if !manual && state.available_update.is_some() {
            return;
        }
        state.update_status = UpdateUiStatus::Checking;
        (
            state.owner_hwnd.0 as usize,
            state.update_tx.clone(),
            Arc::clone(&state.alive),
            state.installed_mode,
        )
    };
    sync_update_status(dispatcher, UpdateUiStatus::Checking);

    std::thread::spawn(move || {
        let result = check_latest_release(APP_VERSION, installed_mode);
        let _ = tx.send(UpdateWorkerMsg::CheckDone { manual, result });
        if alive.load(Ordering::Acquire) && owner_raw != 0 {
            let hwnd = HWND(owner_raw as *mut c_void);
            // SAFETY: `hwnd` is alive per `alive` flag; posts a custom app message to the UI thread.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_UPDATE_WORKER, WPARAM(0), LPARAM(0));
            }
        }
    });
}

fn start_update_download(dispatcher: &Rc<Dispatcher>, info: UpdateInfo) {
    flush_pending_saves_inner(dispatcher, false);
    let version = info.version.clone();
    let expected_sha256 = info.asset.sha256.clone();
    let (owner_raw, tx, alive, installed_mode) = {
        let mut state = dispatcher.state.borrow_mut();
        if matches!(
            state.update_status,
            UpdateUiStatus::Checking | UpdateUiStatus::Downloading { .. }
        ) {
            return;
        }
        state.update_status = UpdateUiStatus::Downloading {
            version: version.clone(),
        };
        (
            state.owner_hwnd.0 as usize,
            state.update_tx.clone(),
            Arc::clone(&state.alive),
            state.installed_mode,
        )
    };
    sync_update_status(dispatcher, UpdateUiStatus::Downloading { version });

    std::thread::spawn(move || {
        let result = download_and_prepare_update(&info, APP_VERSION, installed_mode);
        let _ = tx.send(UpdateWorkerMsg::DownloadDone {
            expected_sha256,
            result,
        });
        if alive.load(Ordering::Acquire) && owner_raw != 0 {
            let hwnd = HWND(owner_raw as *mut c_void);
            // SAFETY: `hwnd` is alive per `alive` flag; posts completion back to the UI thread.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_UPDATE_WORKER, WPARAM(0), LPARAM(0));
            }
        }
    });
}

fn handle_update_worker_ready(dispatcher: &Rc<Dispatcher>) {
    let msgs: Vec<UpdateWorkerMsg> = {
        let state = dispatcher.state.borrow();
        let mut collected = Vec::new();
        while let Ok(msg) = state.update_rx.try_recv() {
            collected.push(msg);
        }
        collected
    };

    for msg in msgs {
        match msg {
            UpdateWorkerMsg::CheckDone { manual, result } => match result {
                Ok(Some(info)) => {
                    let version = info.version.clone();
                    {
                        let mut state = dispatcher.state.borrow_mut();
                        state.available_update = Some(info);
                        state.update_status = UpdateUiStatus::Available {
                            version: version.clone(),
                        };
                    }
                    sync_update_status(
                        dispatcher,
                        UpdateUiStatus::Available {
                            version: version.clone(),
                        },
                    );
                    notify_toast_impl(
                        dispatcher,
                        ToastKind::Info,
                        format!("Đã có RiNotes v{version} — Nhấn để mở Cài đặt và cập nhật."),
                        true,
                    );
                }
                Ok(None) => {
                    {
                        let mut state = dispatcher.state.borrow_mut();
                        state.available_update = None;
                        state.update_status = UpdateUiStatus::UpToDate;
                    }
                    sync_update_status(dispatcher, UpdateUiStatus::UpToDate);
                    if manual {
                        notify_toast(
                            dispatcher,
                            ToastKind::Success,
                            format!("Bạn đang dùng phiên bản mới nhất (v{APP_VERSION})."),
                        );
                    }
                }
                Err(err) => {
                    let next_status = if manual {
                        UpdateUiStatus::Error(err.clone())
                    } else {
                        UpdateUiStatus::Idle
                    };
                    dispatcher.state.borrow_mut().update_status = next_status.clone();
                    sync_update_status(dispatcher, next_status);
                    if manual {
                        notify_toast(
                            dispatcher,
                            ToastKind::Error,
                            format!("Không thể kiểm tra cập nhật: {err}"),
                        );
                    }
                }
            },
            UpdateWorkerMsg::DownloadDone {
                expected_sha256,
                result,
            } => match result {
                Ok(staged_path) => {
                    flush_pending_saves_inner(dispatcher, false);
                    let installed_mode = dispatcher.state.borrow().installed_mode;
                    match launch_prepared_update(&staged_path, &expected_sha256, installed_mode) {
                        Ok(()) => {
                            perform_graceful_quit(dispatcher);
                            return;
                        }
                        Err(err) => {
                            let status = UpdateUiStatus::Error(err.clone());
                            dispatcher.state.borrow_mut().update_status = status.clone();
                            sync_update_status(dispatcher, status);
                            notify_toast(dispatcher, ToastKind::Error, err);
                        }
                    }
                }
                Err(err) => {
                    let status = UpdateUiStatus::Error(err.clone());
                    dispatcher.state.borrow_mut().update_status = status.clone();
                    sync_update_status(dispatcher, status);
                    notify_toast(
                        dispatcher,
                        ToastKind::Error,
                        format!("Tải bản cập nhật thất bại: {err}"),
                    );
                }
            },
        }
    }
}

fn notify_toast(dispatcher: &Rc<Dispatcher>, kind: ToastKind, message: impl Into<String>) {
    notify_toast_impl(dispatcher, kind, message, false);
}

fn notify_toast_impl(
    dispatcher: &Rc<Dispatcher>,
    kind: ToastKind,
    message: impl Into<String>,
    force_desktop_when_hidden: bool,
) {
    let message = message.into();
    let (mgr_visible, need_desktop_toast, need_create_toast, is_dark, primary) = {
        let state = dispatcher.state.borrow();
        let mgr_visible = state
            .manager
            .as_ref()
            .is_some_and(ManagerWindow::is_visible);
        if let Some(manager) = &state.manager {
            manager.show_toast(kind, message.clone());
        }
        let want_desktop = !mgr_visible
            && (force_desktop_when_hidden || matches!(kind, ToastKind::Warning | ToastKind::Error));
        let is_dark = state
            .manager
            .as_ref()
            .map_or_else(is_system_dark_mode, ManagerWindow::is_dark_mode);
        let primary = primary_monitor_or_fallback(&state.monitors);
        (
            mgr_visible,
            want_desktop,
            want_desktop && state.desktop_toast.is_none(),
            is_dark,
            primary,
        )
    };
    if mgr_visible || !need_desktop_toast {
        return;
    }
    if need_create_toast {
        let sink = make_desktop_toast_sink(dispatcher);
        if let Ok(toast_win) = DesktopToastWindow::create(sink) {
            dispatcher.state.borrow_mut().desktop_toast = Some(toast_win);
        }
    }
    let duration_ms = match kind {
        ToastKind::Warning => 6500,
        ToastKind::Error => 8000,
        _ => 4000,
    };
    if let Some(toast_win) = dispatcher.state.borrow().desktop_toast.as_ref() {
        toast_win.show(kind, &message, is_dark, primary, duration_ms);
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
        graceful_quit_msg: graceful_quit_message_id(),
        taskbar_created_msg: taskbar_created_message_id(),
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
            match wparam.0 {
                SAVE_TIMER_ID => dispatch_from_owner(hwnd, AppEvent::SaveTimer),
                AUTO_HIDE_TIMER_ID => dispatch_from_owner(hwnd, AppEvent::AutoHideTimer),
                AUTO_REVEAL_TIMER_ID => dispatch_from_owner(hwnd, AppEvent::AutoRevealTimer),
                UPDATE_STARTUP_TIMER_ID => dispatch_from_owner(hwnd, AppEvent::UpdateStartupTimer),
                UPDATE_PERIODIC_TIMER_ID => dispatch_from_owner(hwnd, AppEvent::UpdatePeriodicTimer),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            dispatch_from_owner(hwnd, AppEvent::DisplayChanged);
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            if let Some(dispatcher) = owner_state(hwnd).and_then(|s| s.dispatcher.upgrade()) {
                flush_for_session_end(&dispatcher, false);
            }
            LRESULT(1)
        }
        WM_ENDSESSION => {
            if is_session_ending(wparam)
                && let Some(dispatcher) = owner_state(hwnd).and_then(|s| s.dispatcher.upgrade())
            {
                flush_for_session_end(&dispatcher, true);
            }
            LRESULT(0)
        }
        WM_APP_SHOW_WARNINGS => {
            dispatch_from_owner(hwnd, AppEvent::ShowWarnings);
            LRESULT(0)
        }
        WM_APP_UPDATE_WORKER => {
            dispatch_from_owner(hwnd, AppEvent::UpdateWorkerReady);
            LRESULT(0)
        }
        other => {
            let matched = owner_state(hwnd).and_then(|s| {
                if s.wakeup_msg != 0 && other == s.wakeup_msg {
                    Some(AppEvent::Wakeup)
                } else if s.graceful_quit_msg != 0 && other == s.graceful_quit_msg {
                    Some(AppEvent::GracefulQuit)
                } else if s.taskbar_created_msg != 0 && other == s.taskbar_created_msg {
                    Some(AppEvent::TaskbarCreated)
                } else {
                    None
                }
            });
            if let Some(event) = matched {
                dispatch_from_owner(hwnd, event);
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

    #[test]
    fn collect_auto_bubbled_notes_excludes_manually_bubbled_and_non_bubble_notes() {
        let mut collection = NoteCollection::default();
        let settings = AppSettings::default();
        let rect = NoteRect {
            x: 20,
            y: 40,
            width: 280,
            height: 260,
        };

        collection.create_note("auto_b".into(), rect, 100, &settings);
        collection.collapse_to_bubble_with_mode("auto_b", true);
        collection.create_note("manual_b".into(), rect, 100, &settings);
        collection.collapse_to_bubble_with_mode("manual_b", false);
        collection.create_note("expanded_id".into(), rect, 100, &settings);
        collection.create_note("hidden_id".into(), rect, 100, &settings);
        collection.hide_note("hidden_id");

        let candidates = collect_auto_bubbled_notes(&collection);
        assert_eq!(candidates, vec![("auto_b".to_string(), rect)]);
    }

    #[test]
    fn apply_collapse_to_bubble_batch_collapses_multiple_notes_and_tracks_auto_flag() {
        let monitor = MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let settings = AppSettings::default();
        let normal_rect = NoteRect {
            x: 100,
            y: 120,
            width: 280,
            height: 260,
        };
        let offscreen_rect = NoteRect {
            x: 2050,
            y: 1200,
            width: 280,
            height: 260,
        };

        let mut collection = NoteCollection::default();
        collection.create_note("exp1".into(), offscreen_rect, 100, &settings);
        collection.create_note("exp2".into(), normal_rect, 100, &settings);
        collection.create_note("rolled".into(), normal_rect, 100, &settings);
        collection.toggle_roll_up("rolled");
        collection.create_note("bubble_old".into(), normal_rect, 100, &settings);
        collection.collapse_to_bubble("bubble_old");
        collection.create_note("hidden_id".into(), normal_rect, 100, &settings);
        collection.hide_note("hidden_id");

        let mut auto_hide = AutoHideTracker::default();
        let mut reveal_tracker = DockRevealTracker::default();
        for id in ["exp1", "exp2", "rolled"] {
            auto_hide.touch(id, 0);
        }
        assert!(
            reveal_tracker
                .poll_ready_to_reveal(&[("exp1".to_string(), normal_rect)], &[], 100, 1500)
                .is_empty()
        );

        let batch_ids = vec![
            "exp1".to_string(),
            "exp2".to_string(),
            "rolled".to_string(),
            "bubble_old".to_string(),
            "hidden_id".to_string(),
        ];
        let targets = apply_collapse_to_bubble_batch(
            &mut collection,
            &mut auto_hide,
            &mut reveal_tracker,
            &batch_ids,
            true,
            (&[monitor], 96),
        );

        let target_ids: Vec<&str> = targets.iter().map(|(n, _)| n.id.as_str()).collect();
        assert_eq!(target_ids, vec!["exp1", "exp2", "rolled"]);
        assert_eq!(
            targets[0].1,
            NoteRect {
                x: 1920 - BUBBLE_SIZE_DIP,
                y: 1080 - BUBBLE_SIZE_DIP,
                width: 280,
                height: 260,
            }
        );
        for id in ["exp1", "exp2", "rolled"] {
            assert!(collection.get(id).unwrap().auto_bubbled);
        }
        assert!(!collection.get("bubble_old").unwrap().auto_bubbled);
        assert!(
            auto_hide
                .collect_expired(&batch_ids, 10 * 60_000, true, 1)
                .is_empty()
        );
        assert!(
            reveal_tracker
                .poll_ready_to_reveal(&[("exp1".to_string(), normal_rect)], &[], 1700, 1500)
                .is_empty()
        );

        collection.create_note("manual_exp".into(), normal_rect, 100, &settings);
        let manual_targets = apply_collapse_to_bubble_batch(
            &mut collection,
            &mut auto_hide,
            &mut reveal_tracker,
            &["manual_exp".to_string()],
            false,
            (&[monitor], 96),
        );
        assert_eq!(manual_targets.len(), 1);
        assert_eq!(
            collection.get("manual_exp").unwrap().visibility,
            Visibility::Bubble
        );
        assert!(!collection.get("manual_exp").unwrap().auto_bubbled);
    }

    #[test]
    fn apply_pending_data_events_preserving_others_applies_data_and_keeps_ui_events() {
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
            x: 140,
            y: 90,
            width: 300,
            height: 280,
        };
        let mut queue = VecDeque::from([
            AppEvent::TrayContextMenu,
            AppEvent::Note(NoteUiEvent::ContentChanged {
                id: id.clone(),
                content: "Saved on query end session".to_string(),
            }),
            AppEvent::Manager(ManagerUiEvent::NewNote),
            AppEvent::Note(NoteUiEvent::RectChanged {
                id: id.clone(),
                rect: moved_rect,
            }),
            AppEvent::Note(NoteUiEvent::OpenManager),
        ]);
        let mut debouncer = SaveDebouncer::new(DEFAULT_SAVE_DELAY_MS);

        apply_pending_data_events_preserving_others(
            &mut queue,
            &mut collection,
            &mut debouncer,
            200,
            1000,
        );

        assert_eq!(queue.len(), 3);
        assert!(matches!(queue[0], AppEvent::TrayContextMenu));
        assert!(matches!(queue[1], AppEvent::Manager(ManagerUiEvent::NewNote)));
        assert!(matches!(
            queue[2],
            AppEvent::Note(NoteUiEvent::OpenManager)
        ));
        assert!(debouncer.flush_now());
        let note = collection.get(&id).expect("note should exist");
        assert_eq!(note.content, "Saved on query end session");
        assert_eq!(note.rect, moved_rect);
    }

    #[test]
    fn is_session_ending_distinguishes_cancelled_and_confirmed_shutdown() {
        assert!(!is_session_ending(WPARAM(0)));
        assert!(is_session_ending(WPARAM(1)));
    }
}
