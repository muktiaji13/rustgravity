use crate::acp::{AcpSupervisor, PromptImage};
use crate::auth::{extract_bearer_token, verify_bearer_token};
use crate::cli_parsers::discover_gemini_dirs;
use crate::fs_browse::{canonicalize_scoped_dir, list_directory};
use crate::skills::{
    import_skill_bytes, install_skill_from_path, install_skill_from_url, preview_rule, preview_skill,
    remove_user_rule, remove_user_skill, run_agy_mcp_command, run_agy_plugin_command, save_user_rule,
    scan_default_customizations, user_rules_dir, user_skills_dir,
};
use crate::state::{BridgeEvent, ExecutionMode};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};

#[derive(Clone)]
pub struct AppState {
    pub supervisor: AcpSupervisor,
    pub token: Arc<Vec<u8>>,
    pub allowed_roots: Arc<Vec<PathBuf>>,
    pub events_tx: broadcast::Sender<BridgeEvent>,
}

#[derive(Deserialize)]
struct FsQuery {
    path: Option<String>,
}

#[derive(Deserialize)]
struct SessionsQuery {
    cwd: Option<String>,
}

#[derive(Deserialize)]
struct WsQuery {
    token: Option<String>,
}

#[derive(Deserialize)]
struct CustomizationsQuery {
    cwd: Option<String>,
}

#[derive(Deserialize)]
struct SkillPreviewQuery {
    name: String,
    cwd: Option<String>,
}

#[derive(Deserialize)]
struct AccountLoginCompleteBody {
    code: String,
}

#[derive(Deserialize)]
struct SkillImportBody {
    filename: String,
    content_base64: String,
    overwrite: Option<bool>,
}

#[derive(Deserialize)]
struct SkillInstallPathBody {
    path: String,
    overwrite: Option<bool>,
}

#[derive(Deserialize)]
struct SkillInstallUrlBody {
    url: String,
    overwrite: Option<bool>,
}

#[derive(Deserialize)]
struct SkillRemoveBody {
    name: String,
}

#[derive(Deserialize)]
struct PluginToggleBody {
    name: String,
    enabled: bool,
}

#[derive(Deserialize)]
struct PluginInstallBody {
    target: String,
}

#[derive(Deserialize)]
struct RulePreviewQuery {
    target: String,
    cwd: Option<String>,
}

#[derive(Deserialize)]
struct RuleSaveBody {
    name: String,
    content: String,
}

#[derive(Deserialize)]
struct RuleRemoveBody {
    name: String,
}

