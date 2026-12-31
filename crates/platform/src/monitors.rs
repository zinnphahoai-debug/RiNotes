use std::ffi::c_void;

use rinotes_core::geometry::MonitorRect;
use rinotes_core::model::NoteRect;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, MONITORINFOF_PRIMARY, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
use windows::core::BOOL;

/// Returns the effective DPI for the monitor nearest to screen-space point `(x, y)`.
pub fn dpi_for_point(x: i32, y: i32) -> u32 {
    let pt = POINT { x, y };
    // SAFETY: `MonitorFromPoint` accepts plain value parameters.
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    dpi_for_hmonitor(hmon)
}

/// Returns the effective DPI for the monitor containing the largest overlap with `rect`.
pub fn dpi_for_rect(rect: NoteRect) -> u32 {
    let rc = RECT {
        left: rect.x,
        top: rect.y,
        right: rect.x.saturating_add(rect.width.max(1)),
        bottom: rect.y.saturating_add(rect.height.max(1)),
    };
    // SAFETY: `rc` is valid stack storage for the synchronous `MonitorFromRect` call.
    let hmon = unsafe { MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST) };
    dpi_for_hmonitor(hmon)
}

fn dpi_for_hmonitor(hmon: HMONITOR) -> u32 {
    if !hmon.0.is_null() {
        let mut dpi_x: u32 = 0;
        let mut dpi_y: u32 = 0;
        // SAFETY: `hmon` is valid and `dpi_x` / `dpi_y` are writable stack out-parameters.
        if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_ok()
            && dpi_x > 0
        {
            return dpi_x;
        }
    }
    // SAFETY: `GetDpiForSystem` takes no pointers.
    match unsafe { GetDpiForSystem() } {
        0 => 96,
        dpi => dpi,
    }
}

/// Enumerates the work area rectangles of all active display monitors.
pub fn enumerate_monitor_work_areas() -> Vec<MonitorRect> {
    let mut work_areas: Vec<MonitorRect> = Vec::new();
    let ptr: *mut Vec<MonitorRect> = &mut work_areas;

    // SAFETY: `ptr` points to the stack-local `work_areas` vector, which lives for the entire
    // synchronous duration of `EnumDisplayMonitors`. The callback only accesses it on this thread.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor_work_area),
            LPARAM(ptr as isize),
        );
    }

    work_areas
}

fn push_monitor_area(areas: &mut Vec<MonitorRect>, is_primary: bool, rect: MonitorRect) {
    if is_primary {
        areas.insert(0, rect);
    } else {
        areas.push(rect);
    }
}

/// Callback invoked synchronously by `EnumDisplayMonitors` for each active monitor.
///
/// # Safety
/// `lparam` must be a valid non-null pointer to a `Vec<MonitorRect>` alive for the duration of
/// the `EnumDisplayMonitors` call.
unsafe extern "system" fn collect_monitor_work_area(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };

    // SAFETY: `info.cbSize` is properly initialized to `size_of::<MONITORINFO>()`, and
    // `hmonitor` is supplied by `EnumDisplayMonitors`.
    if unsafe { GetMonitorInfoW(hmonitor, &mut info) }.as_bool() && lparam.0 != 0 {
        let work = info.rcWork;
        let is_primary = (info.dwFlags & MONITORINFOF_PRIMARY) != 0;
        // SAFETY: Caller `enumerate_monitor_work_areas` passes a valid `&mut Vec<MonitorRect>`
        // cast to `LPARAM` and `EnumDisplayMonitors` invokes this callback synchronously.
        let areas = unsafe { &mut *(lparam.0 as *mut Vec<MonitorRect>) };
        push_monitor_area(
            areas,
            is_primary,
            MonitorRect {
                left: work.left,
                top: work.top,
                right: work.right,
                bottom: work.bottom,
            },
        );
    }

    BOOL(1)
}

struct BlockingWindowCollector {
    self_pid: u32,
    rects: Vec<MonitorRect>,
}

/// Returns `true` for Windows desktop/shell chrome window classes that never count as user apps.
fn is_ignored_shell_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TaskListThumbnailWnd"
            | "Windows.UI.Core.CoreWindow"
            | "ApplicationManager_DesktopShellWindow"
            | "ForegroundStaging"
            | "EdgeUiInputTopWndClass"
    )
}

