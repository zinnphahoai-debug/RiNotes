use serde::Deserialize;

/// GitHub repository owner hosting official RiNotes releases.
pub const GITHUB_OWNER: &str = "zinnphahoai-debug";
/// GitHub repository name hosting official RiNotes releases.
pub const GITHUB_REPO: &str = "RiNotes";
/// Unauthenticated GitHub API endpoint returning the latest stable release.
pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/zinnphahoai-debug/RiNotes/releases/latest";
/// Base URL prefix enforced on downloaded release binaries.
pub const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/zinnphahoai-debug/RiNotes/releases/download/";
/// Base URL prefix allowed for release notes links.
pub const ALLOWED_RELEASE_PAGE_PREFIX: &str =
    "https://github.com/zinnphahoai-debug/RiNotes/releases/";
/// Installer asset published on each GitHub release tag.
pub const SETUP_ASSET_NAME: &str = "RiNotes-Setup.exe";
/// Standalone executable asset published on each GitHub release tag.
pub const PORTABLE_ASSET_NAME: &str = "rinotes.exe";

/// Parsed semantic version (`major.minor.patch`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

/// Verified metadata for a downloadable release asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub sha256: String,
}

/// Metadata for a newer stable GitHub Release available to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub tag_name: String,
    pub release_url: String,
    pub notes: String,
    pub asset: ReleaseAssetInfo,
}

/// UI-safe snapshot of background update state displayed in Settings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateUiStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
    },
    Downloading {
        version: String,
    },
    Error(String),
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// Parses a stable semantic version (`[v|V]major.minor.patch[+build]`).
/// Rejects prereleases (`-...`) and malformed strings.
pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let without_prefix = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let without_build = without_prefix
        .split_once('+')
        .map_or(without_prefix, |(base, _)| base);
    if without_build.contains('-') {
        return None;
    }
    let mut parts = without_build.split('.');
    let major = parse_numeric_part(parts.next()?)?;
    let minor = parse_numeric_part(parts.next()?)?;
    let patch = parse_numeric_part(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
    })
}

fn parse_numeric_part(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse::<u64>().ok()
}

/// Returns `true` when both strings are valid stable semvers and `remote > current`.
pub fn is_newer_version(current: &str, remote: &str) -> bool {
    match (parse_semver(current), parse_semver(remote)) {
        (Some(cur), Some(rem)) => rem > cur,
        _ => false,
    }
}

/// Returns the expected release asset filename for installed vs portable mode.
pub const fn asset_name_for_mode(installed_mode: bool) -> &'static str {
    if installed_mode {
        SETUP_ASSET_NAME
    } else {
        PORTABLE_ASSET_NAME
    }
}

/// Parses GitHub's `/releases/latest` JSON and validates download URL & SHA-256 digest.
///
/// Returns `Ok(None)` when the release is a draft/prerelease or not newer than `current_version`.
pub fn parse_latest_release_json(
    json: &str,
    current_version: &str,
    asset_name: &str,
) -> Result<Option<UpdateInfo>, String> {
    let release: GhRelease =
        serde_json::from_str(json).map_err(|e| format!("Phản hồi cập nhật không hợp lệ: {e}"))?;

    if release.draft || release.prerelease {
        return Ok(None);
    }
    let Some(remote_ver) = parse_semver(&release.tag_name) else {
        return Ok(None);
    };
    let Some(current_ver) = parse_semver(current_version) else {
        return Err(format!("Phiên bản hiện tại không hợp lệ: {current_version}"));
    };
    if remote_ver <= current_ver {
        return Ok(None);
    }

    let Some(asset) = release.assets.into_iter().find(|a| a.name == asset_name) else {
        return Err(format!(
            "Bản phát hành {} chưa có tệp {}",
            release.tag_name, asset_name
        ));
    };

    if !asset.browser_download_url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err("URL tải bản cập nhật không thuộc kho phát hành chính thức.".to_string());
    }

    let sha256 = parse_sha256_digest(asset.digest.as_deref())
        .ok_or_else(|| format!("Tệp {} thiếu mã kiểm tra SHA-256 hợp lệ.", asset.name))?;

    let release_url = if release.html_url.starts_with(ALLOWED_RELEASE_PAGE_PREFIX) {
        release.html_url
    } else {
        format!("{ALLOWED_RELEASE_PAGE_PREFIX}tag/{}", release.tag_name)
    };

    Ok(Some(UpdateInfo {
        version: format!("{}.{}.{}", remote_ver.major, remote_ver.minor, remote_ver.patch),
        tag_name: release.tag_name,
        release_url,
        notes: release.body.unwrap_or_default(),
        asset: ReleaseAssetInfo {
            name: asset.name,
            download_url: asset.browser_download_url,
            size: asset.size,
            sha256,
        },
    }))
}

