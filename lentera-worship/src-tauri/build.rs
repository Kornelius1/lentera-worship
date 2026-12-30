use std::{env, fs, path::PathBuf};

fn copy_dlls() {
    println!("cargo:rerun-if-changed=player");

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR tidak ditemukan"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR tidak ditemukan"));
    let profile_dir = out.ancestors().nth(3).expect("profile dir tidak ditemukan").to_path_buf();

    for entry in fs::read_dir(manifest.join("player")).expect("folder player tidak ditemukan") {
        let path = entry.expect("gagal membaca entry").path();
        if path.extension().map_or(false, |e| e == "dll") {
            fs::copy(&path, profile_dir.join(path.file_name().unwrap()))
                .expect("gagal menyalin DLL");
        }
    }
}

fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR tidak ditemukan");
    let protoc = protoc_bin_vendored::protoc_bin_path().expect("protoc vendored tidak ditemukan");

    let mut config = prost_build::Config::new();
    config.protoc_executable(protoc);
    config.file_descriptor_set_path(format!("{out_dir}/custom_descriptors.bin"));
    config
        .compile_protos(&["src/pro_parser/schema.proto"], &["src/pro_parser/"])
        .expect("Gagal mengompilasi schema.proto");

    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-changed=tauri.ndi.conf.json");
    println!("cargo:rerun-if-changed=src/pro_parser/schema.proto");

    tauri_build::build();
    copy_dlls();
}