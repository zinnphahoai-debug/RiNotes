use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr;

use rinotes_core::update::{
    LATEST_RELEASE_API_URL, Sha256Hasher, UpdateInfo, asset_name_for_mode, has_pe_magic,
    parse_latest_release_json, sanitize_version_for_filename, split_https_url,
};
use windows::Win32::Foundation::{HANDLE, HWND, TRUST_E_NOSIGNATURE};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_FLAG_SECURE,
    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
    WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CHOICE_FILE, WTD_LIFETIME_SIGNING_FLAG, WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
    WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    WTD_USE_DEFAULT_OSVER_CHECK, WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain,
    WTHelperProvDataFromStateData, WinVerifyTrust,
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

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

fn ensure_not_reparse_point(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink()
                || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
            {
                return Err(format!(
                    "Từ chối đường dẫn liên kết không an toàn: {}",
                    path.display()
                ));
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Không thể kiểm tra tệp {}: {err}", path.display())),
    }
}

fn update_staging_dir() -> Result<PathBuf, String> {
    let base = crate::storage::local_app_data_dir()
        .map_err(|e| format!("Không thể xác định thư mục cập nhật: {e}"))?;
    let app_dir = base.join("RiNotes");
    let updates_dir = app_dir.join("updates");
    ensure_not_reparse_point(&app_dir)?;
    ensure_not_reparse_point(&updates_dir)?;
    fs::create_dir_all(&updates_dir)
        .map_err(|e| format!("Không thể tạo thư mục cập nhật: {e}"))?;
    ensure_not_reparse_point(&updates_dir)?;
    Ok(updates_dir)
}

fn staging_path_for_update(info: &UpdateInfo, installed_mode: bool) -> Result<PathBuf, String> {
    let ver = sanitize_version_for_filename(&info.version);
    if installed_mode {
        Ok(update_staging_dir()?.join(format!("RiNotes-Setup-{ver}.exe")))
    } else {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Không thể xác định đường dẫn rinotes.exe: {e}"))?;
        let mut new_name = exe.as_os_str().to_os_string();
        new_name.push(NEW_EXE_SUFFIX);
        Ok(PathBuf::from(new_name))
    }
}

fn verify_staged_update_file(path: &Path, expected_sha256: &str) -> Result<(), String> {
    ensure_not_reparse_point(path)?;
    let mut file = File::open(path)
        .map_err(|e| format!("Không thể mở tệp cập nhật để xác minh: {e}"))?;
    let mut hasher = Sha256Hasher::new();
    let mut buf = vec![0u8; READ_CHUNK_SIZE];
    let mut magic_buf = Vec::with_capacity(2);
    let mut total_bytes: u64 = 0;

    loop {
        let read = file
            .read(&mut buf)
            .map_err(|e| format!("Lỗi đọc tệp cập nhật khi xác minh: {e}"))?;
        if read == 0 {
            break;
        }
        total_bytes = total_bytes.saturating_add(read as u64);
        if total_bytes > MAX_DOWNLOAD_BYTES {
            return Err("Tệp cập nhật vượt quá giới hạn dung lượng an toàn.".to_string());
        }
        if magic_buf.len() < 2 {
            let need = 2 - magic_buf.len();
            let take = need.min(read);
            magic_buf.extend_from_slice(&buf[..take]);
        }
        hasher.update(&buf[..read]);
    }

    if !has_pe_magic(&magic_buf) {
        return Err("Tệp cập nhật không phải tệp thực thi Windows hợp lệ.".to_string());
    }
    if hasher.finish_hex() != expected_sha256 {
        return Err("Mã kiểm tra SHA-256 không còn khớp — đã hủy cập nhật.".to_string());
    }
    Ok(())
}

