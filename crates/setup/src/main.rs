#![windows_subsystem = "windows"]

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_PATH_NOT_FOUND, HANDLE,
    HWND, LPARAM, RPC_E_CHANGED_MODE, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, ShellExecuteW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IDYES, MB_DEFBUTTON2, MB_ICONERROR,
    MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE,
    MessageBoxW, PostMessageW, RegisterWindowMessageW, SW_SHOWNORMAL,
};
use windows::core::{BOOL, GUID, Interface, PCWSTR, PWSTR, w};

#[cfg(rinotes_bundle)]
const RINOTES_EXE: &[u8] = include_bytes!(env!("RINOTES_EXE"));
#[cfg(not(rinotes_bundle))]
const RINOTES_EXE: &[u8] = &[];

const APP_NAME: &str = "RiNotes";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_EXE_NAME: &str = "rinotes.exe";
const UNINSTALLER_EXE_NAME: &str = "rinotes-uninstall.exe";
const SHORTCUT_FILE_NAME: &str = "RiNotes.lnk";
const SHORTCUT_DESCRIPTION: &str = "RiNotes — Ghi chú nổi trên màn hình";
const GRACEFUL_QUIT_MSG_NAME: &str = "RiNotesGracefulQuit";
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const UNINSTALL_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\RiNotes";
const ESTIMATED_OVERHEAD_BYTES: usize = 650_000;
const GRACEFUL_QUIT_WAIT_MS: u32 = 2000;
const TERMINATE_WAIT_MS: u32 = 3000;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FACILITY_WIN32_MASK: u32 = 0xFFFF_0000;
const FACILITY_WIN32_PREFIX: u32 = 0x8007_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Install { silent: bool, relaunch: bool },
    Uninstall { silent: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RegValue {
    Sz(String),
    Dword(u32),
}

#[derive(Debug, Clone)]
struct InstallPaths {
    install_dir: PathBuf,
    app_exe: PathBuf,
    uninstaller_exe: PathBuf,
    desktop_lnk: PathBuf,
    start_menu_lnk: PathBuf,
    data_dir: PathBuf,
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is exclusively owned by this `OwnedHandle` and verified valid.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct OwnedHKey(HKEY);

impl Drop for OwnedHKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is exclusively owned by this `OwnedHKey` and verified valid.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

struct CoTaskMemGuard(PWSTR);

impl Drop for CoTaskMemGuard {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: `self.0` was allocated by `SHGetKnownFolderPath` using COM task memory
            // and is freed exactly once here.
            unsafe {
                CoTaskMemFree(Some(self.0.0.cast()));
            }
        }
    }
}

struct ComGuard {
    initialized: bool,
}

impl ComGuard {
    fn init_sta() -> io::Result<Self> {
        // SAFETY: Initializes COM on the current thread as single-threaded apartment with null
        // reserved pointer.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_ok() {
            Ok(Self { initialized: true })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self { initialized: false })
        } else {
            Err(io::Error::from_raw_os_error(hr.0))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: Matches the successful `CoInitializeEx` call on this thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn parse_cli_args<I, S>(args: I) -> Result<Mode, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut silent = false;
    let mut uninstall = false;
    let mut relaunch = false;

    for arg in args {
        let flag = arg.as_ref();
        match flag {
            "--silent" => silent = true,
            "--uninstall" => uninstall = true,
            "--relaunch" => relaunch = true,
            other if other.starts_with("--") => {
                return Err(format!("Tham số không hợp lệ: {other}"));
            }
            other => {
                return Err(format!("Tham số không được hỗ trợ: {other}"));
            }
        }
    }

    if uninstall {
        if relaunch {
            return Err("Không thể dùng --relaunch cùng với --uninstall".to_string());
        }
        Ok(Mode::Uninstall { silent })
    } else {
        Ok(Mode::Install { silent, relaunch })
    }
}

fn format_quoted_exe(path: &Path) -> String {
    format!("\"{}\"", path.to_string_lossy())
}

