fn main() {
    let ndi = std::env::var_os("CARGO_FEATURE_NDI").is_some();
    let win = std::env::var("CARGO_CFG_TARGET_OS").map_or(false, |o| o == "windows");
    if ndi && win {
        println!("cargo:rustc-link-lib=delayimp");
        println!("cargo:rustc-link-arg=/DELAYLOAD:Processing.NDI.Lib.x64.dll");
    }
    if win && std::env::var_os("CARGO_FEATURE_SPOUT").is_some() {
        build_spout();
    }
    copy_dlls();
}

fn build_spout() {
    let root = std::path::Path::new("third_party/spout");
    let shim = root.join("spout_shim.cpp");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .include(root)
        .warnings(false)
        .file(&shim);
    println!("cargo:rerun-if-changed={}", shim.display());
    build.compile("spout_shim");
}


fn copy_dlls() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let profile_dir = out.ancestors().nth(3).unwrap().to_path_buf();
    let player = manifest.join("../src-tauri/player");
    println!("cargo:rerun-if-changed={}", player.display());
    if let Ok(rd) = std::fs::read_dir(&player) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().map_or(false, |e| e == "dll") {
                let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
                let is_crt = name.starts_with("msvcp140")
                    || name.starts_with("vcruntime140")
                    || name.starts_with("concrt140");
                if !is_crt {
                    let _ = std::fs::copy(&path, profile_dir.join(path.file_name().unwrap()));
                }
            }
        }
    }
}