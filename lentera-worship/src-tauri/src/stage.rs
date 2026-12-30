#[derive(serde::Deserialize)]
pub struct StageRect {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}

#[tauri::command]
pub async fn stage_show(
    app: tauri::AppHandle,
    id: String,
    rect: Option<StageRect>,
) -> Result<(), String> {
    use tauri::{LogicalSize, Manager, PhysicalPosition, PhysicalSize};
    let e = |x: tauri::Error| x.to_string();
    let label = format!("stage-{id}");
    let win = match app.get_webview_window(&label) {
        Some(w) => w,
        None => tauri::WebviewWindowBuilder::new(
            &app,
            &label,
            tauri::WebviewUrl::App(format!("windows/stage.html?id={id}").into()),
        )
        .title("Lentera Worship - Stage Display")
        .inner_size(960.0, 540.0)
        .decorations(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(e)?,
    };
    match rect {
        Some(r) => {
            win.set_fullscreen(false).map_err(e)?;
            win.set_position(PhysicalPosition::new(r.x, r.y))
                .map_err(e)?;
            win.set_size(PhysicalSize::new(r.w, r.h)).map_err(e)?;
            win.set_fullscreen(true).map_err(e)?;
            let _ = win.set_cursor_visible(false);
        }
        None => {
            win.set_fullscreen(false).map_err(e)?;
            let _ = win.set_decorations(true);
            let _ = win.set_cursor_visible(true);
            win.set_size(LogicalSize::new(960.0, 540.0)).map_err(e)?;
            win.center().map_err(e)?;
        }
    }
    win.show().map_err(e)
}

#[tauri::command]
pub fn stage_hide(app: tauri::AppHandle, id: String) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window(&format!("stage-{id}")) {
        let _ = w.close();
    }
}