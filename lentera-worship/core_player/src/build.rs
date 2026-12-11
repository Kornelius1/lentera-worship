fn main() {
    let ndi = std::env::var_os("CARGO_FEATURE_NDI").is_some();
    let win = std::env::var("CARGO_CFG_TARGET_OS").map_or(false, |o| o == "windows");
    if ndi && win {
        println!("cargo:rustc-link-lib=delayimp");
        println!("cargo:rustc-link-arg=/DELAYLOAD:Processing.NDI.Lib.x64.dll");
    }
}