#[derive(Deserialize)]
struct McpManageBody {
    op: String,
    name: String,
    transport: Option<String>,
    target: Option<String>,
    #[serde(default)]
    args: Vec<String>,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum WsClientMessage {
    #[serde(rename = "session.new")]
    SessionNew {
        client_req_id: Option<String>,
        cwd: String,
        model: Option<String>,
        thought_level: Option<String>,
        execution_mode: Option<ExecutionMode>,
    },
    #[serde(rename = "session.attach")]
    SessionAttach { session_id: String },
    #[serde(rename = "session.load")]
    SessionLoad {
        session_id: String,
        cwd: Option<String>,
    },
    #[serde(rename = "session.fork")]
    SessionFork { session_id: String, cwd: String },
    #[serde(rename = "session.prompt")]
    SessionPrompt {
        session_id: String,
        text: String,
        #[serde(default)]
        images: Vec<PromptImage>,
    },
    #[serde(rename = "session.cancel")]
    SessionCancel { session_id: String },
    #[serde(rename = "session.config")]
    SessionConfig {
        session_id: String,
        model_family: Option<String>,
        thought_level: Option<String>,
        execution_mode: Option<ExecutionMode>,
    },
    #[serde(rename = "permission.reply")]
    PermissionReply {
        session_id: String,
        request_id: String,
        option_id: String,
    },
    #[serde(rename = "session.delete")]
    SessionDelete { session_id: String },
}

fn is_authorized(state: &AppState, headers: &HeaderMap, query_token: Option<&str>) -> bool {
    let header_tok = extract_bearer_token(
        headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok()),
    );
    if let Some(tok) = header_tok {
        return verify_bearer_token(&state.token, tok);
    }
    if let Some(tok) = query_token {
        return verify_bearer_token(&state.token, tok);
    }
    false
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "unauthorized", "message": "Invalid or missing bearer token" })),
    )
        .into_response()
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(handle_health))
        .route("/api/status", get(handle_status))
        .route("/api/account/refresh", post(handle_account_refresh))
        .route("/api/account/logout", post(handle_account_logout))
        .route("/api/account/login/start", post(handle_account_login_start))
        .route("/api/account/login/complete", post(handle_account_login_complete))
        .route("/api/models", get(handle_models))
        .route("/api/usage", get(handle_usage))
        .route("/api/fs/list", get(handle_fs_list))
        .route("/api/sessions", get(handle_sessions))
        .route("/api/customizations", get(handle_customizations))
        .route("/api/skills/preview", get(handle_skill_preview))
        .route(
            "/api/skills/import",
            post(handle_skill_import).layer(DefaultBodyLimit::max(14 * 1024 * 1024)),
        )
        .route("/api/skills/install-path", post(handle_skill_install_path))
        .route("/api/skills/install-url", post(handle_skill_install_url))
        .route("/api/skills/remove", post(handle_skill_remove))
        .route("/api/rules/preview", get(handle_rule_preview))
        .route("/api/rules/save", post(handle_rule_save))
        .route("/api/rules/remove", post(handle_rule_remove))
        .route("/api/mcp/manage", post(handle_mcp_manage))
        .route("/api/plugins/toggle", post(handle_plugin_toggle))
        .route("/api/plugins/install", post(handle_plugin_install))
        .route("/ws", get(handle_ws_upgrade))
        .with_state(state)
}

async fn handle_health() -> impl IntoResponse {
    Json(json!({
        "ok": true,
        "bridge_version": env!("CARGO_PKG_VERSION")
    }))
}

async fn handle_status(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    Json(state.supervisor.status_snapshot().await).into_response()
}

async fn handle_models(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    Json(state.supervisor.models_snapshot().await).into_response()
}

async fn handle_usage(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    Json(state.supervisor.usage_snapshot().await).into_response()
}

async fn handle_fs_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<FsQuery>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match list_directory(q.path.as_deref(), &state.allowed_roots) {
        Ok(res) => Json(res).into_response(),
        Err(err) => {
            let code = StatusCode::from_u16(err.status).unwrap_or(StatusCode::BAD_REQUEST);
            (code, Json(err)).into_response()
        }
    }
}

async fn handle_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SessionsQuery>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match state.supervisor.list_sessions(q.cwd.as_deref()).await {
        Ok(sessions) => Json(json!({ "sessions": sessions })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "sessions_failed", "message": e })),
        )
            .into_response(),
    }
}

fn resolve_optional_cwd(
    raw_cwd: Option<&str>,
    allowed_roots: &[PathBuf],
) -> Result<Option<PathBuf>, Response> {
    let Some(raw) = raw_cwd.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    match canonicalize_scoped_dir(raw, allowed_roots) {
        Ok(p) => Ok(Some(p)),
        Err(err) => {
            let code = StatusCode::from_u16(err.status).unwrap_or(StatusCode::FORBIDDEN);
            Err((code, Json(err)).into_response())
        }
    }
}