fn build_uninstall_registry_values(
    app_exe: &Path,
    install_dir: &Path,
    uninstaller_exe: &Path,
    version: &str,
    payload_len: usize,
) -> Vec<(&'static str, RegValue)> {
    let estimated_kb =
        u32::try_from(payload_len.saturating_add(ESTIMATED_OVERHEAD_BYTES) / 1024)
            .unwrap_or(u32::MAX);

    vec![
        ("DisplayName", RegValue::Sz(APP_NAME.to_string())),
        ("DisplayVersion", RegValue::Sz(version.to_string())),
        ("Publisher", RegValue::Sz(APP_NAME.to_string())),
        ("DisplayIcon", RegValue::Sz(format!("{},0", app_exe.display()))),
        (
            "InstallLocation",
            RegValue::Sz(install_dir.to_string_lossy().into_owned()),
        ),
        (
            "UninstallString",
            RegValue::Sz(format!("{} --uninstall", format_quoted_exe(uninstaller_exe))),
        ),
        (
            "QuietUninstallString",
            RegValue::Sz(format!(
                "{} --uninstall --silent",
                format_quoted_exe(uninstaller_exe)
            )),
        ),
        ("NoModify", RegValue::Dword(1)),
        ("NoRepair", RegValue::Dword(1)),
        ("EstimatedSize", RegValue::Dword(estimated_kb)),
    ]
}

fn to_wide_null(text: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    wide
}

fn path_to_wide_null(path: &Path) -> Vec<u16> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide
}

fn extract_win32_error(err: &windows::core::Error) -> Option<u32> {
    let raw = err.code().0 as u32;
    if (raw & FACILITY_WIN32_MASK) == FACILITY_WIN32_PREFIX {
        Some(raw & 0xFFFF)
    } else {
        None
    }
}

fn win32_io_error(err: windows::core::Error) -> io::Error {
    match extract_win32_error(&err) {
        Some(code) => io::Error::from_raw_os_error(code as i32),
        None => io::Error::other(err),
    }
}

fn show_message(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let wide = to_wide_null(text);
    // SAFETY: `wide` is NUL-terminated UTF-16 alive for the entire `MessageBoxW` call.
    unsafe { MessageBoxW(None, PCWSTR(wide.as_ptr()), w!("RiNotes Setup"), style) }
}

fn show_error(message: &str) {
    let _ = show_message(message, MB_OK | MB_ICONERROR);
}

fn known_folder_path(folder_id: &GUID, label: &str) -> io::Result<PathBuf> {
    // SAFETY: `folder_id` points to a valid static `KNOWNFOLDERID`; the returned COM buffer is
    // immediately wrapped in `CoTaskMemGuard`.
    let raw_ptr = unsafe { SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None) }
        .map_err(win32_io_error)?;
    let guard = CoTaskMemGuard(raw_ptr);

    if guard.0.0.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("SHGetKnownFolderPath returned null for {label}"),
        ));
    }

    // SAFETY: `guard.0` is a valid NUL-terminated UTF-16 string kept alive by `guard`.
    let len = unsafe { guard.0.len() };
    // SAFETY: `guard.0.0` points to at least `len` initialized `u16` elements.
    let slice = unsafe { std::slice::from_raw_parts(guard.0.0, len) };
    Ok(PathBuf::from(OsString::from_wide(slice)))
}

fn resolve_install_paths() -> io::Result<InstallPaths> {
    let local_app_data = known_folder_path(&FOLDERID_LocalAppData, "FOLDERID_LocalAppData")?;
    let desktop_dir = known_folder_path(&FOLDERID_Desktop, "FOLDERID_Desktop")?;
    let programs_dir = known_folder_path(&FOLDERID_Programs, "FOLDERID_Programs")?;

    let install_dir = local_app_data.join("Programs").join(APP_NAME);
    Ok(InstallPaths {
        app_exe: install_dir.join(APP_EXE_NAME),
        uninstaller_exe: install_dir.join(UNINSTALLER_EXE_NAME),
        desktop_lnk: desktop_dir.join(SHORTCUT_FILE_NAME),
        start_menu_lnk: programs_dir.join(SHORTCUT_FILE_NAME),
        data_dir: local_app_data.join(APP_NAME),
        install_dir,
    })
}

fn wide_array_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn query_process_image_path(process: HANDLE) -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    loop {
        let mut len = buf.len() as u32;
        // SAFETY: `process` is a valid handle with `PROCESS_QUERY_LIMITED_INFORMATION`, `buf`
        // holds `len` writable `u16` elements, and `len` receives the written character count.
        let res = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        };
        match res {
            Ok(()) => {
                let path = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
                return Some(path);
            }
            Err(err)
                if extract_win32_error(&err) == Some(ERROR_INSUFFICIENT_BUFFER.0)
                    && buf.len() < 32_768 =>
            {
                buf.resize(buf.len() * 2, 0);
            }
            Err(_) => return None,
        }
    }
}

struct QuitTarget {
    pid: u32,
    msg: u32,
    posted: usize,
}

