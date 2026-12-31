use std::ffi::{OsStr, OsString, c_void};
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rinotes_core::envelope::{encode_dpapi_envelope, try_parse_dpapi_envelope};
use rinotes_core::model::NotesFile;
use rinotes_core::settings::AppSettings;
use serde::Serialize;
use serde::de::DeserializeOwned;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{PCWSTR, PWSTR, w};

/// Result of loading a persisted JSON file from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome<T> {
    Loaded(T),
    Missing,
    RecoveredCorrupt { backup_path: PathBuf },
}

/// Manages atomic JSON persistence and corrupt-file recovery inside a data directory.
#[derive(Debug, Clone)]
pub struct DataStore {
    dir: PathBuf,
}

impl DataStore {
    /// Resolves the default data directory:
    /// 1. `RINOTES_DATA_DIR` environment variable if set and non-empty.
    /// 2. `%LOCALAPPDATA%\RiNotes` via `SHGetKnownFolderPath`.
    ///
    /// On startup, performs a safe one-time migration of missing `notes.json` / `settings.json`
    /// from legacy `<exe_dir>/data` into `%LOCALAPPDATA%\RiNotes` without overwriting existing
    /// files or failing on read-only executable directories.
    pub fn resolve_default() -> io::Result<Self> {
        if let Some(env_dir) = std::env::var_os("RINOTES_DATA_DIR")
            && !env_dir.is_empty()
        {
            return Ok(Self::with_dir(env_dir));
        }

        let target_dir = local_app_data_dir()?.join("RiNotes");
        if let Ok(exe_path) = std::env::current_exe()
            && let Some(exe_dir) = exe_path.parent()
        {
            let legacy_dir = exe_dir.join("data");
            let _ = migrate_legacy_data_if_needed(&legacy_dir, &target_dir);
        }

        Ok(Self::with_dir(target_dir))
    }

    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn notes_path(&self) -> PathBuf {
        self.dir.join("notes.json")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    pub fn load_notes(&self) -> io::Result<LoadOutcome<NotesFile>> {
        load_notes_or_recover(&self.notes_path())
    }

    pub fn save_notes(&self, file: &NotesFile) -> io::Result<()> {
        self.save_notes_with_encryption(file, false)
    }

    pub fn save_notes_with_encryption(&self, file: &NotesFile, encrypt: bool) -> io::Result<()> {
        let plain_bytes = serde_json::to_vec_pretty(file)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let out_bytes = if encrypt {
            let ciphertext = dpapi_encrypt(&plain_bytes)?;
            encode_dpapi_envelope(&ciphertext)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
        } else {
            plain_bytes
        };
        atomic_write_bytes(&self.dir, &self.notes_path(), &out_bytes)
    }

    pub fn load_settings(&self) -> io::Result<LoadOutcome<AppSettings>> {
        match load_json_or_recover::<AppSettings>(&self.settings_path())? {
            LoadOutcome::Loaded(settings) => Ok(LoadOutcome::Loaded(settings.validated())),
            LoadOutcome::Missing => Ok(LoadOutcome::Missing),
            LoadOutcome::RecoveredCorrupt { backup_path } => {
                Ok(LoadOutcome::RecoveredCorrupt { backup_path })
            }
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> io::Result<()> {
        let validated = settings.clone().validated();
        atomic_save_json(&self.dir, &self.settings_path(), &validated)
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

pub(crate) fn local_app_data_dir() -> io::Result<PathBuf> {
    // SAFETY: `FOLDERID_LocalAppData` is a valid static KNOWNFOLDERID reference, and the
    // returned COM-allocated PWSTR is immediately owned by `CoTaskMemGuard`.
    let raw_ptr = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None) }
        .map_err(crate::win32_io_error)?;
    let guard = CoTaskMemGuard(raw_ptr);

    if guard.0.0.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "SHGetKnownFolderPath returned null for FOLDERID_LocalAppData",
        ));
    }

    // SAFETY: `guard.0` is a valid NUL-terminated UTF-16 string allocated by Windows
    // and remains alive until `guard` drops at the end of this function.
    let len = unsafe { guard.0.len() };
    // SAFETY: `guard.0.0` points to at least `len` initialized `u16` elements.
    let slice = unsafe { std::slice::from_raw_parts(guard.0.0, len) };
    Ok(PathBuf::from(OsString::from_wide(slice)))
}

