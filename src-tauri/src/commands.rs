use crate::agy_cli::{
    check_agy_health_fast, check_agy_health_with_cache, enrich_health_from_profile_cache,
    fetch_models, fetch_usage_snapshot, load_cached_or_fallback_models, load_cached_usage,
    logout_agy, manage_remote_control, run_conversations_maintenance, set_remote_device_name,
    toggle_agy_plugin, AgyLoginManager, SleepInhibitorManager,
};
use crate::antigravity_sync::{
    compute_local_token_analytics, discover_gemini_dirs, inspect_conversation_overview,
    load_brain_transcript_from_dirs, poll_ide_live_state, read_brain_item_preview,
    read_skill_markdown_preview, rollback_cli_conversation_to_turn, scan_customizations,
    summarize_local_token_usage, sync_ide_snapshot_to_cli, sync_local_antigravity_state,
};
use crate::models::{
    AgyHealth, AppSettings, BootstrapState, ConversationMeta, ConversationOverview,
    CustomizationsSnapshot, ExecutionMode, FilePreviewContent, GitDiffSummary,
    LiveAntigravityUpdate, ModelEntry, Project, QuotaSnapshot, RemoteControlStatus,
    SyncStateResult, TokenAnalyticsSnapshot, Transcript, UndoTurnResult,
};
use crate::session::SessionManager;
use crate::storage::Storage;
use crate::workspace::{inspect_git_changes, list_workspace_files, read_workspace_file_preview};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

pub struct AppContext {
    pub storage: Arc<Storage>,
    pub sessions: SessionManager,
    pub login: AgyLoginManager,
    pub sleep_inhibitor: SleepInhibitorManager,
}

#[tauri::command]
pub async fn get_bootstrap_state(ctx: State<'_, AppContext>) -> Result<BootstrapState, String> {
    // Only block startup on local Antigravity DB sync on first launch when index is empty;
    // otherwise return cached index immediately and sync incrementally in background.
    if ctx.storage.list_conversations()?.is_empty() {
        let gemini_dirs = discover_gemini_dirs();
        let _ = sync_local_antigravity_state(&ctx.storage, &gemini_dirs);
    }

    let settings = ctx.storage.load_settings()?;
    ctx.sleep_inhibitor.apply(settings.prevent_sleep).await;
    let projects = ctx.storage.list_projects()?;
    let conversations = ctx.storage.list_conversations()?;
    let mut agy_health = check_agy_health_fast(settings.agy_path.as_deref());
    enrich_health_from_profile_cache(&mut agy_health, ctx.storage.root_dir());
    let models = load_cached_or_fallback_models(ctx.storage.root_dir());
    let cached_usage = load_cached_usage(ctx.storage.root_dir());
    Ok(BootstrapState {
        settings,
        projects,
        conversations,
        models,
        agy_health,
        cached_usage,
    })
}

#[tauri::command]
pub async fn sync_antigravity_state_cmd(ctx: State<'_, AppContext>) -> Result<SyncStateResult, String> {
    let storage = ctx.storage.clone();
    tokio::task::spawn_blocking(move || {
        let gemini_dirs = discover_gemini_dirs();
        sync_local_antigravity_state(&storage, &gemini_dirs)?;
        let projects = storage.list_projects()?;
        let conversations = storage.list_conversations()?;
        Ok(SyncStateResult {
            projects,
            conversations,
        })
    })
    .await
    .map_err(|e| format!("Antigravity state sync task failed: {e}"))?
}

#[tauri::command]
pub async fn start_agy_login_cmd(ctx: State<'_, AppContext>) -> Result<String, String> {
    let settings = ctx.storage.load_settings()?;
    ctx.login
        .start_no_browser(settings.agy_path.as_deref())
        .await
}

#[tauri::command]
pub async fn complete_agy_login_cmd(
    ctx: State<'_, AppContext>,
    code: String,
) -> Result<AgyHealth, String> {
    let settings = ctx.storage.load_settings()?;
    let mut health = ctx
        .login
        .complete_no_browser(settings.agy_path.as_deref(), &code)
        .await?;
    if health.authenticated {
        health = check_agy_health_with_cache(
            settings.agy_path.as_deref(),
            Some(ctx.storage.root_dir()),
        )
        .await;
    }
    Ok(health)
}