/// Callback invoked synchronously by `EnumWindows` to post `RiNotesGracefulQuit` to windows owned
/// by `target.pid`.
///
/// # Safety
/// `lparam` must point to a live `QuitTarget` for the duration of `EnumWindows`.
unsafe extern "system" fn post_graceful_quit_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    // SAFETY: Caller `post_graceful_quit_to_pid` provides a live mutable `QuitTarget`.
    let target = unsafe { &mut *(lparam.0 as *mut QuitTarget) };
    let mut win_pid = 0u32;
    // SAFETY: `hwnd` is supplied by `EnumWindows` and `win_pid` is writable stack storage.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
    }
    if win_pid == target.pid {
        // SAFETY: Posts a registered message with zero payload to the matching process window.
        if unsafe { PostMessageW(Some(hwnd), target.msg, WPARAM(0), LPARAM(0)) }.is_ok() {
            target.posted += 1;
        }
    }
    BOOL(1)
}

fn post_graceful_quit_to_pid(pid: u32) -> bool {
    let wide = to_wide_null(GRACEFUL_QUIT_MSG_NAME);
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string alive during the call.
    let msg = unsafe { RegisterWindowMessageW(PCWSTR(wide.as_ptr())) };
    if msg == 0 {
        return false;
    }
    let mut target = QuitTarget {
        pid,
        msg,
        posted: 0,
    };
    // SAFETY: `&mut target` remains alive on this stack frame for synchronous `EnumWindows`.
    unsafe {
        let _ = EnumWindows(
            Some(post_graceful_quit_callback),
            LPARAM((&mut target as *mut QuitTarget) as isize),
        );
    }
    target.posted > 0
}

fn stop_running_app(expected_exe_path: &Path) -> io::Result<()> {
    let Some(exe_name) = expected_exe_path.file_name().and_then(|n| n.to_str()) else {
        return Ok(());
    };
    // SAFETY: `GetCurrentProcessId` takes no pointers and always succeeds.
    let self_pid = unsafe { GetCurrentProcessId() };
    let mut self_session = 0u32;
    // SAFETY: `self_session` is a valid stack out-pointer.
    unsafe {
        ProcessIdToSessionId(self_pid, &mut self_session).map_err(win32_io_error)?;
    }

    // SAFETY: Creates a process snapshot handle with no pointers; immediately wrapped in
    // `OwnedHandle`.
    let raw_snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(win32_io_error)?;
    let snapshot = OwnedHandle(raw_snapshot);

    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..PROCESSENTRY32W::default()
    };

    // SAFETY: `snapshot.0` is a valid snapshot handle and `entry.dwSize` is properly initialized.
    if unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_err() {
        return Ok(());
    }

    loop {
        let pid = entry.th32ProcessID;
        if pid > 4
            && pid != self_pid
            && wide_array_to_string(&entry.szExeFile).eq_ignore_ascii_case(exe_name)
        {
            let mut target_session = 0u32;
            // SAFETY: `target_session` is a valid stack out-pointer.
            let same_session = unsafe { ProcessIdToSessionId(pid, &mut target_session) }.is_ok()
                && target_session == self_session;

            if same_session {
                let access =
                    PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
                // SAFETY: Opens the candidate process with minimal required rights; on success it
                // is immediately wrapped in `OwnedHandle`.
                if let Ok(raw_proc) = unsafe { OpenProcess(access, false, pid) } {
                    let proc_handle = OwnedHandle(raw_proc);
                    if let Some(image_path) = query_process_image_path(proc_handle.0)
                        && paths_refer_to_same_file(&image_path, expected_exe_path)
                    {
                        let mut exited_cleanly = false;
                        if post_graceful_quit_to_pid(pid) {
                            // SAFETY: `proc_handle.0` has `PROCESS_SYNCHRONIZE`.
                            let wait_res =
                                unsafe { WaitForSingleObject(proc_handle.0, GRACEFUL_QUIT_WAIT_MS) };
                            exited_cleanly = wait_res != WAIT_TIMEOUT;
                        }
                        if !exited_cleanly {
                            // SAFETY: `proc_handle.0` is exclusively owned, verified to belong to
                            // the same session, and failed to exit within the graceful window.
                            if unsafe { TerminateProcess(proc_handle.0, 0) }.is_ok() {
                                // SAFETY: `proc_handle.0` has `PROCESS_SYNCHRONIZE`.
                                unsafe {
                                    let _ = WaitForSingleObject(proc_handle.0, TERMINATE_WAIT_MS);
                                }
                            }
                        }
                    }
                }
            }
        }

        // SAFETY: `snapshot.0` is valid and `entry` has initialized `dwSize`.
        if unsafe { Process32NextW(snapshot.0, &mut entry) }.is_err() {
            break;
        }
    }

    Ok(())
}

