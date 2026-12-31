use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;
const APP_ICON_GROUP_ID: u16 = 1;
const VERSION_INFO_ID: u16 = 1;
const APP_MANIFEST_ID: u16 = 1;
const RES_HEADER_SIZE: u32 = 32;
const LANG_EN_US: u16 = 0x0409;
const CODEPAGE_UNICODE: u16 = 0x04B0;
const MEM_ICON: u16 = 0x1010;
const MEM_GROUP_ICON: u16 = 0x1030;
const MEM_VERSION: u16 = 0x0030;
const MEM_MANIFEST: u16 = 0x0030;

/// Metadata strings embedded in a Win32 `VS_VERSION_INFO` resource block.
pub struct VersionMetadata<'a> {
    pub company_name: &'a str,
    pub file_description: &'a str,
    pub internal_name: &'a str,
    pub legal_copyright: &'a str,
    pub original_filename: &'a str,
    pub product_name: &'a str,
    pub pkg_version: &'a str,
}

/// Builds a complete Win32 `.res` file embedding icon frames from `ico` and `VS_VERSION_INFO`.
pub fn build_win32_res(ico: &[u8], meta: &VersionMetadata<'_>) -> Vec<u8> {
    assert!(ico.len() >= 6, "ICO file too short for ICONDIR header");
    let reserved = read_u16(ico, 0);
    let icon_type = read_u16(ico, 2);
    let count = read_u16(ico, 4) as usize;
    assert_eq!(reserved, 0, "ICO reserved field must be 0");
    assert_eq!(icon_type, 1, "ICO type field must be 1");
    assert!(
        count > 0 && count <= u16::MAX as usize,
        "invalid ICO image count: {count}"
    );

    let table_end = 6 + count * 16;
    assert!(
        ico.len() >= table_end,
        "ICO file too short for directory entries"
    );

    let mut res = Vec::with_capacity(ico.len() + 1024);

    // Mandatory 32-byte empty resource header at the start of every Win32 .res file.
    write_res_header(&mut res, 0, 0, 0, 0, 0);

    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&0u16.to_le_bytes()); // reserved
    group.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    group.extend_from_slice(&(count as u16).to_le_bytes());

    for idx in 0..count {
        let entry_offset = 6 + idx * 16;
        let entry = &ico[entry_offset..entry_offset + 16];
        let bytes_in_res = read_u32(entry, 8) as usize;
        let image_offset = read_u32(entry, 12) as usize;
        let image_end = image_offset
            .checked_add(bytes_in_res)
            .expect("ICO image offset overflow");
        assert!(
            image_end <= ico.len(),
            "ICO frame {} extends past EOF ({image_end} > {})",
            idx + 1,
            ico.len()
        );

        let resource_id = (idx + 1) as u16;
        let image_data = &ico[image_offset..image_end];
        write_res_header(
            &mut res,
            image_data.len() as u32,
            RT_ICON,
            resource_id,
            MEM_ICON,
            LANG_EN_US,
        );
        res.extend_from_slice(image_data);
        pad_to_4(&mut res);

        group.extend_from_slice(&entry[0..12]);
        group.extend_from_slice(&resource_id.to_le_bytes());
    }

    write_res_header(
        &mut res,
        group.len() as u32,
        RT_GROUP_ICON,
        APP_ICON_GROUP_ID,
        MEM_GROUP_ICON,
        LANG_EN_US,
    );
    res.extend_from_slice(&group);
    pad_to_4(&mut res);

    let version_info = build_vs_version_info(meta);
    write_res_header(
        &mut res,
        version_info.len() as u32,
        RT_VERSION,
        VERSION_INFO_ID,
        MEM_VERSION,
        LANG_EN_US,
    );
    res.extend_from_slice(&version_info);
    pad_to_4(&mut res);

    let manifest = build_app_manifest_xml(meta.internal_name, meta.pkg_version);
    let manifest_bytes = manifest.as_bytes();
    write_res_header(
        &mut res,
        manifest_bytes.len() as u32,
        RT_MANIFEST,
        APP_MANIFEST_ID,
        MEM_MANIFEST,
        LANG_EN_US,
    );
    res.extend_from_slice(manifest_bytes);
    pad_to_4(&mut res);

    res
}

