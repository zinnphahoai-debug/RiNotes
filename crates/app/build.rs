use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const APP_ICON_GROUP_ID: u16 = 1;
const RES_HEADER_SIZE: u32 = 32;
const LANG_EN_US: u16 = 0x0409;
const MEM_ICON: u16 = 0x1010;
const MEM_GROUP_ICON: u16 = 0x1030;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/rinotes.ico");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env != "msvc" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("assets").join("rinotes.ico");
    let ico_bytes = fs::read(&ico_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", ico_path.display()));

    let res_bytes = ico_to_win32_res(&ico_bytes);
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("rinotes.res");
    fs::write(&res_path, res_bytes)
        .unwrap_or_else(|err| panic!("failed to write {}: {err}", res_path.display()));

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

fn ico_to_win32_res(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6, "ICO file too short for ICONDIR header");
    let reserved = read_u16(ico, 0);
    let icon_type = read_u16(ico, 2);
    let count = read_u16(ico, 4) as usize;
    assert_eq!(reserved, 0, "ICO reserved field must be 0");
    assert_eq!(icon_type, 1, "ICO type field must be 1");
    assert!(count > 0 && count <= u16::MAX as usize, "invalid ICO image count: {count}");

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
        write_res_header(&mut res, image_data.len() as u32, RT_ICON, resource_id, MEM_ICON, LANG_EN_US);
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

    res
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
