use crate::agy_cli::{
    check_agy_health_fast, check_agy_health_with_cache, check_antigravity_updates,
    enrich_health_from_profile_cache, fetch_models, fetch_usage_snapshot, list_agy_agents,
    load_cached_or_fallback_models, load_cached_usage, logout_agy, manage_agy_mcp,
    manage_agy_plugin, manage_remote_control, run_antigravity_cli_update,
    run_conversations_maintenance, set_remote_device_name, toggle_agy_plugin, AgyLoginManager,
    SleepInhibitorManager,
};
use crate::antigravity_sync::{
    compute_local_token_analytics, create_user_skill, discover_gemini_dirs,
    import_user_skill_from_path, inspect_conversation_overview, load_brain_transcript_with_mode,
    poll_ide_live_state, read_brain_item_preview, read_skill_markdown_preview_with_project,
    remove_user_skill, rollback_cli_conversation_to_turn, scan_customizations_with_project,
    slice_transcript_page, summarize_local_token_usage, sync_ide_snapshot_to_cli,
    sync_local_antigravity_state,
};
use crate::media_viewer::{
    open_local_path_viewer_scoped, save_composer_image_attachment, MediaRegistry,
};
use crate::models::{
    AgyHealth, AntigravityUpdateStatus, AppSettings, BootstrapState, ComposerImageAttachment,
    ConversationMeta, ConversationOverview, CustomizationsSnapshot, ExecutionMode,
    FilePreviewContent, GitDiffSummary, LiveAntigravityUpdate, ModelEntry, Project, QuotaSnapshot,
    RemoteControlStatus, SyncStateResult, TokenAnalyticsSnapshot, Transcript, UndoTurnResult,
    ViewerPayload,
};
use crate::session::SessionManager;
use crate::storage::Storage;
use crate::web_preview::{
    open_or_navigate_web_preview, set_web_preview_visible, update_web_preview_bounds,
    web_preview_control,
};
use crate::workspace::{
    export_markdown_file, git_file_action, inspect_git_changes, list_workspace_files,
    read_workspace_file_preview,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, State};

pub struct AppContext {
    pub storage: Arc<Storage>,
    pub sessions: SessionManager,
    pub login: AgyLoginManager,
    pub sleep_inhibitor: SleepInhibitorManager,
    pub media: Arc<MediaRegistry>,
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
    if !settings.auto_prewarm {
        ctx.sessions.reap_all_idle().await;
    }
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
        meta.title_source = "user".to_string();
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
    ctx.sessions.forget_conversation(&local_id);
    ctx.storage.delete_conversation(&local_id)
}

fn turn_response_char_len(turn: &crate::models::TurnRecord) -> usize {
    turn.steps
        .iter()
        .filter(|s| matches!(s.kind, crate::models::StepKind::AgentResponse))
        .map(|s| s.text.len())
        .sum()
}

fn turn_contains_truncation_marker(turn: &crate::models::TurnRecord) -> bool {
    turn.steps.iter().any(|s| {
        s.text.contains("\n<truncated ")
            || s.text.contains("<truncated ") && s.text.contains(" bytes>")
    })
}

fn should_prefer_local_turn(
    local: &crate::models::TurnRecord,
    imported: &crate::models::TurnRecord,
    is_active: bool,
) -> bool {
    if is_active {
        return true;
    }
    let local_truncated = turn_contains_truncation_marker(local);
    let imported_truncated = turn_contains_truncation_marker(imported);
    if imported_truncated && !local_truncated {
        return true;
    }
    let local_resp_len = turn_response_char_len(local);
    let imported_resp_len = turn_response_char_len(imported);
    if local_resp_len > imported_resp_len {
        return true;
    }
    local.steps.len() > imported.steps.len() && local_resp_len >= imported_resp_len
}