fn tmp_path_for(dst: &Path) -> PathBuf {
    let mut tmp: OsString = dst.as_os_str().to_os_string();
    tmp.push(OsStr::new(".tmp"));
    PathBuf::from(tmp)
}

fn write_file_atomic(dst: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp = tmp_path_for(dst);
    let write_res = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }

    let tmp_wide = path_to_wide_null(&tmp);
    let dst_wide = path_to_wide_null(dst);
    // SAFETY: Both `tmp_wide` and `dst_wide` are valid NUL-terminated UTF-16 buffers kept alive
    // for the entire `MoveFileExW` call.
    let move_res = unsafe {
        MoveFileExW(
            PCWSTR(tmp_wide.as_ptr()),
            PCWSTR(dst_wide.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if let Err(err) = move_res {
        let _ = fs::remove_file(&tmp);
        return Err(win32_io_error(err));
    }

    Ok(())
}

fn paths_refer_to_same_file(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .to_lowercase()
    };
    norm(a) == norm(b)
}

fn create_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    working_dir: &Path,
    description: &str,
) -> io::Result<()> {
    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let wide_target = path_to_wide_null(target_exe);
    let wide_dir = path_to_wide_null(working_dir);
    let wide_desc = to_wide_null(description);
    let wide_lnk = path_to_wide_null(lnk_path);

    // SAFETY: COM is initialized on this thread by `ComGuard`. `ShellLink` is a standard Windows
    // CLSID implemented in-process.
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(win32_io_error)?;

    // SAFETY: All `PCWSTR` buffers are valid NUL-terminated UTF-16 strings kept alive through the
    // end of `create_shortcut`.
    unsafe {
        link.SetPath(PCWSTR(wide_target.as_ptr()))
            .map_err(win32_io_error)?;
        link.SetWorkingDirectory(PCWSTR(wide_dir.as_ptr()))
            .map_err(win32_io_error)?;
        link.SetIconLocation(PCWSTR(wide_target.as_ptr()), 0)
            .map_err(win32_io_error)?;
        link.SetDescription(PCWSTR(wide_desc.as_ptr()))
            .map_err(win32_io_error)?;
    }

    let persist: IPersistFile = link.cast().map_err(win32_io_error)?;
    // SAFETY: `wide_lnk` is a valid NUL-terminated UTF-16 path alive for the entire `Save` call.
    unsafe { persist.Save(PCWSTR(wide_lnk.as_ptr()), true) }.map_err(win32_io_error)?;

    Ok(())
}

fn create_hkcu_key(subkey: &str) -> io::Result<OwnedHKey> {
    let wide_subkey = to_wide_null(subkey);
    let mut raw_key = HKEY::default();
    // SAFETY: `wide_subkey` is NUL-terminated UTF-16 and `raw_key` is a valid stack out-pointer;
    // on success the handle is immediately wrapped in `OwnedHKey`.
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_subkey.as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut raw_key,
            None,
        )
    };
    if err.is_err() {
        return Err(io::Error::from_raw_os_error(err.0 as i32));
    }
    Ok(OwnedHKey(raw_key))
}

fn set_reg_value(key: &OwnedHKey, name: &str, value: &RegValue) -> io::Result<()> {
    let wide_name = to_wide_null(name);
    let (reg_type, bytes): (_, Vec<u8>) = match value {
        RegValue::Sz(text) => {
            let wide = to_wide_null(text);
            let mut out = Vec::with_capacity(wide.len() * 2);
            for unit in wide {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            (REG_SZ, out)
        }
        RegValue::Dword(num) => (REG_DWORD, num.to_le_bytes().to_vec()),
    };

    // SAFETY: `key.0` is an open handle with `KEY_SET_VALUE`, `wide_name` is NUL-terminated
    // UTF-16, and `bytes` matches `reg_type` (NUL-terminated UTF-16LE for `REG_SZ`, 4 bytes for
    // `REG_DWORD`).
    let err = unsafe {
        RegSetValueExW(
            key.0,
            PCWSTR(wide_name.as_ptr()),
            None,
            reg_type,
            Some(&bytes),
        )
    };
    if err.is_err() {
        return Err(io::Error::from_raw_os_error(err.0 as i32));
    }
    Ok(())
}

fn delete_hkcu_value(subkey: &str, name: &str) -> io::Result<()> {
    let wide_subkey = to_wide_null(subkey);
    let mut raw_key = HKEY::default();
    // SAFETY: `wide_subkey` is NUL-terminated UTF-16 and `raw_key` is a valid stack out-pointer.
    let err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_subkey.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut raw_key,
        )
    };
    if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        return Ok(());
    }
    if err.is_err() {
        return Err(io::Error::from_raw_os_error(err.0 as i32));
    }
    let key = OwnedHKey(raw_key);

    let wide_name = to_wide_null(name);
    // SAFETY: `key.0` is valid with `KEY_SET_VALUE` and `wide_name` is NUL-terminated UTF-16.
    let err = unsafe { RegDeleteValueW(key.0, PCWSTR(wide_name.as_ptr())) };
    if err.is_ok() || err == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(err.0 as i32))
    }
}

