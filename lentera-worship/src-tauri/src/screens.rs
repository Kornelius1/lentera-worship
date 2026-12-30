use std::fs;

use crate::data_dir;

#[derive(serde::Deserialize)]
pub struct IdentItem {
    index: usize,
    x: i32,
    y: i32,
}

#[tauri::command]
pub fn screens_load(app: tauri::AppHandle) -> Result<String, String> {
    let path = data_dir::data_dir(&app)?.join("screens.json");
    Ok(fs::read_to_string(path).unwrap_or_default())
}

#[tauri::command]
pub fn screens_save(app: tauri::AppHandle, json: String) -> Result<(), String> {
    serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string())?;
    let dir = data_dir::data_dir(&app)?;
    let tmp = dir.join("screens.json.tmp");
    fs::write(&tmp, json.as_bytes()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, dir.join("screens.json")).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn screens_identify(
    app: tauri::AppHandle,
    items: Vec<IdentItem>,
) -> Result<(), String> {
    use tauri::{Manager, PhysicalPosition, PhysicalSize};
    let mut opened = Vec::new();
    for it in items {
        let label = format!("identify-{}", it.index);
        if let Some(old) = app.get_webview_window(&label) {
            let _ = old.close();
        }
        let url = tauri::WebviewUrl::App(format!("windows/identify.html?n={}", it.index + 1).into());
        let win = tauri::WebviewWindowBuilder::new(&app, &label, url)
            .decorations(false)
            .always_on_top(true)
            .focused(false)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false)
            .build()
            .map_err(|e| e.to_string())?;
        let _ = win.set_size(PhysicalSize::new(360u32, 360u32));
        let _ = win.set_position(PhysicalPosition::new(it.x + 40, it.y + 40));
        let _ = win.show();
        opened.push(win);
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        for w in opened {
            let _ = w.close();
        }
    });
    Ok(())
}