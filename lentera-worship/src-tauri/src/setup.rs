use tauri::Manager;

use crate::{bible, camera, data_dir, lib_commands};

pub fn init(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let bible_state = bible::BibleState::default();
    if let Ok(sqlite_path) = app.path().resolve(
        "resources/alkitab.sqlite",
        tauri::path::BaseDirectory::Resource,
    ) {
        if let Err(e) = bible_state.load_sqlite(&sqlite_path) {
            eprintln!("Warning: failed to load Bible SQLite: {}", e);
        }
    }
    app.manage(bible_state);

    let dir = data_dir::data_dir(app.handle())?;
    app.manage(lib_commands::LibState::load(&dir));

    camera::start_server(app.state::<camera::CameraHub>().inner().clone())?;

    let audience = tauri::WebviewWindowBuilder::new(
        app,
        "audience",
        tauri::WebviewUrl::App("windows/audience.html".into()),
    )
    .title("Lentera Worship - Audience Display")
    .inner_size(1280.0, 720.0)
    .visible(false)
    .build()?;

    let a = audience.clone();
    audience.on_window_event(move |ev| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
            api.prevent_close();
            let _ = a.set_fullscreen(false);
            let _ = a.hide();
        }
    });

    if let Some(main) = app.get_webview_window("main") {
        let h = app.handle().clone();
        main.on_window_event(move |ev| {
            if let tauri::WindowEvent::Destroyed = ev {
                h.exit(0);
            }
        });
    }
    crate::remote::start(app.handle());
    if let Err(e) = crate::remote_web::start(app.handle()) {
        eprintln!("Remote web failed to start: {e}");
    }
    Ok(())
}

pub fn on_run_event(_app: &tauri::AppHandle, event: tauri::RunEvent) {
    if let tauri::RunEvent::Exit = event {
        data_dir::cleanup();
    }
}