#[tauri::command]
pub async fn cancel_agy_login_cmd(ctx: State<'_, AppContext>) -> Result<(), String> {
    ctx.login.cancel().await;
    Ok(())
}

#[tauri::command]
pub async fn probe_agy_health_cmd(ctx: State<'_, AppContext>) -> Result<AgyHealth, String> {
    let settings = ctx.storage.load_settings()?;
    Ok(check_agy_health_with_cache(
        settings.agy_path.as_deref(),
        Some(ctx.storage.root_dir()),
    )
    .await)
}

#[tauri::command]
pub async fn save_app_settings(
    ctx: State<'_, AppContext>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    ctx.storage.save_settings(&settings)?;
    ctx.sleep_inhibitor.apply(settings.prevent_sleep).await;
    ctx.storage.load_settings()
}

#[tauri::command]
pub async fn add_project_folder(
    ctx: State<'_, AppContext>,
    path: String,
) -> Result<Project, String> {
    ctx.storage.add_project(&path)
}

#[tauri::command]
pub async fn remove_project_folder(
    ctx: State<'_, AppContext>,
    project_id: String,
) -> Result<(), String> {
    ctx.storage.remove_project(&project_id)
}

#[tauri::command]
pub async fn create_new_conversation(
    ctx: State<'_, AppContext>,
    project_id: Option<String>,
    title: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    mode: Option<ExecutionMode>,
) -> Result<ConversationMeta, String> {
    let settings = ctx.storage.load_settings()?;
    ctx.storage.create_conversation(
        project_id,
        title.as_deref().unwrap_or("New Conversation"),
        model.as_deref().unwrap_or(&settings.default_model),
        effort.as_deref().unwrap_or(&settings.default_effort),
        mode.unwrap_or(settings.default_mode),
    )
}

#[tauri::command]
pub async fn rename_conversation(
    ctx: State<'_, AppContext>,
    local_id: String,
    title: String,
) -> Result<ConversationMeta, String> {
    let mut meta = ctx
        .storage
        .get_conversation(&local_id)?
        .ok_or_else(|| format!("Conversation not found: {local_id}"))?;
    let trimmed = title.trim();
    if !trimmed.is_empty() {
        meta.title = trimmed.to_string();
    }
    ctx.storage.update_conversation(meta)
}

