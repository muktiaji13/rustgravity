use crate::agy_cli::{configure_no_window, locate_agy_binary, strip_ansi_and_spinners};
use crate::models::{
    ExecutionMode, FrontendStreamEvent, StepKind, StepRecord, StepStatus, TurnRecord,
};
use crate::protocol::{build_session_args, format_user_turn_ndjson, parse_agy_line, ParsedAgyEvent};
use crate::storage::{now_ms, Storage};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex;
use uuid::Uuid;

const IDLE_TIMEOUT: Duration = Duration::from_secs(300);

pub type EventSink = Arc<dyn Fn(FrontendStreamEvent) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct SessionKey {
    local_id: String,
    model: String,
    effort: String,
    mode: ExecutionMode,
    sandbox: bool,
    remote_control: bool,
    cwd: PathBuf,
}

struct InFlightTurn {
    turn_id: String,
    steps: Vec<StepRecord>,
}

struct WarmProcess {
    key: SessionKey,
    pid: u32,
    stdin: Option<ChildStdin>,
    child: Arc<Mutex<Child>>,
    active_turn: Arc<Mutex<Option<InFlightTurn>>>,
    last_activity: Arc<StdMutex<Instant>>,
    cancelled: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct SessionManager {
    storage: Arc<Storage>,
    sink: EventSink,
    warm: Arc<Mutex<Option<WarmProcess>>>,
}

fn derive_auto_title(prompt: &str) -> String {
    let first_line = prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("New Conversation");
    let mut out = String::new();
    for (idx, ch) in first_line.chars().enumerate() {
        if idx >= 48 {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "New Conversation".to_string()
    } else {
        out
    }
}

fn map_step_status(state: &str) -> StepStatus {
    match state.to_ascii_uppercase().as_str() {
        "DONE" | "COMPLETED" | "SUCCESS" => StepStatus::Done,
        "ERROR" | "FAILED" => StepStatus::Error,
        _ => StepStatus::Active,
    }
}

impl SessionManager {
    pub fn new(storage: Arc<Storage>, sink: EventSink) -> Self {
        Self {
            storage,
            sink,
            warm: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn active_pid(&self, local_id: &str) -> Option<u32> {
        let guard = self.warm.lock().await;
        let wp = guard.as_ref()?;
        if wp.key.local_id == local_id && wp.alive.load(Ordering::SeqCst) {
            Some(wp.pid)
        } else {
            None
        }
    }

    pub async fn active_turn_id(&self, local_id: &str) -> Option<String> {
        let active_arc = {
            let guard = self.warm.lock().await;
            let wp = guard.as_ref()?;
            if wp.key.local_id == local_id {
                wp.active_turn.clone()
            } else {
                return None;
            }
        };
        let guard = active_arc.lock().await;
        guard.as_ref().map(|t| t.turn_id.clone())
    }

    pub async fn stop_active(&self, local_id: &str) -> Result<(), String> {
        let maybe_proc = {
            let mut guard = self.warm.lock().await;
            if guard
                .as_ref()
                .map(|w| w.key.local_id == local_id)
                .unwrap_or(false)
            {
                guard.take()
            } else {
                None
            }
        };

        if let Some(wp) = maybe_proc {
            Self::terminate_warm(wp, true).await;
        }
        Ok(())
    }

    pub async fn shutdown_all(&self) {
        let maybe_proc = {
            let mut guard = self.warm.lock().await;
            guard.take()
        };
        if let Some(wp) = maybe_proc {
            Self::terminate_warm(wp, true).await;
        }
    }

    async fn terminate_warm(mut wp: WarmProcess, mark_cancelled: bool) {
        if mark_cancelled {
            wp.cancelled.store(true, Ordering::SeqCst);
        }
        wp.alive.store(false, Ordering::SeqCst);
        drop(wp.stdin.take());
        let mut child = wp.child.lock().await;
        let _ = child.kill().await;
    }

    fn resolve_session_cwd(&self, project_id: Option<&str>) -> Result<PathBuf, String> {
        if let Some(pid) = project_id {
            let projects = self.storage.list_projects()?;
            let proj = projects
                .into_iter()
                .find(|p| p.id == pid)
                .ok_or_else(|| "Project not found in registry".to_string())?;
            let path = PathBuf::from(&proj.path);
            if !path.is_dir() {
                return Err(format!("Project directory does not exist: {}", proj.path));
            }
            return Ok(path);
        }
        Ok(dirs::home_dir().unwrap_or_else(|| self.storage.root_dir().to_path_buf()))
    }

    fn prepare_session_target(
        &self,
        local_id: &str,
        mode_override: Option<ExecutionMode>,
    ) -> Result<(PathBuf, crate::models::ConversationMeta, SessionKey), String> {
        let settings = self.storage.load_settings()?;
        let conv = self
            .storage
            .get_conversation(local_id)?
            .ok_or_else(|| format!("Conversation not found: {local_id}"))?;
        let cwd = self.resolve_session_cwd(conv.project_id.as_deref())?;
        let agy_bin = locate_agy_binary(settings.agy_path.as_deref()).ok_or_else(|| {
            "Antigravity CLI (`agy`) binary not found. Configure its path in Settings or install `agy`."
                .to_string()
        })?;

        let effective_mode = mode_override.unwrap_or(conv.mode);
        let desired_key = SessionKey {
            local_id: local_id.to_string(),
            model: conv.model.clone(),
            effort: conv.effort.clone(),
            mode: effective_mode,
            sandbox: settings.sandbox_enabled,
            remote_control: settings.remote_control_on_session,
            cwd,
        };
        Ok((agy_bin, conv, desired_key))
    }

    pub async fn prewarm(&self, local_id: String) -> Result<(), String> {
        let Ok((agy_bin, conv, desired_key)) = self.prepare_session_target(&local_id, None) else {
            return Ok(());
        };

        let mut guard = self.warm.lock().await;
        if let Some(existing) = guard.as_ref() {
            if existing.alive.load(Ordering::SeqCst)
                && existing.stdin.is_some()
                && (existing.key == desired_key || existing.active_turn.lock().await.is_some())
            {
                return Ok(());
            }
        }
        if let Some(old) = guard.take() {
            Self::terminate_warm(old, true).await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let fresh_agy_conv_id = self
            .storage
            .get_conversation(&local_id)?
            .and_then(|c| c.agy_conversation_id)
            .or(conv.agy_conversation_id);
        if let Some(ref agy_id) = fresh_agy_conv_id {
            let id_owned = agy_id.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let gemini_dirs = crate::antigravity_sync::discover_gemini_dirs();
                crate::antigravity_sync::sync_ide_snapshot_to_cli(&gemini_dirs, &id_owned, false)
            })
            .await;
        }
        let wp = self
            .spawn_warm_process(&agy_bin, desired_key, fresh_agy_conv_id.as_deref())
            .await?;
        *guard = Some(wp);
        Ok(())
    }

    pub async fn send_turn(
        &self,
        local_id: String,
        prompt: String,
        mode_override: Option<ExecutionMode>,
    ) -> Result<String, String> {
        let trimmed_prompt = prompt.trim();
        if trimmed_prompt.is_empty() {
            return Err("Prompt cannot be empty".to_string());
        }

        let settings = self.storage.load_settings()?;
        let (agy_bin, mut conv, desired_key) =
            self.prepare_session_target(&local_id, mode_override)?;

        // Acquire warm lock BEFORE mutating transcript so busy rejections never leave orphan turns
        let mut guard = self.warm.lock().await;

        let need_spawn = match guard.as_ref() {
            Some(existing) => {
                !existing.alive.load(Ordering::SeqCst)
                    || existing.key != desired_key
                    || existing.stdin.is_none()
            }
            None => true,
        };

        if !need_spawn {
            let is_busy = match guard.as_ref() {
                Some(existing) => existing.active_turn.lock().await.is_some(),
                None => false,
            };
            if is_busy {
                if settings.queue_mode == crate::models::QueueMode::Immediate {
                    if let Some(old) = guard.take() {
                        Self::terminate_warm(old, true).await;
                    }
                    // Yield briefly so reader task finalizes Turn 1 into transcript first
                    tokio::time::sleep(Duration::from_millis(35)).await;
                    // Refresh conv in case agy_conversation_id was bound during Turn 1
                    if let Some(fresh_conv) = self.storage.get_conversation(&local_id)? {
                        conv = fresh_conv;
                    }
                } else {
                    return Err("A turn is already in progress for this conversation".to_string());
                }
            }
        } else if let Some(old) = guard.take() {
            Self::terminate_warm(old, true).await;
            tokio::time::sleep(Duration::from_millis(20)).await;
            if let Some(fresh_conv) = self.storage.get_conversation(&local_id)? {
                conv = fresh_conv;
            }
        }

        let mut imported_from_ide = false;
        if guard.is_none() {
            if let Some(ref agy_id) = conv.agy_conversation_id {
                let id_owned = agy_id.clone();
                if let Ok(Ok(did_import)) = tokio::task::spawn_blocking(move || {
                    let gemini_dirs = crate::antigravity_sync::discover_gemini_dirs();
                    crate::antigravity_sync::sync_ide_snapshot_to_cli(&gemini_dirs, &id_owned, false)
                })
                .await
                {
                    imported_from_ide = did_import;
                }
            }
            let wp = self
                .spawn_warm_process(&agy_bin, desired_key, conv.agy_conversation_id.as_deref())
                .await?;
            *guard = Some(wp);
        }

        let turn_id = Uuid::new_v4().to_string();
        let ts = now_ms();

        // Update title on first prompt & record turn now that warm process is ready
        let mut transcript = self.storage.load_transcript(&local_id)?;
        if imported_from_ide {
            transcript.turns.retain(|t| !t.steps.is_empty());
        }
        let mut title_changed = false;
        if transcript.turns.is_empty() && conv.title == "New Conversation" {
            conv.title = derive_auto_title(trimmed_prompt);
            title_changed = true;
        }
        conv.updated_at_ms = ts;
        conv = self.storage.update_conversation(conv)?;
        if title_changed {
            (self.sink)(FrontendStreamEvent::ConversationUpdated {
                conversation: conv.clone(),
            });
        }

        transcript.turns.push(TurnRecord {
            turn_id: turn_id.clone(),
            user_text: prompt.clone(),
            created_at_ms: ts,
            steps: Vec::new(),
            usage: None,
            denied_actions: Vec::new(),
        });
        self.storage.save_transcript(&transcript)?;

        let wp = guard.as_mut().expect("warm process initialized");
        {
            let mut active = wp.active_turn.lock().await;
            *active = Some(InFlightTurn {
                turn_id: turn_id.clone(),
                steps: Vec::new(),
            });
        }
        if let Ok(mut last) = wp.last_activity.lock() {
            *last = Instant::now();
        }

        let pid = wp.pid;
        (self.sink)(FrontendStreamEvent::TurnStarted {
            local_id: local_id.clone(),
            turn_id: turn_id.clone(),
            pid,
        });

        let payload = format_user_turn_ndjson(&prompt);
        let write_res = match wp.stdin.as_mut() {
            Some(stdin) => {
                let res = stdin.write_all(payload.as_bytes()).await;
                if res.is_ok() {
                    stdin.flush().await
                } else {
                    res
                }
            }
            None => Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "agy stdin closed",
            )),
        };

        if let Err(e) = write_res {
            // TurnStarted was already emitted; drop dead warm slot with mark_cancelled=false
            // so the stdout EOF handler guarantees a matching TurnFinished { status: "ERROR" }
            if let Some(old) = guard.take() {
                Self::terminate_warm(old, false).await;
            }
            if e.kind() != std::io::ErrorKind::BrokenPipe {
                return Err(format!("Failed writing prompt to agy stdin: {e}"));
            }
        }

        Ok(turn_id)
    }

    async fn spawn_warm_process(
        &self,
        agy_bin: &Path,
        key: SessionKey,
        agy_conv_id: Option<&str>,
    ) -> Result<WarmProcess, String> {
        let args = build_session_args(
            &key.model,
            &key.effort,
            key.mode,
            key.sandbox,
            key.remote_control,
            agy_conv_id,
        );

        let mut cmd = Command::new(agy_bin);
        cmd.args(&args)
            .current_dir(&key.cwd)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_no_window(&mut cmd);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn agy ({}): {e}", agy_bin.display()))?;

        let pid = child.id().unwrap_or(0);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed capturing agy stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed capturing agy stdout".to_string())?;
        let stderr = child.stderr.take();

        let child_arc = Arc::new(Mutex::new(child));
        let active_turn = Arc::new(Mutex::new(None::<InFlightTurn>));
        let last_activity = Arc::new(StdMutex::new(Instant::now()));
        let cancelled = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));