fn delete_hkcu_tree(subkey: &str) -> io::Result<()> {
    let wide_subkey = to_wide_null(subkey);
    // SAFETY: `wide_subkey` is a valid NUL-terminated UTF-16 subkey path under `HKCU`.
    let err = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(wide_subkey.as_ptr())) };
    if err.is_ok() || err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(err.0 as i32))
    }
}

fn register_uninstall_entry(paths: &InstallPaths, payload_len: usize) -> io::Result<()> {
    let key = create_hkcu_key(UNINSTALL_SUBKEY)?;
    let values = build_uninstall_registry_values(
        &paths.app_exe,
        &paths.install_dir,
        &paths.uninstaller_exe,
        APP_VERSION,
        payload_len,
    );
    for (name, value) in &values {
        set_reg_value(&key, name, value)?;
    }
    Ok(())
}

fn has_hkcu_value(subkey: &str, name: &str) -> io::Result<bool> {
    let wide_subkey = to_wide_null(subkey);
    let mut raw_key = HKEY::default();
    // SAFETY: `wide_subkey` is NUL-terminated UTF-16 and `raw_key` is a valid stack out-pointer.
    let err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_subkey.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE,
            &mut raw_key,
        )
    };
    if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        return Ok(false);
    }
    if err.is_err() {
        return Err(io::Error::from_raw_os_error(err.0 as i32));
    }
    let key = OwnedHKey(raw_key);

    let wide_name = to_wide_null(name);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut data_len = 0u32;
    // SAFETY: `key.0` is valid with `KEY_QUERY_VALUE`, `wide_name` is NUL-terminated UTF-16, and
    // passing `None` for the data buffer queries only value type and byte length into stack locals.
    let err = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(wide_name.as_ptr()),
            None,
            Some(&mut value_type),
            None,
            Some(&mut data_len),
        )
    };
    if err == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    if err.is_err() {
        return Err(io::Error::from_raw_os_error(err.0 as i32));
    }

    Ok(value_type == REG_SZ && data_len > size_of::<u16>() as u32)
}

