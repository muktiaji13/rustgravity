pub mod agy_cli;
pub mod commands;
pub mod models;
pub mod protocol;
pub mod session;
pub mod storage;
pub mod workspace;

use commands::AppContext;
use session::SessionManager;
use std::sync::Arc;
use storage::{resolve_default_data_dir, Storage};
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_root = resolve_default_data_dir();
            let storage = Arc::new(
                Storage::new(data_root)
                    .expect("failed to initialize RustGravity local storage directory"),
            );
            let app_handle = app.handle().clone();
            let sessions = SessionManager::new(
                storage.clone(),
                Arc::new(move |event| {
                    let _ = app_handle.emit("agy://stream", event);
                }),
            );
            app.manage(AppContext { storage, sessions });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state,
            commands::probe_agy_health_cmd,
            commands::save_app_settings,
            commands::add_project_folder,
            commands::remove_project_folder,
            commands::create_new_conversation,
            commands::rename_conversation,
            commands::toggle_pin_conversation,
            commands::update_conversation_config,
            commands::delete_conversation_cmd,
            commands::get_conversation_transcript,
            commands::send_chat_message,
            commands::stop_chat_generation,
            commands::retry_turn_with_mode,
            commands::list_project_files,
            commands::get_project_git_diff,
            commands::refresh_models_cmd,
            commands::remote_control_cmd,
            commands::get_usage_cmd,
            commands::conversations_maintenance_cmd,
        ])
        .build(tauri::generate_context!())
        .expect("error while building RustGravity application")
        .run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(ctx) = app_handle.try_state::<AppContext>() {
                    tauri::async_runtime::block_on(ctx.sessions.shutdown_all());
                }
            }
        });
}
