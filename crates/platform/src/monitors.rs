use rinotes_core::geometry::MonitorRect;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::core::BOOL;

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
        // SAFETY: Caller `enumerate_monitor_work_areas` passes a valid `&mut Vec<MonitorRect>`
        // cast to `LPARAM` and `EnumDisplayMonitors` invokes this callback synchronously.
        let areas = unsafe { &mut *(lparam.0 as *mut Vec<MonitorRect>) };
        areas.push(MonitorRect {
            left: work.left,
            top: work.top,
            right: work.right,
            bottom: work.bottom,
        });
    }

    BOOL(1)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