/// Enumerates visible, non-minimized, non-cloaked top-level app window rects owned by other processes.
pub fn enumerate_blocking_window_rects(self_pid: u32) -> Vec<MonitorRect> {
    let mut collector = BlockingWindowCollector {
        self_pid,
        rects: Vec::new(),
    };
    let ptr: *mut BlockingWindowCollector = &mut collector;

    // SAFETY: `ptr` points to stack-local `collector`, which lives for the entire synchronous
    // duration of `EnumWindows` and is only accessed on this thread.
    unsafe {
        let _ = EnumWindows(Some(collect_blocking_window), LPARAM(ptr as isize));
    }

    collector.rects
}

/// Callback invoked synchronously by `EnumWindows` for each top-level window.
///
/// # Safety
/// `lparam` must be a valid non-null pointer to a `BlockingWindowCollector` alive for the duration
/// of the `EnumWindows` call.
unsafe extern "system" fn collect_blocking_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    // SAFETY: `hwnd` is supplied by `EnumWindows`.
    if unsafe { !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() } {
        return BOOL(1);
    }

    // SAFETY: Caller `enumerate_blocking_window_rects` passes a live `&mut BlockingWindowCollector`.
    let collector = unsafe { &mut *(lparam.0 as *mut BlockingWindowCollector) };

    let mut pid: u32 = 0;
    // SAFETY: `hwnd` is valid and `pid` is writable stack storage.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 || pid == collector.self_pid {
        return BOOL(1);
    }

    let mut cloaked: u32 = 0;
    // SAFETY: `cloaked` is writable 4-byte storage matching `DWMWA_CLOAKED`.
    let cloaked_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    }
    .is_ok();
    if cloaked_ok && cloaked != 0 {
        return BOOL(1);
    }

    // SAFETY: `hwnd` is valid; reading extended style flags has no pointer side effects.
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 || (ex_style & WS_EX_TRANSPARENT.0) != 0 {
        return BOOL(1);
    }

    let mut class_buf = [0u16; 128];
    // SAFETY: `class_buf` is a writable UTF-16 slice passed to `GetClassNameW`.
    let class_len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
    if class_len > 0 {
        let len = (class_len as usize).min(class_buf.len());
        let class_name = String::from_utf16_lossy(&class_buf[..len]);
        if is_ignored_shell_class(&class_name) {
            return BOOL(1);
        }
    }

    let mut rect = RECT::default();
    // SAFETY: `rect` is writable stack storage matching `DWMWA_EXTENDED_FRAME_BOUNDS`.
    let got_dwm = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut RECT).cast::<c_void>(),
            size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if !got_dwm {
        // SAFETY: `hwnd` is valid and `rect` is writable stack storage.
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return BOOL(1);
        }
    }

    if rect.right.saturating_sub(rect.left) <= 1 || rect.bottom.saturating_sub(rect.top) <= 1 {
        return BOOL(1);
    }

    collector.rects.push(MonitorRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    });
    BOOL(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_ignored_shell_class_filters_desktop_and_keeps_app_classes() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "NotifyIconOverflowWindow",
            "TaskListThumbnailWnd",
            "Windows.UI.Core.CoreWindow",
            "ApplicationManager_DesktopShellWindow",
            "ForegroundStaging",
            "EdgeUiInputTopWndClass",
        ] {
            assert!(is_ignored_shell_class(class), "expected ignored: {class}");
        }
        assert!(!is_ignored_shell_class("Chrome_WidgetWin_1"));
        assert!(!is_ignored_shell_class("Notepad"));
        assert!(!is_ignored_shell_class("CabinetWClass"));
    }

    #[test]
    fn enumerate_monitor_work_areas_returns_at_least_one_valid_monitor() {
        let monitors = enumerate_monitor_work_areas();
        assert!(
            !monitors.is_empty(),
            "expected at least one active monitor work area"
        );
        for mon in monitors {
            assert!(mon.width() > 0, "monitor width must be positive: {mon:?}");
            assert!(mon.height() > 0, "monitor height must be positive: {mon:?}");
        }
    }

    #[test]
    fn push_monitor_area_places_primary_first_and_preserves_secondary_order() {
        let left_secondary = MonitorRect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let primary = MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let right_secondary = MonitorRect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };

        let mut areas = Vec::new();
        push_monitor_area(&mut areas, false, left_secondary);
        push_monitor_area(&mut areas, true, primary);
        push_monitor_area(&mut areas, false, right_secondary);

        assert_eq!(areas, vec![primary, left_secondary, right_secondary]);
    }
}
