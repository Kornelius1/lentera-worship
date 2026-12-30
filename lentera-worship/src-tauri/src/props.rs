use std::fs;

use crate::data_dir;

#[tauri::command]
pub fn props_load(app: tauri::AppHandle) -> Result<String, String> {
    let path = data_dir::data_dir(&app)?.join("props.json");
    Ok(fs::read_to_string(path).unwrap_or_default())
}

#[tauri::command]
pub fn props_save(app: tauri::AppHandle, json: String) -> Result<(), String> {
    serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string())?;
    let dir = data_dir::data_dir(&app)?;
    let tmp = dir.join("props.json.tmp");
    fs::write(&tmp, json.as_bytes()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, dir.join("props.json")).map_err(|e| e.to_string())
}