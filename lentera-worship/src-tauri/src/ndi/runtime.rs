use std::path::PathBuf;

const DLL: &str = "Processing.NDI.Lib.x64.dll";

#[cfg(windows)]
fn registry_env(name: &str) -> Option<String> {
    use winreg::{enums::*, RegKey};
    let sys = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment")
        .ok()
        .and_then(|k| k.get_value::<String, _>(name).ok());
    sys.or_else(|| {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Environment")
            .ok()
            .and_then(|k| k.get_value::<String, _>(name).ok())
    })
}

#[cfg(not(windows))]
fn registry_env(_: &str) -> Option<String> {
    None
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|d| d.to_path_buf())
}

fn bundled_dir() -> Option<PathBuf> {
    let dir = exe_dir()?;
    dir.join(DLL).is_file().then_some(dir)
}

fn system_dir() -> Option<PathBuf> {
    let raw = std::env::var("NDI_RUNTIME_DIR_V6")
        .ok()
        .or_else(|| registry_env("NDI_RUNTIME_DIR_V6"))?;
    let dir = PathBuf::from(raw);
    dir.join(DLL).is_file().then_some(dir)
}

pub(crate) fn runtime_dir() -> Option<PathBuf> {
    bundled_dir().or_else(system_dir)
}

#[cfg(feature = "ndi")]
pub(super) fn prepare_dll_path(dir: &std::path::Path) {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if exe_dir().as_deref() == Some(dir) {
            return;
        }
        let old = std::env::var("PATH").unwrap_or_default();
        unsafe { std::env::set_var("PATH", format!("{};{old}", dir.display())) };
    });
}