fn read_launch_on_startup_from_json(json: &str) -> Option<bool> {
    let key = "\"launch_on_startup\"";
    let key_pos = json.find(key)?;
    let after_key = &json[key_pos + key.len()..];
    let colon_pos = after_key.find(':')?;
    let val = after_key[colon_pos + 1..].trim_start();
    if val.starts_with("true") {
        Some(true)
    } else if val.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn should_register_startup(
    silent: bool,
    saved_startup: Option<bool>,
    settings_exists: bool,
    run_entry_exists: bool,
) -> bool {
    if let Some(enabled) = saved_startup {
        return enabled;
    }
    !(silent && settings_exists && !run_entry_exists)
}

fn register_startup_entry(app_exe: &Path) -> io::Result<()> {
    let key = create_hkcu_key(RUN_SUBKEY)?;
    let value = RegValue::Sz(format_quoted_exe(app_exe));
    set_reg_value(&key, APP_NAME, &value)
}

fn launch_app(app_exe: &Path, install_dir: &Path) -> io::Result<()> {
    let wide_app = path_to_wide_null(app_exe);
    let wide_dir = path_to_wide_null(install_dir);

    // SAFETY: `wide_app` and `wide_dir` are valid NUL-terminated UTF-16 strings alive during the
    // `ShellExecuteW` call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide_app.as_ptr()),
            PCWSTR::null(),
            PCWSTR(wide_dir.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    if (result.0 as isize) <= 32 {
        return Err(io::Error::other(format!(
            "Không thể khởi chạy RiNotes (mã lỗi {})",
            result.0 as isize
        )));
    }
    Ok(())
}

fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn has_unsafe_cmd_chars(path: &Path) -> bool {
    path.to_string_lossy()
        .chars()
        .any(|ch| matches!(ch, '"' | '%' | '!' | '\r' | '\n' | '\0'))
}

fn system32_dir() -> io::Result<PathBuf> {
    let mut buf = vec![0u16; 260];
    // SAFETY: `buf` is a valid writable UTF-16 buffer for `GetSystemDirectoryW`.
    let written = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    if written >= buf.len() {
        buf.resize(written + 1, 0);
        // SAFETY: `buf` was resized to hold the required directory length plus the NUL terminator.
        let retry = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
        if retry == 0 || retry >= buf.len() {
            return Err(io::Error::last_os_error());
        }
        return Ok(PathBuf::from(OsString::from_wide(&buf[..retry])));
    }
    Ok(PathBuf::from(OsString::from_wide(&buf[..written])))
}

fn schedule_self_cleanup(uninstaller_exe: &Path, install_dir: &Path) -> io::Result<()> {
    let system32 = system32_dir()?;
    let cmd_path = system32.join("cmd.exe");
    let ping_path = system32.join("ping.exe");
    if !cmd_path.is_file() || !ping_path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Không tìm thấy cmd.exe hoặc ping.exe trong thư mục System32",
        ));
    }
    if has_unsafe_cmd_chars(&ping_path)
        || has_unsafe_cmd_chars(uninstaller_exe)
        || has_unsafe_cmd_chars(install_dir)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Đường dẫn gỡ cài đặt chứa ký tự không an toàn",
        ));
    }

    // `/D` disables AutoRun. Outer quotes prevent cmd.exe /C from stripping the inner quotes when
    // `&` is present in the command line.
    let raw_cmd = format!(
        "/D /C \"\"{}\" -n 2 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"\"",
        ping_path.display(),
        uninstaller_exe.display(),
        install_dir.display()
    );

    Command::new(cmd_path)
        .current_dir(&system32)
        .raw_arg(raw_cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

fn run_install(silent: bool, relaunch: bool) -> io::Result<()> {
    if RINOTES_EXE.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Bản cài đặt này được biên dịch mà chưa nhúng rinotes.exe (thiếu biến môi trường RINOTES_EXE).",
        ));
    }

    let paths = resolve_install_paths()?;
    let settings_path = paths.data_dir.join("settings.json");
    let settings_exists = settings_path.is_file();
    if !silent {
        let prompt = format!(
            "Bạn có muốn cài đặt RiNotes v{APP_VERSION} vào máy tính này?\n\n\
             Vị trí cài đặt: {}\n\
             Không cần quyền quản trị (Admin).\n\
             Tùy chọn tự động khởi động cùng Windows có thể đổi bất cứ lúc nào trong Cài đặt.",
            paths.install_dir.display()
        );
        if show_message(&prompt, MB_YESNO | MB_ICONQUESTION) != IDYES {
            return Ok(());
        }
    }

    stop_running_app(&paths.app_exe)?;

    write_file_atomic(&paths.app_exe, RINOTES_EXE)?;

    let current_exe = std::env::current_exe()?;
    if !paths_refer_to_same_file(&current_exe, &paths.uninstaller_exe) {
        let self_bytes = fs::read(&current_exe)?;
        write_file_atomic(&paths.uninstaller_exe, &self_bytes)?;
    }

    let _com = ComGuard::init_sta()?;
    create_shortcut(
        &paths.desktop_lnk,
        &paths.app_exe,
        &paths.install_dir,
        SHORTCUT_DESCRIPTION,
    )?;
    create_shortcut(
        &paths.start_menu_lnk,
        &paths.app_exe,
        &paths.install_dir,
        SHORTCUT_DESCRIPTION,
    )?;

    register_uninstall_entry(&paths, RINOTES_EXE.len())?;

    let saved_startup = fs::read_to_string(&settings_path)
        .ok()
        .and_then(|json| read_launch_on_startup_from_json(&json));
    let run_entry_exists = has_hkcu_value(RUN_SUBKEY, APP_NAME)?;
    let enable_startup = if !silent && !settings_exists {
        let choice = show_message(
            "Bạn có muốn RiNotes tự động khởi động cùng Windows khi đăng nhập?\n\n\
             (Chọn \"No\" nếu bạn chỉ muốn mở ứng dụng thủ công.)",
            MB_YESNO | MB_ICONQUESTION,
        );
        choice == IDYES
    } else {
        should_register_startup(silent, saved_startup, settings_exists, run_entry_exists)
    };
    if enable_startup {
        register_startup_entry(&paths.app_exe)?;
    } else if !silent && !settings_exists {
        let minimal_settings = b"{\n  \"schema_version\": 1,\n  \"launch_on_startup\": false\n}\n";
        write_file_atomic(&settings_path, minimal_settings)?;
    }

    if !silent || relaunch {
        launch_app(&paths.app_exe, &paths.install_dir)?;
    }
    if !silent {
        let startup_line = if enable_startup {
            "• Tự động khởi động cùng Windows: Đã bật (tắt được trong Cài đặt)."
        } else {
            "• Tự động khởi động cùng Windows: Đã tắt (bật lại được trong Cài đặt)."
        };
        let done = format!(
            "Đã cài đặt RiNotes v{APP_VERSION} thành công!\n\n\
             • Biểu tượng RiNotes đã được tạo trên Desktop.\n\
             • Bạn có thể tìm \"RiNotes\" trong Windows Search / Start Menu.\n\
             {startup_line}\n\
             • Ứng dụng đang chạy trên khay hệ thống (System Tray)."
        );
        let _ = show_message(&done, MB_OK | MB_ICONINFORMATION);
    }

    Ok(())
}

