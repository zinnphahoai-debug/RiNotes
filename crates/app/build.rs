use std::env;
use std::path::PathBuf;

use rinotes_winres::{VersionMetadata, emit_msvc_resources};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/rinotes.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=../../Cargo.toml");

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("assets").join("rinotes.ico");
    let pkg_version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let meta = VersionMetadata {
        company_name: "RiNotes",
        file_description: "RiNotes",
        internal_name: "rinotes",
        legal_copyright: "Copyright (c) 2027 zinnphahoai-debug",
        original_filename: "rinotes.exe",
        product_name: "RiNotes",
        pkg_version: &pkg_version,
    };

    emit_msvc_resources(&ico_path, "rinotes.res", &meta);
}