async fn handle_customizations(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<CustomizationsQuery>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    let cwd = match resolve_optional_cwd(q.cwd.as_deref(), &state.allowed_roots) {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    match tokio::task::spawn_blocking(move || scan_default_customizations(cwd.as_deref())).await {
        Ok(snap) => Json(snap).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "customizations_failed", "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn handle_skill_preview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SkillPreviewQuery>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    let cwd = match q.cwd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => match canonicalize_scoped_dir(raw, &state.allowed_roots) {
            Ok(p) => Some(p),
            Err(err) => {
                let code = StatusCode::from_u16(err.status).unwrap_or(StatusCode::FORBIDDEN);
                return (code, Json(err)).into_response();
            }
        },
        None => None,
    };
    let name = q.name;
    match tokio::task::spawn_blocking(move || {
        let dirs = discover_gemini_dirs();
        preview_skill(&dirs, cwd.as_deref(), &name)
    })
    .await
    {
        Ok(Ok(prev)) => Json(prev).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "skill_preview_failed", "message": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "skill_preview_failed", "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn handle_skill_import(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SkillImportBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(body.content_base64.trim())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_base64", "message": "Malformed base64 skill payload" })),
        )
            .into_response();
    };
    let overwrite = body.overwrite.unwrap_or(false);
    let fname = body.filename;
    match tokio::task::spawn_blocking(move || {
        let dirs = discover_gemini_dirs();
        let target_dir = user_skills_dir(&dirs)?;
        let imported = import_skill_bytes(&target_dir, &fname, &bytes, overwrite)?;
        let snapshot = scan_default_customizations(None);
        Ok::<_, String>((imported, snapshot))
    })
    .await
    {
        Ok(Ok((imported, snapshot))) => Json(json!({ "imported": imported, "snapshot": snapshot })).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "skill_import_failed", "message": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "skill_import_failed", "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn handle_skill_install_path(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SkillInstallPathBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    let roots = Arc::clone(&state.allowed_roots);
    let path = body.path;
    let overwrite = body.overwrite.unwrap_or(false);
    match tokio::task::spawn_blocking(move || {
        let dirs = discover_gemini_dirs();
        let target_dir = user_skills_dir(&dirs)?;
        let imported = install_skill_from_path(&target_dir, &path, &roots, overwrite)?;
        let snapshot = scan_default_customizations(None);
        Ok::<_, String>((imported, snapshot))
    })
    .await
    {
        Ok(Ok((imported, snapshot))) => Json(json!({ "imported": imported, "snapshot": snapshot })).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "skill_install_failed", "message": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "skill_install_failed", "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn handle_skill_install_url(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SkillInstallUrlBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    let dirs = discover_gemini_dirs();
    let target_dir = match user_skills_dir(&dirs) {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "skill_install_failed", "message": e })),
            )
                .into_response()
        }
    };
    match install_skill_from_url(&target_dir, &body.url, body.overwrite.unwrap_or(false)).await {
        Ok(imported) => {
            let snapshot = tokio::task::spawn_blocking(|| scan_default_customizations(None))
                .await
                .unwrap_or_else(|_| scan_default_customizations(None));
            Json(json!({ "imported": imported, "snapshot": snapshot })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "skill_url_install_failed", "message": e })),
        )
            .into_response(),
    }
}

async fn handle_skill_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SkillRemoveBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match tokio::task::spawn_blocking(move || {
        let dirs = discover_gemini_dirs();
        let target_dir = user_skills_dir(&dirs)?;
        remove_user_skill(&target_dir, &body.name)?;
        Ok::<_, String>(scan_default_customizations(None))
    })
    .await
    {
        Ok(Ok(snapshot)) => Json(json!({ "snapshot": snapshot })).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "skill_remove_failed", "message": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "skill_remove_failed", "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn handle_plugin_toggle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PluginToggleBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    let sub = if body.enabled { "enable" } else { "disable" };
    match run_agy_plugin_command(state.supervisor.agy_bin(), sub, &body.name).await {
        Ok(output) => {
            let snapshot = tokio::task::spawn_blocking(|| scan_default_customizations(None))
                .await
                .unwrap_or_else(|_| scan_default_customizations(None));
            Json(json!({ "output": output, "snapshot": snapshot })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "plugin_toggle_failed", "message": e })),
        )
            .into_response(),
    }
}

