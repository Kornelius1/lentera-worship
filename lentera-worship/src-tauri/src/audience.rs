#[tauri::command]
pub fn toggle_audience(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri::{LogicalSize, Manager};
    let e = |x: tauri::Error| x.to_string();
    let win = app
        .get_webview_window("audience")
        .ok_or("window audience tidak ditemukan")?;

    if win.is_visible().map_err(e)? {
        let _ = win.set_fullscreen(false);
        win.hide().map_err(e)?;
        return Ok(false);
    }

    let main_mon = app
        .get_webview_window("main")
        .and_then(|m| m.current_monitor().ok().flatten());
    let monitors = win.available_monitors().map_err(e)?;
    let external = monitors.iter().find(|m| match &main_mon {
        Some(mm) => m.position() != mm.position(),
        None => false,
    });

    win.show().map_err(e)?;
    if let Some(m) = external {
        win.set_position(*m.position()).map_err(e)?;
        win.set_fullscreen(true).map_err(e)?;
    } else {
        win.set_fullscreen(false).map_err(e)?;
        win.set_size(LogicalSize::new(960.0, 540.0)).map_err(e)?;
        win.center().map_err(e)?;
    }
    Ok(external.is_some())
}