use crate::agy_cli::{
    check_agy_health, fetch_models, fetch_usage, manage_remote_control,
    run_conversations_maintenance,
};
use crate::models::{
    AppSettings, BootstrapState, ConversationMeta, ExecutionMode, GitDiffSummary, ModelEntry,
    Project, RemoteControlStatus, Transcript,
};
use crate::session::SessionManager;
use crate::storage::Storage;
use crate::workspace::{inspect_git_changes, list_workspace_files};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

pub struct AppContext {
    pub storage: Arc<Storage>,
    pub sessions: SessionManager,
}

#[tauri::command]
pub async fn get_bootstrap_state(ctx: State<'_, AppContext>) -> Result<BootstrapState, String> {
    let settings = ctx.storage.load_settings()?;
    let projects = ctx.storage.list_projects()?;
    let conversations = ctx.storage.list_conversations()?;
    let agy_health = check_agy_health(settings.agy_path.as_deref()).await;
    let models = fetch_models(settings.agy_path.as_deref(), ctx.storage.root_dir()).await;
    Ok(BootstrapState {
        settings,
        projects,
        conversations,
        models,
        agy_health,
    })
}

#[tauri::command]
pub async fn save_app_settings(
    ctx: State<'_, AppContext>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    ctx.storage.save_settings(&settings)?;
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

#[tauri::command]
pub async fn get_conversation_transcript(
    ctx: State<'_, AppContext>,
    local_id: String,
) -> Result<Transcript, String> {
    ctx.storage.load_transcript(&local_id)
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
    let root = resolve_project_root(&ctx.storage, project_id.as_deref())?;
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
    let root = resolve_project_root(&ctx.storage, project_id.as_deref())?;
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
pub async fn get_usage_cmd(ctx: State<'_, AppContext>) -> Result<String, String> {
    let settings = ctx.storage.load_settings()?;
    fetch_usage(settings.agy_path.as_deref()).await
}

#[tauri::command]
pub async fn conversations_maintenance_cmd(
    ctx: State<'_, AppContext>,
    action: String,
) -> Result<String, String> {
    let settings = ctx.storage.load_settings()?;
    run_conversations_maintenance(settings.agy_path.as_deref(), &action).await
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