fn run_uninstall(silent: bool) -> io::Result<()> {
    let paths = resolve_install_paths()?;
    if !silent {
        let prompt = "Bạn có chắc chắn muốn gỡ cài đặt RiNotes khỏi máy tính này?";
        if show_message(prompt, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
            return Ok(());
        }
    }

    stop_running_app(&paths.app_exe)?;

    remove_file_if_exists(&paths.desktop_lnk)?;
    remove_file_if_exists(&paths.start_menu_lnk)?;
    delete_hkcu_value(RUN_SUBKEY, APP_NAME)?;
    delete_hkcu_tree(UNINSTALL_SUBKEY)?;
    remove_file_if_exists(&paths.app_exe)?;

    if !silent {
        let delete_notes_prompt = format!(
            "Bạn có muốn xóa luôn toàn bộ ghi chú và cài đặt đã lưu tại:\n{}\n\n\
             Chọn \"No\" để giữ lại dữ liệu ghi chú.",
            paths.data_dir.display()
        );
        if show_message(
            &delete_notes_prompt,
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
            && let Err(err) = fs::remove_dir_all(&paths.data_dir)
            && err.kind() != io::ErrorKind::NotFound
        {
            return Err(err);
        }
    }

    let current_exe = std::env::current_exe()?;
    if paths_refer_to_same_file(&current_exe, &paths.uninstaller_exe) {
        schedule_self_cleanup(&paths.uninstaller_exe, &paths.install_dir)?;
    } else {
        remove_file_if_exists(&paths.uninstaller_exe)?;
        let _ = fs::remove_dir(&paths.install_dir);
    }

    if !silent {
        let _ = show_message(
            "Đã gỡ cài đặt RiNotes khỏi máy tính.",
            MB_OK | MB_ICONINFORMATION,
        );
    }

    Ok(())
}

fn main() -> ExitCode {
    // SAFETY: Configures Per-Monitor V2 DPI awareness for crisp setup dialogs on HiDPI displays.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let raw_args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let silent_hint = raw_args.iter().any(|arg| arg == "--silent");

    let mode = match parse_cli_args(&raw_args) {
        Ok(mode) => mode,
        Err(err) => {
            if !silent_hint {
                show_error(&err);
            }
            return ExitCode::FAILURE;
        }
    };

    let (result, silent) = match mode {
        Mode::Install { silent, relaunch } => (run_install(silent, relaunch), silent),
        Mode::Uninstall { silent } => (run_uninstall(silent), silent),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            if !silent {
                show_error(&format!("Thao tác thất bại: {err}"));
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cli_args_handles_default_silent_uninstall_and_rejects_unknown() {
        assert_eq!(
            parse_cli_args([] as [&str; 0]),
            Ok(Mode::Install {
                silent: false,
                relaunch: false
            })
        );
        assert_eq!(
            parse_cli_args(["--silent"]),
            Ok(Mode::Install {
                silent: true,
                relaunch: false
            })
        );
        assert_eq!(
            parse_cli_args(["--silent", "--relaunch"]),
            Ok(Mode::Install {
                silent: true,
                relaunch: true
            })
        );
        assert_eq!(
            parse_cli_args(["--uninstall"]),
            Ok(Mode::Uninstall { silent: false })
        );
        assert_eq!(
            parse_cli_args(["--uninstall", "--silent"]),
            Ok(Mode::Uninstall { silent: true })
        );
        assert_eq!(
            parse_cli_args(["--silent", "--uninstall"]),
            Ok(Mode::Uninstall { silent: true })
        );
        assert!(parse_cli_args(["--uninstall", "--relaunch"]).is_err());
        assert!(parse_cli_args(["--unknown"]).is_err());
        assert!(parse_cli_args(["--silent", "--bogus"]).is_err());
        assert!(parse_cli_args(["positional"]).is_err());
    }

    #[test]
    fn format_quoted_exe_handles_spaces_and_vietnamese() {
        let path = Path::new(r"C:\Users\Nguyễn Văn A\AppData\Local\Programs\RiNotes\rinotes.exe");
        assert_eq!(
            format_quoted_exe(path),
            r#""C:\Users\Nguyễn Văn A\AppData\Local\Programs\RiNotes\rinotes.exe""#
        );
    }

    #[test]
    fn build_uninstall_registry_values_formats_correctly() {
        let install_dir = Path::new(r"C:\Users\Test User\AppData\Local\Programs\RiNotes");
        let app_exe = install_dir.join("rinotes.exe");
        let uninstaller_exe = install_dir.join("rinotes-uninstall.exe");
        let payload_len = 500_000usize;

        let values = build_uninstall_registry_values(
            &app_exe,
            install_dir,
            &uninstaller_exe,
            "0.2.0",
            payload_len,
        );

        let find = |key: &str| {
            values
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.clone())
        };

        assert_eq!(find("DisplayName"), Some(RegValue::Sz("RiNotes".into())));
        assert_eq!(find("DisplayVersion"), Some(RegValue::Sz("0.2.0".into())));
        assert_eq!(find("Publisher"), Some(RegValue::Sz("RiNotes".into())));
        assert_eq!(
            find("DisplayIcon"),
            Some(RegValue::Sz(format!("{},0", app_exe.display())))
        );
        assert_eq!(
            find("InstallLocation"),
            Some(RegValue::Sz(install_dir.to_string_lossy().into_owned()))
        );
        assert_eq!(
            find("UninstallString"),
            Some(RegValue::Sz(format!(
                "\"{}\" --uninstall",
                uninstaller_exe.display()
            )))
        );
        assert_eq!(
            find("QuietUninstallString"),
            Some(RegValue::Sz(format!(
                "\"{}\" --uninstall --silent",
                uninstaller_exe.display()
            )))
        );
        assert_eq!(find("NoModify"), Some(RegValue::Dword(1)));
        assert_eq!(find("NoRepair"), Some(RegValue::Dword(1)));
        assert_eq!(
            find("EstimatedSize"),
            Some(RegValue::Dword(((500_000 + 650_000) / 1024) as u32))
        );
    }

    #[test]
    fn has_unsafe_cmd_chars_rejects_expansion_and_control_chars() {
        for bad in [
            r#"C:\Users\a"b\RiNotes"#,
            r"C:\Users\%USERNAME%\RiNotes",
            r"C:\Users\a!b\RiNotes",
            "C:\\Users\\a\rb\\RiNotes",
            "C:\\Users\\a\nb\\RiNotes",
            "C:\\Users\\a\0b\\RiNotes",
        ] {
            assert!(
                has_unsafe_cmd_chars(Path::new(bad)),
                "expected unsafe path to be rejected: {bad:?}"
            );
        }

        assert!(!has_unsafe_cmd_chars(Path::new(
            r"C:\Users\Nguyễn Văn A\AppData\Local\Programs\RiNotes\rinotes-uninstall.exe"
        )));
    }

    #[test]
    fn extract_win32_error_unwraps_only_facility_win32() {
        use windows::core::HRESULT;

        let insufficient = windows::core::Error::from_hresult(HRESULT(0x8007_007Au32 as i32));
        assert_eq!(
            extract_win32_error(&insufficient),
            Some(ERROR_INSUFFICIENT_BUFFER.0)
        );
        assert_eq!(
            win32_io_error(insufficient).raw_os_error(),
            Some(ERROR_INSUFFICIENT_BUFFER.0 as i32)
        );

        let non_win32 = windows::core::Error::from_hresult(HRESULT(0x8000_007Au32 as i32));
        assert_eq!(extract_win32_error(&non_win32), None);
        assert_eq!(
            win32_io_error(non_win32).kind(),
            io::ErrorKind::Other
        );
    }

    #[test]
    fn should_register_startup_respects_saved_setting_and_silent_updates() {
        assert_eq!(
            read_launch_on_startup_from_json(r#"{"launch_on_startup": false}"#),
            Some(false)
        );
        assert_eq!(
            read_launch_on_startup_from_json(r#"{"launch_on_startup":true}"#),
            Some(true)
        );
        assert_eq!(read_launch_on_startup_from_json(r#"{"appearance":"dark"}"#), None);

        assert!(!should_register_startup(false, Some(false), true, true));
        assert!(should_register_startup(false, Some(true), true, false));
        assert!(should_register_startup(false, None, true, false));
        assert!(should_register_startup(true, None, false, false));
        assert!(should_register_startup(true, None, true, true));
        assert!(!should_register_startup(true, None, true, false));
    }
}