        // Capture last stderr line in case process exits immediately with auth/flag error
        let last_stderr = Arc::new(StdMutex::new(String::new()));
        let stderr_handle = stderr.map(|err_pipe| {
            let stderr_buf = last_stderr.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err_pipe).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let cleaned = strip_ansi_and_spinners(&line);
                    let trimmed = cleaned.trim();
                    if !trimmed.is_empty() {
                        if let Ok(mut slot) = stderr_buf.lock() {
                            *slot = trimmed.to_string();
                        }
                    }
                }
            })
        });

        // Background stdout NDJSON event loop
        {
            let storage = self.storage.clone();
            let sink = self.sink.clone();
            let local_id = key.local_id.clone();
            let active_turn_clone = active_turn.clone();
            let last_activity_clone = last_activity.clone();
            let cancelled_clone = cancelled.clone();
            let alive_clone = alive.clone();
            let child_clone = child_arc.clone();
            let stderr_clone = last_stderr.clone();

            tokio::spawn(async move {
                let mut reader = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    if let Ok(mut last) = last_activity_clone.lock() {
                        *last = Instant::now();
                    }
                    match parse_agy_line(&line) {
                        ParsedAgyEvent::Ignored => {}
                        ParsedAgyEvent::Init {
                            conversation_id, ..
                        } => {
                            if let Ok(Some(mut meta)) = storage.get_conversation(&local_id) {
                                if meta.agy_conversation_id.as_deref()
                                    != Some(conversation_id.as_str())
                                {
                                    meta.agy_conversation_id = Some(conversation_id.clone());
                                    let _ = storage.update_conversation(meta);
                                }
                            }
                            sink(FrontendStreamEvent::SessionBound {
                                local_id: local_id.clone(),
                                agy_conversation_id: conversation_id,
                            });
                        }
                        ParsedAgyEvent::StepUpdate {
                            step_index,
                            state,
                            step_type,
                            text_delta,
                            thought_delta,
                            tool_name,
                            tool_params_json,
                            tool_output,
                            error_message,
                            is_permission_denial,
                            duration_seconds,
                            ..
                        } => {
                            if step_type == "user_input" {
                                continue;
                            }
                            let mut turn_guard = active_turn_clone.lock().await;
                            let Some(in_flight) = turn_guard.as_mut() else {
                                continue;
                            };
                            let turn_id = in_flight.turn_id.clone();

                            if let Some(td) = thought_delta.filter(|s| !s.is_empty()) {
                                let step_snapshot = upsert_step(
                                    &mut in_flight.steps,
                                    step_index,
                                    StepKind::Thinking,
                                    map_step_status(&state),
                                    Some(&td),
                                    None,
                                    None,
                                    None,
                                    None,
                                    duration_seconds,
                                );
                                sink(FrontendStreamEvent::StepDelta {
                                    local_id: local_id.clone(),
                                    turn_id: turn_id.clone(),
                                    step: step_snapshot,
                                    delta: Some(td),
                                });
                            }

                            let kind = if is_permission_denial {
                                StepKind::PermissionDenied
                            } else if step_type == "tool" {
                                StepKind::Tool
                            } else if step_type == "thinking" {
                                StepKind::Thinking
                            } else {
                                StepKind::AgentResponse
                            };

                            if kind == StepKind::Thinking && text_delta.is_none() {
                                // Still transition an existing Thinking step (e.g. ACTIVE -> DONE)
                                if let Some(existing) = in_flight
                                    .steps
                                    .iter_mut()
                                    .find(|s| s.step_index == step_index && s.kind == StepKind::Thinking)
                                {
                                    existing.status = map_step_status(&state);
                                    if duration_seconds.is_some() {
                                        existing.duration_seconds = duration_seconds;
                                    }
                                    let snap = existing.clone();
                                    sink(FrontendStreamEvent::StepDelta {
                                        local_id: local_id.clone(),
                                        turn_id,
                                        step: snap,
                                        delta: None,
                                    });
                                }
                                continue;
                            }

                            if kind == StepKind::AgentResponse
                                && text_delta.as_deref().map_or(true, str::is_empty)
                            {
                                // Tool-calling planner_response updates have no prose; only transition
                                // an already-created non-empty AgentResponse step rather than inserting ""
                                if let Some(existing) = in_flight.steps.iter_mut().find(|s| {
                                    s.step_index == step_index && s.kind == StepKind::AgentResponse
                                }) {
                                    existing.status = map_step_status(&state);
                                    if duration_seconds.is_some() {
                                        existing.duration_seconds = duration_seconds;
                                    }
                                    let snap = existing.clone();
                                    sink(FrontendStreamEvent::StepDelta {
                                        local_id: local_id.clone(),
                                        turn_id,
                                        step: snap,
                                        delta: None,
                                    });
                                }
                                continue;
                            }

                            let step_snapshot = upsert_step(
                                &mut in_flight.steps,
                                step_index,
                                kind,
                                map_step_status(&state),
                                text_delta.as_deref(),
                                tool_name,
                                tool_params_json,
                                tool_output,
                                error_message,
                                duration_seconds,
                            );
                            sink(FrontendStreamEvent::StepDelta {
                                local_id: local_id.clone(),
                                turn_id,
                                step: step_snapshot,
                                delta: text_delta,
                            });
                        }
                        ParsedAgyEvent::Result {
                            conversation_id,
                            status,
                            response,
                            error,
                            usage,
                            denied_actions,
                            ..
                        } => {
                            let finished = active_turn_clone.lock().await.take();
                            if let Some(mut turn_state) = finished {
                                for s in &mut turn_state.steps {
                                    if s.status == StepStatus::Active {
                                        s.status = StepStatus::Done;
                                        sink(FrontendStreamEvent::StepDelta {
                                            local_id: local_id.clone(),
                                            turn_id: turn_state.turn_id.clone(),
                                            step: s.clone(),
                                            delta: None,
                                        });
                                    }
                                }

                                let has_agent_text = turn_state
                                    .steps
                                    .iter()
                                    .any(|s| s.kind == StepKind::AgentResponse && !s.text.is_empty());
                                if !has_agent_text && !response.is_empty() {
                                    let idx = turn_state.steps.len() + 1;
                                    let fallback_step = StepRecord {
                                        step_index: idx,
                                        kind: StepKind::AgentResponse,
                                        status: StepStatus::Done,
                                        text: response.clone(),
                                        tool_name: None,
                                        tool_params_json: None,
                                        tool_output: None,
                                        error_message: None,
                                        duration_seconds: None,
                                    };
                                    turn_state.steps.push(fallback_step.clone());
                                    sink(FrontendStreamEvent::StepDelta {
                                        local_id: local_id.clone(),
                                        turn_id: turn_state.turn_id.clone(),
                                        step: fallback_step,
                                        delta: Some(response),
                                    });
                                }

                                persist_finished_turn(
                                    &storage,
                                    &local_id,
                                    &turn_state.turn_id,
                                    turn_state.steps,
                                    usage.clone(),
                                    denied_actions.clone(),
                                    conversation_id,
                                );

                                sink(FrontendStreamEvent::TurnFinished {
                                    local_id: local_id.clone(),
                                    turn_id: turn_state.turn_id,
                                    status,
                                    usage,
                                    denied_actions,
                                    error,
                                });
                            }
                        }
                    }
                }

                // Child stdout hit EOF
                alive_clone.store(false, Ordering::SeqCst);
                if let Some(handle) = stderr_handle {
                    let _ = tokio::time::timeout(Duration::from_millis(250), handle).await;
                }
                let exit_status = child_clone.lock().await.wait().await.ok();
                if let Some(mut unfinished) = active_turn_clone.lock().await.take() {
                    let was_cancelled = cancelled_clone.load(Ordering::SeqCst);
                    for s in &mut unfinished.steps {
                        if s.status == StepStatus::Active {
                            s.status = if was_cancelled {
                                StepStatus::Done
                            } else {
                                StepStatus::Error
                            };
                        }
                    }
                    let err_msg = if was_cancelled {
                        Some("Generation stopped by user.".to_string())
                    } else {
                        let stderr_tail = stderr_clone
                            .lock()
                            .ok()
                            .map(|s| s.clone())
                            .unwrap_or_default();
                        if !stderr_tail.is_empty() {
                            Some(stderr_tail)
                        } else {
                            Some(format!(
                                "agy process exited unexpectedly ({})",
                                exit_status
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| "unknown status".to_string())
                            ))
                        }
                    };
                    let final_status = if was_cancelled {
                        "INTERRUPTED".to_string()
                    } else {
                        "ERROR".to_string()
                    };

                    if !was_cancelled && unfinished.steps.is_empty() {
                        if let Ok(mut tr) = storage.load_transcript(&local_id) {
                            let before = tr.turns.len();
                            tr.turns.retain(|t| t.turn_id != unfinished.turn_id);
                            if tr.turns.len() != before {
                                let _ = storage.save_transcript(&tr);
                            }
                        }
                    } else {
                        persist_finished_turn(
                            &storage,
                            &local_id,
                            &unfinished.turn_id,
                            unfinished.steps,
                            None,
                            Vec::new(),
                            None,
                        );
                    }

                    sink(FrontendStreamEvent::TurnFinished {
                        local_id,
                        turn_id: unfinished.turn_id,
                        status: final_status,
                        usage: None,
                        denied_actions: Vec::new(),
                        error: err_msg,
                    });
                }
            });
        }

        // 5-minute idle reaper task (wakes once per minute while alive, exits immediately once closed)
        {
            let warm_slot = self.warm.clone();
            let alive_watch = alive.clone();
            let last_watch = last_activity.clone();
            let active_watch = active_turn.clone();
            let target_pid = pid;
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    if !alive_watch.load(Ordering::SeqCst) {
                        break;
                    }
                    let is_busy = active_watch.lock().await.is_some();
                    if is_busy {
                        continue;
                    }
                    let elapsed = last_watch
                        .lock()
                        .map(|t| t.elapsed())
                        .unwrap_or(Duration::ZERO);
                    if elapsed >= IDLE_TIMEOUT {
                        let evicted = {
                            let mut guard = warm_slot.lock().await;
                            if guard.as_ref().map(|w| w.pid == target_pid).unwrap_or(false) {
                                guard.take()
                            } else {
                                None
                            }
                        };
                        if let Some(wp) = evicted {
                            SessionManager::terminate_warm(wp, true).await;
                        }
                        break;
                    }
                }
            });
        }

        Ok(WarmProcess {
            key,
            pid,
            stdin: Some(stdin),
            child: child_arc,
            active_turn,
            last_activity,
            cancelled,
            alive,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn upsert_step(
    steps: &mut Vec<StepRecord>,
    step_index: usize,
    kind: StepKind,
    status: StepStatus,
    delta: Option<&str>,
    tool_name: Option<String>,
    tool_params_json: Option<String>,
    tool_output: Option<String>,
    error_message: Option<String>,
    duration_seconds: Option<f64>,
) -> StepRecord {
    if let Some(existing) = steps
        .iter_mut()
        .find(|s| s.step_index == step_index && (s.kind == kind || (s.kind == StepKind::Tool && kind == StepKind::PermissionDenied)))
    {
        existing.kind = kind;
        existing.status = status;
        if let Some(d) = delta {
            existing.text.push_str(d);
        }
        if tool_name.is_some() {
            existing.tool_name = tool_name;
        }
        if tool_params_json.is_some() {
            existing.tool_params_json = tool_params_json;
        }
        if tool_output.is_some() {
            existing.tool_output = tool_output;
        }
        if error_message.is_some() {
            existing.error_message = error_message;
        }
        if duration_seconds.is_some() {
            existing.duration_seconds = duration_seconds;
        }
        return existing.clone();
    }

    let created = StepRecord {
        step_index,
        kind,
        status,
        text: delta.unwrap_or_default().to_string(),
        tool_name,
        tool_params_json,
        tool_output,
        error_message,
        duration_seconds,
    };
    steps.push(created.clone());
    created
}

fn persist_finished_turn(
    storage: &Storage,
    local_id: &str,
    turn_id: &str,
    steps: Vec<StepRecord>,
    usage: Option<crate::models::UsageStats>,
    denied_actions: Vec<String>,
    agy_conv_id: Option<String>,
) {
    if let Ok(mut transcript) = storage.load_transcript(local_id) {
        if let Some(turn) = transcript.turns.iter_mut().find(|t| t.turn_id == turn_id) {
            turn.steps = steps;
            turn.usage = usage.clone();
            turn.denied_actions = denied_actions;
            let _ = storage.save_transcript(&transcript);
        }
    }
    if let Ok(Some(mut meta)) = storage.get_conversation(local_id) {
        meta.updated_at_ms = now_ms();
        if let Some(cid) = agy_conv_id.filter(|s| !s.is_empty()) {
            meta.agy_conversation_id = Some(cid);
        }
        if usage.is_some() {
            meta.last_usage = usage;
        }
        let _ = storage.update_conversation(meta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ExecutionMode, FrontendStreamEvent};
    use crate::storage::Storage;
    use std::sync::Arc;
    use tempfile::tempdir;

    async fn wait_turn_done(rx: &mut tokio::sync::mpsc::UnboundedReceiver<FrontendStreamEvent>) {
        while let Ok(Some(ev)) =
            tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await
        {
            if matches!(ev, FrontendStreamEvent::TurnFinished { .. }) {
                return;
            }
        }
        panic!("timed out waiting for TurnFinished");
    }

    #[tokio::test]
    async fn test_warm_session_handles_two_turns_without_respawn() {
        let dir = tempdir().unwrap();
        let fake_agy = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_warm",
            r#"use std::io::{self, BufRead, Write};
fn main() {
    let mut out = io::stdout();
    writeln!(out, "{{\"event\":\"init\",\"conversation_id\":\"agy-123\",\"init\":{{}}}}").unwrap();
    out.flush().unwrap();
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        if line.is_err() { break; }
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"ok\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-123\",\"status\":\"SUCCESS\",\"response\":\"ok\"}}}}").unwrap();
        out.flush().unwrap();
    }
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut settings = store.load_settings().unwrap();
        settings.agy_path = Some(fake_agy.to_string_lossy().to_string());
        store.save_settings(&settings).unwrap();

        let proj = store.add_project(dir.path().to_str().unwrap()).unwrap();
        let conv = store
            .create_conversation(
                Some(proj.id),
                "Test",
                "gemini-4-carbon-low",
                "low",
                ExecutionMode::RequestReview,
            )
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store.clone(),
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );

        mgr.send_turn(conv.local_id.clone(), "Turn 1".into(), None)
            .await
            .unwrap();
        wait_turn_done(&mut rx).await;
        let pid1 = mgr
            .active_pid(&conv.local_id)
            .await
            .expect("process stays warm");

        mgr.send_turn(conv.local_id.clone(), "Turn 2".into(), None)
            .await
            .unwrap();
        wait_turn_done(&mut rx).await;
        let pid2 = mgr
            .active_pid(&conv.local_id)
            .await
            .expect("same warm process");
        assert_eq!(pid1, pid2);
        assert_eq!(store.load_transcript(&conv.local_id).unwrap().turns.len(), 2);
    }

    #[tokio::test]
    async fn test_unexpected_child_exit_emits_error_and_unlocks_turn() {
        let dir = tempdir().unwrap();
        let crash_agy = crate::test_support::compile_mock_agy(
            dir.path(),
            "crash_agy",
            r#"fn main() { std::process::exit(1); }"#,
        );
        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(crash_agy.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();
        let conv = store
            .create_conversation(
                None,
                "Crash",
                "gemini-4-carbon-low",
                "low",
                ExecutionMode::RequestReview,
            )
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store,
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );
        mgr.send_turn(conv.local_id.clone(), "Hello".into(), None)
            .await
            .unwrap();

        let mut saw_error_finish = false;
        while let Ok(Some(ev)) =
            tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv()).await
        {
            if let FrontendStreamEvent::TurnFinished { status, .. } = ev {
                assert_eq!(status, "ERROR");
                saw_error_finish = true;
                break;
            }
        }
        assert!(saw_error_finish);
    }

    #[tokio::test]
    async fn test_missing_project_cwd_returns_clear_error() {
        let dir = tempdir().unwrap();
        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let proj_dir = dir.path().join("vanished");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let proj = store.add_project(proj_dir.to_str().unwrap()).unwrap();
        std::fs::remove_dir_all(&proj_dir).unwrap();
        let conv = store
            .create_conversation(
                Some(proj.id),
                "Gone",
                "gemini-4-carbon-low",
                "low",
                ExecutionMode::RequestReview,
            )
            .unwrap();

        let mgr = SessionManager::new(store, Arc::new(|_| {}));
        let err = mgr
            .send_turn(conv.local_id, "Hi".into(), None)
            .await
            .unwrap_err();
        assert!(err.contains("Project directory does not exist"));
    }

    #[tokio::test]
    async fn test_immediate_interrupt_replaces_active_turn_and_finalizes_steps_and_emits_meta() {
        let dir = tempdir().unwrap();
        let script = crate::test_support::compile_mock_agy(
            dir.path(),
            "slow_then_fast_agy",
            r#"use std::io::{self, BufRead, Write};
use std::time::Duration;
fn main() {
    let mut out = io::stdout();
    writeln!(out, "{{\"event\":\"init\",\"conversation_id\":\"agy-imm\",\"init\":{{}}}}").unwrap();
    out.flush().unwrap();
    let mut first_line = String::new();
    let _ = io::stdin().lock().read_line(&mut first_line);
    if first_line.contains("SLOW") {
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"ACTIVE\",\"step_type\":\"thinking\",\"thought_delta\":\"hmm\"}}}}").unwrap();
        out.flush().unwrap();
        std::thread::sleep(Duration::from_secs(10));
    } else {
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"ACTIVE\",\"step_type\":\"thinking\",\"thought_delta\":\"quick\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"DONE\",\"step_type\":\"thinking\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":2,\"state\":\"ACTIVE\",\"step_type\":\"agent_response\",\"text_delta\":\"Done!\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-imm\",\"status\":\"SUCCESS\",\"response\":\"Done!\"}}}}").unwrap();
        out.flush().unwrap();
    }
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(script.to_string_lossy().to_string());
        s.queue_mode = crate::models::QueueMode::Immediate;
        store.save_settings(&s).unwrap();

        let conv = store
            .create_conversation(
                None,
                "New Conversation",
                "gemini-4-carbon-low",
                "low",
                ExecutionMode::RequestReview,
            )
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store.clone(),
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );

        // Start SLOW turn 1
        mgr.send_turn(conv.local_id.clone(), "SLOW prompt title".into(), None)
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;

        // Immediately send FAST turn 2 in Immediate mode; must interrupt turn 1 cleanly and succeed!
        mgr.send_turn(conv.local_id.clone(), "FAST replacement".into(), None)
            .await
            .unwrap();

        let mut saw_meta_update = false;
        let mut saw_success = false;
        while let Ok(Some(ev)) =
            tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await
        {
            match ev {
                FrontendStreamEvent::ConversationUpdated { conversation } => {
                    if conversation.title == "SLOW prompt title" {
                        saw_meta_update = true;
                    }
                }
                FrontendStreamEvent::TurnFinished { status, .. } if status == "SUCCESS" => {
                    saw_success = true;
                    break;
                }
                _ => {}
            }
        }
        assert!(saw_meta_update);
        assert!(saw_success);

        let saved = store.load_transcript(&conv.local_id).unwrap();
        assert_eq!(saved.turns.len(), 2);
        let last_turn = saved.turns.last().unwrap();
        assert!(last_turn.steps.iter().all(|st| st.status == StepStatus::Done));
    }

    #[tokio::test]
    async fn test_prewarm_spawns_idle_process_reused_by_send_turn_and_skips_if_busy() {
        let dir = tempdir().unwrap();
        let fake_agy = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_prewarm",
            r#"use std::io::{self, BufRead, Write};
fn main() {
    let mut out = io::stdout();
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        if line.is_err() { break; }
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"ready\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-pw\",\"status\":\"SUCCESS\",\"response\":\"ready\"}}}}").unwrap();
        out.flush().unwrap();
    }
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(fake_agy.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();

        let conv1 = store
            .create_conversation(
                None,
                "Warm 1",
                "gemini-4-carbon-high",
                "high",
                ExecutionMode::RequestReview,
            )
            .unwrap();
        let conv2 = store
            .create_conversation(
                None,
                "Warm 2",
                "gemini-4-carbon-low",
                "low",
                ExecutionMode::RequestReview,
            )
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store,
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );

        mgr.prewarm(conv1.local_id.clone()).await.unwrap();
        let pid_prewarm = mgr
            .active_pid(&conv1.local_id)
            .await
            .expect("prewarmed process active");

        mgr.send_turn(conv1.local_id.clone(), "Hello prewarm".into(), None)
            .await
            .unwrap();
        wait_turn_done(&mut rx).await;

        let pid_after_turn = mgr
            .active_pid(&conv1.local_id)
            .await
            .expect("same prewarmed process kept alive");
        assert_eq!(pid_prewarm, pid_after_turn);

        // Calling prewarm again for conv2 while idle cleanly swaps to conv2
        mgr.prewarm(conv2.local_id.clone()).await.unwrap();
        assert!(mgr.active_pid(&conv2.local_id).await.is_some());
    }

    #[tokio::test]
    async fn test_early_stderr_crash_preserves_real_cli_error_before_stdout_eof() {
        let dir = tempdir().unwrap();
        let fake_agy = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_stderr_crash",
            r#"use std::io::{self, Write};
fn main() {
    // Sleep briefly before writing stderr after stdout drops to simulate stderr reader race
    drop(io::stdout());
    std::thread::sleep(std::time::Duration::from_millis(25));
    let mut err = io::stderr();
    writeln!(err, "error: invalid model selection (--model \"gemini-4-neon-medium\" --effort \"high\")").unwrap();
    let _ = err.flush();
    std::process::exit(1);
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(fake_agy.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();

        let conv = store
            .create_conversation(
                None,
                "Crash Test",
                "gemini-4-neon-medium",
                "medium",
                ExecutionMode::RequestReview,
            )
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store,
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );

        mgr.send_turn(conv.local_id.clone(), "Trigger stderr race".into(), None)
            .await
            .unwrap();

        while let Ok(Some(ev)) =
            tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await
        {
            if let FrontendStreamEvent::TurnFinished { status, error, .. } = ev {
                assert_eq!(status, "ERROR");
                let msg = error.unwrap_or_default();
                assert!(
                    msg.contains("invalid model selection"),
                    "expected captured stderr message, got: {msg:?}"
                );
                return;
            }
        }
        panic!("timed out waiting for TurnFinished");
    }

    #[tokio::test]
    async fn test_planner_tool_steps_without_text_do_not_emit_empty_agent_response_steps() {
        let dir = tempdir().unwrap();
        let fake_agy = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_planner_tools",
            r#"use std::io::{self, BufRead, Write};
fn main() {
    let mut out = io::stdout();
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        if line.is_err() { break; }
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"DONE\",\"step_type\":\"planner_response\",\"thought_delta\":\"Checking files\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":2,\"state\":\"DONE\",\"step_type\":\"tool\",\"tool_name\":\"read_file\",\"tool_params\":{{\"Path\":\"src/main.ts\"}}}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":3,\"state\":\"DONE\",\"step_type\":\"planner_response\",\"thought_delta\":\"Running cargo test\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":4,\"state\":\"DONE\",\"step_type\":\"tool\",\"tool_name\":\"run_command\",\"tool_params\":{{\"CommandLine\":\"cargo test\"}}}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":5,\"state\":\"DONE\",\"step_type\":\"planner_response\",\"text_delta\":\"All checks passed.\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-unified\",\"status\":\"SUCCESS\",\"response\":\"All checks passed.\"}}}}").unwrap();
        out.flush().unwrap();
    }
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(fake_agy.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();

        let conv = store
            .create_conversation(
                None,
                "Unified Worked Test",
                "gemini-4-carbon-high",
                "high",
                ExecutionMode::Turbo,
            )
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store.clone(),
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );

        mgr.send_turn(conv.local_id.clone(), "Check and test".into(), None)
            .await
            .unwrap();
        wait_turn_done(&mut rx).await;

        let tr = store.load_transcript(&conv.local_id).unwrap();
        assert_eq!(tr.turns.len(), 1);
        let steps = &tr.turns[0].steps;
        let empty_responses: Vec<_> = steps
            .iter()
            .filter(|st| st.kind == StepKind::AgentResponse && st.text.trim().is_empty())
            .collect();
        assert!(
            empty_responses.is_empty(),
            "tool-only planner steps must not create empty AgentResponse steps, got: {steps:?}"
        );
        let non_empty_responses: Vec<_> = steps
            .iter()
            .filter(|st| st.kind == StepKind::AgentResponse)
            .collect();
        assert_eq!(non_empty_responses.len(), 1);
        assert_eq!(non_empty_responses[0].text, "All checks passed.");
    }
}