fn migrate_legacy_data_if_needed(legacy_dir: &Path, target_dir: &Path) -> io::Result<()> {
    if legacy_dir == target_dir || !legacy_dir.is_dir() {
        return Ok(());
    }

    let mut first_err: Option<io::Error> = None;
    for filename in ["notes.json", "settings.json"] {
        if let Err(err) = atomic_copy_if_missing(&legacy_dir.join(filename), target_dir, filename)
            && first_err.is_none()
        {
            first_err = Some(err);
        }
    }

    match first_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn atomic_copy_if_missing(src: &Path, target_dir: &Path, filename: &str) -> io::Result<()> {
    let dst = target_dir.join(filename);
    if !src.is_file() || dst.exists() {
        return Ok(());
    }

    fs::create_dir_all(target_dir)?;
    let bytes = fs::read(src)?;
    let tmp = tmp_path_for(&dst);

    let write_result = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }

    let tmp_wide = path_to_wide_null(&tmp);
    let dst_wide = path_to_wide_null(&dst);
    // SAFETY: Both `tmp_wide` and `dst_wide` are valid NUL-terminated UTF-16 buffers that
    // remain alive for the entire `MoveFileExW` call. Omitting `MOVEFILE_REPLACE_EXISTING`
    // ensures concurrent writers can never be overwritten during migration.
    let result = unsafe {
        MoveFileExW(
            PCWSTR(tmp_wide.as_ptr()),
            PCWSTR(dst_wide.as_ptr()),
            MOVEFILE_WRITE_THROUGH,
        )
    };

    if let Err(err) = result {
        let _ = fs::remove_file(&tmp);
        if matches!(
            crate::extract_win32_error(&err),
            Some(code) if code == ERROR_ALREADY_EXISTS.0 || code == ERROR_FILE_EXISTS.0
        ) {
            return Ok(());
        }
        return Err(crate::win32_io_error(err));
    }

    Ok(())
}

fn path_to_wide_null(path: &Path) -> Vec<u16> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide
}

fn tmp_path_for(dst: &Path) -> PathBuf {
    let mut tmp: OsString = dst.as_os_str().to_os_string();
    tmp.push(OsStr::new(".tmp"));
    PathBuf::from(tmp)
}

fn backup_candidate_path(path: &Path, unix_secs: u64, suffix: u32) -> PathBuf {
    let mut backup: OsString = path.as_os_str().to_os_string();
    if suffix == 0 {
        backup.push(OsStr::new(&format!(".bak.{unix_secs}")));
    } else {
        backup.push(OsStr::new(&format!(".bak.{unix_secs}-{suffix}")));
    }
    PathBuf::from(backup)
}

const MOVE_RETRY_DELAYS_MS: [u64; 3] = [10, 25, 50];
const WIN32_ERROR_ACCESS_DENIED: u32 = 5;
const WIN32_ERROR_SHARING_VIOLATION: u32 = 32;

pub(crate) fn is_retryable_fs_error_code(code: u32) -> bool {
    matches!(code, WIN32_ERROR_ACCESS_DENIED | WIN32_ERROR_SHARING_VIOLATION)
}

struct LocalFreeGuard(*mut u8);

impl Drop for LocalFreeGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by Windows DPAPI (`LocalAlloc`) and is freed once.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0.cast::<c_void>())));
            }
        }
    }
}

fn dpapi_encrypt(plaintext: &[u8]) -> io::Result<Vec<u8>> {
    if plaintext.is_empty() {
        return Ok(Vec::new());
    }
    let len = u32::try_from(plaintext.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "dữ liệu ghi chú quá lớn"))?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: plaintext.as_ptr().cast_mut(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `in_blob` references `plaintext` for the duration of the synchronous call; on
    // success, `out_blob.pbData` is immediately owned by `LocalFreeGuard`.
    unsafe {
        CryptProtectData(
            &in_blob,
            w!("RiNotes Notes"),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    }
    .map_err(crate::win32_io_error)?;
    let _guard = LocalFreeGuard(out_blob.pbData);
    if out_blob.pbData.is_null() || out_blob.cbData == 0 {
        return Ok(Vec::new());
    }
    // SAFETY: `out_blob.pbData` is non-null with `cbData` initialized bytes kept alive by `_guard`.
    Ok(unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }.to_vec())
}

fn dpapi_decrypt(ciphertext: &[u8]) -> io::Result<Vec<u8>> {
    if ciphertext.is_empty() {
        return Ok(Vec::new());
    }
    let len = u32::try_from(ciphertext.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "dữ liệu mã hóa quá lớn"))?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: ciphertext.as_ptr().cast_mut(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `in_blob` references `ciphertext` for the duration of the synchronous call; on
    // success, `out_blob.pbData` is immediately owned by `LocalFreeGuard`.
    unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    }
    .map_err(crate::win32_io_error)?;
    let _guard = LocalFreeGuard(out_blob.pbData);
    if out_blob.pbData.is_null() || out_blob.cbData == 0 {
        return Ok(Vec::new());
    }
    // SAFETY: `out_blob.pbData` is non-null with `cbData` initialized bytes kept alive by `_guard`.
    Ok(unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }.to_vec())
}

