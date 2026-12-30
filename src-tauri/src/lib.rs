pub mod agy_cli;
pub mod antigravity_sync;
pub mod commands;
pub mod linux_env;
pub mod models;
pub mod protocol;
pub mod session;
pub mod storage;
pub mod workspace;

#[cfg(test)]
pub(crate) mod test_support {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// Compiles a tiny standalone `std`-only Rust mock executable so tests exercise real native
    /// subprocess spawning, PID tracking, pipe flushing, and process termination identically on
    /// both Linux/Unix and Windows (`%TEMP%\*.exe`).
    pub fn compile_mock_agy(dir: &Path, stem: &str, rust_source: &str) -> PathBuf {
        let src_path = dir.join(format!("{stem}.rs"));
        std::fs::write(&src_path, rust_source).expect("failed writing mock rust source");
        let bin_name = if cfg!(windows) {
            format!("{stem}.exe")
        } else {
            stem.to_string()
        };
        let bin_path = dir.join(bin_name);
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
        let out = Command::new(rustc)
            .arg(&src_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("failed invoking rustc to build mock agy binary");
        assert!(
            out.status.success(),
            "rustc failed compiling mock {stem}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        bin_path
    }
}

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
            app.manage(AppContext {
                storage,
                sessions,
                login: agy_cli::AgyLoginManager::new(),
                sleep_inhibitor: agy_cli::SleepInhibitorManager::new(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state,
            commands::sync_antigravity_state_cmd,
            commands::poll_antigravity_live_cmd,
            commands::probe_agy_health_cmd,
            commands::start_agy_login_cmd,
            commands::complete_agy_login_cmd,
            commands::cancel_agy_login_cmd,
            commands::save_app_settings,
            commands::add_project_folder,
            commands::remove_project_folder,
            commands::create_new_conversation,
            commands::rename_conversation,
            commands::toggle_pin_conversation,
            commands::update_conversation_config,
            commands::delete_conversation_cmd,
            commands::get_conversation_transcript,
            commands::undo_conversation_turn_cmd,
            commands::sync_ide_conversation_snapshot_cmd,
            commands::prewarm_session_cmd,
            commands::send_chat_message,
            commands::stop_chat_generation,
            commands::retry_turn_with_mode,
            commands::list_project_files,
            commands::get_project_git_diff,
            commands::refresh_models_cmd,
            commands::remote_control_cmd,
            commands::set_remote_device_name_cmd,
            commands::refresh_usage_snapshot_cmd,
            commands::get_usage_cmd,
            commands::conversations_maintenance_cmd,
            commands::logout_agy_cmd,
            commands::get_token_analytics_cmd,
            commands::get_customizations_cmd,
            commands::toggle_agy_plugin_cmd,
            commands::clear_local_caches_cmd,
            commands::get_conversation_overview_cmd,
            commands::read_conversation_brain_item_cmd,
            commands::read_project_file_cmd,
            commands::read_skill_preview_cmd,
        ])
        .build(tauri::generate_context!())
        .expect("error while building RustGravity application")
        .run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(ctx) = app_handle.try_state::<AppContext>() {
                    tauri::async_runtime::block_on(async {
                        ctx.sessions.shutdown_all().await;
                        ctx.sleep_inhibitor.shutdown().await;
                    });
                }
            }
        });
}
