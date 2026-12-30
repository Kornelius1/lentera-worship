mod audience;
mod background;
mod bible;
mod camera;
mod commands;
mod data_dir;
mod groups;
mod ipc_bench;
mod jsonfile;
mod lib_commands;
mod ndi;
mod no_select;
mod presentation;
mod preview_cmd;
mod pro_parser;
mod props;
mod remote;
mod remote_web;
mod screens;
mod session_pack;
mod setup;
mod stage;
mod store_ops;
mod video_player;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(no_select::init())
        .manage(camera::CameraHub::default())
        .manage(video_player::Player::new())
        .setup(setup::init)
        .invoke_handler(tauri::generate_handler![
            video_player::native_send,
            video_player::video_frame_preview,
            video_player::native_quit,
            audience::toggle_audience,
            presentation::load_presentation_bundle,
            commands::export_session,
            commands::import_session,
            commands::load_background_state,
            commands::save_background_state,
            commands::load_groups,
            commands::save_groups,
            commands::new_window,
            commands::launch_file,
            commands::is_isolated,
            commands::is_dev,
            ndi::commands::ndi_status,
            ndi::commands::ndi_set_config,
            ndi::commands::ndi_open_download,
            ndi::commands::ndi_discover,
            ndi::commands::ndi_preview_start,
            ndi::commands::ndi_preview_stop,
            camera::cam_list,
            camera::cam_start,
            camera::cam_stop,
            lib_commands::library_get,
            lib_commands::library_create_group,
            lib_commands::library_rename_group,
            lib_commands::library_delete_group,
            lib_commands::library_restore_group,
            lib_commands::library_ensure_group,
            lib_commands::library_add_files,
            lib_commands::library_add_input,
            lib_commands::library_add_blank,
            lib_commands::library_replace_slides,
            lib_commands::library_set_tag,
            lib_commands::library_copy_in_many,
            lib_commands::library_remove_item,
            lib_commands::library_restore_items,
            lib_commands::library_move_item,
            lib_commands::library_sort_group,
            lib_commands::library_update_item,
            bible::commands::bible_list,
            bible::commands::bible_passage,
            bible::commands::bible_search,
            bible::commands::bible_import_usfm,
            bible::commands::bible_download_usfm,
            bible::commands::bible_remove,
            ipc_bench::ipc_bench,
            screens::screens_identify,
            screens::screens_load,
            screens::screens_save,
            stage::stage_show,
            stage::stage_hide,
            props::props_load,
            props::props_save,
            remote::remote_slide_changed,
            remote_web::remote_web_state,
            remote_web::remote_web_messages,
            remote_web::remote_web_info,
            remote_web::remote_web_reset,
            remote::remote_config_get,
            remote::remote_config_set,
            remote::remote_companion_export,
            remote::remote_midi_ports,
            preview_cmd::preview_frame,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(setup::on_run_event);
}