/// Writes a `.res` file to `OUT_DIR` and links it into binaries when targeting MSVC.
pub fn emit_msvc_resources(ico_path: &Path, res_file_name: &str, meta: &VersionMetadata<'_>) {
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env != "msvc" {
        return;
    }

    let ico_bytes = fs::read(ico_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", ico_path.display()));
    let res_bytes = build_win32_res(&ico_bytes, meta);
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join(res_file_name);
    fs::write(&res_path, res_bytes)
        .unwrap_or_else(|err| panic!("failed to write {}: {err}", res_path.display()));

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

fn parse_version_quad(version: &str) -> (u16, u16, u16, u16) {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.').map(|s| s.parse::<u16>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn push_utf16_null(out: &mut Vec<u8>, s: &str) {
    for unit in s.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
}

fn finalize_block_len(block: &mut [u8]) {
    let len = u16::try_from(block.len()).expect("version info block exceeds u16::MAX bytes");
    block[0..2].copy_from_slice(&len.to_le_bytes());
}

fn build_version_string_entry(key: &str, value: &str) -> Vec<u8> {
    let value_units: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let value_len_words =
        u16::try_from(value_units.len()).expect("version string value exceeds u16::MAX words");

    let mut block = Vec::new();
    block.extend_from_slice(&0u16.to_le_bytes()); // wLength placeholder
    block.extend_from_slice(&value_len_words.to_le_bytes()); // wValueLength (in UTF-16 words)
    block.extend_from_slice(&1u16.to_le_bytes()); // wType = text
    push_utf16_null(&mut block, key);
    pad_to_4(&mut block);
    for unit in value_units {
        block.extend_from_slice(&unit.to_le_bytes());
    }
    finalize_block_len(&mut block);
    block
}

fn build_version_container(w_type: u16, key: &str, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let value_len_bytes =
        u16::try_from(value.len()).expect("version block value exceeds u16::MAX bytes");

    let mut block = Vec::new();
    block.extend_from_slice(&0u16.to_le_bytes()); // wLength placeholder
    block.extend_from_slice(&value_len_bytes.to_le_bytes()); // wValueLength (in bytes)
    block.extend_from_slice(&w_type.to_le_bytes());
    push_utf16_null(&mut block, key);
    pad_to_4(&mut block);
    if !value.is_empty() {
        block.extend_from_slice(value);
    }
    for child in children {
        pad_to_4(&mut block);
        block.extend_from_slice(child);
    }
    finalize_block_len(&mut block);
    block
}

fn build_vs_version_info(meta: &VersionMetadata<'_>) -> Vec<u8> {
    let (major, minor, patch, build) = parse_version_quad(meta.pkg_version);
    let version_ms = (u32::from(major) << 16) | u32::from(minor);
    let version_ls = (u32::from(patch) << 16) | u32::from(build);
    let file_version_str = format!("{major}.{minor}.{patch}.{build}");

    let mut fixed = Vec::with_capacity(52);
    for field in [
        0xFEEF_04BDu32, // dwSignature
        0x0001_0000u32, // dwStrucVersion
        version_ms,     // dwFileVersionMS
        version_ls,     // dwFileVersionLS
        version_ms,     // dwProductVersionMS
        version_ls,     // dwProductVersionLS
        0x0000_003Fu32, // dwFileFlagsMask
        0x0000_0000u32, // dwFileFlags
        0x0004_0004u32, // dwFileOS = VOS_NT_WINDOWS32
        0x0000_0001u32, // dwFileType = VFT_APP
        0x0000_0000u32, // dwFileSubtype
        0x0000_0000u32, // dwFileDateMS
        0x0000_0000u32, // dwFileDateLS
    ] {
        fixed.extend_from_slice(&field.to_le_bytes());
    }

    let entries = [
        build_version_string_entry("CompanyName", meta.company_name),
        build_version_string_entry("FileDescription", meta.file_description),
        build_version_string_entry("FileVersion", &file_version_str),
        build_version_string_entry("InternalName", meta.internal_name),
        build_version_string_entry("LegalCopyright", meta.legal_copyright),
        build_version_string_entry("OriginalFilename", meta.original_filename),
        build_version_string_entry("ProductName", meta.product_name),
        build_version_string_entry("ProductVersion", meta.pkg_version),
    ];
    let string_table = build_version_container(1, "040904B0", &[], &entries);
    let string_file_info = build_version_container(1, "StringFileInfo", &[], &[string_table]);

    let mut translation = Vec::with_capacity(4);
    translation.extend_from_slice(&LANG_EN_US.to_le_bytes());
    translation.extend_from_slice(&CODEPAGE_UNICODE.to_le_bytes());
    let var_entry = build_version_container(0, "Translation", &translation, &[]);
    let var_file_info = build_version_container(1, "VarFileInfo", &[], &[var_entry]);

    build_version_container(
        0,
        "VS_VERSION_INFO",
        &fixed,
        &[string_file_info, var_file_info],
    )
}

fn xml_escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Builds a UTF-8 Windows application manifest enabling Common Controls v6, `asInvoker`
/// execution level, Windows 10/11 compatibility, and Per-Monitor DPI Awareness V2.
pub fn build_app_manifest_xml(name: &str, version: &str) -> String {
    let (major, minor, patch, build) = parse_version_quad(version);
    let safe_name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '.'
            }
        })
        .collect();
    let identity_name = if safe_name.is_empty() {
        "RiNotes".to_string()
    } else {
        safe_name
    };
    let ver = format!("{major}.{minor}.{patch}.{build}");
    let escaped_name = xml_escape_attr(&identity_name);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="{ver}" processorArchitecture="*" name="{escaped_name}" type="win32"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#
    )
}