#[tauri::command]
pub async fn toggle_pin_conversation(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<ConversationMeta, String> {
    let mut meta = ctx
        .storage
        .get_conversation(&local_id)?
        .ok_or_else(|| format!("Conversation not found: {local_id}"))?;
    meta.pinned = !meta.pinned;
    ctx.storage.update_conversation(meta)
}

#[tauri::command]
pub async fn update_conversation_config(
    ctx: State<'_, AppContext>,
    local_id: String,
    model: String,
    effort: String,
    mode: ExecutionMode,
) -> Result<ConversationMeta, String> {
    let mut meta = ctx
        .storage
        .get_conversation(&local_id)?
        .ok_or_else(|| format!("Conversation not found: {local_id}"))?;
    meta.model = model;
    meta.effort = effort;
    meta.mode = mode;
    ctx.storage.update_conversation(meta)
}

#[tauri::command]
pub async fn delete_conversation_cmd(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<(), String> {
    let _ = ctx.sessions.stop_active(&local_id).await;
    ctx.storage.delete_conversation(&local_id)
}

async fn assemble_conversation_transcript(
    ctx: &AppContext,
    local_id: &str,
) -> Result<Transcript, String> {
    let mut local_transcript = ctx.storage.load_transcript(local_id)?;
    let active_turn_id = ctx.sessions.active_turn_id(local_id).await;
    if let Ok(Some(meta)) = ctx.storage.get_conversation(local_id) {
        if let Some(agy_id) = meta.agy_conversation_id {
            let local_id_owned = local_id.to_string();
            if let Ok(Some(mut imported)) = tokio::task::spawn_blocking(move || {
                let gemini_dirs = discover_gemini_dirs();
                load_brain_transcript_from_dirs(&gemini_dirs, &local_id_owned, &agy_id)
            })
            .await
            {
                let imported_max_ts = imported
                    .turns
                    .iter()
                    .map(|t| t.created_at_ms)
                    .max()
                    .unwrap_or(0);
                for lt in local_transcript.turns.drain(..) {
                    let is_active = active_turn_id.as_deref() == Some(lt.turn_id.as_str());
                    if lt.steps.is_empty() && !is_active {
                        continue;
                    }
                    let lt_prompt = lt.user_text.trim();
                    if let Some(existing) = imported.turns.iter_mut().find(|bt| {
                        bt.user_text.trim() == lt_prompt
                            && bt.created_at_ms.abs_diff(lt.created_at_ms) <= 90_000
                    }) {
                        if is_active || lt.steps.len() > existing.steps.len() {
                            existing.turn_id = lt.turn_id;
                            existing.steps = lt.steps;
                            existing.usage = lt.usage;
                            existing.denied_actions = lt.denied_actions;
                        }
                    } else if is_active || lt.created_at_ms > imported_max_ts.saturating_add(1500) {
                        imported.turns.push(lt);
                    }
                }
                if imported.turns.len() > 60 {
                    let drain_count = imported.turns.len() - 60;
                    imported.turns.drain(0..drain_count);
                }
                return Ok(imported);
            }
        }
    }
    Ok(local_transcript)
}

#[tauri::command]
pub async fn get_conversation_transcript(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<Transcript, String> {
    assemble_conversation_transcript(&ctx, &local_id).await
}

#[tauri::command]
pub async fn undo_conversation_turn_cmd(
    ctx: State<'_, AppContext>,
    local_id: String,
    turn_id: String,
    user_text: String,
) -> Result<UndoTurnResult, String> {
    let _ = ctx.sessions.stop_active(&local_id).await;
    let current = assemble_conversation_transcript(&ctx, &local_id).await?;
    let target_pos = current
        .turns
        .iter()
        .position(|t| t.turn_id == turn_id)
        .or_else(|| {
            let trimmed = user_text.trim();
            if trimmed.is_empty() {
                None
            } else {
                current.turns.iter().rposition(|t| t.user_text.trim() == trimmed)
            }
        })
        .ok_or_else(|| "Turn not found for undo".to_string())?;

    let target_turn = &current.turns[target_pos];
    let restored_prompt = target_turn.user_text.clone();
    let target_created_ms = target_turn.created_at_ms;
    let undone_turn_ids: std::collections::HashSet<&str> = current.turns[target_pos..]
        .iter()
        .map(|t| t.turn_id.as_str())
        .collect();

    let mut local_transcript = ctx.storage.load_transcript(&local_id)?;
    let local_cut = local_transcript.turns.iter().position(|lt| {
        undone_turn_ids.contains(lt.turn_id.as_str())
            || lt.created_at_ms >= target_created_ms
            || (lt.user_text.trim() == restored_prompt.trim()
                && lt.created_at_ms.abs_diff(target_created_ms) <= 90_000)
    });
    if let Some(cut_idx) = local_cut {
        local_transcript.turns.truncate(cut_idx);
        ctx.storage.save_transcript(&local_transcript)?;
    }

    if let Some(mut meta) = ctx.storage.get_conversation(&local_id)? {
        if let Some(agy_id) = meta.agy_conversation_id.clone() {
            let prompt_for_sync = restored_prompt.clone();
            tokio::task::spawn_blocking(move || {
                let gemini_dirs = discover_gemini_dirs();
                rollback_cli_conversation_to_turn(
                    &gemini_dirs,
                    &agy_id,
                    &prompt_for_sync,
                    target_created_ms,
                )
            })
            .await
            .map_err(|e| format!("Undo rollback task failed: {e}"))??;
        }
        meta.updated_at_ms = crate::storage::now_ms();
        let _ = ctx.storage.update_conversation(meta);
    }

    let transcript = assemble_conversation_transcript(&ctx, &local_id).await?;
    Ok(UndoTurnResult {
        transcript,
        restored_prompt,
    })
}

#[tauri::command]
pub async fn poll_antigravity_live_cmd(
    ctx: State<'_, AppContext>,
    active_local_id: Option<String>,
) -> Result<LiveAntigravityUpdate, String> {
    let storage = ctx.storage.clone();
    let active_agy_id = if let Some(ref lid) = active_local_id {
        ctx.storage
            .get_conversation(lid)?
            .and_then(|m| m.agy_conversation_id)
    } else {
        None
    };
    let active_agy_clone = active_agy_id.clone();

    let (summary_changed, transcript_changed) = tokio::task::spawn_blocking(move || {
        let gemini_dirs = discover_gemini_dirs();
        poll_ide_live_state(&storage, &gemini_dirs, active_agy_clone.as_deref())
    })
    .await
    .map_err(|e| format!("Antigravity live poll failed: {e}"))??;

    let (projects, conversations) = if summary_changed {
        (
            Some(ctx.storage.list_projects()?),
            Some(ctx.storage.list_conversations()?),
        )
    } else {
        (None, None)
    };

    let active_transcript = if let Some(ref lid) = active_local_id {
        if transcript_changed {
            assemble_conversation_transcript(&ctx, lid).await.ok()
        } else {
            None
        }
    } else {
        None
    };

    Ok(LiveAntigravityUpdate {
        changed: summary_changed || transcript_changed,
        conversations,
        projects,
        active_transcript,
    })
}

#[tauri::command]
pub async fn sync_ide_conversation_snapshot_cmd(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<Transcript, String> {
    if ctx.sessions.active_turn_id(&local_id).await.is_some() {
        return Err("Wait for the active turn to finish before syncing from IDE.".to_string());
    }
    let meta = ctx
        .storage
        .get_conversation(&local_id)?
        .ok_or_else(|| format!("Conversation not found: {local_id}"))?;
    let agy_id = meta
        .agy_conversation_id
        .ok_or_else(|| "This conversation is not linked to an Antigravity session ID.".to_string())?;
    let _ = ctx.sessions.stop_active(&local_id).await;

    let agy_id_clone = agy_id.clone();
    tokio::task::spawn_blocking(move || {
        let gemini_dirs = discover_gemini_dirs();
        sync_ide_snapshot_to_cli(&gemini_dirs, &agy_id_clone, true)
    })
    .await
    .map_err(|e| format!("IDE snapshot sync task failed: {e}"))??;

    let _ = ctx.storage.save_transcript(&Transcript {
        local_id: local_id.clone(),
        turns: Vec::new(),
    });
    get_conversation_transcript(ctx, local_id).await
}

#[tauri::command]
pub async fn prewarm_session_cmd(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<(), String> {
    let settings = ctx.storage.load_settings()?;
    if !settings.auto_prewarm {
        return Ok(());
    }
    ctx.sessions.prewarm(local_id).await
}

#[tauri::command]
pub async fn send_chat_message(
    ctx: State<'_, AppContext>,
    local_id: String,
    prompt: String,
) -> Result<String, String> {
    ctx.sessions.send_turn(local_id, prompt, None).await
}

#[tauri::command]
pub async fn stop_chat_generation(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<(), String> {
    ctx.sessions.stop_active(&local_id).await
}

#[tauri::command]
pub async fn retry_turn_with_mode(
    ctx: State<'_, AppContext>,
    local_id: String,
    mode: ExecutionMode,
) -> Result<String, String> {
    ctx.sessions
        .send_turn(
            local_id,
            "Please proceed with the previously blocked action.".to_string(),
            Some(mode),
        )
        .await
}

#[tauri::command]
pub async fn list_project_files(
    ctx: State<'_, AppContext>,
    project_id: Option<String>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<String>, String> {
    let Some(pid) = project_id.filter(|s| !s.trim().is_empty()) else {
        // Never recursively walk $HOME on every keystroke for Not In Project conversations
        return Ok(Vec::new());
    };
    let root = resolve_project_root(&ctx.storage, Some(&pid))?;
    tokio::task::spawn_blocking(move || {
        list_workspace_files(&root, query.as_deref(), limit.unwrap_or(50))
    })
    .await
    .map_err(|e| format!("File indexing task failed: {e}"))?
}

#[tauri::command]
pub async fn get_project_git_diff(
    ctx: State<'_, AppContext>,
    project_id: Option<String>,
    file_filter: Option<String>,
) -> Result<GitDiffSummary, String> {
    let Some(pid) = project_id.filter(|s| !s.trim().is_empty()) else {
        return Ok(GitDiffSummary {
            files: Vec::new(),
            diff_text: String::new(),
            is_git_repo: false,
        });
    };
    let root = resolve_project_root(&ctx.storage, Some(&pid))?;
    inspect_git_changes(&root, file_filter.as_deref()).await
}

#[tauri::command]
pub async fn refresh_models_cmd(ctx: State<'_, AppContext>) -> Result<Vec<ModelEntry>, String> {
    let settings = ctx.storage.load_settings()?;
    Ok(fetch_models(settings.agy_path.as_deref(), ctx.storage.root_dir()).await)
}

#[tauri::command]
pub async fn remote_control_cmd(
    ctx: State<'_, AppContext>,
    action: String,
) -> Result<RemoteControlStatus, String> {
    let settings = ctx.storage.load_settings()?;
    manage_remote_control(settings.agy_path.as_deref(), &action).await
}

#[tauri::command]
pub async fn set_remote_device_name_cmd(
    ctx: State<'_, AppContext>,
    name: String,
) -> Result<RemoteControlStatus, String> {
    let settings = ctx.storage.load_settings()?;
    set_remote_device_name(settings.agy_path.as_deref(), &name).await
}

#[tauri::command]
pub async fn refresh_usage_snapshot_cmd(ctx: State<'_, AppContext>) -> Result<QuotaSnapshot, String> {
    let settings = ctx.storage.load_settings()?;
    fetch_usage_snapshot(settings.agy_path.as_deref(), ctx.storage.root_dir()).await
}

#[tauri::command]
pub async fn get_usage_cmd(ctx: State<'_, AppContext>) -> Result<String, String> {
    let settings = ctx.storage.load_settings()?;
    let server_quota = match fetch_usage_snapshot(settings.agy_path.as_deref(), ctx.storage.root_dir()).await {
        Ok(snap) => {
            if !snap.raw_text.trim().is_empty() {
                format!("=== Server Account Quota (agy usage) ===\n{}", snap.raw_text)
            } else {
                let mut lines = vec!["=== Server Account Quota (agy usage) ===".to_string()];
                for g in &snap.groups {
                    for b in &g.buckets {
                        let status = if b.disabled {
                            "disabled".to_string()
                        } else {
                            format!("{}%", (b.remaining_fraction * 100.0).round() as i64)
                        };
                        lines.push(format!("{:<22} {:<26} {}", g.name, b.name, status));
                    }
                }
                lines.join("\n")
            }
        }
        Err(err) => format!(
            "=== Server Account Quota (agy usage) ===\nUnavailable until signed into agy CLI ({err})\nTip: Google Antigravity reports remaining quota as rolling 5-hour & weekly percentages (%) rather than fixed remaining token integers."
        ),
    };
    let gemini_dirs = discover_gemini_dirs();
    let local_summary = tokio::task::spawn_blocking(move || summarize_local_token_usage(&gemini_dirs))
        .await
        .unwrap_or_default();
    Ok(format!("{server_quota}\n\n{local_summary}"))
}

#[tauri::command]
pub async fn conversations_maintenance_cmd(
    ctx: State<'_, AppContext>,
    action: String,
) -> Result<String, String> {
    let settings = ctx.storage.load_settings()?;
    run_conversations_maintenance(settings.agy_path.as_deref(), &action).await
}

#[tauri::command]
pub async fn logout_agy_cmd(ctx: State<'_, AppContext>) -> Result<AgyHealth, String> {
    let _ = std::fs::remove_file(ctx.storage.root_dir().join("google_profile_cache.json"));
    let settings = ctx.storage.load_settings()?;
    logout_agy(settings.agy_path.as_deref()).await
}

#[tauri::command]
pub async fn get_token_analytics_cmd() -> Result<TokenAnalyticsSnapshot, String> {
    tokio::task::spawn_blocking(|| compute_local_token_analytics(&discover_gemini_dirs()))
        .await
        .map_err(|e| format!("Token analytics task failed: {e}"))
}

#[tauri::command]
pub async fn get_customizations_cmd(
    force_refresh: Option<bool>,
) -> Result<CustomizationsSnapshot, String> {
    let force = force_refresh.unwrap_or(false);
    tokio::task::spawn_blocking(move || scan_customizations(&discover_gemini_dirs(), force))
        .await
        .map_err(|e| format!("Customizations scan failed: {e}"))
}

#[tauri::command]
pub async fn toggle_agy_plugin_cmd(
    ctx: State<'_, AppContext>,
    plugin_name: String,
    enabled: bool,
) -> Result<CustomizationsSnapshot, String> {
    let settings = ctx.storage.load_settings()?;
    toggle_agy_plugin(settings.agy_path.as_deref(), &plugin_name, enabled).await?;
    tokio::task::spawn_blocking(|| scan_customizations(&discover_gemini_dirs(), true))
        .await
        .map_err(|e| format!("Customizations refresh failed: {e}"))
}

#[tauri::command]
pub async fn clear_local_caches_cmd(ctx: State<'_, AppContext>) -> Result<(), String> {
    ctx.storage.clear_ui_caches()
}

#[tauri::command]
pub async fn get_conversation_overview_cmd(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<ConversationOverview, String> {
    let agy_id = ctx
        .storage
        .get_conversation(&local_id)?
        .and_then(|c| c.agy_conversation_id);
    let Some(id) = agy_id else {
        return Ok(ConversationOverview::default());
    };
    tokio::task::spawn_blocking(move || inspect_conversation_overview(&discover_gemini_dirs(), &id))
        .await
        .map_err(|e| format!("Overview inspection failed: {e}"))
}

#[tauri::command]
pub async fn read_conversation_brain_item_cmd(
    ctx: State<'_, AppContext>,
    local_id: String,
    kind: String,
    filename: String,
) -> Result<FilePreviewContent, String> {
    let agy_id = ctx
        .storage
        .get_conversation(&local_id)?
        .and_then(|c| c.agy_conversation_id)
        .ok_or_else(|| "Conversation has no bound brain directory".to_string())?;
    tokio::task::spawn_blocking(move || {
        read_brain_item_preview(&discover_gemini_dirs(), &agy_id, &kind, &filename)
    })
    .await
    .map_err(|e| format!("Brain item preview failed: {e}"))?
}

#[tauri::command]
pub async fn read_project_file_cmd(
    ctx: State<'_, AppContext>,
    project_id: Option<String>,
    rel_path: String,
) -> Result<FilePreviewContent, String> {
    let Some(pid) = project_id.filter(|s| !s.trim().is_empty()) else {
        return Err("Select a workspace project to preview files".to_string());
    };
    let root = resolve_project_root(&ctx.storage, Some(&pid))?;
    tokio::task::spawn_blocking(move || read_workspace_file_preview(&root, &rel_path))
        .await
        .map_err(|e| format!("File preview failed: {e}"))?
}

#[tauri::command]
pub async fn read_skill_preview_cmd(skill_name: String) -> Result<FilePreviewContent, String> {
    tokio::task::spawn_blocking(move || {
        read_skill_markdown_preview(&discover_gemini_dirs(), &skill_name)
    })
    .await
    .map_err(|e| format!("Skill preview failed: {e}"))?
}

fn resolve_project_root(storage: &Storage, project_id: Option<&str>) -> Result<PathBuf, String> {
    if let Some(pid) = project_id {
        let projects = storage.list_projects()?;
        if let Some(proj) = projects.into_iter().find(|p| p.id == pid) {
            return Ok(PathBuf::from(proj.path));
        }
    }
    Ok(dirs::home_dir().unwrap_or_else(|| storage.root_dir().to_path_buf()))
}