fn merge_and_page_turns(
    mut local_transcript: Transcript,
    active_snap: Option<&(String, Vec<crate::models::StepRecord>)>,
    imported: Option<(Transcript, bool)>,
    limit: Option<usize>,
    before_turn_id: Option<&str>,
    before_created_at_ms: Option<u64>,
) -> Transcript {
    let local_id = local_transcript.local_id.clone();
    let active_turn_id = active_snap.map(|(tid, _)| tid.as_str());
    if let Some((ref tid, ref active_steps)) = active_snap {
        if !active_steps.is_empty() {
            if let Some(lt) = local_transcript.turns.iter_mut().find(|t| &t.turn_id == tid) {
                if lt.steps.is_empty() {
                    lt.steps = active_steps.clone();
                }
            }
        }
    }

    if let Some((mut imp, has_older_beyond)) = imported {
        let imported_max_ts = imp
            .turns
            .iter()
            .map(|t| t.created_at_ms)
            .max()
            .unwrap_or(0);
        for lt in local_transcript.turns.drain(..) {
            let is_active = active_turn_id == Some(lt.turn_id.as_str());
            if lt.steps.is_empty() && !is_active {
                continue;
            }
            let lt_prompt = lt.user_text.trim();
            if let Some(existing) = imp.turns.iter_mut().find(|bt| {
                bt.user_text.trim() == lt_prompt
                    && bt.created_at_ms.abs_diff(lt.created_at_ms) <= 90_000
            }) {
                if should_prefer_local_turn(&lt, existing, is_active) {
                    existing.turn_id = lt.turn_id;
                    existing.steps = lt.steps;
                    existing.usage = lt.usage;
                    existing.denied_actions = lt.denied_actions;
                }
            } else if is_active || lt.created_at_ms > imported_max_ts.saturating_add(1500) {
                imp.turns.push(lt);
            }
        }
        return slice_transcript_page(
            &local_id,
            imp.turns,
            has_older_beyond,
            limit,
            before_turn_id,
            before_created_at_ms,
        );
    }

    slice_transcript_page(
        &local_id,
        local_transcript.turns,
        false,
        limit,
        before_turn_id,
        before_created_at_ms,
    )
}

async fn assemble_conversation_transcript_page(
    ctx: &AppContext,
    local_id: &str,
    limit: Option<usize>,
    before_turn_id: Option<&str>,
    before_created_at_ms: Option<u64>,
) -> Result<Transcript, String> {
    let local_transcript = ctx.storage.load_transcript(local_id)?;
    let active_snap = ctx.sessions.active_turn_snapshot(local_id).await;
    if let Ok(Some(meta)) = ctx.storage.get_conversation(local_id) {
        if let Some(agy_id) = meta.agy_conversation_id {
            let need_full = before_turn_id.is_some() || limit.is_none();
            let lid_owned = local_id.to_string();
            let aid_owned = agy_id.clone();
            let imported = tokio::task::spawn_blocking(move || {
                let gemini_dirs = discover_gemini_dirs();
                load_brain_transcript_with_mode(&gemini_dirs, &lid_owned, &aid_owned, need_full)
            })
            .await
            .ok()
            .flatten();

            if let Some((imp_tr, has_older_beyond)) = imported {
                let first_pass = merge_and_page_turns(
                    local_transcript.clone(),
                    active_snap.as_ref(),
                    Some((imp_tr, has_older_beyond)),
                    limit,
                    before_turn_id,
                    before_created_at_ms,
                );
                if !need_full
                    && has_older_beyond
                    && limit.is_some_and(|n| first_pass.turns.len() < n)
                {
                    let lid2 = local_id.to_string();
                    let aid2 = agy_id;
                    let full_imported = tokio::task::spawn_blocking(move || {
                        let gemini_dirs = discover_gemini_dirs();
                        load_brain_transcript_with_mode(&gemini_dirs, &lid2, &aid2, true)
                    })
                    .await
                    .ok()
                    .flatten();
                    if full_imported.is_some() {
                        return Ok(merge_and_page_turns(
                            local_transcript,
                            active_snap.as_ref(),
                            full_imported,
                            limit,
                            before_turn_id,
                            before_created_at_ms,
                        ));
                    }
                }
                return Ok(first_pass);
            }
        }
    }
    Ok(merge_and_page_turns(
        local_transcript,
        active_snap.as_ref(),
        None,
        limit,
        before_turn_id,
        before_created_at_ms,
    ))
}

