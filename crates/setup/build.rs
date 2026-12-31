use std::env;
use std::path::PathBuf;

use rinotes_winres::{VersionMetadata, emit_msvc_resources};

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

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir
        .join("..")
        .join("app")
        .join("assets")
        .join("rinotes.ico");
    let pkg_version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let meta = VersionMetadata {
        company_name: "RiNotes",
        file_description: "RiNotes Setup",
        internal_name: "rinotes-setup",
        legal_copyright: "Copyright (c) 2027 zinnphahoai-debug",
        original_filename: "RiNotes-Setup.exe",
        product_name: "RiNotes",
        pkg_version: &pkg_version,
    };

    emit_msvc_resources(&ico_path, "setup.res", &meta);
}
