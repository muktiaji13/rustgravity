pub mod agy_cli;
pub mod antigravity_sync;
pub mod commands;
pub mod linux_env;
pub mod media_viewer;
pub mod models;
pub mod protocol;
pub mod session;
pub mod storage;
pub mod web_preview;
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
use media_viewer::{serve_media_head, serve_media_slice, MediaRegistry};
use session::SessionManager;
use std::sync::Arc;
use storage::{resolve_default_data_dir, Storage};
use tauri::{
    http::{Method, StatusCode},
    Emitter, Manager,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("rgmedia", |ctx, request, responder| {
            let media_registry = ctx.app_handle().state::<AppContext>().media.clone();
            let path_part = request.uri().path().to_string();
            let is_head = request.method() == Method::HEAD;
            let range_hdr = request
                .headers()
                .get("range")
                .and_then(|v| v.to_str().ok())
                .map(ToString::to_string);

            tauri::async_runtime::spawn_blocking(move || {
                let token = path_part.trim_start_matches('/').strip_prefix("asset/").unwrap_or("");
                let Some(file_path) = media_registry.resolve(token) else {
                    let resp = tauri::http::Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .header("Content-Type", "text/plain; charset=utf-8")
                        .header("X-Content-Type-Options", "nosniff")
                        .header("Cache-Control", "no-store")
                        .body(b"Media asset not found or unauthorized".to_vec())
                        .unwrap();
                    responder.respond(resp);
                    return;
                };
                if is_head {
                    match serve_media_head(&file_path) {
                        Ok((mime, total_len)) => {
                            let resp = tauri::http::Response::builder()
                                .status(StatusCode::OK)
                                .header("Content-Type", mime)
                                .header("Accept-Ranges", "bytes")
                                .header("Content-Length", total_len.to_string())
                                .header("X-Content-Type-Options", "nosniff")
                                .header("Cache-Control", "no-store")
                                .body(Vec::new())
                                .unwrap();
                            responder.respond(resp);
                        }
                        Err(err) => {
                            let resp = tauri::http::Response::builder()
                                .status(StatusCode::INTERNAL_SERVER_ERROR)
                                .header("Content-Type", "text/plain; charset=utf-8")
                                .header("X-Content-Type-Options", "nosniff")
                                .body(err.into_bytes())
                                .unwrap();
                            responder.respond(resp);
                        }
                    }
                    return;
                }
                match serve_media_slice(&file_path, range_hdr.as_deref()) {
                    Ok((416, _, _, Some((_, _, total)))) => {
                        let resp = tauri::http::Response::builder()
                            .status(StatusCode::RANGE_NOT_SATISFIABLE)
                            .header("Content-Range", format!("bytes */{total}"))
                            .header("Accept-Ranges", "bytes")
                            .header("X-Content-Type-Options", "nosniff")
                            .header("Cache-Control", "no-store")
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(resp);
                    }
                    Ok((status, mime, data, Some((start, end, total)))) => {
                        let resp = tauri::http::Response::builder()
                            .status(status)
                            .header("Content-Type", mime)
                            .header("Accept-Ranges", "bytes")
                            .header("Content-Range", format!("bytes {start}-{end}/{total}"))
                            .header("Content-Length", data.len().to_string())
                            .header("X-Content-Type-Options", "nosniff")
                            .header("Cache-Control", "no-store")
                            .body(data)
                            .unwrap();
                        responder.respond(resp);
                    }
                    Ok((status, mime, data, None)) => {
                        let resp = tauri::http::Response::builder()
                            .status(status)
                            .header("Content-Type", mime)
                            .header("Accept-Ranges", "bytes")
                            .header("Content-Length", data.len().to_string())
                            .header("X-Content-Type-Options", "nosniff")
                            .header("Cache-Control", "no-store")
                            .body(data)
                            .unwrap();
                        responder.respond(resp);
                    }
                    Err(err) => {
                        let resp = tauri::http::Response::builder()
                            .status(StatusCode::INTERNAL_SERVER_ERROR)
                            .header("Content-Type", "text/plain; charset=utf-8")
                            .header("X-Content-Type-Options", "nosniff")
                            .body(err.into_bytes())
                            .unwrap();
                        responder.respond(resp);
                    }
                }
            });
        })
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
                media: Arc::new(MediaRegistry::new()),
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
            commands::get_conversation_transcript_page,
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
            commands::manage_agy_plugin_cmd,
            commands::manage_agy_mcp_cmd,
            commands::import_user_skill_cmd,
            commands::create_user_skill_cmd,
            commands::remove_user_skill_cmd,
            commands::check_antigravity_updates_cmd,
            commands::run_antigravity_cli_update_cmd,
            commands::git_file_action_cmd,
            commands::export_markdown_file_cmd,
            commands::fork_conversation_cmd,
            commands::update_conversation_extra_cmd,
            commands::clear_local_caches_cmd,
            commands::get_conversation_overview_cmd,
            commands::read_conversation_brain_item_cmd,
            commands::read_project_file_cmd,
            commands::read_skill_preview_cmd,
            commands::open_local_path_viewer_cmd,
            commands::open_local_path_externally_cmd,
            commands::save_composer_image_cmd,
            commands::open_web_preview_cmd,
            commands::update_web_preview_bounds_cmd,
            commands::set_web_preview_visible_cmd,
            commands::web_preview_control_cmd,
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
