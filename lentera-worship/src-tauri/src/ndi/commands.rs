use serde::Serialize;
use std::sync::atomic::Ordering;

use super::config::{HARD_MAX_FPS, MAX_FPS, STATS_ON};
use super::runtime_dir;

#[derive(Serialize)]
pub struct NdiSource {
    pub name: String,
}

#[derive(Serialize)]
pub struct NdiStatus {
    pub enabled: bool,
    pub installed: bool,
}

#[tauri::command]
pub fn ndi_status() -> NdiStatus {
    NdiStatus {
        enabled: cfg!(feature = "ndi"),
        installed: runtime_dir().is_some(),
    }
}

#[tauri::command]
pub fn ndi_set_config(max_fps: Option<u32>, stats: Option<bool>) {
    if let Some(f) = max_fps {
        let f = if f == 0 { 0 } else { f.clamp(1, HARD_MAX_FPS) };
        MAX_FPS.store(f, Ordering::Relaxed);
    }
    if let Some(s) = stats {
        STATS_ON.store(s, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn ndi_open_download() -> Result<(), String> {
    std::process::Command::new("cmd")
        .args(["/C", "start", "", "https://ndi.video/"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(feature = "ndi")]
#[tauri::command]
pub async fn ndi_discover(app: tauri::AppHandle) -> Result<Vec<NdiSource>, String> {
    use std::time::Duration;

    let dir = runtime_dir().ok_or("NDI_RUNTIME_MISSING")?;
    super::finder::start(app, dir);
    tauri::async_runtime::spawn_blocking(|| super::finder::snapshot(Duration::from_secs(5)))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(not(feature = "ndi"))]
#[tauri::command]
pub async fn ndi_discover() -> Result<Vec<NdiSource>, String> {
    Err("NDI_DISABLED".into())
}

#[cfg(feature = "ndi")]
#[tauri::command]
pub async fn ndi_preview_start(
    window: tauri::WebviewWindow,
    name: String,
    width: Option<u32>,
    fps: Option<u32>,
    slot: Option<String>,
    on_frame: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
) -> Result<(), String> {
    use tauri::Manager;

    let app = window.app_handle().clone();
    let tag = slot.unwrap_or_else(|| "default".into());
    let key = format!("{}:{tag}", window.label());
    let w = width.unwrap_or(640) as usize;
    let fps = fps.unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || {
        super::preview::start(app, key, name, w, fps, on_frame)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(feature = "ndi")]
#[tauri::command]
pub fn ndi_preview_stop(window: tauri::WebviewWindow, slot: Option<String>) {
    let tag = slot.unwrap_or_else(|| "default".into());
    let key = format!("{}:{tag}", window.label());
    super::preview::stop(&key);
}

#[cfg(not(feature = "ndi"))]
#[tauri::command]
pub async fn ndi_preview_start(
    _window: tauri::WebviewWindow,
    _name: String,
    _width: Option<u32>,
    _fps: Option<u32>,
    _slot: Option<String>,
    _on_frame: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
) -> Result<(), String> {
    Err("NDI_DISABLED".into())
}

#[cfg(not(feature = "ndi"))]
#[tauri::command]
pub fn ndi_preview_stop(_window: tauri::WebviewWindow, _slot: Option<String>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ndi_set_config_clamps_max_fps_and_preserves_zero() {
        ndi_set_config(Some(120), None);
        assert_eq!(MAX_FPS.load(Ordering::Relaxed), HARD_MAX_FPS);

        ndi_set_config(Some(24), None);
        assert_eq!(MAX_FPS.load(Ordering::Relaxed), 24);

        ndi_set_config(Some(0), None);
        assert_eq!(MAX_FPS.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn ndi_set_config_updates_stats_flag_independently() {
        ndi_set_config(Some(30), Some(true));
        assert_eq!(MAX_FPS.load(Ordering::Relaxed), 30);
        assert!(STATS_ON.load(Ordering::Relaxed));

        ndi_set_config(None, Some(false));
        assert_eq!(MAX_FPS.load(Ordering::Relaxed), 30);
        assert!(!STATS_ON.load(Ordering::Relaxed));
    }
}