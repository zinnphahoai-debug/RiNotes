use std::io;
use std::sync::OnceLock;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, PostMessageW, RegisterWindowMessageW,
};
use windows::core::PCWSTR;

use crate::raii::OwnedHandle;
use crate::to_wide_null;

pub const SINGLE_INSTANCE_MUTEX_NAME: &str = "Local\\RiNotesSingleInstance";
pub const WAKEUP_MSG_NAME: &str = "RiNotesWakeupExistingInstance";
pub const GRACEFUL_QUIT_MSG_NAME: &str = "RiNotesGracefulQuit";

static WAKEUP_MSG_ID: OnceLock<u32> = OnceLock::new();
static GRACEFUL_QUIT_MSG_ID: OnceLock<u32> = OnceLock::new();

/// Holds the named mutex enforcing a single running instance of RiNotes.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    _handle: OwnedHandle,
}

impl SingleInstanceGuard {
    /// Attempts to acquire the named single-instance mutex.
    ///
    /// Returns `Ok(None)` if another instance already owns the mutex.
    pub fn acquire(mutex_name: &str) -> io::Result<Option<Self>> {
        if mutex_name.is_empty() || mutex_name.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "mutex name must be non-empty and contain no interior NUL bytes",
            ));
        }

        let wide = to_wide_null(mutex_name);

        // SAFETY: `wide` is a valid NUL-terminated UTF-16 buffer alive during `CreateMutexW`.
        // The returned handle (if `Ok`) is immediately wrapped in `OwnedHandle`.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }
            .map_err(crate::win32_io_error)?;
        // SAFETY: `GetLastError` reads the calling thread's last-error code set by `CreateMutexW`.
        let last_err = unsafe { GetLastError() };
        let owned = OwnedHandle::new(handle);

        if last_err == ERROR_ALREADY_EXISTS {
            return Ok(None);
        }

        Ok(Some(Self { _handle: owned }))
    }
}

/// Returns the registered window message ID used to wake an existing instance.
pub fn wakeup_message_id() -> u32 {
    *WAKEUP_MSG_ID.get_or_init(|| {
        let wide = to_wide_null(WAKEUP_MSG_NAME);
        // SAFETY: `wide` is a valid NUL-terminated UTF-16 string alive during the call.
        unsafe { RegisterWindowMessageW(PCWSTR(wide.as_ptr())) }
    })
}

/// Returns the registered window message ID used by Setup/Uninstall to request a clean flush & exit.
pub fn graceful_quit_message_id() -> u32 {
    *GRACEFUL_QUIT_MSG_ID.get_or_init(|| {
        let wide = to_wide_null(GRACEFUL_QUIT_MSG_NAME);
        // SAFETY: `wide` is a valid NUL-terminated UTF-16 string alive during the call.
        unsafe { RegisterWindowMessageW(PCWSTR(wide.as_ptr())) }
    })
}

/// Returns the standard Windows `TaskbarCreated` message ID broadcast after `explorer.exe` restarts.
pub fn taskbar_created_message_id() -> u32 {
    let wide = to_wide_null("TaskbarCreated");
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string alive during the call.
    unsafe { RegisterWindowMessageW(PCWSTR(wide.as_ptr())) }
}

/// Broadcasts the wakeup window message to notify an existing RiNotes instance.
pub fn broadcast_wakeup() {
    let msg = wakeup_message_id();
    if msg == 0 {
        return;
    }

    // SAFETY: Broadcasting a registered message ID with zero WPARAM/LPARAM carries no pointers
    // and is safe across top-level windows in the session.
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), msg, WPARAM(0), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static MUTEX_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn unique_mutex_name() -> String {
        let pid = std::process::id();
        let seq = MUTEX_COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("Local\\RiNotesTest_{pid}_{seq}")
    }

    #[test]
    fn single_instance_guard_blocks_second_acquire_until_dropped() {
        let name = unique_mutex_name();

        let first = SingleInstanceGuard::acquire(&name).expect("first acquire");
        assert!(first.is_some(), "first acquire should succeed");

        let second = SingleInstanceGuard::acquire(&name).expect("second acquire");
        assert!(second.is_none(), "second acquire should be blocked");

        drop(first);

        let third = SingleInstanceGuard::acquire(&name).expect("third acquire after drop");
        assert!(third.is_some(), "third acquire after drop should succeed");
    }

    #[test]
    fn single_instance_guard_rejects_empty_or_nul_name() {
        let empty = SingleInstanceGuard::acquire("");
        assert_eq!(
            empty.expect_err("empty name must error").kind(),
            io::ErrorKind::InvalidInput
        );

        let nul = SingleInstanceGuard::acquire("Local\\Bad\0Name");
        assert_eq!(
            nul.expect_err("interior NUL name must error").kind(),
            io::ErrorKind::InvalidInput
        );
    }
}