fn atomic_save_json<T: Serialize>(dir: &Path, dst: &Path, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write_bytes(dir, dst, &bytes)
}

fn atomic_write_bytes(dir: &Path, dst: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = tmp_path_for(dst);

    let write_result = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }

    let tmp_wide = path_to_wide_null(&tmp);
    let dst_wide = path_to_wide_null(dst);

    let mut attempt = 0usize;
    loop {
        // SAFETY: Both `tmp_wide` and `dst_wide` are valid NUL-terminated UTF-16 buffers that
        // remain alive for the entire `MoveFileExW` call.
        let result = unsafe {
            MoveFileExW(
                PCWSTR(tmp_wide.as_ptr()),
                PCWSTR(dst_wide.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };

        match result {
            Ok(()) => return Ok(()),
            Err(err) => {
                let retryable = crate::extract_win32_error(&err)
                    .is_some_and(is_retryable_fs_error_code);
                if retryable && attempt < MOVE_RETRY_DELAYS_MS.len() {
                    std::thread::sleep(std::time::Duration::from_millis(
                        MOVE_RETRY_DELAYS_MS[attempt],
                    ));
                    attempt += 1;
                    continue;
                }
                let _ = fs::remove_file(&tmp);
                return Err(crate::win32_io_error(err));
            }
        }
    }
}

fn move_corrupt_to_unique_backup(src: &Path) -> io::Result<PathBuf> {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let src_wide = path_to_wide_null(src);

    let mut suffix = 0u32;
    loop {
        let candidate = backup_candidate_path(src, unix_secs, suffix);
        if candidate.exists() {
            suffix = suffix.checked_add(1).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "exhausted unique backup filenames",
                )
            })?;
            continue;
        }

        let dst_wide = path_to_wide_null(&candidate);
        // SAFETY: Both `src_wide` and `dst_wide` are valid NUL-terminated UTF-16 buffers that
        // remain alive for the entire `MoveFileExW` call.
        let result = unsafe {
            MoveFileExW(
                PCWSTR(src_wide.as_ptr()),
                PCWSTR(dst_wide.as_ptr()),
                MOVEFILE_WRITE_THROUGH,
            )
        };

        match result {
            Ok(()) => return Ok(candidate),
            Err(err) => {
                if matches!(
                    crate::extract_win32_error(&err),
                    Some(code) if code == ERROR_ALREADY_EXISTS.0 || code == ERROR_FILE_EXISTS.0
                ) {
                    suffix = suffix.checked_add(1).ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            "exhausted unique backup filenames",
                        )
                    })?;
                    continue;
                }
                return Err(crate::win32_io_error(err));
            }
        }
    }
}

fn load_notes_or_recover(path: &Path) -> io::Result<LoadOutcome<NotesFile>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(LoadOutcome::Missing),
        Err(err) => return Err(err),
    };

    if let Some(envelope_res) = try_parse_dpapi_envelope(&bytes) {
        let ciphertext = envelope_res
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let plaintext = dpapi_decrypt(&ciphertext).map_err(|err| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "Không thể giải mã ghi chú DPAPI ({err}). Tệp này được giữ nguyên và chỉ giải mã được trên đúng tài khoản Windows đã mã hóa."
                ),
            )
        })?;
        let file = serde_json::from_slice::<NotesFile>(&plaintext).map_err(|err| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Dữ liệu sau giải mã DPAPI không hợp lệ ({err})."),
            )
        })?;
        return Ok(LoadOutcome::Loaded(file));
    }

    match serde_json::from_slice::<NotesFile>(&bytes) {
        Ok(value) => Ok(LoadOutcome::Loaded(value)),
        Err(_) => {
            let backup_path = move_corrupt_to_unique_backup(path)?;
            Ok(LoadOutcome::RecoveredCorrupt { backup_path })
        }
    }
}