async fn assemble_conversation_transcript(
    ctx: &AppContext,
    local_id: &str,
) -> Result<Transcript, String> {
    assemble_conversation_transcript_page(ctx, local_id, None, None, None).await
}

#[tauri::command]
pub async fn get_conversation_transcript(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<Transcript, String> {
    assemble_conversation_transcript(&ctx, &local_id).await
}

#[tauri::command]
pub async fn get_conversation_transcript_page(
    ctx: State<'_, AppContext>,
    local_id: String,
    limit: Option<usize>,
    before_turn_id: Option<String>,
    before_created_at_ms: Option<u64>,
) -> Result<Transcript, String> {
    assemble_conversation_transcript_page(
        &ctx,
        &local_id,
        limit.or(Some(25)),
        before_turn_id.as_deref(),
        before_created_at_ms,
    )
    .await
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
            assemble_conversation_transcript_page(&ctx, lid, Some(25), None, None)
                .await
                .ok()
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

    let _ = ctx.storage.save_transcript(&Transcript::from_turns(local_id.clone(), Vec::new()));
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

async fn load_full_customizations(
    ctx: &AppContext,
    project_id: Option<String>,
    force_refresh: bool,
) -> Result<CustomizationsSnapshot, String> {
    let settings = ctx.storage.load_settings()?;
    let project_root = match project_id.filter(|s| !s.trim().is_empty()) {
        Some(pid) => Some(resolve_project_root(&ctx.storage, Some(&pid))?),
        None => None,
    };
    let mut snap = tokio::task::spawn_blocking(move || {
        scan_customizations_with_project(&discover_gemini_dirs(), project_root.as_deref(), force_refresh)
    })
    .await
    .map_err(|e| format!("Customizations scan failed: {e}"))?;
    snap.agents = list_agy_agents(settings.agy_path.as_deref()).await;
    Ok(snap)
}

fn primary_user_gemini_dir() -> Result<PathBuf, String> {
    dirs::home_dir()
        .map(|h| h.join(".gemini"))
        .ok_or_else(|| "Home directory unavailable".to_string())
}

#[tauri::command]
pub async fn get_customizations_cmd(
    ctx: State<'_, AppContext>,
    force_refresh: Option<bool>,
    project_id: Option<String>,
) -> Result<CustomizationsSnapshot, String> {
    load_full_customizations(&ctx, project_id, force_refresh.unwrap_or(false)).await
}

#[tauri::command]
pub async fn toggle_agy_plugin_cmd(
    ctx: State<'_, AppContext>,
    plugin_name: String,
    enabled: bool,
) -> Result<CustomizationsSnapshot, String> {
    let settings = ctx.storage.load_settings()?;
    toggle_agy_plugin(settings.agy_path.as_deref(), &plugin_name, enabled).await?;
    load_full_customizations(&ctx, None, true).await
}

#[tauri::command]
pub async fn manage_agy_plugin_cmd(
    ctx: State<'_, AppContext>,
    op: String,
    target: String,
) -> Result<serde_json::Value, String> {
    let settings = ctx.storage.load_settings()?;
    let output = manage_agy_plugin(settings.agy_path.as_deref(), &op, &target).await?;
    let snapshot = if op == "validate" {
        None
    } else {
        Some(load_full_customizations(&ctx, None, true).await?)
    };
    Ok(serde_json::json!({
        "snapshot": snapshot,
        "output": output,
    }))
}

#[tauri::command]
pub async fn manage_agy_mcp_cmd(
    ctx: State<'_, AppContext>,
    op: String,
    name: String,
    transport: Option<String>,
    target: Option<String>,
    args: Vec<String>,
    env: Vec<String>,
) -> Result<CustomizationsSnapshot, String> {
    let settings = ctx.storage.load_settings()?;
    manage_agy_mcp(
        settings.agy_path.as_deref(),
        &op,
        &name,
        transport.as_deref(),
        target.as_deref(),
        &args,
        &env,
    )
    .await?;
    load_full_customizations(&ctx, None, true).await
}

#[tauri::command]
pub async fn import_user_skill_cmd(
    ctx: State<'_, AppContext>,
    source_path: String,
) -> Result<CustomizationsSnapshot, String> {
    let gemini_dir = primary_user_gemini_dir()?;
    let src = PathBuf::from(source_path);
    tokio::task::spawn_blocking(move || import_user_skill_from_path(&gemini_dir, &src))
        .await
        .map_err(|e| format!("Skill import task failed: {e}"))??;
    load_full_customizations(&ctx, None, true).await
}

#[tauri::command]
pub async fn create_user_skill_cmd(
    ctx: State<'_, AppContext>,
    name: String,
    description: String,
    instructions: String,
) -> Result<CustomizationsSnapshot, String> {
    let gemini_dir = primary_user_gemini_dir()?;
    tokio::task::spawn_blocking(move || {
        create_user_skill(&gemini_dir, &name, &description, &instructions)
    })
    .await
    .map_err(|e| format!("Create skill task failed: {e}"))??;
    load_full_customizations(&ctx, None, true).await
}

#[tauri::command]
pub async fn remove_user_skill_cmd(
    ctx: State<'_, AppContext>,
    name: String,
) -> Result<CustomizationsSnapshot, String> {
    let gemini_dir = primary_user_gemini_dir()?;
    tokio::task::spawn_blocking(move || remove_user_skill(&gemini_dir, &name))
        .await
        .map_err(|e| format!("Remove skill task failed: {e}"))??;
    load_full_customizations(&ctx, None, true).await
}

#[tauri::command]
pub async fn check_antigravity_updates_cmd(
    ctx: State<'_, AppContext>,
) -> Result<AntigravityUpdateStatus, String> {
    let settings = ctx.storage.load_settings()?;
    Ok(check_antigravity_updates(settings.agy_path.as_deref(), env!("CARGO_PKG_VERSION")).await)
}

#[tauri::command]
pub async fn run_antigravity_cli_update_cmd(
    ctx: State<'_, AppContext>,
    action: String,
) -> Result<AntigravityUpdateStatus, String> {
    let settings = ctx.storage.load_settings()?;
    run_antigravity_cli_update(
        settings.agy_path.as_deref(),
        &action,
        env!("CARGO_PKG_VERSION"),
    )
    .await
}

#[tauri::command]
pub async fn git_file_action_cmd(
    ctx: State<'_, AppContext>,
    project_id: Option<String>,
    action: String,
    rel_path: Option<String>,
    commit_message: Option<String>,
) -> Result<GitDiffSummary, String> {
    let pid = project_id
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Select a workspace project to run git actions".to_string())?;
    let root = resolve_project_root(&ctx.storage, Some(&pid))?;
    git_file_action(&root, &action, rel_path.as_deref(), commit_message.as_deref()).await
}

#[tauri::command]
pub async fn export_markdown_file_cmd(dest_path: String, content: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || export_markdown_file(Path::new(&dest_path), &content))
        .await
        .map_err(|e| format!("Export markdown task failed: {e}"))?
}

#[tauri::command]
pub async fn fork_conversation_cmd(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<ConversationMeta, String> {
    ctx.storage.fork_conversation(&local_id)
}

#[tauri::command]
pub async fn update_conversation_extra_cmd(
    ctx: State<'_, AppContext>,
    local_id: String,
    additional_dirs: Vec<String>,
    agent: Option<String>,
) -> Result<ConversationMeta, String> {
    let mut meta = ctx
        .storage
        .get_conversation(&local_id)?
        .ok_or_else(|| format!("Conversation not found: {local_id}"))?;
    let mut deduped = Vec::new();
    for dir in additional_dirs {
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('-') || trimmed.chars().any(char::is_control) {
            return Err(format!("Unsafe directory path rejected: {trimmed}"));
        }
        if !deduped.iter().any(|existing: &String| existing == trimmed) {
            deduped.push(trimmed.to_string());
        }
    }
    let clean_agent = match agent
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
    {
        Some(ag) => {
            if ag.starts_with('-') || ag.chars().any(char::is_control) {
                return Err(format!("Unsafe agent profile name rejected: {ag}"));
            }
            Some(ag)
        }
        None => None,
    };
    meta.additional_dirs = deduped;
    meta.agent = clean_agent;
    meta.updated_at_ms = crate::storage::now_ms();
    ctx.storage.update_conversation(meta)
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
pub async fn read_skill_preview_cmd(
    ctx: State<'_, AppContext>,
    skill_name: String,
    project_id: Option<String>,
) -> Result<FilePreviewContent, String> {
    let project_root = match project_id.filter(|s| !s.trim().is_empty()) {
        Some(pid) => Some(resolve_project_root(&ctx.storage, Some(&pid))?),
        None => None,
    };
    tokio::task::spawn_blocking(move || {
        read_skill_markdown_preview_with_project(
            &discover_gemini_dirs(),
            project_root.as_deref(),
            &skill_name,
        )
    })
    .await
    .map_err(|e| format!("Skill preview failed: {e}"))?
}

fn collect_allowed_viewer_roots(
    storage: &Storage,
    project_root: Option<&Path>,
) -> Vec<PathBuf> {
    let mut roots = discover_gemini_dirs();
    roots.push(storage.root_dir().join("attachments"));
    if let Some(pr) = project_root {
        roots.push(pr.to_path_buf());
    }
    if let Ok(convs) = storage.list_conversations() {
        for c in convs {
            for d in c.additional_dirs {
                let p = PathBuf::from(d);
                if p.is_dir() && !roots.contains(&p) {
                    roots.push(p);
                }
            }
        }
    }
    roots
}

#[tauri::command]
pub async fn open_local_path_viewer_cmd(
    ctx: State<'_, AppContext>,
    project_id: Option<String>,
    target: String,
) -> Result<ViewerPayload, String> {
    let project_root = match project_id.filter(|s| !s.trim().is_empty()) {
        Some(pid) => Some(resolve_project_root(&ctx.storage, Some(&pid))?),
        None => None,
    };
    let allowed_roots = collect_allowed_viewer_roots(&ctx.storage, project_root.as_deref());
    let registry = ctx.media.clone();
    tokio::task::spawn_blocking(move || {
        open_local_path_viewer_scoped(&registry, project_root.as_deref(), &allowed_roots, &target)
    })
    .await
    .map_err(|e| format!("Local path viewer task failed: {e}"))?
}

#[tauri::command]
pub async fn open_local_path_externally_cmd(
    ctx: State<'_, AppContext>,
    project_id: Option<String>,
    target: String,
) -> Result<(), String> {
    let project_root = match project_id.filter(|s| !s.trim().is_empty()) {
        Some(pid) => Some(resolve_project_root(&ctx.storage, Some(&pid))?),
        None => None,
    };
    let allowed_roots = collect_allowed_viewer_roots(&ctx.storage, project_root.as_deref());
    let registry = ctx.media.clone();
    let payload = tokio::task::spawn_blocking(move || {
        open_local_path_viewer_scoped(&registry, project_root.as_deref(), &allowed_roots, &target)
    })
    .await
    .map_err(|e| format!("External path check failed: {e}"))??;
    tauri_plugin_opener::open_path(&payload.path, None::<&str>)
        .map_err(|e| format!("Failed opening {}: {e}", payload.path))
}

#[tauri::command]
pub async fn save_composer_image_cmd(
    ctx: State<'_, AppContext>,
    conv_id: String,
    filename: String,
    bytes: Vec<u8>,
) -> Result<ComposerImageAttachment, String> {
    let registry = ctx.media.clone();
    let root = ctx.storage.root_dir().to_path_buf();
    tokio::task::spawn_blocking(move || {
        save_composer_image_attachment(&registry, &root, &conv_id, &filename, &bytes)
    })
    .await
    .map_err(|e| format!("Image attachment save failed: {e}"))?
}

#[tauri::command]
pub async fn open_web_preview_cmd(
    app: AppHandle,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<String, String> {
    open_or_navigate_web_preview(app, url, x, y, width, height).await
}

#[tauri::command]
pub async fn update_web_preview_bounds_cmd(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
) -> Result<(), String> {
    update_web_preview_bounds(app, x, y, width, height, visible).await
}

#[tauri::command]
pub async fn set_web_preview_visible_cmd(
    app: AppHandle,
    visible: bool,
) -> Result<(), String> {
    set_web_preview_visible(app, visible).await
}

#[tauri::command]
pub async fn web_preview_control_cmd(
    app: AppHandle,
    action: String,
) -> Result<(), String> {
    web_preview_control(app, &action).await
}

fn resolve_project_root(storage: &Storage, project_id: Option<&str>) -> Result<PathBuf, String> {
    if let Some(pid) = project_id {
        let projects = storage.list_projects()?;
        let proj = projects
            .into_iter()
            .find(|p| p.id == pid)
            .ok_or_else(|| format!("Project not found: {pid}"))?;
        return Ok(PathBuf::from(proj.path));
    }
    Ok(dirs::home_dir().unwrap_or_else(|| storage.root_dir().to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::{merge_and_page_turns, should_prefer_local_turn};
    use crate::models::{StepKind, StepRecord, StepStatus, TurnRecord};

    fn make_turn(resp_text: &str, tool_count: usize) -> TurnRecord {
        let mut steps = Vec::new();
        for i in 0..tool_count {
            steps.push(StepRecord {
                step_index: i + 1,
                kind: StepKind::Tool,
                status: StepStatus::Done,
                text: String::new(),
                tool_name: Some("read_file".into()),
                tool_params_json: None,
                tool_output: None,
                error_message: None,
                duration_seconds: None,
            });
        }
        steps.push(StepRecord {
            step_index: tool_count + 1,
            kind: StepKind::AgentResponse,
            status: StepStatus::Done,
            text: resp_text.to_string(),
            tool_name: None,
            tool_params_json: None,
            tool_output: None,
            error_message: None,
            duration_seconds: None,
        });
        TurnRecord {
            turn_id: "t1".into(),
            user_text: "prompt".into(),
            created_at_ms: 1000,
            steps,
            usage: None,
            denied_actions: vec![],
        }
    }

    #[test]
    fn test_should_prefer_local_turn_preserves_full_text_over_truncated_import() {
        let full_local = make_turn("Full [APK](file:///dist/app.apk) response without cut", 1);
        let trunc_import = make_turn("Full [APK](file\n<truncated 4083 bytes>\ncut", 5);
        assert!(should_prefer_local_turn(&full_local, &trunc_import, false));
        assert!(!should_prefer_local_turn(&trunc_import, &full_local, false));
    }

    #[test]
    fn test_merge_and_page_turns_supports_over_60_local_and_imported_turns() {
        let mut local_turns = Vec::new();
        for i in 1..=80 {
            let mut t = make_turn(&format!("resp {i}"), 1);
            t.turn_id = format!("t-{i}");
            t.user_text = format!("user {i}");
            t.created_at_ms = (i as u64) * 10_000;
            local_turns.push(t);
        }
        let local = crate::models::Transcript {
            local_id: "c1".into(),
            turns: local_turns,
            has_more_older: false,
            total_turns: 80,
            oldest_loaded_index: 0,
        };
        let p0 = merge_and_page_turns(local.clone(), None, None, Some(25), None, None);
        assert_eq!(p0.turns.len(), 25);
        assert!(p0.has_more_older);
        assert_eq!(p0.total_turns, 80);
        assert_eq!(p0.oldest_loaded_index, 55);
        assert_eq!(p0.turns[0].turn_id, "t-56");

        let p1 = merge_and_page_turns(local, None, None, Some(25), Some("t-56"), Some(560_000));
        assert_eq!(p1.turns.len(), 25);
        assert!(p1.has_more_older);
        assert_eq!(p1.oldest_loaded_index, 30);
        assert_eq!(p1.turns[0].turn_id, "t-31");
        assert_eq!(p1.turns.last().unwrap().turn_id, "t-55");
    }
}