async fn handle_plugin_install(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PluginInstallBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match run_agy_plugin_command(state.supervisor.agy_bin(), "install", &body.target).await {
        Ok(output) => {
            let snapshot = tokio::task::spawn_blocking(|| scan_default_customizations(None))
                .await
                .unwrap_or_else(|_| scan_default_customizations(None));
            Json(json!({ "output": output, "snapshot": snapshot })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "plugin_install_failed", "message": e })),
        )
            .into_response(),
    }
}

async fn handle_rule_preview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RulePreviewQuery>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    let cwd = match resolve_optional_cwd(q.cwd.as_deref(), &state.allowed_roots) {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let target = q.target;
    match tokio::task::spawn_blocking(move || {
        let dirs = discover_gemini_dirs();
        preview_rule(&dirs, cwd.as_deref(), &target)
    })
    .await
    {
        Ok(Ok(prev)) => Json(prev).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "rule_preview_failed", "message": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "rule_preview_failed", "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn handle_rule_save(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<RuleSaveBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match tokio::task::spawn_blocking(move || {
        let dirs = discover_gemini_dirs();
        let dir = user_rules_dir(&dirs)?;
        let saved = save_user_rule(&dir, &body.name, &body.content)?;
        let snapshot = scan_default_customizations(None);
        Ok::<_, String>((saved, snapshot))
    })
    .await
    {
        Ok(Ok((saved, snapshot))) => {
            Json(json!({ "output": format!("Rule '{}' saved", saved.name), "snapshot": snapshot }))
                .into_response()
        }
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "rule_save_failed", "message": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "rule_save_failed", "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn handle_rule_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<RuleRemoveBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match tokio::task::spawn_blocking(move || {
        let dirs = discover_gemini_dirs();
        let dir = user_rules_dir(&dirs)?;
        remove_user_rule(&dir, &body.name)?;
        Ok::<_, String>(scan_default_customizations(None))
    })
    .await
    {
        Ok(Ok(snapshot)) => Json(json!({ "snapshot": snapshot })).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "rule_remove_failed", "message": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "rule_remove_failed", "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn handle_mcp_manage(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<McpManageBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match run_agy_mcp_command(
        state.supervisor.agy_bin(),
        &body.op,
        &body.name,
        body.transport.as_deref(),
        body.target.as_deref(),
        &body.args,
    )
    .await
    {
        Ok(output) => {
            let snapshot = tokio::task::spawn_blocking(|| scan_default_customizations(None))
                .await
                .unwrap_or_else(|_| scan_default_customizations(None));
            Json(json!({ "output": output, "snapshot": snapshot })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "mcp_manage_failed", "message": e })),
        )
            .into_response(),
    }
}

async fn handle_account_refresh(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    Json(state.supervisor.refresh_account_snapshot().await).into_response()
}

async fn handle_account_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match state.supervisor.logout_account().await {
        Ok(snapshot) => Json(snapshot).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "account_logout_failed", "message": e })),
        )
            .into_response(),
    }
}

async fn handle_account_login_start(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match state.supervisor.start_account_login().await {
        Ok(url) => Json(json!({ "url": url })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "account_login_start_failed", "message": e })),
        )
            .into_response(),
    }
}

async fn handle_account_login_complete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AccountLoginCompleteBody>,
) -> Response {
    if !is_authorized(&state, &headers, None) {
        return unauthorized();
    }
    match state.supervisor.complete_account_login(&body.code).await {
        Ok(snapshot) => Json(snapshot).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "account_login_complete_failed", "message": e })),
        )
            .into_response(),
    }
}

async fn handle_ws_upgrade(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    if !is_authorized(&state, &headers, q.token.as_deref()) {
        return unauthorized();
    }
    ws.max_message_size(8 * 1024 * 1024)
        .on_upgrade(move |socket| handle_ws_socket(state, socket))
}