/// Extracts a normalized 64-char lowercase hex SHA-256 digest from GitHub's `sha256:<hex>` field.
pub fn parse_sha256_digest(raw: Option<&str>) -> Option<String> {
    let hex = raw?.trim().strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_ascii_lowercase())
}

/// Splits an `https://host[:port]/path...` URL into `(host, port, request_target)`.
pub fn split_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Chỉ hỗ trợ kết nối HTTPS.".to_string())?;
    if rest.is_empty() {
        return Err("URL HTTPS rỗng.".to_string());
    }
    let (authority, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("Tên miền HTTPS không hợp lệ.".to_string());
    }
    let (host, port) = if let Some((h, p_str)) = authority.rsplit_once(':') {
        if h.is_empty() || !p_str.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Cổng HTTPS không hợp lệ.".to_string());
        }
        let port = p_str
            .parse::<u16>()
            .map_err(|_| "Cổng HTTPS vượt giới hạn.".to_string())?;
        (h, port)
    } else {
        (authority, 443)
    };
    if host.contains([' ', '\r', '\n', '\\']) || path_and_query.contains(['\r', '\n']) {
        return Err("URL chứa ký tự không hợp lệ.".to_string());
    }
    Ok((host.to_string(), port, path_and_query.to_string()))
}

/// Checks whether a downloaded binary starts with the Windows PE `MZ` signature.
pub fn has_pe_magic(prefix: &[u8]) -> bool {
    prefix.len() >= 2 && prefix[0] == b'M' && prefix[1] == b'Z'
}

/// Sanitizes a version label for safe use inside a temporary filename.
pub fn sanitize_version_for_filename(version: &str) -> String {
    let cleaned: String = version
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .collect();
    if cleaned.is_empty() {
        "latest".to_string()
    } else {
        cleaned
    }
}

/// Pure-Rust streaming SHA-256 hasher (FIPS 180-4) with zero external dependencies or `unsafe`.
#[derive(Debug, Clone)]
pub struct Sha256Hasher {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

const SHA256_K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4,
    0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe,
    0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f,
    0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da, 0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
    0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc,
    0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
    0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070, 0x19a4_c116,
    0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7,
    0xc671_78f2,
];

