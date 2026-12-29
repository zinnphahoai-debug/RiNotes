use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const APP_ICON_GROUP_ID: u16 = 1;
const VERSION_INFO_ID: u16 = 1;
const RES_HEADER_SIZE: u32 = 32;
const LANG_EN_US: u16 = 0x0409;
const CODEPAGE_UNICODE: u16 = 0x04B0;
const MEM_ICON: u16 = 0x1010;
const MEM_GROUP_ICON: u16 = 0x1030;
const MEM_VERSION: u16 = 0x0030;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(rinotes_bundle)");
    println!("cargo:rerun-if-env-changed=RINOTES_EXE");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../app/assets/rinotes.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=../../Cargo.toml");

    if let Some(exe_path) = env::var_os("RINOTES_EXE")
        && !exe_path.is_empty()
    {
        let path_str = exe_path
            .to_str()
            .expect("RINOTES_EXE path must be valid UTF-8");
        println!("cargo:rerun-if-changed={path_str}");
        println!("cargo:rustc-cfg=rinotes_bundle");
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env != "msvc" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir
        .join("..")
        .join("app")
        .join("assets")
        .join("rinotes.ico");
    let ico_bytes = fs::read(&ico_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", ico_path.display()));
    let pkg_version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());

    let res_bytes = build_win32_res(&ico_bytes, &pkg_version);
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("setup.res");
    fs::write(&res_path, res_bytes)
        .unwrap_or_else(|err| panic!("failed to write {}: {err}", res_path.display()));

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

fn build_win32_res(ico: &[u8], pkg_version: &str) -> Vec<u8> {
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
    assert!(ico.len() >= table_end, "ICO file too short for directory entries");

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

    let version_info = build_vs_version_info(pkg_version);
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

    res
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

fn build_vs_version_info(pkg_version: &str) -> Vec<u8> {
    let (major, minor, patch, build) = parse_version_quad(pkg_version);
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
        build_version_string_entry("CompanyName", "RiNotes"),
        build_version_string_entry("FileDescription", "RiNotes Setup"),
        build_version_string_entry("FileVersion", &file_version_str),
        build_version_string_entry("InternalName", "rinotes-setup"),
        build_version_string_entry("OriginalFilename", "RiNotes-Setup.exe"),
        build_version_string_entry("ProductName", "RiNotes"),
        build_version_string_entry("ProductVersion", pkg_version),
    ];
    let string_table = build_version_container(1, "040904B0", &[], &entries);
    let string_file_info = build_version_container(1, "StringFileInfo", &[], &[string_table]);

    let mut translation = Vec::with_capacity(4);
    translation.extend_from_slice(&LANG_EN_US.to_le_bytes());
    translation.extend_from_slice(&CODEPAGE_UNICODE.to_le_bytes());
    let var_entry = build_version_container(0, "Translation", &translation, &[]);
    let var_file_info = build_version_container(1, "VarFileInfo", &[], &[var_entry]);

    build_version_container(0, "VS_VERSION_INFO", &fixed, &[string_file_info, var_file_info])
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