async fn handle_ws_socket(state: AppState, socket: WebSocket) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut bcast_rx = state.events_tx.subscribe();
    let (direct_tx, mut direct_rx) = mpsc::channel::<BridgeEvent>(64);

    let writer_task = tokio::spawn(async move {
        loop {
            let ev = tokio::select! {
                Some(direct) = direct_rx.recv() => direct,
                bcast = bcast_rx.recv() => match bcast {
                    Ok(v) => v,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            };
            let Ok(txt) = serde_json::to_string(&ev) else {
                continue;
            };
            if ws_tx.send(Message::Text(txt)).await.is_err() {
                break;
            }
        }
    });

    let (cmd_tx, mut cmd_rx) = mpsc::channel::<WsClientMessage>(64);
    let sup = state.supervisor.clone();
    let allowed_roots = Arc::clone(&state.allowed_roots);
    let dtx = direct_tx.clone();
    // Execute client commands strictly in FIFO arrival order per socket (each SessionPrompt spawns its turn internally).
    let cmd_task = tokio::spawn(async move {
        while let Some(parsed) = cmd_rx.recv().await {
            match parsed {
                WsClientMessage::SessionNew {
                    client_req_id,
                    cwd,
                    model,
                    thought_level,
                    execution_mode,
                } => {
                    let valid_cwd = if cwd.trim().is_empty() {
                        allowed_roots
                            .first()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_default()
                    } else {
                        match canonicalize_scoped_dir(&cwd, &allowed_roots) {
                            Ok(p) => p.to_string_lossy().to_string(),
                            Err(err) => {
                                let _ = dtx
                                    .send(BridgeEvent::BridgeError {
                                        session_id: None,
                                        code: "invalid_cwd".into(),
                                        message: err.message,
                                        recoverable: true,
                                    })
                                    .await;
                                continue;
                            }
                        }
                    };
                    match sup
                        .new_session(client_req_id, valid_cwd, model, thought_level, execution_mode)
                        .await
                    {
                        Ok(ev) => {
                            let _ = dtx.send(ev).await;
                        }
                        Err(e) => {
                            let _ = dtx
                                .send(BridgeEvent::BridgeError {
                                    session_id: None,
                                    code: "session_new_failed".into(),
                                    message: e,
                                    recoverable: true,
                                })
                                .await;
                        }
                    }
                }
                WsClientMessage::SessionAttach { session_id } => {
                    match sup.attach_or_load_session(&session_id, None).await {
                        Ok(evs) => {
                            for ev in evs {
                                let _ = dtx.send(ev).await;
                            }
                        }
                        Err(e) => {
                            let _ = dtx
                                .send(BridgeEvent::BridgeError {
                                    session_id: Some(session_id),
                                    code: "session_attach_failed".into(),
                                    message: e,
                                    recoverable: true,
                                })
                                .await;
                        }
                    }
                }
                WsClientMessage::SessionLoad { session_id, cwd } => {
                    let valid_cwd = match cwd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        Some(raw) => match canonicalize_scoped_dir(raw, &allowed_roots) {
                            Ok(p) => Some(p.to_string_lossy().to_string()),
                            Err(err) => {
                                let _ = dtx
                                    .send(BridgeEvent::BridgeError {
                                        session_id: Some(session_id),
                                        code: "invalid_cwd".into(),
                                        message: err.message,
                                        recoverable: true,
                                    })
                                    .await;
                                continue;
                            }
                        },
                        None => None,
                    };
                    match sup
                        .attach_or_load_session(&session_id, valid_cwd.as_deref())
                        .await
                    {
                        Ok(evs) => {
                            for ev in evs {
                                let _ = dtx.send(ev).await;
                            }
                        }
                        Err(e) => {
                            let _ = dtx
                                .send(BridgeEvent::BridgeError {
                                    session_id: Some(session_id),
                                    code: "session_load_failed".into(),
                                    message: e,
                                    recoverable: true,
                                })
                                .await;
                        }
                    }
                }
                WsClientMessage::SessionFork { session_id, cwd } => {
                    let valid_cwd = match canonicalize_scoped_dir(&cwd, &allowed_roots) {
                        Ok(p) => p.to_string_lossy().to_string(),
                        Err(err) => {
                            let _ = dtx
                                .send(BridgeEvent::BridgeError {
                                    session_id: Some(session_id),
                                    code: "invalid_cwd".into(),
                                    message: err.message,
                                    recoverable: true,
                                })
                                .await;
                            continue;
                        }
                    };
                    match sup.fork_session(&session_id, &valid_cwd).await {
                        Ok(ev) => {
                            let _ = dtx.send(ev).await;
                        }
                        Err(e) => {
                            let _ = dtx
                                .send(BridgeEvent::BridgeError {
                                    session_id: Some(session_id),
                                    code: "session_fork_failed".into(),
                                    message: e,
                                    recoverable: true,
                                })
                                .await;
                        }
                    }
                }
                WsClientMessage::SessionPrompt {
                    session_id,
                    text,
                    images,
                } => {
                    if let Err(err_msg) = validate_prompt_images(&images) {
                        let _ = dtx
                            .send(BridgeEvent::BridgeError {
                                session_id: Some(session_id),
                                code: "invalid_attachment".into(),
                                message: err_msg,
                                recoverable: true,
                            })
                            .await;
                        continue;
                    }
                    if let Err(e) = sup.send_prompt(session_id.clone(), text, images).await {
                        let _ = dtx
                            .send(BridgeEvent::BridgeError {
                                session_id: Some(session_id),
                                code: "prompt_dispatch_failed".into(),
                                message: e,
                                recoverable: true,
                            })
                            .await;
                    }
                }
                WsClientMessage::SessionCancel { session_id } => {
                    let _ = sup.cancel_turn(&session_id).await;
                }
                WsClientMessage::SessionDelete { session_id } => {
                    sup.delete_session(&session_id).await;
                }
                WsClientMessage::SessionConfig {
                    session_id,
                    model_family,
                    thought_level,
                    execution_mode,
                } => {
                    if let Err(e) = sup
                        .set_config(&session_id, model_family, thought_level, execution_mode)
                        .await
                    {
                        let _ = dtx
                            .send(BridgeEvent::BridgeError {
                                session_id: Some(session_id),
                                code: "config_update_failed".into(),
                                message: e,
                                recoverable: true,
                            })
                            .await;
                    }
                }
                WsClientMessage::PermissionReply {
                    session_id,
                    request_id,
                    option_id,
                } => {
                    if let Err(e) = sup
                        .reply_permission(&session_id, &request_id, &option_id)
                        .await
                    {
                        let _ = dtx
                            .send(BridgeEvent::BridgeError {
                                session_id: Some(session_id),
                                code: "permission_reply_failed".into(),
                                message: e,
                                recoverable: true,
                            })
                            .await;
                    }
                }
            }
        }
    });

    while let Some(Ok(msg)) = ws_rx.next().await {
        let Message::Text(txt) = msg else {
            if matches!(msg, Message::Close(_)) {
                break;
            }
            continue;
        };
        let parsed = match serde_json::from_str::<WsClientMessage>(&txt) {
            Ok(m) => m,
            Err(e) => {
                let _ = direct_tx
                    .send(BridgeEvent::BridgeError {
                        session_id: None,
                        code: "bad_message".to_string(),
                        message: format!("Invalid WebSocket payload: {e}"),
                        recoverable: true,
                    })
                    .await;
                continue;
            }
        };

        if cmd_tx.send(parsed).await.is_err() {
            break;
        }
    }

    drop(cmd_tx);
    cmd_task.abort();
    writer_task.abort();
}

fn validate_prompt_images(images: &[PromptImage]) -> Result<(), String> {
    if images.len() > 6 {
        return Err("At most 6 image attachments are allowed per turn".to_string());
    }
    for img in images {
        let mime = img.mime_type.trim().to_ascii_lowercase();
        if !matches!(
            mime.as_str(),
            "image/jpeg" | "image/jpg" | "image/png" | "image/webp" | "image/gif"
        ) {
            return Err(format!("Unsupported image MIME type: {}", img.mime_type));
        }
        if img.base64.len() > 5_600_000 {
            return Err("Single image attachment exceeds 4 MiB decoded limit".to_string());
        }
    }
    Ok(())
}