impl Default for Sha256Hasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256Hasher {
    pub const fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    pub fn update(&mut self, mut input: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((input.len() as u64) * 8);
        while !input.is_empty() {
            let space = 64 - self.buf_len;
            let take = space.min(input.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&input[..take]);
            self.buf_len += take;
            input = &input[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                compress_block(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
    }

    pub fn finish_hex(mut self) -> String {
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            compress_block(&mut self.state, &block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&self.total_bits.to_be_bytes());
        let block = self.buf;
        compress_block(&mut self.state, &block);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            for b in word.to_be_bytes() {
                const LUT: &[u8; 16] = b"0123456789abcdef";
                hex.push(LUT[(b >> 4) as usize] as char);
                hex.push(LUT[(b & 0x0F) as usize] as char);
            }
        }
        hex
    }
}

fn compress_block(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for (i, word) in w.iter_mut().take(16).enumerate() {
        let j = i * 4;
        *word = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// Computes lowercase hex SHA-256 of an in-memory byte slice.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256Hasher::new();
    hasher.update(bytes);
    hasher.finish_hex()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison_reject_prereleases_and_bad_formats() {
        assert_eq!(
            parse_semver("v0.6.0"),
            Some(SemVer {
                major: 0,
                minor: 6,
                patch: 0
            })
        );
        assert_eq!(
            parse_semver("V1.2.3+meta"),
            Some(SemVer {
                major: 1,
                minor: 2,
                patch: 3
            })
        );
        assert_eq!(parse_semver("0.6.0-beta.1"), None);
        assert_eq!(parse_semver("0.6"), None);
        assert_eq!(parse_semver(""), None);

        assert!(is_newer_version("0.5.0", "v0.6.0"));
        assert!(is_newer_version("0.5.0", "v0.5.1"));
        assert!(!is_newer_version("0.6.0", "v0.6.0"));
        assert!(!is_newer_version("0.6.0", "v0.5.9"));
        assert!(!is_newer_version("0.5.0", "v0.6.0-rc1"));
    }

    #[test]
    fn sha256_matches_standard_nist_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn parse_latest_release_validates_version_origin_and_sha256() {
        let digest = "sha256:494576cfa0ada88fa2b215409826ccfa68ae29db3387e253557d85228cd02392";
        let json = format!(
            r#"{{
                "tag_name": "v0.7.0",
                "html_url": "https://github.com/zinnphahoai-debug/RiNotes/releases/tag/v0.7.0",
                "body": "Bug fixes",
                "draft": false,
                "prerelease": false,
                "assets": [
                    {{
                        "name": "RiNotes-Setup.exe",
                        "browser_download_url": "https://github.com/zinnphahoai-debug/RiNotes/releases/download/v0.7.0/RiNotes-Setup.exe",
                        "size": 123456,
                        "digest": "{digest}"
                    }},
                    {{
                        "name": "rinotes.exe",
                        "browser_download_url": "https://github.com/zinnphahoai-debug/RiNotes/releases/download/v0.7.0/rinotes.exe",
                        "size": 98765,
                        "digest": "sha256:914674485a4f4689f4f869c6ab65951f52f94412b345238357f8093ecc26b140"
                    }}
                ]
            }}"#
        );

        let setup = parse_latest_release_json(&json, "0.6.0", SETUP_ASSET_NAME)
            .expect("valid setup release")
            .expect("newer release present");
        assert_eq!(setup.version, "0.7.0");
        assert_eq!(setup.asset.name, SETUP_ASSET_NAME);
        assert_eq!(
            setup.asset.sha256,
            "494576cfa0ada88fa2b215409826ccfa68ae29db3387e253557d85228cd02392"
        );

        let portable = parse_latest_release_json(&json, "0.6.0", PORTABLE_ASSET_NAME)
            .expect("valid portable release")
            .expect("newer release present");
        assert_eq!(portable.asset.name, PORTABLE_ASSET_NAME);

        // Up-to-date returns Ok(None).
        assert_eq!(
            parse_latest_release_json(&json, "0.7.0", SETUP_ASSET_NAME).unwrap(),
            None
        );

        // Bad origin is rejected.
        let evil = json.replace(
            "https://github.com/zinnphahoai-debug/RiNotes/releases/download/",
            "https://evil.example/download/",
        );
        assert!(parse_latest_release_json(&evil, "0.6.0", SETUP_ASSET_NAME).is_err());

        // Missing digest is rejected.
        let no_digest = json.replace(&format!(r#""digest": "{digest}""#), r#""digest": null"#);
        assert!(parse_latest_release_json(&no_digest, "0.6.0", SETUP_ASSET_NAME).is_err());
    }

    #[test]
    fn split_https_url_and_helpers_validate_strictly() {
        assert_eq!(
            split_https_url("https://api.github.com/repos/a/b/releases/latest"),
            Ok((
                "api.github.com".to_string(),
                443,
                "/repos/a/b/releases/latest".to_string()
            ))
        );
        assert_eq!(
            split_https_url("https://example.com:8443/file.exe?x=1"),
            Ok(("example.com".to_string(), 8443, "/file.exe?x=1".to_string()))
        );
        assert!(split_https_url("http://api.github.com/test").is_err());
        assert!(split_https_url("https://user@example.com/file").is_err());
        assert!(has_pe_magic(b"MZ\x90\x00"));
        assert!(!has_pe_magic(b"<!DOC"));
        assert_eq!(sanitize_version_for_filename("v0.6.1/../bad"), "v0.6.1..bad");
    }
}
