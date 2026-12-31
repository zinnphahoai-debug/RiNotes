#![windows_subsystem = "windows"]

use std::process::ExitCode;

use rinotes_platform::instance::{
    SINGLE_INSTANCE_MUTEX_NAME, SingleInstanceGuard, broadcast_wakeup, wakeup_message_id,
};
use rinotes_platform::storage::DataStore;
use rinotes_ui::controller::AppController;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{PCWSTR, w};

fn show_error(message: &str) {
    let mut wide: Vec<u16> = message.encode_utf16().collect();
    wide.push(0);
    // SAFETY: `wide` is a NUL-terminated UTF-16 buffer alive for the duration of `MessageBoxW`.
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(wide.as_ptr()),
            w!("RiNotes"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn acquire_single_instance(wait_after_update: bool) -> std::io::Result<Option<SingleInstanceGuard>> {
    if !wait_after_update {
        return SingleInstanceGuard::acquire(SINGLE_INSTANCE_MUTEX_NAME);
    }
    for attempt in 0..66 {
        match SingleInstanceGuard::acquire(SINGLE_INSTANCE_MUTEX_NAME)? {
            Some(guard) => return Ok(Some(guard)),
            None if attempt < 65 => {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            None => return Ok(None),
        }
    }
    Ok(None)
}

fn main() -> ExitCode {
    // SAFETY: Setting process DPI awareness takes a predefined system handle constant and must
    // run before creating any windows. Errors are ignored if already set by a manifest.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    rinotes_platform::updater::cleanup_stale_update_artifacts();

    let wait_after_update = std::env::args_os().skip(1).any(|arg| arg == "--after-update");

    let _instance_guard = match acquire_single_instance(wait_after_update) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            broadcast_wakeup();
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            show_error(&format!("Không thể khởi tạo khóa đơn phiên bản: {err}"));
            return ExitCode::FAILURE;
        }
    };

    let store = match DataStore::resolve_default() {
        Ok(store) => store,
        Err(err) => {
            show_error(&format!("Không thể xác định thư mục lưu dữ liệu: {err}"));
            return ExitCode::FAILURE;
        }
    };

    let controller = match AppController::start(store, wakeup_message_id()) {
        Ok(controller) => controller,
        Err(err) => {
            show_error(&format!("Không thể khởi động RiNotes: {err}"));
            return ExitCode::FAILURE;
        }
    };

    let exit_code = controller.run_message_loop();

    ExitCode::from((exit_code & 0xFF) as u8)
}