fn write_res_header(
    out: &mut Vec<u8>,
    data_size: u32,
    type_id: u16,
    name_id: u16,
    memory_flags: u16,
    language_id: u16,
) {
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&RES_HEADER_SIZE.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&type_id.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&name_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&memory_flags.to_le_bytes());
    out.extend_from_slice(&language_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
}

fn pad_to_4(out: &mut Vec<u8>) {
    let rem = out.len() % 4;
    if rem != 0 {
        out.resize(out.len() + (4 - rem), 0);
    }
}

fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16_le(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    fn parse_res_records(res: &[u8]) -> Vec<(u16, u16, u32)> {
        let mut offset = 0usize;
        let mut records = Vec::new();
        while offset < res.len() {
            assert_eq!(offset % 4, 0, "record header must be 4-byte aligned");
            assert!(offset + 32 <= res.len(), "truncated .res header");
            let data_size = read_u32(res, offset);
            let header_size = read_u32(res, offset + 4);
            assert_eq!(header_size, RES_HEADER_SIZE);
            assert_eq!(read_u16(res, offset + 8), 0xFFFF);
            let type_id = read_u16(res, offset + 10);
            assert_eq!(read_u16(res, offset + 12), 0xFFFF);
            let name_id = read_u16(res, offset + 14);
            records.push((type_id, name_id, data_size));
            offset += header_size as usize + data_size as usize;
            let rem = offset % 4;
            if rem != 0 {
                offset += 4 - rem;
            }
        }
        assert_eq!(offset, res.len(), "trailing bytes after final .res record");
        records
    }

    #[test]
    fn parse_version_quad_handles_semver_prerelease_and_four_part() {
        assert_eq!(parse_version_quad("0.2.0"), (0, 2, 0, 0));
        assert_eq!(parse_version_quad("1.2.3-beta.1+sha"), (1, 2, 3, 0));
        assert_eq!(parse_version_quad("2.3.4.5"), (2, 3, 4, 5));
        assert_eq!(parse_version_quad("invalid"), (0, 0, 0, 0));
    }

    #[test]
    fn build_vs_version_info_encodes_signature_version_and_strings() {
        let meta = VersionMetadata {
            company_name: "RiNotes",
            file_description: "RiNotes Setup",
            internal_name: "rinotes-setup",
            legal_copyright: "Copyright (c) 2027 zinnphahoai-debug",
            original_filename: "RiNotes-Setup.exe",
            product_name: "RiNotes",
            pkg_version: "0.2.0-rc.1",
        };
        let block = build_vs_version_info(&meta);
        assert_eq!(read_u16(&block, 0) as usize, block.len());
        assert_eq!(read_u16(&block, 2), 52);
        assert_eq!(read_u16(&block, 4), 0);
        assert!(contains_subslice(&block, &0xFEEF_04BDu32.to_le_bytes()));
        assert!(contains_subslice(&block, &0x0000_0002u32.to_le_bytes())); // version_ms (0.2)
        assert!(contains_subslice(&block, &utf16_le("VS_VERSION_INFO")));
        assert!(contains_subslice(&block, &utf16_le("RiNotes Setup")));
        assert!(contains_subslice(&block, &utf16_le("Copyright (c) 2027 zinnphahoai-debug")));
        assert!(contains_subslice(&block, &utf16_le("0.2.0.0")));
        assert!(contains_subslice(&block, &utf16_le("0.2.0-rc.1")));
        assert!(contains_subslice(&block, &utf16_le("RiNotes-Setup.exe")));
    }

    #[test]
    fn build_win32_res_embeds_icons_group_and_version_from_app_ico() {
        let ico_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("app")
            .join("assets")
            .join("rinotes.ico");
        let ico = fs::read(&ico_path).expect("app rinotes.ico should be readable");
        let icon_count = read_u16(&ico, 4) as usize;

        for meta in [
            VersionMetadata {
                company_name: "RiNotes",
                file_description: "RiNotes",
                internal_name: "rinotes",
                legal_copyright: "Copyright (c) 2027 zinnphahoai-debug",
                original_filename: "rinotes.exe",
                product_name: "RiNotes",
                pkg_version: "0.2.0",
            },
            VersionMetadata {
                company_name: "RiNotes",
                file_description: "RiNotes Setup",
                internal_name: "rinotes-setup",
                legal_copyright: "Copyright (c) 2027 zinnphahoai-debug",
                original_filename: "RiNotes-Setup.exe",
                product_name: "RiNotes",
                pkg_version: "0.2.0",
            },
        ] {
            let res = build_win32_res(&ico, &meta);
            let records = parse_res_records(&res);
            assert_eq!(records[0], (0, 0, 0));
            assert_eq!(records.len(), 1 + icon_count + 3);
            for idx in 0..icon_count {
                assert_eq!(records[1 + idx].0, RT_ICON);
                assert_eq!(records[1 + idx].1, (idx + 1) as u16);
            }
            let group_rec = records[1 + icon_count];
            assert_eq!(group_rec.0, RT_GROUP_ICON);
            assert_eq!(group_rec.1, APP_ICON_GROUP_ID);
            assert_eq!(group_rec.2 as usize, 6 + icon_count * 14);
            let ver_rec = records[2 + icon_count];
            assert_eq!(ver_rec.0, RT_VERSION);
            assert_eq!(ver_rec.1, VERSION_INFO_ID);
            assert!(ver_rec.2 > 0);
            let manifest_rec = records[3 + icon_count];
            assert_eq!(manifest_rec.0, RT_MANIFEST);
            assert_eq!(manifest_rec.1, APP_MANIFEST_ID);
            assert!(manifest_rec.2 > 0);
            assert!(contains_subslice(&res, &utf16_le(meta.file_description)));
            assert!(contains_subslice(&res, &utf16_le(meta.legal_copyright)));
            assert!(contains_subslice(&res, &utf16_le(meta.original_filename)));
            assert!(contains_subslice(&res, b"PerMonitorV2"));
        }
    }

    #[test]
    fn build_app_manifest_xml_contains_dpi_v2_as_invoker_and_comctl6() {
        let xml = build_app_manifest_xml("rinotes", "0.6.0-rc.1");
        assert!(xml.contains("version=\"0.6.0.0\""));
        assert!(xml.contains("name=\"rinotes\""));
        assert!(xml.contains("Microsoft.Windows.Common-Controls"));
        assert!(xml.contains("level=\"asInvoker\""));
        assert!(xml.contains("<dpiAwareness xmlns=\"http://schemas.microsoft.com/SMI/2016/WindowsSettings\">PerMonitorV2</dpiAwareness>"));
        assert!(xml.contains("{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"));
    }
}
