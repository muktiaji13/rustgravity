use crate::account::{
    cache_needs_refresh, clear_profile_cache, collect_local_account_snapshot,
    default_profile_cache_path, refresh_profile_cache, AccountSnapshot, AgyBridgeLoginManager,
};
use crate::cli_parsers::{
    build_catalog_from_acp_or_cli, compute_local_token_analytics, discover_gemini_dirs, now_ms,
    parse_models_output, parse_usage_output, ModelsCatalog, QuotaSnapshot, TokenAnalyticsSnapshot,
};
use crate::state::{
    BridgeEvent, ChecklistStepDto, ExecutionMode, LiveSession, PendingPermission,
    PermissionOptionDto, SessionStatus, SlashCommandDto,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{broadcast, oneshot, Mutex, RwLock};
use tokio::time::{timeout, Duration};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptImage {
    pub mime_type: String,
    pub base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusSessionSummary {
    pub session_id: String,
    pub cwd: String,
    pub title: String,
    pub status: SessionStatus,
    pub pending_permission_count: usize,
    pub model_id: String,
    pub execution_mode: ExecutionMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusSnapshot {
    pub agy_version: String,
    pub bridge_version: String,
    pub auth_tier: Option<String>,
    pub acp_ready: bool,
    pub home_dir: String,
    pub active_sessions: Vec<StatusSessionSummary>,
    #[serde(flatten)]
    pub account: AccountSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionListEntry {
    pub session_id: String,
    pub cwd: String,
    pub title: String,
    pub updated_at: Option<String>,
    pub status: SessionStatus,
    pub pending_permission_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombinedUsageSnapshot {
    pub quota: QuotaSnapshot,
    pub analytics: TokenAnalyticsSnapshot,
}

struct AcpProcess {
    child: Mutex<Child>,
    stdin: Arc<Mutex<ChildStdin>>,
    pending_rpc: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
}

struct StoredPermission {
    rpc_id: Value,
    tool_kind: String,
    raw_input: Option<Value>,
    info: PendingPermission,
}

struct SupervisorInner {
    agy_bin: PathBuf,
    broadcast: broadcast::Sender<BridgeEvent>,
    init_lock: Mutex<()>,
    proc_slot: RwLock<Option<Arc<AcpProcess>>>,
    sessions: RwLock<HashMap<String, LiveSession>>,
    pending_perms: RwLock<HashMap<String, StoredPermission>>,
    latest_config_options: RwLock<Option<Value>>,
    cached_models_raw: RwLock<Option<String>>,
    cached_agy_version: RwLock<String>,
    auth_tier: RwLock<Option<String>>,
    profile_refresh_inflight: AtomicBool,
    login_mgr: AgyBridgeLoginManager,
}

#[derive(Clone)]
pub struct AcpSupervisor {
    inner: Arc<SupervisorInner>,
}

impl AcpSupervisor {
    pub fn agy_bin(&self) -> &Path {
        &self.inner.agy_bin
    }

    pub async fn delete_session(&self, session_id: &str) {
        self.inner.sessions.write().await.remove(session_id);
        self.inner
            .pending_perms
            .write()
            .await
            .retain(|_, sp| sp.info.session_id != session_id);
    }

    pub fn spawn(agy_bin: PathBuf, broadcast: broadcast::Sender<BridgeEvent>) -> Self {
        let sup = Self {
            inner: Arc::new(SupervisorInner {
                agy_bin,
                broadcast,
                init_lock: Mutex::new(()),
                proc_slot: RwLock::new(None),
                sessions: RwLock::new(HashMap::new()),
                pending_perms: RwLock::new(HashMap::new()),
                latest_config_options: RwLock::new(None),
                cached_models_raw: RwLock::new(None),
                cached_agy_version: RwLock::new(String::new()),
                auth_tier: RwLock::new(None),
                profile_refresh_inflight: AtomicBool::new(false),
                login_mgr: AgyBridgeLoginManager::new(),
            }),
        };

        // Warm version metadata asynchronously without blocking HTTP startup.
        let sup_ver = sup.clone();
        tokio::spawn(async move {
            let _ = sup_ver.refresh_version_and_models_cache().await;
        });

        sup
    }

    async fn run_agy_short(&self, args: &[&str], secs: u64) -> Result<String, String> {
        let mut cmd = Command::new(&self.inner.agy_bin);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let out = timeout(Duration::from_secs(secs), cmd.output())
            .await
            .map_err(|_| format!("agy {} timed out", args.join(" ")))?
            .map_err(|e| format!("failed spawning agy: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        if out.status.success() {
            Ok(stdout)
        } else {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if stderr.is_empty() { stdout } else { stderr })
        }
    }

    async fn refresh_version_and_models_cache(&self) {
        if let Ok(v) = self.run_agy_short(&["--version"], 5).await {
            let cleaned = v.trim().to_string();
            if !cleaned.is_empty() {
                *self.inner.cached_agy_version.write().await = cleaned;
            }
        }
        if let Ok(m) = self.run_agy_short(&["models"], 10).await {
            if !parse_models_output(&m).is_empty() {
                *self.inner.cached_models_raw.write().await = Some(m);
            }
        }
    }

    async fn current_alive_proc(&self) -> Option<Arc<AcpProcess>> {
        let guard = self.inner.proc_slot.read().await;
        guard
            .as_ref()
            .filter(|p| p.alive.load(Ordering::SeqCst) && p.ready.load(Ordering::SeqCst))
            .cloned()
    }

    async fn abort_proc(&self, proc: &Arc<AcpProcess>) {
        proc.alive.store(false, Ordering::SeqCst);
        proc.ready.store(false, Ordering::SeqCst);
        {
            let mut slot = self.inner.proc_slot.write().await;
            if slot.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, proc)) {
                *slot = None;
            }
        }
        proc.pending_rpc.lock().await.clear();
        let mut child = proc.child.lock().await;
        let _ = child.kill().await;
    }

    pub async fn ensure_ready(&self) -> Result<(), String> {
        if self.current_alive_proc().await.is_some() {
            return Ok(());
        }
        let _lock = self.inner.init_lock.lock().await;
        if self.current_alive_proc().await.is_some() {
            return Ok(());
        }

        let mut cmd = Command::new(&self.inner.agy_bin);
        cmd.args(["acp", "--stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed starting `agy acp --stdio`: {e}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Missing ACP stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Missing ACP stdout".to_string())?;

        let proc = Arc::new(AcpProcess {
            child: Mutex::new(child),
            stdin: Arc::new(Mutex::new(stdin)),
            pending_rpc: Arc::new(Mutex::new(HashMap::new())),
            next_id: AtomicU64::new(1),
            alive: Arc::new(AtomicBool::new(true)),
            ready: Arc::new(AtomicBool::new(false)),
        });

        *self.inner.proc_slot.write().await = Some(Arc::clone(&proc));

        // Spawn reader loop before issuing initialize/authenticate RPCs.
        let inner_reader = Arc::clone(&self.inner);
        let proc_reader = Arc::clone(&proc);
        tokio::spawn(async move {
            Self::acp_reader_loop(inner_reader, proc_reader, stdout).await;
        });

        let init_res = match self
            .call_rpc(
                &proc,
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": {
                        "fs": { "readTextFile": false, "writeTextFile": false },
                        "terminal": false
                    }
                }),
                15,
            )
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.abort_proc(&proc).await;
                return Err(e);
            }
        };

        if let Some(err_msg) = init_res.pointer("/error/message").and_then(Value::as_str) {
            self.abort_proc(&proc).await;
            return Err(err_msg.to_string());
        }

        if let Some(ver) = init_res
            .pointer("/result/agentInfo/version")
            .and_then(Value::as_str)
        {
            *self.inner.cached_agy_version.write().await = ver.to_string();
        }

        let auth_res = match self
            .call_rpc(
                &proc,
                "authenticate",
                json!({ "methodId": "oauth-personal" }),
                15,
            )
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.abort_proc(&proc).await;
                return Err(e);
            }
        };

        if let Some(err) = auth_res.get("error") {
            let msg = err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Authentication required")
                .to_string();
            *self.inner.auth_tier.write().await = None;
            let _ = self.inner.broadcast.send(BridgeEvent::BridgeError {
                session_id: None,
                code: "auth_required".to_string(),
                message: format!("{msg}. Run `agy login` inside Termux and reconnect."),
                recoverable: true,
            });
            self.abort_proc(&proc).await;
            return Err(msg);
        }

        let tier = auth_res
            .pointer("/result/_meta/antigravity/tier/name")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        *self.inner.auth_tier.write().await = tier;
        proc.ready.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn call_rpc(
        &self,
        proc: &Arc<AcpProcess>,
        method: &str,
        params: Value,
        timeout_secs: u64,
    ) -> Result<Value, String> {
        let id = proc.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel::<Value>();
        proc.pending_rpc.lock().await.insert(id, tx);

        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        if let Err(e) = Self::write_json_line(&proc.stdin, &payload).await {
            proc.pending_rpc.lock().await.remove(&id);
            return Err(e);
        }

        match timeout(Duration::from_secs(timeout_secs), rx).await {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(_)) => {
                proc.pending_rpc.lock().await.remove(&id);
                Err(format!("ACP process closed while waiting for `{method}`"))
            }
            Err(_) => {
                proc.pending_rpc.lock().await.remove(&id);
                Err(format!("ACP RPC `{method}` timed out"))
            }
        }
    }

    async fn write_json_line(stdin: &Arc<Mutex<ChildStdin>>, payload: &Value) -> Result<(), String> {
        let mut line = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        line.push('\n');
        let mut guard = stdin.lock().await;
        guard
            .write_all(line.as_bytes())
            .await
            .map_err(|e| format!("Failed writing to ACP stdin: {e}"))?;
        guard
            .flush()
            .await
            .map_err(|e| format!("Failed flushing ACP stdin: {e}"))?;
        Ok(())
    }

    async fn acp_reader_loop(
        inner: Arc<SupervisorInner>,
        proc: Arc<AcpProcess>,
        stdout: tokio::process::ChildStdout,
    ) {
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf).await {
                Ok(0) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf);
                    let trimmed = line.trim();
                    if !trimmed.starts_with('{') {
                        continue;
                    }
                    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                        continue;
                    };
                    Self::dispatch_acp_frame(&inner, &proc, val).await;
                }
                Err(_) => break,
            }
        }

        // Clean recovery on child exit.
        proc.alive.store(false, Ordering::SeqCst);
        {
            let mut slot = inner.proc_slot.write().await;
            if slot.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, &proc)) {
                *slot = None;
            }
        }
        {
            let mut pending = proc.pending_rpc.lock().await;
            for (_, tx) in pending.drain() {
                let _ = tx.send(json!({"error": {"code": -32099, "message": "ACP server exited"}}));
            }
        }
        inner.pending_perms.write().await.clear();
        {
            let mut sessions = inner.sessions.write().await;
            for s in sessions.values_mut() {
                if s.status != SessionStatus::Idle {
                    s.status = SessionStatus::Idle;
                    s.active_turn_id = None;
                    s.pending_permissions.clear();
                }
            }
        }
        let _ = inner.broadcast.send(BridgeEvent::BridgeError {
            session_id: None,
            code: "acp_exited".to_string(),
            message: "Antigravity ACP worker exited; next action will restart it.".to_string(),
            recoverable: true,
        });
    }

    async fn dispatch_acp_frame(inner: &Arc<SupervisorInner>, proc: &Arc<AcpProcess>, val: Value) {
        let method = val.get("method").and_then(Value::as_str);
        if method.is_none() {
            if let Some(id_num) = val.get("id").and_then(Value::as_u64) {
                if let Some(tx) = proc.pending_rpc.lock().await.remove(&id_num) {
                    let _ = tx.send(val);
                }
            }
            return;
        }

        match method.unwrap_or_default() {
            "session/update" => Self::handle_session_update(inner, &val).await,
            "session/request_permission" => Self::handle_permission_request(inner, proc, &val).await,
            _ => {}
        }
    }

    async fn handle_session_update(inner: &Arc<SupervisorInner>, val: &Value) {
        let Some(sid) = val.pointer("/params/sessionId").and_then(Value::as_str) else {
            return;
        };
        let Some(upd) = val.pointer("/params/update") else {
            return;
        };
        let update_type = upd
            .get("sessionUpdate")
            .and_then(Value::as_str)
            .unwrap_or_default();

        if update_type == "config_option_update" {
            if let Some(opts) = upd.get("configOptions") {
                *inner.latest_config_options.write().await = Some(opts.clone());
                if let Some(sess) = inner.sessions.write().await.get_mut(sid) {
                    if let Some(arr) = opts.as_array() {
                        for item in arr {
                            let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
                            let cur = item.get("currentValue").and_then(Value::as_str);
                            if let Some(c) = cur {
                                if id == "model" {
                                    sess.model_id = c.to_string();
                                } else if id == "thought_level" {
                                    sess.thought_level = c.to_string();
                                } else if id == "mode" {
                                    sess.execution_mode = ExecutionMode::from_acp_mode_id(
                                        c,
                                        sess.execution_mode,
                                        sess.bridge_managed_auto,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            return;
        }

        let mut emit_evs: Vec<BridgeEvent> = Vec::new();
        {
            let mut guard = inner.sessions.write().await;
            let Some(sess) = guard.get_mut(sid) else {
                return;
            };
            let turn_id = sess
                .active_turn_id
                .clone()
                .unwrap_or_else(|| "turn-live".to_string());

            match update_type {
                "user_message_chunk" => {
                    let text = upd
                        .pointer("/content/text")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if !text.is_empty() {
                        let ev = BridgeEvent::UserHistory {
                            session_id: sid.to_string(),
                            turn_id,
                            text: text.to_string(),
                        };
                        sess.push_turn_event(ev.clone());
                        emit_evs.push(ev);
                    }
                }
                "agent_message_chunk" => {
                    let text = upd
                        .pointer("/content/text")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if !text.is_empty() {
                        let ev = BridgeEvent::StepDelta {
                            session_id: sid.to_string(),
                            turn_id,
                            text_delta: Some(text.to_string()),
                            thought_delta: None,
                        };
                        sess.push_turn_event(ev.clone());
                        emit_evs.push(ev);
                    }
                }
                "agent_thought_chunk" => {
                    let thought = upd
                        .pointer("/content/text")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if !thought.is_empty() {
                        let ev = BridgeEvent::StepDelta {
                            session_id: sid.to_string(),
                            turn_id,
                            text_delta: None,
                            thought_delta: Some(thought.to_string()),
                        };
                        sess.push_turn_event(ev.clone());
                        emit_evs.push(ev);
                    }
                }
                "tool_call" | "tool_call_update" => {
                    let tool_call_id = upd
                        .get("toolCallId")
                        .and_then(Value::as_str)
                        .unwrap_or("call")
                        .to_string();
                    let name = upd
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("tool")
                        .to_string();
                    let title = upd
                        .get("title")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&name)
                        .to_string();
                    let kind = upd
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("other")
                        .to_string();
                    let status = upd
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("in_progress")
                        .to_string();
                    let raw_in_val = upd.get("rawInput").or_else(|| upd.get("args"));
                    let raw_input = raw_in_val
                        .map(|v| serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string()));
                    let content = extract_tool_content_text(upd.get("content"));
                    let raw_output = upd.get("rawOutput").map(|v| {
                        v.get("output")
                            .and_then(Value::as_str)
                            .map(ToString::to_string)
                            .unwrap_or_else(|| {
                                serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
                            })
                    });

                    let is_terminal_tool = matches!(
                        status.to_ascii_lowercase().as_str(),
                        "completed" | "done" | "failed" | "error"
                    );
                    let duration_ms = if is_terminal_tool {
                        sess.tool_started_ms
                            .remove(&tool_call_id)
                            .map(|st| now_ms().saturating_sub(st))
                    } else {
                        sess.tool_started_ms
                            .entry(tool_call_id.clone())
                            .or_insert_with(now_ms);
                        None
                    };

                    if name == "update_steps" || title == "update_steps" {
                        if let Some(steps_arr) = raw_in_val.and_then(|v| v.get("steps")).and_then(Value::as_array) {
                            let parsed_steps: Vec<ChecklistStepDto> = steps_arr
                                .iter()
                                .filter_map(|s| {
                                    let stitle = s.get("title").and_then(Value::as_str)?.trim();
                                    if stitle.is_empty() {
                                        return None;
                                    }
                                    let sstatus = s
                                        .get("status")
                                        .and_then(Value::as_str)
                                        .unwrap_or("pending")
                                        .to_string();
                                    Some(ChecklistStepDto {
                                        title: stitle.to_string(),
                                        status: sstatus,
                                    })
                                })
                                .collect();
                            if !parsed_steps.is_empty() {
                                let sev = BridgeEvent::StepsUpdate {
                                    session_id: sid.to_string(),
                                    turn_id: turn_id.clone(),
                                    steps: parsed_steps,
                                };
                                sess.push_turn_event(sev.clone());
                                emit_evs.push(sev);
                            }
                        }
                    }

                    let ev = BridgeEvent::StepTool {
                        session_id: sid.to_string(),
                        turn_id,
                        tool_call_id,
                        title,
                        kind,
                        status,
                        raw_input,
                        content,
                        raw_output,
                        duration_ms,
                    };
                    sess.push_turn_event(ev.clone());
                    emit_evs.push(ev);
                }
                "available_commands_update" => {
                    if let Some(arr) = upd.get("availableCommands").and_then(Value::as_array) {
                        sess.commands = arr
                            .iter()
                            .filter_map(|c| {
                                let name = c.get("name").and_then(Value::as_str)?.to_string();
                                let description = c
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string();
                                Some(SlashCommandDto { name, description })
                            })
                            .collect();
                        emit_evs.push(BridgeEvent::SessionCommands {
                            session_id: sid.to_string(),
                            commands: sess.commands.clone(),
                        });
                    }
                }
                "session_info_update" => {
                    if let Some(title) = upd.get("title").and_then(Value::as_str) {
                        let t = title.trim();
                        if !t.is_empty() {
                            sess.title = t.to_string();
                        }
                    }
                }
                "usage_update" => {
                    let used = upd.get("used").and_then(Value::as_u64).unwrap_or(0);
                    let size = upd
                        .get("size")
                        .and_then(Value::as_u64)
                        .unwrap_or(sess.context_limit);
                    sess.used_tokens = used;
                    sess.context_limit = size;
                    let ev = BridgeEvent::UsageUpdate {
                        session_id: sid.to_string(),
                        used_tokens: used,
                        context_limit: size,
                    };
                    sess.push_turn_event(ev.clone());
                    emit_evs.push(ev);
                }
                "current_mode_update" => {
                    if let Some(mode_id) = upd.get("currentModeId").and_then(Value::as_str) {
                        sess.execution_mode = ExecutionMode::from_acp_mode_id(
                            mode_id,
                            sess.execution_mode,
                            sess.bridge_managed_auto,
                        );
                    }
                }
                _ => {}
            }
        }

        for ev in emit_evs {
            let _ = inner.broadcast.send(ev);
        }
    }

    async fn handle_permission_request(
        inner: &Arc<SupervisorInner>,
        proc: &Arc<AcpProcess>,
        val: &Value,
    ) {
        let Some(rpc_id) = val.get("id").cloned() else {
            return;
        };
        let Some(params) = val.get("params") else {
            return;
        };
        let Some(sid) = params.get("sessionId").and_then(Value::as_str) else {
            return;
        };

        let options: Vec<PermissionOptionDto> = params
            .get("options")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|o| {
                        Some(PermissionOptionDto {
                            option_id: o.get("optionId").and_then(Value::as_str)?.to_string(),
                            name: o
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("Option")
                                .to_string(),
                            kind: o
                                .get("kind")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let tool_call = params.get("toolCall");
        let tool_name = tool_call
            .and_then(|t| t.get("name").or_else(|| t.get("toolName")))
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let tool_kind = tool_call
            .and_then(|t| t.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("other")
            .to_string();
        let title = tool_call
            .and_then(|t| t.get("title"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| tool_name.clone())
            .unwrap_or_else(|| "Permission Requested".to_string());
        let raw_input_val = tool_call.and_then(|t| t.get("rawInput").or_else(|| t.get("args")));
        let command = tool_call
            .and_then(|t| {
                t.pointer("/args/CommandLine")
                    .or_else(|| t.pointer("/rawInput/CommandLine"))
                    .or_else(|| t.pointer("/rawInput/command"))
                    .or_else(|| t.pointer("/args/command"))
                    .or_else(|| t.pointer("/rawInput/cmd"))
                    .or_else(|| t.pointer("/args/cmd"))
            })
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let description = raw_input_val
            .map(|v| serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string()))
            .unwrap_or_default();

        // In Turbo mode (always) or bridge-managed Auto mode (safe ops), auto-approve per session.
        let (exec_mode, bridge_managed_auto, session_cwd) = {
            let guard = inner.sessions.read().await;
            guard
                .get(sid)
                .map(|s| (s.execution_mode, s.bridge_managed_auto, s.cwd.clone()))
                .unwrap_or((ExecutionMode::RequestReview, false, String::new()))
        };
        let auto_approve = match exec_mode {
            ExecutionMode::Turbo => true,
            ExecutionMode::Auto if bridge_managed_auto => is_safe_auto_permission(
                &tool_kind,
                tool_name.as_deref(),
                &title,
                command.as_deref(),
                raw_input_val,
                Some(session_cwd.as_str()).filter(|s| !s.is_empty()),
            ),
            _ => false,
        };
        if auto_approve {
            let allow_opt = pick_allow_option(&options);
            let reply = json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "result": { "outcome": { "outcome": "selected", "optionId": allow_opt } }
            });
            let _ = Self::write_json_line(&proc.stdin, &reply).await;
            return;
        }

        let request_id = Uuid::new_v4().to_string();
        let perm = PendingPermission {
            request_id: request_id.clone(),
            session_id: sid.to_string(),
            title,
            description,
            tool_name,
            command,
            options,
        };

        inner.pending_perms.write().await.insert(
            request_id.clone(),
            StoredPermission {
                rpc_id,
                tool_kind,
                raw_input: raw_input_val.cloned(),
                info: perm.clone(),
            },
        );

        {
            let mut guard = inner.sessions.write().await;
            if let Some(sess) = guard.get_mut(sid) {
                sess.status = SessionStatus::WaitingPermission;
                sess.pending_permissions.insert(request_id, perm.clone());
            }
        }
        let _ = inner.broadcast.send(BridgeEvent::PermissionRequest(perm));
    }

    pub async fn new_session(
        &self,
        client_req_id: Option<String>,
        cwd: String,
        model: Option<String>,
        thought_level: Option<String>,
        execution_mode: Option<ExecutionMode>,
    ) -> Result<BridgeEvent, String> {
        self.ensure_ready().await?;
        let proc = self
            .current_alive_proc()
            .await
            .ok_or_else(|| "ACP process unavailable".to_string())?;

        let resolved_cwd = if cwd.trim().is_empty() {
            std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string())
        } else {
            cwd
        };

        let res = self
            .call_rpc(
                &proc,
                "session/new",
                json!({ "cwd": resolved_cwd, "mcpServers": [] }),
                20,
            )
            .await?;
        if let Some(err) = res.pointer("/error/message").and_then(Value::as_str) {
            return Err(err.to_string());
        }
        let sid = res
            .pointer("/result/sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| "session/new missing sessionId".to_string())?
            .to_string();

        if let Some(opts) = res.pointer("/result/configOptions") {
            *self.inner.latest_config_options.write().await = Some(opts.clone());
        }

        let mut sess = LiveSession::new(sid.clone(), resolved_cwd.clone());
        sess.available_modes = extract_available_modes(&res);
        if let Some(m) = res
            .pointer("/result/models/currentModelId")
            .and_then(Value::as_str)
        {
            sess.model_id = m.to_string();
        }
        if let Some(mode) = execution_mode {
            sess.execution_mode = mode;
        }
        if let Some(ref m) = model {
            sess.model_id = m.clone();
        }
        if let Some(ref tl) = thought_level {
            sess.thought_level = tl.clone();
        }

        self.inner.sessions.write().await.insert(sid.clone(), sess);

        if execution_mode.is_some() || model.is_some() || thought_level.is_some() {
            let _ = self
                .set_config(&sid, model, thought_level, execution_mode)
                .await;
        }

        let ready = {
            let guard = self.inner.sessions.read().await;
            let s = guard
                .get(&sid)
                .ok_or_else(|| "Newly created session missing".to_string())?;
            BridgeEvent::SessionReady {
                session_id: sid.clone(),
                client_req_id,
                cwd: s.cwd.clone(),
                model_id: s.model_id.clone(),
                thought_level: s.thought_level.clone(),
                execution_mode: s.execution_mode,
                status: s.status,
                commands: s.commands.clone(),
            }
        };
        Ok(ready)
    }

    /// Re-attach cleanly when already live in memory (NEVER call ACP session/load mid-turn).
    pub async fn attach_or_load_session(
        &self,
        session_id: &str,
        cwd: Option<&str>,
    ) -> Result<Vec<BridgeEvent>, String> {
        if let Some(sess) = self.inner.sessions.read().await.get(session_id).cloned() {
            let perms = sess.pending_permissions.values().cloned().collect();
            return Ok(vec![
                BridgeEvent::SessionReady {
                    session_id: sess.session_id.clone(),
                    client_req_id: None,
                    cwd: sess.cwd.clone(),
                    model_id: sess.model_id.clone(),
                    thought_level: sess.thought_level.clone(),
                    execution_mode: sess.execution_mode,
                    status: sess.status,
                    commands: sess.commands.clone(),
                },
                BridgeEvent::SessionReplay {
                    session_id: sess.session_id.clone(),
                    events: sess.buffered_events(),
                    pending_permissions: perms,
                },
            ]);
        }

        self.ensure_ready().await?;
        let proc = self
            .current_alive_proc()
            .await
            .ok_or_else(|| "ACP process unavailable".to_string())?;
        let resolved_cwd = cwd
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()));

        let mut sess = LiveSession::new(session_id.to_string(), resolved_cwd.clone());
        sess.status = SessionStatus::Idle;
        self.inner
            .sessions
            .write()
            .await
            .insert(session_id.to_string(), sess);

        let res = match self
            .call_rpc(
                &proc,
                "session/load",
                json!({
                    "sessionId": session_id,
                    "cwd": resolved_cwd,
                    "mcpServers": []
                }),
                20,
            )
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.inner.sessions.write().await.remove(session_id);
                return Err(e);
            }
        };
        if let Some(err) = res.pointer("/error/message").and_then(Value::as_str) {
            self.inner.sessions.write().await.remove(session_id);
            return Err(err.to_string());
        }

        // Capture any historical session/update chunks streamed while session/load executed.
        let loaded_modes = extract_available_modes(&res);
        let (ready, replay) = {
            let mut guard = self.inner.sessions.write().await;
            let sess = guard
                .get_mut(session_id)
                .ok_or_else(|| "Loaded session disappeared".to_string())?;
            if !loaded_modes.is_empty() {
                sess.available_modes = loaded_modes;
            }
            let mut events = sess.buffered_events();
            let has_done = events
                .iter()
                .any(|e| matches!(e, BridgeEvent::TurnDone { .. }));
            if !events.is_empty() && sess.active_turn_id.is_none() && !has_done {
                let hist_done = BridgeEvent::TurnDone {
                    session_id: sess.session_id.clone(),
                    turn_id: "turn-live".to_string(),
                    stop_reason: "history_loaded".to_string(),
                    input_tokens: None,
                    output_tokens: None,
                    elapsed_ms: None,
                };
                sess.push_turn_event(hist_done.clone());
                events.push(hist_done);
            }
            if sess.pending_permissions.is_empty() && sess.active_turn_id.is_none() {
                sess.status = SessionStatus::Idle;
            }
            let ready = BridgeEvent::SessionReady {
                session_id: sess.session_id.clone(),
                client_req_id: None,
                cwd: sess.cwd.clone(),
                model_id: sess.model_id.clone(),
                thought_level: sess.thought_level.clone(),
                execution_mode: sess.execution_mode,
                status: sess.status,
                commands: sess.commands.clone(),
            };
            let replay = BridgeEvent::SessionReplay {
                session_id: sess.session_id.clone(),
                events,
                pending_permissions: sess.pending_permissions.values().cloned().collect(),
            };
            (ready, replay)
        };
        Ok(vec![ready, replay])
    }

    pub async fn fork_session(&self, session_id: &str, cwd: &str) -> Result<BridgeEvent, String> {
        self.ensure_ready().await?;
        let proc = self
            .current_alive_proc()
            .await
            .ok_or_else(|| "ACP process unavailable".to_string())?;
        let res = self
            .call_rpc(
                &proc,
                "session/fork",
                json!({ "sessionId": session_id, "cwd": cwd }),
                20,
            )
            .await?;
        if let Some(err) = res.pointer("/error/message").and_then(Value::as_str) {
            return Err(err.to_string());
        }
        let new_sid = res
            .pointer("/result/sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| "session/fork missing sessionId".to_string())?
            .to_string();
        let sess = LiveSession::new(new_sid.clone(), cwd.to_string());
        let ready = BridgeEvent::SessionReady {
            session_id: new_sid.clone(),
            client_req_id: None,
            cwd: sess.cwd.clone(),
            model_id: sess.model_id.clone(),
            thought_level: sess.thought_level.clone(),
            execution_mode: sess.execution_mode,
            status: sess.status,
            commands: sess.commands.clone(),
        };
        self.inner.sessions.write().await.insert(new_sid, sess);
        Ok(ready)
    }

    pub async fn send_prompt(
        &self,
        session_id: String,
        text: String,
        images: Vec<PromptImage>,
    ) -> Result<(), String> {
        self.ensure_ready().await?;
        let proc = self
            .current_alive_proc()
            .await
            .ok_or_else(|| "ACP process unavailable".to_string())?;

        let turn_id = Uuid::new_v4().to_string();
        {
            let mut guard = self.inner.sessions.write().await;
            let Some(sess) = guard.get_mut(&session_id) else {
                return Err(format!("Unknown session `{session_id}`"));
            };
            if sess.active_turn_id.is_some() {
                return Err("A turn is already active on this session".to_string());
            }
            sess.status = SessionStatus::Running;
            sess.active_turn_id = Some(turn_id.clone());
            sess.turn_started_ms = Some(now_ms());
            sess.tool_started_ms.clear();
        }

        let mut prompt_blocks = vec![json!({ "type": "text", "text": text })];
        for img in images {
            prompt_blocks.push(json!({
                "type": "image",
                "data": img.base64,
                "mimeType": img.mime_type
            }));
        }

        let inner = Arc::clone(&self.inner);
        let sup = self.clone();
        tokio::spawn(async move {
            let res = sup
                .call_rpc(
                    &proc,
                    "session/prompt",
                    json!({
                        "sessionId": session_id,
                        "prompt": prompt_blocks
                    }),
                    3600,
                )
                .await;

            match res {
                Ok(val) => {
                    if let Some(err_msg) = val.pointer("/error/message").and_then(Value::as_str) {
                        {
                            let mut guard = inner.sessions.write().await;
                            if let Some(s) = guard.get_mut(&session_id) {
                                s.status = SessionStatus::Idle;
                                s.active_turn_id = None;
                                s.turn_started_ms = None;
                                s.tool_started_ms.clear();
                            }
                        }
                        let _ = inner.broadcast.send(BridgeEvent::BridgeError {
                            session_id: Some(session_id),
                            code: "prompt_failed".to_string(),
                            message: err_msg.to_string(),
                            recoverable: true,
                        });
                        return;
                    }
                    let stop_reason = val
                        .pointer("/result/stopReason")
                        .and_then(Value::as_str)
                        .unwrap_or("end_turn")
                        .to_string();
                    let in_tok = val.pointer("/result/usage/inputTokens").and_then(Value::as_u64);
                    let out_tok = val.pointer("/result/usage/outputTokens").and_then(Value::as_u64);

                    let done_ev = {
                        let mut guard = inner.sessions.write().await;
                        let elapsed_ms = guard
                            .get_mut(&session_id)
                            .and_then(|s| s.turn_started_ms.take())
                            .map(|started| now_ms().saturating_sub(started));
                        let ev = BridgeEvent::TurnDone {
                            session_id: session_id.clone(),
                            turn_id,
                            stop_reason,
                            input_tokens: in_tok,
                            output_tokens: out_tok,
                            elapsed_ms,
                        };
                        if let Some(s) = guard.get_mut(&session_id) {
                            s.status = if s.pending_permissions.is_empty() {
                                SessionStatus::Idle
                            } else {
                                SessionStatus::WaitingPermission
                            };
                            s.active_turn_id = None;
                            s.tool_started_ms.clear();
                            s.push_turn_event(ev.clone());
                        }
                        ev
                    };
                    let _ = inner.broadcast.send(done_ev);
                }
                Err(err) => {
                    {
                        let mut guard = inner.sessions.write().await;
                        if let Some(s) = guard.get_mut(&session_id) {
                            s.status = SessionStatus::Idle;
                            s.active_turn_id = None;
                            s.turn_started_ms = None;
                            s.tool_started_ms.clear();
                        }
                    }
                    let _ = inner.broadcast.send(BridgeEvent::BridgeError {
                        session_id: Some(session_id),
                        code: "prompt_error".to_string(),
                        message: err,
                        recoverable: true,
                    });
                }
            }
        });

        Ok(())
    }

    pub async fn cancel_turn(&self, session_id: &str) -> Result<(), String> {
        let Some(proc) = self.current_alive_proc().await else {
            return Err("ACP process is not running".to_string());
        };
        let payload = json!({
            "jsonrpc": "2.0",
            "method": "session/cancel",
            "params": { "sessionId": session_id }
        });
        Self::write_json_line(&proc.stdin, &payload).await
    }

    pub async fn set_config(
        &self,
        session_id: &str,
        model_family: Option<String>,
        thought_level: Option<String>,
        execution_mode: Option<ExecutionMode>,
    ) -> Result<(), String> {
        self.ensure_ready().await?;
        let proc = self
            .current_alive_proc()
            .await
            .ok_or_else(|| "ACP process unavailable".to_string())?;

        if let Some(mode) = execution_mode {
            self.apply_execution_mode(&proc, session_id, mode).await?;
        }

        if let Some(ref model) = model_family {
            let res = self
                .call_rpc(
                    &proc,
                    "session/set_config_option",
                    json!({ "sessionId": session_id, "configId": "model", "value": model }),
                    10,
                )
                .await?;
            if let Some(err_msg) = res.pointer("/error/message").and_then(Value::as_str) {
                return Err(err_msg.to_string());
            }
            let mut guard = self.inner.sessions.write().await;
            if let Some(s) = guard.get_mut(session_id) {
                s.model_id = model.clone();
            }
        }

        if let Some(ref effort) = thought_level {
            let effective_model = {
                if let Some(ref mf) = model_family {
                    mf.clone()
                } else {
                    self.inner
                        .sessions
                        .read()
                        .await
                        .get(session_id)
                        .map(|s| s.model_id.clone())
                        .unwrap_or_default()
                }
            };
            let effort_unsupported = model_disallows_thought_level(&effective_model);
            if !effort_unsupported && !effort.trim().is_empty() {
                let res = self
                    .call_rpc(
                        &proc,
                        "session/set_config_option",
                        json!({ "sessionId": session_id, "configId": "thought_level", "value": effort }),
                        10,
                    )
                    .await?;
                if let Some(err_msg) = res.pointer("/error/message").and_then(Value::as_str) {
                    return Err(err_msg.to_string());
                }
            }
            let mut guard = self.inner.sessions.write().await;
            if let Some(s) = guard.get_mut(session_id) {
                s.thought_level = if effort_unsupported {
                    String::new()
                } else {
                    effort.clone()
                };
            }
        }

        Ok(())
    }

    pub async fn reply_permission(
        &self,
        session_id: &str,
        request_id: &str,
        option_id: &str,
    ) -> Result<(), String> {
        let proc = self
            .current_alive_proc()
            .await
            .ok_or_else(|| "ACP process is not running".to_string())?;
        let stored = {
            let mut perms = self.inner.pending_perms.write().await;
            let owner = perms
                .get(request_id)
                .map(|p| p.info.session_id.clone())
                .ok_or_else(|| format!("Unknown or already answered permission `{request_id}`"))?;
            if owner != session_id {
                return Err(format!(
                    "Permission `{request_id}` belongs to session `{owner}`, not `{session_id}`"
                ));
            }
            perms
                .remove(request_id)
                .ok_or_else(|| format!("Unknown or already answered permission `{request_id}`"))?
        };

        let reply = if option_id == "cancelled" {
            json!({
                "jsonrpc": "2.0",
                "id": stored.rpc_id,
                "result": { "outcome": { "outcome": "cancelled" } }
            })
        } else {
            json!({
                "jsonrpc": "2.0",
                "id": stored.rpc_id,
                "result": { "outcome": { "outcome": "selected", "optionId": option_id } }
            })
        };
        if let Err(err) = Self::write_json_line(&proc.stdin, &reply).await {
            self.inner
                .pending_perms
                .write()
                .await
                .insert(request_id.to_string(), stored);
            return Err(err);
        }

        {
            let mut guard = self.inner.sessions.write().await;
            if let Some(s) = guard.get_mut(session_id) {
                s.pending_permissions.remove(request_id);
                if s.pending_permissions.is_empty() {
                    s.status = if s.active_turn_id.is_some() {
                        SessionStatus::Running
                    } else {
                        SessionStatus::Idle
                    };
                }
            }
        }
        Ok(())
    }

    pub async fn list_sessions(&self, cwd: Option<&str>) -> Result<Vec<SessionListEntry>, String> {
        let mut live_map: HashMap<String, SessionListEntry> = HashMap::new();
        {
            let guard = self.inner.sessions.read().await;
            for s in guard.values() {
                live_map.insert(
                    s.session_id.clone(),
                    SessionListEntry {
                        session_id: s.session_id.clone(),
                        cwd: s.cwd.clone(),
                        title: s.title.clone(),
                        updated_at: None,
                        status: s.status,
                        pending_permission_count: s.pending_permissions.len(),
                    },
                );
            }
        }

        if self.ensure_ready().await.is_ok() {
            if let Some(proc) = self.current_alive_proc().await {
                let mut params = json!({});
                if let Some(dir) = cwd.map(str::trim).filter(|s| !s.is_empty()) {
                    params = json!({ "cwd": dir });
                }
                if let Ok(res) = self.call_rpc(&proc, "session/list", params, 10).await {
                    if let Some(arr) = res.pointer("/result/sessions").and_then(Value::as_array) {
                        for item in arr {
                            let Some(sid) = item.get("sessionId").and_then(Value::as_str) else {
                                continue;
                            };
                            let entry = live_map.entry(sid.to_string()).or_insert_with(|| {
                                SessionListEntry {
                                    session_id: sid.to_string(),
                                    cwd: item
                                        .get("cwd")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string(),
                                    title: item
                                        .get("title")
                                        .and_then(Value::as_str)
                                        .unwrap_or("Conversation")
                                        .to_string(),
                                    updated_at: item
                                        .get("updatedAt")
                                        .and_then(Value::as_str)
                                        .map(ToString::to_string),
                                    status: SessionStatus::Idle,
                                    pending_permission_count: 0,
                                }
                            });
                            if entry.updated_at.is_none() {
                                entry.updated_at = item
                                    .get("updatedAt")
                                    .and_then(Value::as_str)
                                    .map(ToString::to_string);
                            }
                        }
                    }
                }
            }
        }

        let mut list: Vec<SessionListEntry> = live_map.into_values().collect();
        list.sort_by(|a, b| {
            b.pending_permission_count
                .cmp(&a.pending_permission_count)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        Ok(list)
    }

    pub async fn status_snapshot(&self) -> StatusSnapshot {
        let active_sessions: Vec<StatusSessionSummary> = self
            .inner
            .sessions
            .read()
            .await
            .values()
            .map(|s| StatusSessionSummary {
                session_id: s.session_id.clone(),
                cwd: s.cwd.clone(),
                title: s.title.clone(),
                status: s.status,
                pending_permission_count: s.pending_permissions.len(),
                model_id: s.model_id.clone(),
                execution_mode: s.execution_mode,
            })
            .collect();

        let auth_tier = self.inner.auth_tier.read().await.clone();
        let account = collect_local_account_snapshot(auth_tier.as_deref());
        if account.authenticated
            && cache_needs_refresh(account.account_email.as_deref())
            && !self.inner.profile_refresh_inflight.swap(true, Ordering::SeqCst)
        {
            let inner = self.inner.clone();
            tokio::spawn(async move {
                let _ = refresh_profile_cache().await;
                inner
                    .profile_refresh_inflight
                    .store(false, Ordering::SeqCst);
            });
        }

        StatusSnapshot {
            agy_version: self.inner.cached_agy_version.read().await.clone(),
            bridge_version: env!("CARGO_PKG_VERSION").to_string(),
            auth_tier,
            acp_ready: self.current_alive_proc().await.is_some(),
            home_dir: std::env::var("HOME").unwrap_or_else(|_| "/data/data/com.termux/files/home".into()),
            active_sessions,
            account,
        }
    }

    pub async fn refresh_account_snapshot(&self) -> StatusSnapshot {
        let _ = refresh_profile_cache().await;
        self.status_snapshot().await
    }

    pub async fn logout_account(&self) -> Result<StatusSnapshot, String> {
        self.inner.login_mgr.cancel().await;
        let _ = self.run_agy_short(&["logout"], 15).await?;
        clear_profile_cache(&default_profile_cache_path());
        *self.inner.auth_tier.write().await = None;
        if let Some(proc) = self.inner.proc_slot.read().await.clone() {
            self.abort_proc(&proc).await;
        }
        Ok(self.status_snapshot().await)
    }

    pub async fn start_account_login(&self) -> Result<String, String> {
        self.inner.login_mgr.start_no_browser(&self.inner.agy_bin).await
    }

    pub async fn complete_account_login(&self, code: &str) -> Result<StatusSnapshot, String> {
        self.inner.login_mgr.complete_no_browser(code).await?;
        if let Some(proc) = self.inner.proc_slot.read().await.clone() {
            self.abort_proc(&proc).await;
        }
        let _ = refresh_profile_cache().await;
        Ok(self.status_snapshot().await)
    }

    pub async fn models_snapshot(&self) -> ModelsCatalog {
        let cfg = self.inner.latest_config_options.read().await.clone();
        let raw = self.inner.cached_models_raw.read().await.clone();
        build_catalog_from_acp_or_cli(cfg.as_ref(), raw.as_deref())
    }

    pub async fn usage_snapshot(&self) -> CombinedUsageSnapshot {
        let quota = match self.run_agy_short(&["usage", "--json"], 15).await {
            Ok(raw) => parse_usage_output(&raw, now_ms()),
            Err(err) => QuotaSnapshot {
                fetched_at_ms: now_ms(),
                description: String::new(),
                groups: Vec::new(),
                raw_text: err,
            },
        };
        let analytics = tokio::task::spawn_blocking(|| compute_local_token_analytics(&discover_gemini_dirs()))
            .await
            .unwrap_or(TokenAnalyticsSnapshot {
                last_24h_input: 0,
                last_24h_output: 0,
                last_24h_cache_read: 0,
                all_time_input: 0,
                all_time_output: 0,
                all_time_cache_read: 0,
                by_model: Vec::new(),
            });
        CombinedUsageSnapshot { quota, analytics }
    }

    async fn try_upstream_set_mode(
        &self,
        proc: &Arc<AcpProcess>,
        session_id: &str,
        mode_id: &str,
    ) -> Result<Result<(), String>, String> {
        let res = self
            .call_rpc(
                proc,
                "session/set_mode",
                json!({ "sessionId": session_id, "modeId": mode_id }),
                10,
            )
            .await?;
        if let Some(err_msg) = res.pointer("/error/message").and_then(Value::as_str) {
            return Ok(Err(err_msg.to_string()));
        }
        Ok(Ok(()))
    }

    async fn apply_execution_mode(
        &self,
        proc: &Arc<AcpProcess>,
        session_id: &str,
        mode: ExecutionMode,
    ) -> Result<(), String> {
        let avail_modes = {
            let guard = self.inner.sessions.read().await;
            guard
                .get(session_id)
                .map(|s| s.available_modes.clone())
                .unwrap_or_default()
        };

        let bridge_managed = match mode {
            ExecutionMode::RequestReview | ExecutionMode::AcceptEdits | ExecutionMode::Plan => {
                if let Err(err_msg) = self
                    .try_upstream_set_mode(proc, session_id, mode.to_acp_mode_id())
                    .await?
                {
                    return Err(err_msg);
                }
                false
            }
            ExecutionMode::Turbo => {
                // Keep upstream ACP in `default` (supported everywhere, including Termux)
                // while bridge handles instant per-session approval in handle_permission_request.
                let _ = self.try_upstream_set_mode(proc, session_id, "default").await?;
                true
            }
            ExecutionMode::Auto => {
                let mut managed = true;
                if avail_modes.is_empty() || avail_modes.contains("auto") {
                    if self
                        .try_upstream_set_mode(proc, session_id, "auto")
                        .await?
                        .is_ok()
                    {
                        managed = false;
                    }
                }
                if managed {
                    let tried_accept = (avail_modes.is_empty()
                        || avail_modes.contains("accept-edits"))
                        && self
                            .try_upstream_set_mode(proc, session_id, "accept-edits")
                            .await?
                            .is_ok();
                    if !tried_accept {
                        let _ = self.try_upstream_set_mode(proc, session_id, "default").await?;
                    }
                }
                managed
            }
        };

        {
            let mut guard = self.inner.sessions.write().await;
            if let Some(s) = guard.get_mut(session_id) {
                s.execution_mode = mode;
                s.bridge_managed_auto = bridge_managed;
            }
        }

        if mode == ExecutionMode::Turbo || (mode == ExecutionMode::Auto && bridge_managed) {
            self.auto_approve_matching_pending(proc, session_id, mode)
                .await;
        }
        Ok(())
    }

    async fn auto_approve_matching_pending(
        &self,
        proc: &Arc<AcpProcess>,
        session_id: &str,
        mode: ExecutionMode,
    ) {
        let session_cwd = {
            let guard = self.inner.sessions.read().await;
            guard.get(session_id).map(|s| s.cwd.clone())
        };
        let candidates: Vec<(String, StoredPermission)> = {
            let perms = self.inner.pending_perms.read().await;
            perms
                .iter()
                .filter(|(_, sp)| {
                    sp.info.session_id == session_id
                        && (mode == ExecutionMode::Turbo
                            || is_safe_auto_permission(
                                &sp.tool_kind,
                                sp.info.tool_name.as_deref(),
                                &sp.info.title,
                                sp.info.command.as_deref(),
                                sp.raw_input.as_ref(),
                                session_cwd.as_deref(),
                            ))
                })
                .map(|(k, v)| {
                    (
                        k.clone(),
                        StoredPermission {
                            rpc_id: v.rpc_id.clone(),
                            tool_kind: v.tool_kind.clone(),
                            raw_input: v.raw_input.clone(),
                            info: v.info.clone(),
                        },
                    )
                })
                .collect()
        };

        for (req_id, stored) in candidates {
            let allow_opt = pick_allow_option(&stored.info.options);
            let reply = json!({
                "jsonrpc": "2.0",
                "id": stored.rpc_id,
                "result": { "outcome": { "outcome": "selected", "optionId": allow_opt } }
            });
            if Self::write_json_line(&proc.stdin, &reply).await.is_ok() {
                self.inner.pending_perms.write().await.remove(&req_id);
                let mut guard = self.inner.sessions.write().await;
                if let Some(s) = guard.get_mut(session_id) {
                    s.pending_permissions.remove(&req_id);
                    if s.pending_permissions.is_empty() {
                        s.status = if s.active_turn_id.is_some() {
                            SessionStatus::Running
                        } else {
                            SessionStatus::Idle
                        };
                    }
                }
            }
        }
    }

    pub async fn shutdown(&self) {
        if let Some(proc) = self.inner.proc_slot.write().await.take() {
            proc.alive.store(false, Ordering::SeqCst);
            let mut child = proc.child.lock().await;
            let _ = child.kill().await;
        }
    }
}

fn extract_available_modes(res: &Value) -> HashSet<String> {
    res.pointer("/result/modes/availableModes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("id").and_then(Value::as_str).map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn pick_allow_option(options: &[PermissionOptionDto]) -> String {
    options
        .iter()
        .find(|o| o.kind.starts_with("allow") || o.option_id == "allow")
        .or_else(|| options.iter().find(|o| !o.kind.starts_with("reject")))
        .map(|o| o.option_id.clone())
        .unwrap_or_else(|| "allow".to_string())
}

fn model_disallows_thought_level(model_id: &str) -> bool {
    let lc = model_id.trim().to_ascii_lowercase();
    lc.contains("orchestrator")
}

fn contains_sensitive_path_reference(text: &str) -> bool {
    let lc = text.to_ascii_lowercase().replace('\\', "/");
    const SENSITIVE_MARKERS: &[&str] = &[
        ".termux-agy",
        ".termux/",
        "termux.properties",
        ".gemini/",
        "/.gemini",
        "antigravity-oauth",
        ".ssh/",
        "/.ssh",
        ".gnupg",
        ".bashrc",
        ".bash_profile",
        ".profile",
        ".zshrc",
        ".zshenv",
        ".gitconfig",
        "/etc/passwd",
        "/etc/shadow",
        "/data/data/com.termux/files/usr",
    ];
    SENSITIVE_MARKERS.iter().any(|m| lc.contains(m))
}

fn extract_target_paths(raw_input: Option<&Value>, title: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(val) = raw_input {
        for key in [
            "TargetFile",
            "target_file",
            "AbsolutePath",
            "file_path",
            "filePath",
            "path",
            "destination",
            "dest",
            "target",
        ] {
            if let Some(s) = val.get(key).and_then(Value::as_str) {
                let t = s.trim();
                if !t.is_empty() {
                    out.push(t.to_string());
                }
            }
        }
    }
    if out.is_empty() {
        for tok in title.split_whitespace() {
            if tok.contains('/') || tok.contains('.') {
                out.push(tok.trim_matches(|c| matches!(c, '"' | '\'' | ',' | ';')).to_string());
            }
        }
    }
    out
}

fn is_path_within_workspace(raw_path: &str, session_cwd: Option<&str>) -> bool {
    if raw_path.is_empty() || contains_sensitive_path_reference(raw_path) {
        return false;
    }
    let p = Path::new(raw_path);
    if p.components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return false;
    }
    if p.is_absolute() {
        let Some(cwd) = session_cwd.map(str::trim).filter(|s| !s.is_empty()) else {
            return false;
        };
        let cwd_path = Path::new(cwd);
        if p.starts_with(cwd_path) {
            return true;
        }
        if let (Ok(cp), Ok(ccwd)) = (std::fs::canonicalize(p), std::fs::canonicalize(cwd_path)) {
            return cp.starts_with(ccwd);
        }
        if let Some(parent) = p.parent() {
            if let (Ok(cpar), Ok(ccwd)) = (std::fs::canonicalize(parent), std::fs::canonicalize(cwd_path)) {
                return cpar.starts_with(ccwd);
            }
        }
        return false;
    }
    true
}

fn is_safe_auto_permission(
    kind: &str,
    tool_name: Option<&str>,
    title: &str,
    command: Option<&str>,
    raw_input: Option<&Value>,
    session_cwd: Option<&str>,
) -> bool {
    let kind_lc = kind.trim().to_ascii_lowercase();
    let tool_lc = tool_name.unwrap_or_default().trim().to_ascii_lowercase();

    if kind_lc == "delete"
        || tool_lc.contains("delete")
        || tool_lc.contains("remove")
        || tool_lc.contains("unlink")
    {
        return false;
    }

    if kind_lc == "execute"
        || command.is_some()
        || tool_lc.contains("command")
        || tool_lc.contains("bash")
    {
        let raw_cmd = command.map(str::trim).unwrap_or("");
        if raw_cmd.is_empty() {
            return false;
        }
        // Reject ANY shell chaining, subshells, command substitution, or output redirection.
        if raw_cmd.contains('\n')
            || raw_cmd.contains('\r')
            || raw_cmd.contains(';')
            || raw_cmd.contains('&')
            || raw_cmd.contains('|')
            || raw_cmd.contains('>')
            || raw_cmd.contains('`')
            || raw_cmd.contains("$(")
            || raw_cmd.contains("<(")
            || raw_cmd.contains("${")
        {
            return false;
        }
        if contains_sensitive_path_reference(raw_cmd) {
            return false;
        }
        let cmd_lc = raw_cmd.to_ascii_lowercase();
        let tokens: Vec<&str> = cmd_lc.split_whitespace().collect();
        if tokens.is_empty() {
            return false;
        }
        let first_base = Path::new(tokens[0])
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(tokens[0]);
        if matches!(
            first_base,
            "rm" | "rmdir"
                | "mkfs"
                | "dd"
                | "shred"
                | "wipefs"
                | "fdisk"
                | "parted"
                | "shutdown"
                | "reboot"
                | "poweroff"
                | "halt"
                | "chmod"
                | "chown"
                | "sudo"
                | "su"
                | "doas"
                | "env"
                | "busybox"
                | "nohup"
                | "eval"
                | "exec"
                | "xargs"
                | "curl"
                | "wget"
                | "nc"
                | "ncat"
                | "socat"
                | "ssh"
                | "scp"
                | "tee"
                | "kill"
                | "pkill"
                | "killall"
                | "pm"
                | "am"
                | "sh"
                | "bash"
                | "dash"
                | "zsh"
                | "ash"
        ) {
            return false;
        }
        if matches!(first_base, "python" | "python3" | "node" | "perl" | "ruby" | "php")
            && tokens.iter().any(|t| matches!(*t, "-c" | "-e" | "-r"))
        {
            return false;
        }
        if first_base == "find"
            && tokens.iter().any(|t| matches!(*t, "-delete" | "-exec" | "-execdir" | "-ok"))
        {
            return false;
        }
        if first_base == "sed" && tokens.iter().any(|t| *t == "-i" || t.starts_with("-i")) {
            return false;
        }
        const RISKY_SUBSTRINGS: &[&str] = &[
            ":(){",
            "git push --force",
            "git push -f",
            "git reset --hard",
            "git clean -",
            "drop table",
            "drop database",
        ];
        return !RISKY_SUBSTRINGS.iter().any(|p| cmd_lc.contains(p));
    }

    if matches!(kind_lc.as_str(), "edit" | "write") {
        let targets = extract_target_paths(raw_input, title);
        if targets.is_empty() {
            return false;
        }
        return targets
            .iter()
            .all(|t| is_path_within_workspace(t, session_cwd));
    }

    if matches!(kind_lc.as_str(), "read" | "search" | "think") {
        let targets = extract_target_paths(raw_input, title);
        return !targets
            .iter()
            .any(|t| contains_sensitive_path_reference(t));
    }

    false
}

fn extract_tool_content_text(val: Option<&Value>) -> Option<String> {
    let arr = val?.as_array()?;
    let mut parts = Vec::new();
    for item in arr {
        if let Some(t) = item.pointer("/content/text").and_then(Value::as_str) {
            parts.push(t.to_string());
        } else if let Some(t) = item.get("text").and_then(Value::as_str) {
            parts.push(t.to_string());
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_safe_auto_permission_policy_and_mode_preservation() {
        assert!(is_safe_auto_permission(
            "edit",
            Some("write_to_file"),
            "edit a.rs",
            None,
            None,
            Some("/data/data/com.termux/files/home/proj"),
        ));
        assert!(is_safe_auto_permission(
            "execute",
            Some("run_command"),
            "ls",
            Some("ls -la"),
            None,
            None,
        ));
        assert!(!is_safe_auto_permission(
            "delete",
            Some("delete_file"),
            "delete",
            None,
            None,
            None,
        ));
        assert!(!is_safe_auto_permission(
            "execute",
            Some("run_command"),
            "danger",
            Some("rm -rf /tmp/x"),
            None,
            None,
        ));
        assert!(!is_safe_auto_permission(
            "execute",
            Some("run_command"),
            "force",
            Some("git push --force origin main"),
            None,
            None,
        ));

        // Hardened bypass protections
        assert!(!is_safe_auto_permission(
            "execute",
            Some("run_command"),
            "chain",
            Some("ls && rm -rf /tmp/x"),
            None,
            None,
        ));
        assert!(!is_safe_auto_permission(
            "execute",
            Some("run_command"),
            "subshell",
            Some("echo $(id)"),
            None,
            None,
        ));
        assert!(!is_safe_auto_permission(
            "execute",
            Some("run_command"),
            "interp",
            Some("python3 -c 'import shutil; shutil.rmtree(\"/tmp\")'"),
            None,
            None,
        ));
        assert!(!is_safe_auto_permission(
            "execute",
            Some("run_command"),
            "absbin",
            Some("/bin/rm -rf /tmp/x"),
            None,
            None,
        ));
        let token_write = json!({ "TargetFile": "/data/data/com.termux/files/home/.termux-agy/token" });
        assert!(!is_safe_auto_permission(
            "edit",
            Some("write_to_file"),
            "edit token",
            None,
            Some(&token_write),
            Some("/data/data/com.termux/files/home/proj"),
        ));
        let outside_write = json!({ "TargetFile": "/data/data/com.termux/files/home/other/a.txt" });
        assert!(!is_safe_auto_permission(
            "write",
            Some("write_to_file"),
            "write outside",
            None,
            Some(&outside_write),
            Some("/data/data/com.termux/files/home/proj"),
        ));
        assert!(!is_safe_auto_permission("other", Some("mystery"), "unknown", None, None, None));

        assert_eq!(
            ExecutionMode::from_acp_mode_id("default", ExecutionMode::Turbo, true),
            ExecutionMode::Turbo
        );
        assert_eq!(
            ExecutionMode::from_acp_mode_id("accept-edits", ExecutionMode::Auto, true),
            ExecutionMode::Auto
        );
        assert_eq!(
            ExecutionMode::from_acp_mode_id("plan", ExecutionMode::Auto, true),
            ExecutionMode::Plan
        );
    }
}