fn load_json_or_recover<T: DeserializeOwned>(path: &Path) -> io::Result<LoadOutcome<T>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(LoadOutcome::Missing),
        Err(err) => return Err(err),
    };

    match serde_json::from_slice::<T>(&bytes) {
        Ok(value) => Ok(LoadOutcome::Loaded(value)),
        Err(_) => {
            let backup_path = move_corrupt_to_unique_backup(path)?;
            Ok(LoadOutcome::RecoveredCorrupt { backup_path })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use rinotes_core::model::{Note, NoteRect, NoteStyle, SCHEMA_VERSION, Visibility};
    use rinotes_core::settings::{MAX_NOTE_HEIGHT, MIN_NOTE_WIDTH, MIN_OPACITY};

    use super::*;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("rinotes_test_{label}_{pid}_{seq}_{nanos}"));
            fs::create_dir_all(&path).expect("create temp test dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn sample_notes_file(content: &str) -> NotesFile {
        NotesFile {
            schema_version: SCHEMA_VERSION,
            notes: vec![Note {
                id: "note-1".to_string(),
                content: content.to_string(),
                created_at: 1_700_000_000,
                updated_at: 1_700_000_123,
                rect: NoteRect {
                    x: 120,
                    y: 80,
                    width: 280,
                    height: 260,
                },
                visibility: Visibility::Expanded,
                was_rolled_up: false,
                was_bubble: false,
                auto_bubbled: false,
                always_on_top: true,
                style: NoteStyle::default(),
            }],
        }
    }

    #[test]
    fn atomic_save_and_load_notes_roundtrip() {
        let tmp = TempDirGuard::new("roundtrip");
        let store = DataStore::with_dir(tmp.path());
        let expected = sample_notes_file("Ghi chú tiếng Việt");

        store.save_notes(&expected).expect("save_notes");
        assert!(!tmp.path().join("notes.json.tmp").exists());
        assert!(store.notes_path().exists());

        let loaded = store.load_notes().expect("load_notes");
        assert_eq!(loaded, LoadOutcome::Loaded(expected));
    }

    #[test]
    fn atomic_save_overwrites_existing_notes_and_settings() {
        let tmp = TempDirGuard::new("overwrite");
        let store = DataStore::with_dir(tmp.path());

        store
            .save_notes(&sample_notes_file("first"))
            .expect("first save_notes");
        let second = sample_notes_file("second");
        store.save_notes(&second).expect("second save_notes");
        assert_eq!(
            store.load_notes().expect("load_notes"),
            LoadOutcome::Loaded(second)
        );
        assert!(!tmp.path().join("notes.json.tmp").exists());

        let unvalidated = AppSettings {
            schema_version: 99,
            default_width: 10,
            default_height: 9999,
            default_always_on_top: false,
            default_style: NoteStyle {
                shape: "   ".to_string(),
                pin_style: String::new(),
                theme: "mint".to_string(),
                opacity: 5,
            },
            ..AppSettings::default()
        };
        store.save_settings(&unvalidated).expect("save_settings");
        assert!(!tmp.path().join("settings.json.tmp").exists());

        let loaded = store.load_settings().expect("load_settings");
        assert_eq!(
            loaded,
            LoadOutcome::Loaded(AppSettings {
                schema_version: SCHEMA_VERSION,
                default_width: MIN_NOTE_WIDTH,
                default_height: MAX_NOTE_HEIGHT,
                default_always_on_top: false,
                default_style: NoteStyle {
                    shape: "classic_pin".to_string(),
                    pin_style: "push_pin".to_string(),
                    theme: "mint".to_string(),
                    opacity: MIN_OPACITY,
                },
                ..AppSettings::default()
            })
        );
    }

    #[test]
    fn load_missing_returns_missing() {
        let tmp = TempDirGuard::new("missing");
        let store = DataStore::with_dir(tmp.path());

        assert_eq!(store.load_notes().expect("load_notes"), LoadOutcome::Missing);
        assert_eq!(
            store.load_settings().expect("load_settings"),
            LoadOutcome::Missing
        );
    }

    #[test]
    fn corrupt_notes_json_creates_backup_and_returns_recovered_outcome() {
        let tmp = TempDirGuard::new("corrupt");
        let store = DataStore::with_dir(tmp.path());
        let corrupt = br#"{"schema_version": 1, "notes": ["#;
        fs::write(store.notes_path(), corrupt).expect("write corrupt notes.json");

        let outcome = store.load_notes().expect("load_notes recovers corrupt");
        let LoadOutcome::RecoveredCorrupt { backup_path } = outcome else {
            panic!("expected RecoveredCorrupt, got {outcome:?}");
        };

        assert!(backup_path.exists());
        assert_eq!(
            fs::read(&backup_path).expect("read backup"),
            corrupt.as_slice()
        );
        assert!(!store.notes_path().exists());
        assert_eq!(
            store.load_notes().expect("second load_notes"),
            LoadOutcome::Missing
        );
    }

    #[test]
    fn corrupt_notes_json_does_not_overwrite_existing_backup() {
        let tmp = TempDirGuard::new("corrupt_collision");
        let store = DataStore::with_dir(tmp.path());
        let corrupt = br#"{"schema_version": 1, "notes": ["#;
        fs::write(store.notes_path(), corrupt).expect("write corrupt notes.json");

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let sentinel = b"existing-backup-do-not-overwrite";
        let mut preexisting = Vec::new();
        for offset in 0..=5 {
            let path = tmp.path().join(format!("notes.json.bak.{}", now_secs + offset));
            fs::write(&path, sentinel).expect("write preexisting backup");
            preexisting.push(path);
        }

        let outcome = store.load_notes().expect("load_notes recovers corrupt");
        let LoadOutcome::RecoveredCorrupt { backup_path } = outcome else {
            panic!("expected RecoveredCorrupt, got {outcome:?}");
        };

        assert!(!preexisting.contains(&backup_path));
        for path in &preexisting {
            assert_eq!(fs::read(path).expect("read preexisting"), sentinel.as_slice());
        }
        assert_eq!(
            fs::read(&backup_path).expect("read new backup"),
            corrupt.as_slice()
        );
        let name = backup_path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("backup filename utf8");
        assert!(name.ends_with("-1"), "expected -1 suffix, got {name}");
    }

    #[test]
    fn migrate_legacy_data_copies_missing_files_without_overwriting_existing() {
        let legacy = TempDirGuard::new("migrate_legacy");
        let target = TempDirGuard::new("migrate_target");

        fs::write(legacy.path().join("notes.json"), b"legacy-notes").expect("write legacy notes");
        fs::write(legacy.path().join("settings.json"), b"legacy-settings")
            .expect("write legacy settings");
        fs::write(target.path().join("notes.json"), b"existing-notes")
            .expect("write existing notes");

        migrate_legacy_data_if_needed(legacy.path(), target.path()).expect("migrate");

        assert_eq!(
            fs::read(target.path().join("notes.json")).expect("read target notes"),
            b"existing-notes"
        );
        assert_eq!(
            fs::read(target.path().join("settings.json")).expect("read target settings"),
            b"legacy-settings"
        );
        assert_eq!(
            fs::read(legacy.path().join("notes.json")).expect("legacy notes preserved"),
            b"legacy-notes"
        );
        assert_eq!(
            fs::read(legacy.path().join("settings.json")).expect("legacy settings preserved"),
            b"legacy-settings"
        );
        assert!(!target.path().join("notes.json.tmp").exists());
        assert!(!target.path().join("settings.json.tmp").exists());
    }

    #[test]
    fn migrate_legacy_data_noop_when_legacy_dir_missing() {
        let root = TempDirGuard::new("migrate_noop");
        let legacy = root.path().join("missing_data");
        let target = root.path().join("target_data");

        migrate_legacy_data_if_needed(&legacy, &target).expect("migrate noop");
        assert!(!target.exists());
    }

    #[test]
    fn retryable_fs_error_code_matches_access_denied_and_sharing_violation() {
        assert!(is_retryable_fs_error_code(5));
        assert!(is_retryable_fs_error_code(32));
        assert!(!is_retryable_fs_error_code(2));
        assert!(!is_retryable_fs_error_code(183));
    }

    #[test]
    fn dpapi_encrypted_notes_roundtrip_and_preserves_unreadable_envelope() {
        let tmp = TempDirGuard::new("dpapi_roundtrip");
        let store = DataStore::with_dir(tmp.path());
        let expected = sample_notes_file("Bí mật tiếng Việt");

        store
            .save_notes_with_encryption(&expected, true)
            .expect("save encrypted notes");
        let raw = fs::read_to_string(store.notes_path()).expect("read raw envelope");
        assert!(raw.contains("rinotes-dpapi-v1"));
        assert!(!raw.contains("Bí mật tiếng Việt"));

        let loaded = store.load_notes().expect("load encrypted notes");
        assert_eq!(loaded, LoadOutcome::Loaded(expected));

        // Corrupt DPAPI payload must return Err and never delete/overwrite notes.json.
        let bad_env = r#"{"format":"rinotes-dpapi-v1","data":"AQIDBA=="}"#;
        fs::write(store.notes_path(), bad_env).expect("write unreadable envelope");
        assert!(store.load_notes().is_err());
        assert_eq!(
            fs::read_to_string(store.notes_path()).expect("envelope preserved"),
            bad_env
        );
    }
}