/// Downloads the verified release asset to a staging path and verifies size, PE header, and SHA-256.
pub fn download_and_prepare_update(
    info: &UpdateInfo,
    current_version: &str,
    installed_mode: bool,
) -> Result<PathBuf, String> {
    let staged_path = staging_path_for_update(info, installed_mode)?;
    ensure_not_reparse_point(&staged_path)?;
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct SignerIdentity {
    issuer_der: Vec<u8>,
    subject_der: Vec<u8>,
}

fn verify_authenticode_signer(path: &Path) -> Result<Option<SignerIdentity>, String> {
    let wide_path = path_to_wide_null(path);
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide_path.as_ptr()),
        hFile: HANDLE::default(),
        pgKnownSubject: ptr::null_mut(),
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut trust_data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT
            | WTD_USE_DEFAULT_OSVER_CHECK
            | WTD_LIFETIME_SIGNING_FLAG,
        ..WINTRUST_DATA::default()
    };

    // SAFETY: `action` and `trust_data` (pointing to stack-live `file_info` and NUL-terminated
    // `wide_path`) are valid for the synchronous `WinVerifyTrust` call.
    let status = unsafe {
        WinVerifyTrust(
            HWND::default(),
            &mut action,
            (&mut trust_data as *mut WINTRUST_DATA).cast::<c_void>(),
        )
    };

    let result = if status == TRUST_E_NOSIGNATURE.0 {
        Ok(None)
    } else if status != 0 {
        Err(format!(
            "Chữ ký số Authenticode không hợp lệ (mã 0x{:08X}).",
            status as u32
        ))
    } else {
        // SAFETY: `trust_data.hWVTStateData` was populated by a successful `WTD_STATEACTION_VERIFY`
        // call and stays valid until `WTD_STATEACTION_CLOSE` runs below.
        let prov_data = unsafe { WTHelperProvDataFromStateData(trust_data.hWVTStateData) };
        if prov_data.is_null() {
            Err("Không thể đọc dữ liệu chứng chỉ từ WinVerifyTrust.".to_string())
        } else {
            // SAFETY: `prov_data` is non-null and owned by the active verify state.
            let signer = unsafe { WTHelperGetProvSignerFromChain(prov_data, 0, false, 0) };
            if signer.is_null() {
                Err("Không tìm thấy thông tin người ký trong chuỗi chứng chỉ.".to_string())
            } else {
                // SAFETY: `signer` is non-null and owned by the active verify state.
                let cert_entry = unsafe { WTHelperGetProvCertFromChain(signer, 0) };
                let p_cert = if cert_entry.is_null() {
                    ptr::null()
                } else {
                    // SAFETY: `cert_entry` is verified non-null and owned by the active verify state.
                    unsafe { (*cert_entry).pCert }
                };
                let p_cert_info = if p_cert.is_null() {
                    ptr::null()
                } else {
                    // SAFETY: `p_cert` is verified non-null and owned by the active verify state.
                    unsafe { (*p_cert).pCertInfo }
                };
                if p_cert_info.is_null() {
                    Err("Không tìm thấy chứng chỉ lá của tệp cập nhật.".to_string())
                } else {
                    // SAFETY: Verified non-null `p_cert_info` points to valid decoded certificate blobs
                    // for the lifetime of the active WinVerifyTrust state.
                    let info = unsafe { &*p_cert_info };
                    if info.Issuer.pbData.is_null()
                        || info.Issuer.cbData == 0
                        || info.Subject.pbData.is_null()
                        || info.Subject.cbData == 0
                    {
                        Err("Chứng chỉ thiếu thông tin Issuer/Subject hợp lệ.".to_string())
                    } else {
                        // SAFETY: `pbData` pointers are non-null with lengths `cbData` verified > 0.
                        let issuer_der = unsafe {
                            std::slice::from_raw_parts(info.Issuer.pbData, info.Issuer.cbData as usize)
                                .to_vec()
                        };
                        // SAFETY: `pbData` pointers are non-null with lengths `cbData` verified > 0.
                        let subject_der = unsafe {
                            std::slice::from_raw_parts(
                                info.Subject.pbData,
                                info.Subject.cbData as usize,
                            )
                            .to_vec()
                        };
                        Ok(Some(SignerIdentity {
                            issuer_der,
                            subject_der,
                        }))
                    }
                }
            }
        }
    };

    trust_data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: Releases any state allocated by the matching `WTD_STATEACTION_VERIFY` call.
    let _ = unsafe {
        WinVerifyTrust(
            HWND::default(),
            &mut action,
            (&mut trust_data as *mut WINTRUST_DATA).cast::<c_void>(),
        )
    };

    result
}

/// Re-verifies SHA-256 (and Authenticode publisher identity when the running executable itself is
/// validly signed) of a staged update immediately before launching or replacing binaries.
///
/// - Installed mode: spawns `RiNotes-Setup-<ver>.exe --silent --relaunch`.
/// - Portable mode: renames the running executable to `.old`, moves the new `rinotes.exe` into
///   place (rolling back on failure), and spawns the updated binary with `--after-update`.
pub fn launch_prepared_update(
    staged_path: &Path,
    expected_sha256: &str,
    installed_mode: bool,
) -> Result<(), String> {
    if let Err(err) = verify_staged_update_file(staged_path, expected_sha256) {
        let _ = fs::remove_file(staged_path);
        return Err(err);
    }

    // Automatically enforce Authenticode + same-publisher verification once signed builds ship,
    // without breaking updates for current unsigned releases.
    if let Ok(current_exe) = std::env::current_exe()
        && let Ok(Some(expected_signer)) = verify_authenticode_signer(&current_exe)
    {
        match verify_authenticode_signer(staged_path) {
            Ok(Some(actual_signer)) if actual_signer == expected_signer => {}
            Ok(Some(_)) => {
                let _ = fs::remove_file(staged_path);
                return Err(
                    "Nhà phát hành chữ ký số của bản cập nhật không khớp — đã hủy cập nhật để đảm bảo an toàn."
                        .to_string(),
                );
            }
            Ok(None) => {
                let _ = fs::remove_file(staged_path);
                return Err(
                    "Bản cập nhật chưa được ký số Authenticode như bản hiện tại — đã hủy cập nhật."
                        .to_string(),
                );
            }
            Err(err) => {
                let _ = fs::remove_file(staged_path);
                return Err(err);
            }
        }
    }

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

/// Removes leftover `<exe>.old`, `<exe>.new`, and staged `RiNotes-Setup-*.exe` files created by previous updates.
pub fn cleanup_stale_update_artifacts() {
    if let Ok(current_exe) = std::env::current_exe() {
        for suffix in [OLD_EXE_SUFFIX, NEW_EXE_SUFFIX] {
            let mut candidate = current_exe.as_os_str().to_os_string();
            candidate.push(suffix);
            let _ = fs::remove_file(PathBuf::from(candidate));
        }
    }

    if let Ok(base) = crate::storage::local_app_data_dir() {
        let updates_dir = base.join("RiNotes").join("updates");
        if ensure_not_reparse_point(&updates_dir).is_ok()
            && let Ok(entries) = fs::read_dir(&updates_dir)
        {
            for entry in entries.flatten() {
                let path = entry.path();
                let is_setup_exe = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("RiNotes-Setup-") && n.ends_with(".exe"));
                if is_setup_exe && ensure_not_reparse_point(&path).is_ok() {
                    let _ = fs::remove_file(&path);
                }
            }
            let _ = fs::remove_dir(&updates_dir);
        }
    }
}
