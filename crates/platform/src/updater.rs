use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr;

use rinotes_core::update::{
    LATEST_RELEASE_API_URL, Sha256Hasher, UpdateInfo, asset_name_for_mode, has_pe_magic,
    parse_latest_release_json, sanitize_version_for_filename, split_https_url,
};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_FLAG_SECURE,
    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
    WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::core::{PCWSTR, w};

use crate::{to_wide_null, win32_io_error};

const MAX_API_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 32 * 1024 * 1024;
const READ_CHUNK_SIZE: usize = 16 * 1024;
const API_TIMEOUT_MS: i32 = 15_000;
const DOWNLOAD_RECEIVE_TIMEOUT_MS: i32 = 60_000;
const OLD_EXE_SUFFIX: &str = ".old";
const NEW_EXE_SUFFIX: &str = ".new";

struct OwnedWinHttpHandle(*mut c_void);

impl OwnedWinHttpHandle {
    fn new(ptr: *mut c_void) -> Result<Self, String> {
        if ptr.is_null() {
            Err(windows::core::Error::from_thread().to_string())
        } else {
            Ok(Self(ptr))
        }
    }

    fn get(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for OwnedWinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned WinHTTP handle closed exactly once.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn path_to_wide_null(path: &Path) -> Vec<u16> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide
}

fn open_https_request(
    url: &str,
    user_agent: &str,
    accept_header: Option<&str>,
    receive_timeout_ms: i32,
) -> Result<(OwnedWinHttpHandle, OwnedWinHttpHandle, OwnedWinHttpHandle), String> {
    let (host, port, target) = split_https_url(url)?;
    let agent_wide = to_wide_null(user_agent);
    let host_wide = to_wide_null(&host);
    let target_wide = to_wide_null(&target);

    // SAFETY: `agent_wide` is NUL-terminated UTF-16; returned handle is immediately wrapped in RAII.
    let session = OwnedWinHttpHandle::new(unsafe {
        WinHttpOpen(
            PCWSTR(agent_wide.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    })
    .map_err(|e| format!("Không thể khởi tạo kết nối mạng ({e})"))?;

    // SAFETY: `session` is live; configures timeouts in milliseconds.
    unsafe {
        let _ = WinHttpSetTimeouts(
            session.get(),
            API_TIMEOUT_MS,
            API_TIMEOUT_MS,
            API_TIMEOUT_MS,
            receive_timeout_ms,
        );
    }

    let tls12_13 = (WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3)
        .to_ne_bytes();
    // SAFETY: `session` is live; slice holds a `u32` matching `WINHTTP_OPTION_SECURE_PROTOCOLS`.
    let tls_ok = unsafe {
        WinHttpSetOption(
            Some(session.get()),
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            Some(&tls12_13),
        )
    }
    .is_ok();
    if !tls_ok {
        let tls12 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2.to_ne_bytes();
        // SAFETY: Fallback to TLS 1.2 on older Windows 10 builds lacking TLS 1.3 flag support.
        let _ = unsafe {
            WinHttpSetOption(
                Some(session.get()),
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                Some(&tls12),
            )
        };
    }

    let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP.to_ne_bytes();
    // SAFETY: `session` is live; disallows HTTPS->HTTP downgrade redirects.
    unsafe {
        WinHttpSetOption(
            Some(session.get()),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&redirect_policy),
        )
    }
    .map_err(|e| format!("Không thể cấu hình chính sách HTTPS ({e})"))?;

    // SAFETY: `session` is live and `host_wide` is NUL-terminated UTF-16.
    let connect = OwnedWinHttpHandle::new(unsafe {
        WinHttpConnect(session.get(), PCWSTR(host_wide.as_ptr()), port, 0)
    })
    .map_err(|e| format!("Không thể kết nối máy chủ {host} ({e})"))?;

    // SAFETY: `connect` is live and `target_wide` is NUL-terminated UTF-16; enforces HTTPS.
    let request = OwnedWinHttpHandle::new(unsafe {
        WinHttpOpenRequest(
            connect.get(),
            w!("GET"),
            PCWSTR(target_wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    })
    .map_err(|e| format!("Không thể tạo yêu cầu HTTPS ({e})"))?;

    if let Some(accept) = accept_header {
        let header_wide: Vec<u16> = accept.encode_utf16().collect();
        // SAFETY: `request` is live; `header_wide` slice passes exact UTF-16 length without NUL.
        unsafe {
            let _ = WinHttpAddRequestHeaders(
                request.get(),
                &header_wide,
                WINHTTP_ADDREQ_FLAG_ADD,
            );
        }
    }

    // SAFETY: `request` is live; sends a GET request with no body.
    unsafe { WinHttpSendRequest(request.get(), None, None, 0, 0, 0) }
        .map_err(|e| format!("Không thể gửi yêu cầu kiểm tra cập nhật ({e})"))?;
    // SAFETY: `request` has been sent; waits for HTTP response headers.
    unsafe { WinHttpReceiveResponse(request.get(), ptr::null_mut()) }
        .map_err(|e| format!("Không nhận được phản hồi từ GitHub ({e})"))?;

    let mut status_code: u32 = 0;
    let mut status_size = size_of::<u32>() as u32;
    let mut index: u32 = 0;
    // SAFETY: `status_code` is writable stack storage matching `status_size`.
    unsafe {
        WinHttpQueryHeaders(
            request.get(),
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast::<c_void>()),
            &mut status_size,
            &mut index,
        )
    }
    .map_err(|e| format!("Không thể đọc mã phản hồi HTTP ({e})"))?;

    if status_code != 200 {
        return Err(format!("Máy chủ trả về mã HTTP {status_code}."));
    }

    Ok((session, connect, request))
}

fn read_response_into(
    request: &OwnedWinHttpHandle,
    mut on_chunk: impl FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    let mut buf = vec![0u8; READ_CHUNK_SIZE];
    loop {
        let mut available: u32 = 0;
        // SAFETY: `request` is live and `available` is writable stack storage.
        unsafe { WinHttpQueryDataAvailable(request.get(), &mut available) }
            .map_err(|e| format!("Lỗi đọc luồng dữ liệu cập nhật ({e})"))?;
        if available == 0 {
            break;
        }
        let to_read = (available as usize).min(buf.len()) as u32;
        let mut read: u32 = 0;
        // SAFETY: `buf` has capacity >= `to_read` and `read` is writable stack storage.
        unsafe {
            WinHttpReadData(
                request.get(),
                buf.as_mut_ptr().cast::<c_void>(),
                to_read,
                &mut read,
            )
        }
        .map_err(|e| format!("Lỗi tải dữ liệu cập nhật ({e})"))?;
        if read == 0 {
            break;
        }
        on_chunk(&buf[..read as usize])?;
    }
    Ok(())
}

/// Checks GitHub's latest stable release for an update newer than `current_version`.
pub fn check_latest_release(
    current_version: &str,
    installed_mode: bool,
) -> Result<Option<UpdateInfo>, String> {
    let user_agent = format!("RiNotes/{current_version}");
    let accept = "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
    let (_session, _connect, request) =
        open_https_request(LATEST_RELEASE_API_URL, &user_agent, Some(accept), API_TIMEOUT_MS)?;

    let mut body = Vec::new();
    read_response_into(&request, |chunk| {
        if body.len().saturating_add(chunk.len()) > MAX_API_RESPONSE_BYTES {
            return Err("Phản hồi cập nhật từ GitHub quá lớn.".to_string());
        }
        body.extend_from_slice(chunk);
        Ok(())
    })?;

    let text = String::from_utf8(body)
        .map_err(|_| "Phản hồi JSON cập nhật không đúng mã hóa UTF-8.".to_string())?;
    parse_latest_release_json(&text, current_version, asset_name_for_mode(installed_mode))
}

fn staging_path_for_update(info: &UpdateInfo, installed_mode: bool) -> Result<PathBuf, String> {
    let ver = sanitize_version_for_filename(&info.version);
    if installed_mode {
        Ok(std::env::temp_dir().join(format!("RiNotes-Setup-{ver}.exe")))
    } else {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Không thể xác định đường dẫn rinotes.exe: {e}"))?;
        let mut new_name = exe.as_os_str().to_os_string();
        new_name.push(NEW_EXE_SUFFIX);
        Ok(PathBuf::from(new_name))
    }
}

/// Downloads the verified release asset to a staging path and verifies size, PE header, and SHA-256.
pub fn download_and_prepare_update(
    info: &UpdateInfo,
    current_version: &str,
    installed_mode: bool,
) -> Result<PathBuf, String> {
    let staged_path = staging_path_for_update(info, installed_mode)?;
    let user_agent = format!("RiNotes/{current_version}");
    let (_session, _connect, request) = open_https_request(
        &info.asset.download_url,
        &user_agent,
        None,
        DOWNLOAD_RECEIVE_TIMEOUT_MS,
    )?;

    let mut file = File::create(&staged_path).map_err(|e| {
        format!(
            "Không thể tạo tệp cập nhật tại {}: {e}",
            staged_path.display()
        )
    })?;

    let mut hasher = Sha256Hasher::new();
    let mut total_bytes: u64 = 0;
    let mut magic_buf = Vec::with_capacity(2);

    let download_res = read_response_into(&request, |chunk| {
        total_bytes = total_bytes.saturating_add(chunk.len() as u64);
        if total_bytes > MAX_DOWNLOAD_BYTES {
            return Err("Tệp cập nhật vượt quá giới hạn dung lượng an toàn.".to_string());
        }
        if magic_buf.len() < 2 {
            let need = 2 - magic_buf.len();
            let take = need.min(chunk.len());
            magic_buf.extend_from_slice(&chunk[..take]);
        }
        hasher.update(chunk);
        file.write_all(chunk)
            .map_err(|e| format!("Lỗi ghi tệp cập nhật: {e}"))
    });

    if let Err(err) = download_res {
        drop(file);
        let _ = fs::remove_file(&staged_path);
        return Err(err);
    }
    if let Err(err) = file.sync_all() {
        drop(file);
        let _ = fs::remove_file(&staged_path);
        return Err(format!("Không thể hoàn tất ghi tệp cập nhật: {err}"));
    }
    drop(file);

    if !has_pe_magic(&magic_buf) {
        let _ = fs::remove_file(&staged_path);
        return Err("Tệp tải về không phải tệp thực thi Windows hợp lệ.".to_string());
    }

    let actual_sha = hasher.finish_hex();
    if actual_sha != info.asset.sha256 {
        let _ = fs::remove_file(&staged_path);
        return Err("Mã kiểm tra SHA-256 không khớp — đã hủy cập nhật để đảm bảo an toàn.".to_string());
    }

    Ok(staged_path)
}

fn move_file_replace(src: &Path, dst: &Path) -> Result<(), String> {
    let wide_src = path_to_wide_null(src);
    let wide_dst = path_to_wide_null(dst);
    // SAFETY: Both paths are valid NUL-terminated UTF-16 buffers alive for `MoveFileExW`.
    unsafe {
        MoveFileExW(
            PCWSTR(wide_src.as_ptr()),
            PCWSTR(wide_dst.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(|e| win32_io_error(e).to_string())
}

/// Applies a verified staged update and launches the updated process.
///
/// - Installed mode: spawns `RiNotes-Setup-<ver>.exe --silent --relaunch`.
/// - Portable mode: renames the running executable to `.old`, moves the new `rinotes.exe` into
///   place (rolling back on failure), and spawns the updated binary with `--after-update`.
pub fn launch_prepared_update(staged_path: &Path, installed_mode: bool) -> Result<(), String> {
    if installed_mode {
        Command::new(staged_path)
            .args(["--silent", "--relaunch"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Không thể khởi chạy bộ cài cập nhật: {e}"))?;
        Ok(())
    } else {
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Không thể xác định đường dẫn rinotes.exe: {e}"))?;
        let mut old_name = current_exe.as_os_str().to_os_string();
        old_name.push(OLD_EXE_SUFFIX);
        let old_exe = PathBuf::from(old_name);

        // Windows allows renaming a running executable, avoiding fragile cmd.exe scripts.
        move_file_replace(&current_exe, &old_exe)
            .map_err(|e| format!("Không thể sao lưu tệp rinotes.exe hiện tại: {e}"))?;
        if let Err(err) = move_file_replace(staged_path, &current_exe) {
            let _ = move_file_replace(&old_exe, &current_exe);
            return Err(format!("Không thể thay thế rinotes.exe: {err}"));
        }

        if let Err(err) = Command::new(&current_exe)
            .arg("--after-update")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            return Err(format!(
                "Đã cập nhật xong nhưng không thể tự mở lại RiNotes ({err}). Hãy mở lại thủ công."
            ));
        }
        Ok(())
    }
}

/// Removes leftover `<exe>.old` and `<exe>.new` files created by a previous portable self-update.
pub fn cleanup_stale_update_artifacts() {
    let Ok(current_exe) = std::env::current_exe() else {
        return;
    };
    for suffix in [OLD_EXE_SUFFIX, NEW_EXE_SUFFIX] {
        let mut candidate = current_exe.as_os_str().to_os_string();
        candidate.push(suffix);
        let _ = fs::remove_file(PathBuf::from(candidate));
    }
}
