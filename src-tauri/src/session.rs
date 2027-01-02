use crate::agy_cli::{configure_no_window, locate_agy_binary, strip_ansi_and_spinners};
use crate::antigravity_sync::{discover_gemini_dirs, lookup_agy_summary_title};
use crate::models::{
    ActiveBgTask, ActiveBgTimer, ExecutionMode, FrontendStreamEvent, StepKind, StepRecord,
    StepStatus, TurnRecord,
};
use crate::protocol::{
    build_session_args_with_context, format_user_turn_ndjson, parse_agy_line, ParsedAgyEvent,
};
use crate::storage::{now_ms, Storage};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex;
use uuid::Uuid;

const IDLE_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_IDLE_SESSIONS: usize = 1;
const WATCHDOG_INTERVAL: Duration = Duration::from_secs(15);
const STALL_WARN_SECS: u64 = 45;
const STALL_FLAG_SECS: u64 = 60;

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
    additional_dirs: Vec<String>,
    agent: Option<String>,
}

fn should_flag_turn_stalled(steps: &[StepRecord], holding_bg: bool, idle_secs: u64) -> bool {
    if idle_secs < STALL_FLAG_SECS || holding_bg {
        return false;
    }
    !steps.iter().any(|s| {
        s.status == StepStatus::Active
            && matches!(s.kind, StepKind::Tool | StepKind::PermissionDenied)
    })
}

fn compact_bg_label(raw: &str, max_chars: usize) -> String {
    let first_line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let collapsed = first_line.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (idx, ch) in collapsed.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn extract_schedule_label(params_val: Option<&serde_json::Value>) -> String {
    let prompt = params_val
        .and_then(|v| v.get("Prompt").or_else(|| v.get("prompt")))
        .and_then(|v| v.as_str())
        .map(|s| compact_bg_label(s, 72))
        .filter(|s| !s.is_empty());
    if let Some(p) = prompt {
        return p;
    }
    let summary = params_val
        .and_then(|v| {
            v.get("toolSummary")
                .or_else(|| v.get("Description"))
                .or_else(|| v.get("CronExpression"))
        })
        .and_then(|v| v.as_str())
        .map(|s| compact_bg_label(s, 72))
        .filter(|s| !s.is_empty());
    summary.unwrap_or_else(|| "Scheduled timer".to_string())
}

fn extract_bg_task_label(tool_name: &str, params_val: Option<&serde_json::Value>) -> String {
    for key in [
        "toolSummary",
        "Role",
        "role",
        "Description",
        "CommandLine",
        "command",
        "cmd",
        "Prompt",
    ] {
        if let Some(val) = params_val.and_then(|v| v.get(key)).and_then(|v| v.as_str()) {
            let cleaned = compact_bg_label(val, 72);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }
    if tool_name.is_empty() {
        "Background task".to_string()
    } else {
        tool_name.to_string()
    }
}

#[derive(Clone, PartialEq, Eq)]
struct TrackedBgTimer {
    id: String,
    linked_task_id: Option<String>,
    label: String,
    duration_seconds: Option<u64>,
    cron_expression: Option<String>,
    started_at_ms: u64,
    fire_at_ms: Option<u64>,
    fire_instant: Option<Instant>,
}

impl TrackedBgTimer {
    fn to_public(&self) -> ActiveBgTimer {
        ActiveBgTimer {
            id: self.id.clone(),
            label: self.label.clone(),
            duration_seconds: self.duration_seconds,
            cron_expression: self.cron_expression.clone(),
            started_at_ms: self.started_at_ms,
            fire_at_ms: self.fire_at_ms,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct TrackedBgTask {
    task_id: String,
    tool_name: String,
    label: String,
    started_at_ms: u64,
}

impl TrackedBgTask {
    fn to_public(&self) -> ActiveBgTask {
        ActiveBgTask {
            task_id: self.task_id.clone(),
            tool_name: self.tool_name.clone(),
            label: self.label.clone(),
            started_at_ms: self.started_at_ms,
        }
    }
}

#[derive(Default)]
struct BackgroundHoldState {
    active_task_ids: HashSet<String>,
    timers: Vec<TrackedBgTimer>,
    tasks: Vec<TrackedBgTask>,
    hold_until: Option<Instant>,
    timer_expected_fire_at: Option<Instant>,
    scheduled_in_current_turn: bool,
    has_cron: bool,
}

impl BackgroundHoldState {
    fn is_holding(&self) -> bool {
        self.has_cron
            || !self.active_task_ids.is_empty()
            || !self.timers.is_empty()
            || !self.tasks.is_empty()
            || self.hold_until.map(|u| Instant::now() < u).unwrap_or(false)
    }

    fn snapshot_public(&self) -> (Vec<ActiveBgTimer>, Vec<ActiveBgTask>, bool) {
        (
            self.timers.iter().map(TrackedBgTimer::to_public).collect(),
            self.tasks.iter().map(TrackedBgTask::to_public).collect(),
            self.is_holding(),
        )
    }

    fn extend_hold(&mut self, duration: Duration) {
        let candidate = Instant::now() + duration;
        self.hold_until = Some(match self.hold_until {
            Some(existing) if existing > candidate => existing,
            _ => candidate,
        });
    }

    fn clear(&mut self) {
        self.active_task_ids.clear();
        self.timers.clear();
        self.tasks.clear();
        self.hold_until = None;
        self.timer_expected_fire_at = None;
        self.scheduled_in_current_turn = false;
        self.has_cron = false;
    }
}

struct InFlightTurn {
    turn_id: String,
    steps: Vec<StepRecord>,
}

struct WarmProcess {
    key: SessionKey,
    pid: u32,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    has_stdin: Arc<AtomicBool>,
    child: Arc<Mutex<Child>>,
    active_turn: Arc<Mutex<Option<InFlightTurn>>>,
    last_activity: Arc<StdMutex<Instant>>,
    cancelled: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    bg_hold: Arc<StdMutex<BackgroundHoldState>>,
}

impl WarmProcess {
    fn is_holding_background(&self) -> bool {
        self.bg_hold
            .lock()
            .map(|bg| bg.is_holding())
            .unwrap_or(false)
    }
}

#[derive(Clone)]
pub struct SessionManager {
    storage: Arc<Storage>,
    sink: EventSink,
    sessions: Arc<Mutex<HashMap<String, WarmProcess>>>,
    conv_locks: Arc<StdMutex<HashMap<String, Arc<Mutex<()>>>>>,
    current_turn_ids: Arc<StdMutex<HashMap<String, String>>>,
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

fn clean_generated_title(raw: &str) -> Option<String> {
    let first_line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?;
    let stripped = first_line
        .trim_start_matches('#')
        .trim()
        .trim_start_matches("Title:")
        .trim_start_matches("title:")
        .trim()
        .trim_matches(|c| c == '"' || c == '\'' || c == '`')
        .trim()
        .trim_end_matches('.')
        .trim();
    if stripped.is_empty() {
        return None;
    }
    let out: String = stripped.chars().take(64).collect();
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn map_step_status(state: &str) -> StepStatus {
    match state.to_ascii_uppercase().as_str() {
        "DONE" | "COMPLETED" | "SUCCESS" => StepStatus::Done,
        "ERROR" | "FAILED" => StepStatus::Error,
        _ => StepStatus::Active,
    }
}

fn kill_process_tree(pid: u32) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    #[cfg(unix)]
    {
        let pgid = format!("-{pid}");
        let _ = std::process::Command::new("kill")
            .args(["-s", "KILL", "--", &pgid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x08000000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn is_autonomous_wakeup_input(text: Option<&str>) -> bool {
    let Some(raw) = text else {
        return false;
    };
    raw.contains("<SYSTEM_MESSAGE>")
        || raw.contains("[Message] timestamp=")
        || raw.contains("timer fired")
        || raw.contains("cron trigger")
        || raw.contains("Background task")
}

fn format_autonomous_wakeup_label(text: Option<&str>) -> String {
    let Some(raw) = text else {
        return "⏱ Scheduled / background wakeup".to_string();
    };
    if let Some(pos) = raw.find("content=") {
        let snippet = raw[pos + "content=".len()..]
            .lines()
            .next()
            .unwrap_or("")
            .trim();
        let clean: String = snippet
            .replace("<SYSTEM_MESSAGE>", "")
            .replace("</SYSTEM_MESSAGE>", "")
            .trim()
            .chars()
            .take(88)
            .collect();
        if !clean.is_empty() {
            return format!("⏱ {clean}");
        }
    }
    "⏱ Scheduled / background wakeup".to_string()
}

fn extract_task_id_marker(text: &str) -> Option<String> {
    let marker = "task id:";
    let lower = text.to_ascii_lowercase();
    let pos = lower.find(marker)?;
    let rest = &text[pos + marker.len()..];
    let tok = rest
        .trim_start()
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '"' | '\'' | ')'))
        .next()
        .unwrap_or("")
        .trim();
    if tok.is_empty() {
        None
    } else {
        Some(tok.to_string())
    }
}

fn extract_sender_task_id(text: &str) -> Option<String> {
    let pos = text.find("sender=")?;
    let rest = &text[pos + "sender=".len()..];
    let tok = rest
        .split(|c: char| c.is_whitespace() || matches!(c, ']' | '>'))
        .next()
        .unwrap_or("")
        .trim();
    if tok.is_empty() {
        None
    } else {
        Some(tok.to_string())
    }
}

fn update_bg_hold_on_step(
    bg_hold: &StdMutex<BackgroundHoldState>,
    sink: &EventSink,
    local_id: &str,
    step_index: usize,
    step_type: &str,
    tool_name: Option<&str>,
    tool_params_json: Option<&str>,
    tool_output: Option<&str>,
    text_delta: Option<&str>,
) {
    let emission = {
        let Ok(mut bg) = bg_hold.lock() else {
            return;
        };
        let prev = bg.snapshot_public();

        if step_type == "user_input" {
            if let Some(txt) = text_delta {
                if let Some(sender) = extract_sender_task_id(txt) {
                    let short = sender.rsplit('/').next().unwrap_or(&sender).to_string();
                    let matches_sender = |candidate: &str| {
                        candidate == sender || candidate.rsplit('/').next() == Some(short.as_str())
                    };
                    bg.active_task_ids.retain(|tid| !matches_sender(tid));
                    bg.tasks.retain(|t| !matches_sender(&t.task_id));
                    bg.timers.retain(|t| {
                        !t.linked_task_id
                            .as_deref()
                            .map(matches_sender)
                            .unwrap_or(false)
                    });
                    bg.has_cron = bg.timers.iter().any(|t| t.cron_expression.is_some());
                    if bg.has_cron {
                        bg.extend_hold(Duration::from_secs(7200));
                    }
                }
            }
        } else {
            let tool_raw = tool_name.unwrap_or("");
            let lower_tool = tool_raw.to_ascii_lowercase();
            let params_val =
                tool_params_json.and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok());
            let mut schedule_timer_id: Option<String> = None;

            if lower_tool == "schedule" {
                bg.scheduled_in_current_turn = true;
                let dur_secs = params_val
                    .as_ref()
                    .and_then(|v| v.get("DurationSeconds"))
                    .and_then(|v| v.as_u64());
                let cron_expr = params_val
                    .as_ref()
                    .and_then(|v| v.get("CronExpression"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let label = extract_schedule_label(params_val.as_ref());
                let tid = format!("step-{step_index}");
                schedule_timer_id = Some(tid.clone());
                let now_epoch = now_ms();

                if let Some(ref expr) = cron_expr {
                    bg.has_cron = true;
                    bg.extend_hold(Duration::from_secs(7200));
                    if let Some(existing) = bg.timers.iter_mut().find(|t| t.id == tid) {
                        existing.label = label;
                        existing.cron_expression = Some(expr.clone());
                    } else {
                        bg.timers.push(TrackedBgTimer {
                            id: tid,
                            linked_task_id: None,
                            label,
                            duration_seconds: None,
                            cron_expression: Some(expr.clone()),
                            started_at_ms: now_epoch,
                            fire_at_ms: None,
                            fire_instant: None,
                        });
                    }
                } else if let Some(secs) = dur_secs {
                    let clamped = secs.clamp(1, 86_400);
                    let now = Instant::now();
                    let fire_at = now + Duration::from_secs(clamped);
                    bg.timer_expected_fire_at = Some(match bg.timer_expected_fire_at {
                        Some(prev_fire) if prev_fire > fire_at => prev_fire,
                        _ => fire_at,
                    });
                    bg.extend_hold(Duration::from_secs(clamped.saturating_add(180).max(300)));
                    if let Some(existing) = bg.timers.iter_mut().find(|t| t.id == tid) {
                        existing.label = label;
                        if existing.duration_seconds.is_none() {
                            existing.duration_seconds = Some(secs);
                            existing.fire_at_ms =
                                Some(now_epoch.saturating_add(clamped.saturating_mul(1000)));
                            existing.fire_instant = Some(fire_at);
                        }
                    } else {
                        bg.timers.push(TrackedBgTimer {
                            id: tid,
                            linked_task_id: None,
                            label,
                            duration_seconds: Some(secs),
                            cron_expression: None,
                            started_at_ms: now_epoch,
                            fire_at_ms: Some(
                                now_epoch.saturating_add(clamped.saturating_mul(1000)),
                            ),
                            fire_instant: Some(fire_at),
                        });
                    }
                } else {
                    bg.extend_hold(Duration::from_secs(600));
                    if !bg.timers.iter().any(|t| t.id == tid) {
                        bg.timers.push(TrackedBgTimer {
                            id: tid,
                            linked_task_id: None,
                            label,
                            duration_seconds: None,
                            cron_expression: None,
                            started_at_ms: now_epoch,
                            fire_at_ms: None,
                            fire_instant: None,
                        });
                    }
                }
            } else if matches!(lower_tool.as_str(), "invoke_subagent" | "run_workflow") {
                bg.scheduled_in_current_turn = true;
                bg.extend_hold(Duration::from_secs(900));
            } else if lower_tool == "manage_task" {
                if let Some(ref pv) = params_val {
                    let action = pv.get("Action").and_then(|v| v.as_str()).unwrap_or("");
                    if action == "kill" {
                        if let Some(tid_kill) = pv.get("TaskId").and_then(|v| v.as_str()) {
                            let short = tid_kill.rsplit('/').next().unwrap_or(tid_kill).to_string();
                            let matches_kill = |candidate: &str| {
                                candidate == tid_kill
                                    || candidate.rsplit('/').next() == Some(short.as_str())
                            };
                            bg.active_task_ids.retain(|tid| !matches_kill(tid));
                            bg.tasks.retain(|t| !matches_kill(&t.task_id));
                            bg.timers.retain(|t| {
                                t.id != tid_kill
                                    && !t
                                        .linked_task_id
                                        .as_deref()
                                        .map(matches_kill)
                                        .unwrap_or(false)
                            });
                        }
                        bg.has_cron = bg.timers.iter().any(|t| t.cron_expression.is_some());
                        if bg.active_task_ids.is_empty()
                            && !bg.has_cron
                            && bg.timers.is_empty()
                            && bg.tasks.is_empty()
                        {
                            bg.hold_until = None;
                            bg.timer_expected_fire_at = None;
                            bg.scheduled_in_current_turn = false;
                        }
                    }
                }
            } else if lower_tool == "manage_subagents" {
                if let Some(ref pv) = params_val {
                    if pv.get("Action").and_then(|v| v.as_str()) == Some("kill_all") {
                        bg.active_task_ids.clear();
                        bg.tasks.clear();
                    }
                }
            }

            for source in [tool_output, text_delta].into_iter().flatten() {
                if source
                    .to_ascii_lowercase()
                    .contains("background task with task id:")
                {
                    if let Some(tid) = extract_task_id_marker(source) {
                        bg.active_task_ids.insert(tid.clone());
                        bg.scheduled_in_current_turn = true;
                        bg.extend_hold(Duration::from_secs(900));
                        if let Some(ref sched_id) = schedule_timer_id {
                            if let Some(timer) = bg.timers.iter_mut().find(|t| &t.id == sched_id) {
                                timer.linked_task_id = Some(tid);
                            }
                        } else if !bg.tasks.iter().any(|t| t.task_id == tid) {
                            bg.tasks.push(TrackedBgTask {
                                task_id: tid,
                                tool_name: if tool_raw.is_empty() {
                                    "background_task".to_string()
                                } else {
                                    tool_raw.to_string()
                                },
                                label: extract_bg_task_label(tool_raw, params_val.as_ref()),
                                started_at_ms: now_ms(),
                            });
                        }
                    }
                }
            }
        }

        let next = bg.snapshot_public();
        (prev != next).then_some(next)
    };

    if let Some((timers, tasks, holding)) = emission {
        sink(FrontendStreamEvent::BackgroundActivity {
            local_id: local_id.to_string(),
            timers,
            tasks,
            holding,
        });
    }
}

fn finalize_bg_hold_on_result(
    bg_hold: &StdMutex<BackgroundHoldState>,
    sink: &EventSink,
    local_id: &str,
) {
    let emission = {
        let Ok(mut bg) = bg_hold.lock() else {
            return;
        };
        let prev = bg.snapshot_public();
        let scheduled_here = std::mem::replace(&mut bg.scheduled_in_current_turn, false);
        if !scheduled_here {
            let now = Instant::now();
            bg.timers.retain(|t| {
                t.cron_expression.is_some()
                    || t.fire_instant.map(|f| f > now).unwrap_or(false)
            });
            bg.has_cron = bg.timers.iter().any(|t| t.cron_expression.is_some());
            if !bg.has_cron && bg.active_task_ids.is_empty() {
                let timer_due = bg
                    .timer_expected_fire_at
                    .map(|fire_at| now >= fire_at)
                    .unwrap_or(true);
                if timer_due {
                    bg.hold_until = None;
                    bg.timer_expected_fire_at = None;
                    bg.tasks.clear();
                }
            }
        }
        let next = bg.snapshot_public();
        (prev != next).then_some(next)
    };

    if let Some((timers, tasks, holding)) = emission {
        sink(FrontendStreamEvent::BackgroundActivity {
            local_id: local_id.to_string(),
            timers,
            tasks,
            holding,
        });
    }
}

fn start_autonomous_turn(
    storage: &Storage,
    sink: &EventSink,
    local_id: &str,
    pid: u32,
    current_turn_ids: &StdMutex<HashMap<String, String>>,
    user_label: String,
) -> InFlightTurn {
    let turn_id = Uuid::new_v4().to_string();
    let ts = now_ms();
    if let Ok(mut tids) = current_turn_ids.lock() {
        tids.insert(local_id.to_string(), turn_id.clone());
    }
    if let Ok(mut tr) = storage.load_transcript(local_id) {
        tr.turns.push(TurnRecord {
            turn_id: turn_id.clone(),
            user_text: user_label.clone(),
            created_at_ms: ts,
            steps: Vec::new(),
            usage: None,
            denied_actions: Vec::new(),
        });
        let _ = storage.save_transcript(&tr);
    }
    if let Ok(Some(mut meta)) = storage.get_conversation(local_id) {
        meta.is_running = true;
        meta.updated_at_ms = ts;
        if let Ok(updated) = storage.update_conversation(meta) {
            sink(FrontendStreamEvent::ConversationUpdated {
                conversation: updated,
            });
        }
    }
    sink(FrontendStreamEvent::TurnStarted {
        local_id: local_id.to_string(),
        turn_id: turn_id.clone(),
        pid,
        user_text: Some(user_label),
    });
    InFlightTurn {
        turn_id,
        steps: Vec::new(),
    }
}

fn finalize_abandoned_turn(
    storage: &Storage,
    sink: &EventSink,
    local_id: &str,
    mut unfinished: InFlightTurn,
    was_cancelled: bool,
    err_msg: Option<String>,
    current_turn_ids: Option<&StdMutex<HashMap<String, String>>>,
) {
    for s in &mut unfinished.steps {
        if s.status == StepStatus::Active {
            s.status = if was_cancelled {
                StepStatus::Done
            } else {
                StepStatus::Error
            };
        }
    }
    let final_error = if was_cancelled {
        Some("Generation stopped by user.".to_string())
    } else {
        Some(
            err_msg
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| "agy process exited unexpectedly".to_string()),
        )
    };
    let final_status = if was_cancelled {
        "INTERRUPTED".to_string()
    } else {
        "ERROR".to_string()
    };

    if !was_cancelled && unfinished.steps.is_empty() {
        if let Ok(mut tr) = storage.load_transcript(local_id) {
            let before = tr.turns.len();
            tr.turns.retain(|t| t.turn_id != unfinished.turn_id);
            if tr.turns.len() != before {
                let _ = storage.save_transcript(&tr);
            }
        }
        let should_clear = current_turn_ids
            .and_then(|m| m.lock().ok())
            .map(|mut map| {
                let is_cur = map.get(local_id).map(|id| id == &unfinished.turn_id).unwrap_or(true);
                if is_cur {
                    map.remove(local_id);
                }
                is_cur
            })
            .unwrap_or(true);
        if should_clear {
            if let Ok(Some(mut meta)) = storage.get_conversation(local_id) {
                if meta.is_running {
                    meta.is_running = false;
                    meta.updated_at_ms = now_ms();
                    let _ = storage.update_conversation(meta);
                }
            }
        }
    } else {
        persist_finished_turn(
            storage,
            local_id,
            &unfinished.turn_id,
            unfinished.steps,
            None,
            Vec::new(),
            None,
            current_turn_ids,
        );
    }

    sink(FrontendStreamEvent::TurnFinished {
        local_id: local_id.to_string(),
        turn_id: unfinished.turn_id,
        status: final_status,
        usage: None,
        denied_actions: Vec::new(),
        error: final_error,
    });
}

async fn resolve_ai_conversation_title(
    storage: Arc<Storage>,
    sink: EventSink,
    local_id: String,
    agy_bin: PathBuf,
    agy_conv_id: Option<String>,
    user_prompt: String,
) {
    let Ok(Some(meta_now)) = storage.get_conversation(&local_id) else {
        return;
    };
    if meta_now.title_source != "provisional" {
        return;
    }

    let agy_id_lookup = agy_conv_id.or(meta_now.agy_conversation_id);
    if let Some(ref cid) = agy_id_lookup {
        let cid_owned = cid.clone();
        if let Ok(Some(db_title)) = tokio::task::spawn_blocking(move || {
            let dirs = discover_gemini_dirs();
            lookup_agy_summary_title(&dirs, &cid_owned)
        })
        .await
        {
            apply_ai_title(&storage, &sink, &local_id, db_title);
            return;
        }
        tokio::time::sleep(Duration::from_millis(1200)).await;
        let cid_retry = cid.clone();
        if let Ok(Some(db_title)) = tokio::task::spawn_blocking(move || {
            let dirs = discover_gemini_dirs();
            lookup_agy_summary_title(&dirs, &cid_retry)
        })
        .await
        {
            apply_ai_title(&storage, &sink, &local_id, db_title);
            return;
        }
    }

    // Re-check before invoking fallback CLI in case user renamed while waiting
    let Ok(Some(meta_recheck)) = storage.get_conversation(&local_id) else {
        return;
    };
    if meta_recheck.title_source != "provisional" {
        return;
    }

    // Never spawn external `-p` on mock test binaries unless explicitly named for title tests
    let bin_name = agy_bin
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if bin_name.contains("fake_agy") {
        return;
    }

    let snippet: String = user_prompt.trim().chars().take(400).collect();
    let prompt_arg = format!(
        "Generate a concise 3 to 6 word title (plain text only, no quotes, no trailing period) summarizing this user request:\n{}",
        snippet
    );
    let mut cmd = Command::new(&agy_bin);
    cmd.args([
        "-p",
        &prompt_arg,
        "--no-server",
        "--disable-slash-commands",
        "--model",
        "gemini-4-hydrogen-low",
        "--output-format",
        "text",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);
    configure_no_window(&mut cmd);

    let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(12), cmd.output()).await else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let raw_out = String::from_utf8_lossy(&output.stdout);
    let cleaned = strip_ansi_and_spinners(&raw_out);
    if let Some(title) = clean_generated_title(&cleaned) {
        apply_ai_title(&storage, &sink, &local_id, title);
    }
}

fn apply_ai_title(storage: &Storage, sink: &EventSink, local_id: &str, new_title: String) {
    let Ok(Some(mut meta)) = storage.get_conversation(local_id) else {
        return;
    };
    if meta.title_source == "user" || new_title.trim().is_empty() {
        return;
    }
    meta.title = new_title;
    meta.title_source = "ai".to_string();
    if let Ok(updated) = storage.update_conversation(meta) {
        sink(FrontendStreamEvent::ConversationUpdated {
            conversation: updated,
        });
    }
}

impl SessionManager {
    pub fn new(storage: Arc<Storage>, sink: EventSink) -> Self {
        Self {
            storage,
            sink,
            sessions: Arc::new(Mutex::new(HashMap::new())),
            conv_locks: Arc::new(StdMutex::new(HashMap::new())),
            current_turn_ids: Arc::new(StdMutex::new(HashMap::new())),
        }
    }

    pub fn forget_conversation(&self, local_id: &str) {
        if let Ok(mut map) = self.conv_locks.lock() {
            map.remove(local_id);
        }
        if let Ok(mut tids) = self.current_turn_ids.lock() {
            tids.remove(local_id);
        }
    }

    fn conv_lock(&self, local_id: &str) -> Arc<Mutex<()>> {
        let mut map = self.conv_locks.lock().expect("conv_locks mutex poisoned");
        map.entry(local_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    pub async fn active_pid(&self, local_id: &str) -> Option<u32> {
        let guard = self.sessions.lock().await;
        let wp = guard.get(local_id)?;
        if wp.alive.load(Ordering::SeqCst) {
            Some(wp.pid)
        } else {
            None
        }
    }

    pub async fn active_turn_id(&self, local_id: &str) -> Option<String> {
        let active_arc = {
            let guard = self.sessions.lock().await;
            guard.get(local_id)?.active_turn.clone()
        };
        let guard = active_arc.lock().await;
        guard.as_ref().map(|t| t.turn_id.clone())
    }

    pub async fn active_turn_snapshot(&self, local_id: &str) -> Option<(String, Vec<StepRecord>)> {
        let active_arc = {
            let guard = self.sessions.lock().await;
            guard.get(local_id)?.active_turn.clone()
        };
        let guard = active_arc.lock().await;
        guard
            .as_ref()
            .map(|t| (t.turn_id.clone(), t.steps.clone()))
    }

    pub async fn stop_active(&self, local_id: &str) -> Result<(), String> {
        let conv_mutex = self.conv_lock(local_id);
        let _conv_guard = conv_mutex.lock().await;
        let maybe_proc = {
            let mut guard = self.sessions.lock().await;
            guard.remove(local_id)
        };

        if let Some(wp) = maybe_proc {
            Self::terminate_warm(
                wp,
                true,
                &self.sink,
                &self.storage,
                Some(&self.current_turn_ids),
            )
            .await;
            return Ok(());
        }

        if let Ok(Some(mut meta)) = self.storage.get_conversation(local_id) {
            if meta.is_running {
                meta.is_running = false;
                meta.updated_at_ms = now_ms();
                if let Ok(updated) = self.storage.update_conversation(meta) {
                    (self.sink)(FrontendStreamEvent::ConversationUpdated {
                        conversation: updated,
                    });
                }
            }
        }
        Ok(())
    }

    pub async fn shutdown_all(&self) {
        let drained: Vec<WarmProcess> = {
            let mut guard = self.sessions.lock().await;
            guard.drain().map(|(_, wp)| wp).collect()
        };
        for wp in drained {
            Self::terminate_warm(
                wp,
                true,
                &self.sink,
                &self.storage,
                Some(&self.current_turn_ids),
            )
            .await;
        }
    }

    /// Terminates any warm `agy` processes that have no turn in flight to free RAM immediately.
    pub async fn reap_all_idle(&self) {
        let mut to_reap = Vec::new();
        {
            let mut guard = self.sessions.lock().await;
            let idle_ids: Vec<String> = guard
                .iter()
                .filter_map(|(cid, wp)| {
                    let is_idle = wp
                        .active_turn
                        .try_lock()
                        .map(|g| g.is_none())
                        .unwrap_or(false);
                    (is_idle && !wp.is_holding_background()).then(|| cid.clone())
                })
                .collect();
            for cid in idle_ids {
                if let Some(wp) = guard.remove(&cid) {
                    to_reap.push(wp);
                }
            }
        }
        for wp in to_reap {
            Self::terminate_warm(
                wp,
                true,
                &self.sink,
                &self.storage,
                Some(&self.current_turn_ids),
            )
            .await;
        }
    }

    async fn terminate_warm(
        wp: WarmProcess,
        mark_cancelled: bool,
        sink: &EventSink,
        storage: &Storage,
        current_turn_ids: Option<&StdMutex<HashMap<String, String>>>,
    ) {
        let had_bg = wp
            .bg_hold
            .lock()
            .map(|mut bg| {
                let had = bg.is_holding() || !bg.timers.is_empty() || !bg.tasks.is_empty();
                bg.clear();
                had
            })
            .unwrap_or(false);
        if had_bg {
            sink(FrontendStreamEvent::BackgroundActivity {
                local_id: wp.key.local_id.clone(),
                timers: Vec::new(),
                tasks: Vec::new(),
                holding: false,
            });
        }
        if mark_cancelled {
            wp.cancelled.store(true, Ordering::SeqCst);
        }
        let was_alive = wp.alive.swap(false, Ordering::SeqCst);
        wp.has_stdin.store(false, Ordering::SeqCst);
        drop(wp.stdin.lock().await.take());
        if was_alive {
            let pid = wp.pid;
            let _ = tokio::task::spawn_blocking(move || kill_process_tree(pid)).await;
            let mut child = wp.child.lock().await;
            let _ = child.kill().await;
        }
        if let Some(unfinished) = wp.active_turn.lock().await.take() {
            finalize_abandoned_turn(
                storage,
                sink,
                &wp.key.local_id,
                unfinished,
                mark_cancelled,
                None,
                current_turn_ids,
            );
        }
    }

    async fn evict_excess_idle_sessions(&self, keep_local_id: &str) {
        let mut to_evict = Vec::new();
        {
            let mut guard = self.sessions.lock().await;
            let mut idle_candidates: Vec<(String, Instant)> = Vec::new();
            for (cid, wp) in guard.iter() {
                if cid == keep_local_id {
                    continue;
                }
                let is_idle = wp
                    .active_turn
                    .try_lock()
                    .map(|g| g.is_none())
                    .unwrap_or(false);
                if is_idle && !wp.is_holding_background() {
                    let ts = wp
                        .last_activity
                        .lock()
                        .map(|t| *t)
                        .unwrap_or_else(|_| Instant::now());
                    idle_candidates.push((cid.clone(), ts));
                }
            }
            if idle_candidates.len() >= MAX_IDLE_SESSIONS {
                idle_candidates.sort_by_key(|(_, ts)| *ts);
                let remove_count = idle_candidates.len() + 1 - MAX_IDLE_SESSIONS;
                for (cid, _) in idle_candidates.into_iter().take(remove_count) {
                    if let Some(wp) = guard.remove(&cid) {
                        to_evict.push(wp);
                    }
                }
            }
        }
        for wp in to_evict {
            Self::terminate_warm(
                wp,
                true,
                &self.sink,
                &self.storage,
                Some(&self.current_turn_ids),
            )
            .await;
        }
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
            additional_dirs: conv.additional_dirs.clone(),
            agent: conv.agent.clone(),
        };
        Ok((agy_bin, conv, desired_key))
    }

    pub async fn prewarm(&self, local_id: String) -> Result<(), String> {
        let conv_mutex = self.conv_lock(&local_id);
        let _conv_guard = conv_mutex.lock().await;
        let Ok((agy_bin, conv, desired_key)) = self.prepare_session_target(&local_id, None) else {
            return Ok(());
        };

        let existing_old = {
            let mut guard = self.sessions.lock().await;
            if let Some(existing) = guard.get(&local_id) {
                let busy = existing
                    .active_turn
                    .try_lock()
                    .map(|g| g.is_some())
                    .unwrap_or(true);
                if existing.alive.load(Ordering::SeqCst)
                    && existing.has_stdin.load(Ordering::SeqCst)
                    && (existing.key == desired_key || busy)
                {
                    if let Ok(mut last) = existing.last_activity.lock() {
                        *last = Instant::now();
                    }
                    return Ok(());
                }
                guard.remove(&local_id)
            } else {
                None
            }
        };
        if let Some(old) = existing_old {
            Self::terminate_warm(
                old,
                true,
                &self.sink,
                &self.storage,
                Some(&self.current_turn_ids),
            )
            .await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.evict_excess_idle_sessions(&local_id).await;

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
        self.sessions.lock().await.insert(local_id, wp);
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

        let conv_mutex = self.conv_lock(&local_id);
        let _conv_guard = conv_mutex.lock().await;
        let settings = self.storage.load_settings()?;
        let (agy_bin, mut conv, desired_key) =
            self.prepare_session_target(&local_id, mode_override)?;

        enum SlotAction {
            Reuse,
            BusyImmediate,
            ReplaceOld,
            SpawnNew,
        }

        let action = {
            let guard = self.sessions.lock().await;
            match guard.get(&local_id) {
                Some(existing)
                    if existing.alive.load(Ordering::SeqCst)
                        && existing.key == desired_key
                        && existing.has_stdin.load(Ordering::SeqCst) =>
                {
                    let is_busy = existing.active_turn.lock().await.is_some();
                    if is_busy {
                        if settings.queue_mode == crate::models::QueueMode::Immediate {
                            SlotAction::BusyImmediate
                        } else {
                            return Err("A turn is already in progress for this conversation".to_string());
                        }
                    } else {
                        SlotAction::Reuse
                    }
                }
                Some(_) => SlotAction::ReplaceOld,
                None => SlotAction::SpawnNew,
            }
        };

        let mut imported_from_ide = false;
        if !matches!(action, SlotAction::Reuse) {
            let old = self.sessions.lock().await.remove(&local_id);
            if let Some(old_wp) = old {
                Self::terminate_warm(
                    old_wp,
                    true,
                    &self.sink,
                    &self.storage,
                    Some(&self.current_turn_ids),
                )
                .await;
                let delay = if matches!(action, SlotAction::BusyImmediate) {
                    35
                } else {
                    20
                };
                tokio::time::sleep(Duration::from_millis(delay)).await;
                if let Some(fresh_conv) = self.storage.get_conversation(&local_id)? {
                    conv = fresh_conv;
                }
            }
            self.evict_excess_idle_sessions(&local_id).await;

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
                .spawn_warm_process(&agy_bin, desired_key.clone(), conv.agy_conversation_id.as_deref())
                .await?;
            self.sessions.lock().await.insert(local_id.clone(), wp);
        }

        let turn_id = Uuid::new_v4().to_string();
        let ts = now_ms();
        if let Ok(mut tids) = self.current_turn_ids.lock() {
            tids.insert(local_id.clone(), turn_id.clone());
        }

        // Update title provisionally on first prompt & record turn now that warm process is ready
        let mut transcript = self.storage.load_transcript(&local_id)?;
        if imported_from_ide {
            transcript.turns.retain(|t| !t.steps.is_empty());
        }
        if transcript.turns.is_empty()
            && (conv.title == "New Conversation" || conv.title_source == "new")
        {
            conv.title = derive_auto_title(trimmed_prompt);
            conv.title_source = "provisional".to_string();
        }
        conv.is_running = true;
        conv.updated_at_ms = ts;
        conv = self.storage.update_conversation(conv)?;
        (self.sink)(FrontendStreamEvent::ConversationUpdated {
            conversation: conv.clone(),
        });

        transcript.turns.push(TurnRecord {
            turn_id: turn_id.clone(),
            user_text: prompt.clone(),
            created_at_ms: ts,
            steps: Vec::new(),
            usage: None,
            denied_actions: Vec::new(),
        });
        self.storage.save_transcript(&transcript)?;

        // Ensure warm slot exists (if watchdog evicted an idle slot during I/O, respawn cleanly)
        let (stdin_arc, pid) = {
            let need_respawn = {
                let guard = self.sessions.lock().await;
                guard
                    .get(&local_id)
                    .map(|wp| !wp.alive.load(Ordering::SeqCst) || !wp.has_stdin.load(Ordering::SeqCst))
                    .unwrap_or(true)
            };
            if need_respawn {
                let wp = self
                    .spawn_warm_process(&agy_bin, desired_key, conv.agy_conversation_id.as_deref())
                    .await?;
                self.sessions.lock().await.insert(local_id.clone(), wp);
            }
            let guard = self.sessions.lock().await;
            let wp = guard
                .get(&local_id)
                .ok_or_else(|| "Warm session unavailable after spawn".to_string())?;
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
            (wp.stdin.clone(), wp.pid)
        };

        (self.sink)(FrontendStreamEvent::TurnStarted {
            local_id: local_id.clone(),
            turn_id: turn_id.clone(),
            pid,
            user_text: None,
        });

        let payload = format_user_turn_ndjson(&prompt);
        let write_res = {
            let mut stdin_guard = stdin_arc.lock().await;
            match stdin_guard.as_mut() {
                Some(stdin) => {
                    let wr = stdin.write_all(payload.as_bytes()).await;
                    if wr.is_ok() {
                        stdin.flush().await
                    } else {
                        wr
                    }
                }
                None => Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "agy stdin closed",
                )),
            }
        };

        if let Err(e) = write_res {
            if let Some(old) = self.sessions.lock().await.remove(&local_id) {
                Self::terminate_warm(
                    old,
                    false,
                    &self.sink,
                    &self.storage,
                    Some(&self.current_turn_ids),
                )
                .await;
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
        let args = build_session_args_with_context(
            &key.model,
            &key.effort,
            key.mode,
            key.sandbox,
            key.remote_control,
            agy_conv_id,
            &key.additional_dirs,
            key.agent.as_deref(),
        );

        let mut cmd = Command::new(agy_bin);
        cmd.args(&args)
            .current_dir(&key.cwd)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        cmd.process_group(0);
        configure_no_window(&mut cmd);

        let agy_bin_owned = agy_bin.to_path_buf();

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn agy ({}): {e}", agy_bin.display()))?;

        let pid = child.id().unwrap_or(0);
        let stdin_raw = child
            .stdin
            .take()
            .ok_or_else(|| "Failed capturing agy stdin".to_string())?;
        let stdin_arc = Arc::new(Mutex::new(Some(stdin_raw)));
        let has_stdin = Arc::new(AtomicBool::new(true));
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
        let bg_hold = Arc::new(StdMutex::new(BackgroundHoldState::default()));
        let bg_hold_out = bg_hold.clone();
        let bg_hold_watch = bg_hold.clone();
        let current_tids_out = self.current_turn_ids.clone();
        let current_tids_watch = self.current_turn_ids.clone();
        let conv_lock_watch = self.conv_lock(&key.local_id);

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
                            update_bg_hold_on_step(
                                &bg_hold_out,
                                &sink,
                                &local_id,
                                step_index,
                                &step_type,
                                tool_name.as_deref(),
                                tool_params_json.as_deref(),
                                tool_output.as_deref(),
                                text_delta.as_deref(),
                            );
                            let mut turn_guard = active_turn_clone.lock().await;
                            if step_type == "user_input" {
                                if turn_guard.is_none()
                                    && is_autonomous_wakeup_input(text_delta.as_deref())
                                {
                                    let label =
                                        format_autonomous_wakeup_label(text_delta.as_deref());
                                    *turn_guard = Some(start_autonomous_turn(
                                        &storage,
                                        &sink,
                                        &local_id,
                                        pid,
                                        &current_tids_out,
                                        label,
                                    ));
                                }
                                continue;
                            }
                            if turn_guard.is_none() {
                                *turn_guard = Some(start_autonomous_turn(
                                    &storage,
                                    &sink,
                                    &local_id,
                                    pid,
                                    &current_tids_out,
                                    "⏱ Scheduled / background wakeup".to_string(),
                                ));
                            }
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
                            finalize_bg_hold_on_result(&bg_hold_out, &sink, &local_id);
                            let mut finished = active_turn_clone.lock().await.take();
                            if finished.is_none() && !response.trim().is_empty() {
                                finished = Some(start_autonomous_turn(
                                    &storage,
                                    &sink,
                                    &local_id,
                                    pid,
                                    &current_tids_out,
                                    "⏱ Scheduled / background wakeup".to_string(),
                                ));
                            }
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

                                let is_success = status.eq_ignore_ascii_case("SUCCESS");
                                let bound_agy_id = conversation_id.clone();
                                let turn_user_text = storage
                                    .load_transcript(&local_id)
                                    .ok()
                                    .and_then(|tr| {
                                        tr.turns
                                            .into_iter()
                                            .find(|t| t.turn_id == turn_state.turn_id)
                                            .map(|t| t.user_text)
                                    })
                                    .unwrap_or_default();

                                persist_finished_turn(
                                    &storage,
                                    &local_id,
                                    &turn_state.turn_id,
                                    turn_state.steps,
                                    usage.clone(),
                                    denied_actions.clone(),
                                    conversation_id,
                                    Some(&current_tids_out),
                                );

                                sink(FrontendStreamEvent::TurnFinished {
                                    local_id: local_id.clone(),
                                    turn_id: turn_state.turn_id,
                                    status,
                                    usage,
                                    denied_actions,
                                    error,
                                });

                                if is_success {
                                    let st_title = storage.clone();
                                    let sk_title = sink.clone();
                                    let lid_title = local_id.clone();
                                    let bin_title = agy_bin_owned.clone();
                                    tokio::spawn(async move {
                                        resolve_ai_conversation_title(
                                            st_title,
                                            sk_title,
                                            lid_title,
                                            bin_title,
                                            bound_agy_id,
                                            turn_user_text,
                                        )
                                        .await;
                                    });
                                }
                            }
                        }
                    }
                }

                // Child stdout hit EOF
                alive_clone.store(false, Ordering::SeqCst);
                if let Some(handle) = stderr_handle {
                    let _ = tokio::time::timeout(Duration::from_millis(500), handle).await;
                }
                let exit_status = child_clone.lock().await.wait().await.ok();
                if let Some(unfinished) = active_turn_clone.lock().await.take() {
                    let was_cancelled = cancelled_clone.load(Ordering::SeqCst);
                    let err_msg = if was_cancelled {
                        None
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
                    finalize_abandoned_turn(
                        &storage,
                        &sink,
                        &local_id,
                        unfinished,
                        was_cancelled,
                        err_msg,
                        Some(&current_tids_out),
                    );
                }
            });
        }

        // 15s unified watchdog: detects dead child processes, silent stalls (45s warn / 60s stalled), and 5m idle reaper
        {
            let sessions_map = self.sessions.clone();
            let storage_watch = self.storage.clone();
            let sink_watch = self.sink.clone();
            let local_id_watch = key.local_id.clone();
            let alive_watch = alive.clone();
            let last_watch = last_activity.clone();
            let active_watch = active_turn.clone();
            let child_watch = child_arc.clone();
            let stderr_watch = last_stderr.clone();
            let cancelled_watch = cancelled.clone();
            let target_pid = pid;
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(WATCHDOG_INTERVAL).await;
                    if !alive_watch.load(Ordering::SeqCst) {
                        break;
                    }
                    let active_snapshot = {
                        let guard = active_watch.lock().await;
                        guard
                            .as_ref()
                            .map(|t| (t.turn_id.clone(), t.steps.clone()))
                    };

                    if let Some((active_tid, active_steps)) = active_snapshot {
                        let exited_status = {
                            let mut c = child_watch.lock().await;
                            c.try_wait().ok().flatten()
                        };
                        if let Some(st) = exited_status {
                            alive_watch.store(false, Ordering::SeqCst);
                            let was_cancelled = cancelled_watch.load(Ordering::SeqCst);
                            let clear_bg = bg_hold_watch
                                .lock()
                                .map(|mut bg| {
                                    let had = bg.is_holding()
                                        || !bg.timers.is_empty()
                                        || !bg.tasks.is_empty();
                                    bg.clear();
                                    had
                                })
                                .unwrap_or(false);
                            if clear_bg {
                                sink_watch(FrontendStreamEvent::BackgroundActivity {
                                    local_id: local_id_watch.clone(),
                                    timers: Vec::new(),
                                    tasks: Vec::new(),
                                    holding: false,
                                });
                            }
                            if let Some(unfinished) = active_watch.lock().await.take() {
                                let stderr_tail = stderr_watch
                                    .lock()
                                    .ok()
                                    .map(|s| s.clone())
                                    .unwrap_or_default();
                                let msg = if !stderr_tail.is_empty() {
                                    Some(stderr_tail)
                                } else {
                                    Some(format!("agy process exited unexpectedly ({st})"))
                                };
                                finalize_abandoned_turn(
                                    &storage_watch,
                                    &sink_watch,
                                    &local_id_watch,
                                    unfinished,
                                    was_cancelled,
                                    msg,
                                    Some(&current_tids_watch),
                                );
                            }
                            let mut map_guard = sessions_map.lock().await;
                            if map_guard
                                .get(&local_id_watch)
                                .map(|w| w.pid == target_pid)
                                .unwrap_or(false)
                            {
                                map_guard.remove(&local_id_watch);
                            }
                            break;
                        }

                        let idle_secs = last_watch
                            .lock()
                            .map(|t| t.elapsed().as_secs())
                            .unwrap_or(0);
                        let holding_bg = bg_hold_watch
                            .lock()
                            .map(|bg| bg.is_holding())
                            .unwrap_or(false);
                        if idle_secs >= STALL_WARN_SECS {
                            sink_watch(FrontendStreamEvent::TurnHeartbeat {
                                local_id: local_id_watch.clone(),
                                turn_id: active_tid,
                                idle_seconds: idle_secs,
                                is_stalled: should_flag_turn_stalled(
                                    &active_steps,
                                    holding_bg,
                                    idle_secs,
                                ),
                            });
                        }
                        continue;
                    }

                    let exited_idle = {
                        let mut c = child_watch.lock().await;
                        c.try_wait().ok().flatten()
                    };
                    if exited_idle.is_some() {
                        alive_watch.store(false, Ordering::SeqCst);
                        let clear_bg = bg_hold_watch
                            .lock()
                            .map(|mut bg| {
                                let had = bg.is_holding()
                                    || !bg.timers.is_empty()
                                    || !bg.tasks.is_empty();
                                bg.clear();
                                had
                            })
                            .unwrap_or(false);
                        if clear_bg {
                            sink_watch(FrontendStreamEvent::BackgroundActivity {
                                local_id: local_id_watch.clone(),
                                timers: Vec::new(),
                                tasks: Vec::new(),
                                holding: false,
                            });
                        }
                        let mut map_guard = sessions_map.lock().await;
                        if map_guard
                            .get(&local_id_watch)
                            .map(|w| w.pid == target_pid)
                            .unwrap_or(false)
                        {
                            map_guard.remove(&local_id_watch);
                        }
                        break;
                    }

                    let elapsed = last_watch
                        .lock()
                        .map(|t| t.elapsed())
                        .unwrap_or(Duration::ZERO);
                    let (holding_bg, stale_cleared) = bg_hold_watch
                        .lock()
                        .map(|mut bg| {
                            let holding = bg.is_holding();
                            if !holding && (!bg.timers.is_empty() || !bg.tasks.is_empty()) {
                                bg.clear();
                                (false, true)
                            } else {
                                (holding, false)
                            }
                        })
                        .unwrap_or((false, false));
                    if stale_cleared {
                        sink_watch(FrontendStreamEvent::BackgroundActivity {
                            local_id: local_id_watch.clone(),
                            timers: Vec::new(),
                            tasks: Vec::new(),
                            holding: false,
                        });
                    }
                    if !holding_bg && elapsed >= IDLE_TIMEOUT {
                        let Ok(_conv_busy) = conv_lock_watch.try_lock() else {
                            continue;
                        };
                        let evicted = {
                            let mut guard = sessions_map.lock().await;
                            if guard
                                .get(&local_id_watch)
                                .map(|w| w.pid == target_pid)
                                .unwrap_or(false)
                            {
                                guard.remove(&local_id_watch)
                            } else {
                                None
                            }
                        };
                        if let Some(wp) = evicted {
                            SessionManager::terminate_warm(
                                wp,
                                true,
                                &sink_watch,
                                &storage_watch,
                                Some(&current_tids_watch),
                            )
                            .await;
                        }
                        break;
                    }
                }
            });
        }

        Ok(WarmProcess {
            key,
            pid,
            stdin: stdin_arc,
            has_stdin,
            child: child_arc,
            active_turn,
            last_activity,
            cancelled,
            alive,
            bg_hold,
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
    current_turn_ids: Option<&StdMutex<HashMap<String, String>>>,
) {
    if let Ok(mut transcript) = storage.load_transcript(local_id) {
        if let Some(turn) = transcript.turns.iter_mut().find(|t| t.turn_id == turn_id) {
            turn.steps = steps;
            turn.usage = usage.clone();
            turn.denied_actions = denied_actions;
            let _ = storage.save_transcript(&transcript);
        }
    }
    let should_clear_running = current_turn_ids
        .and_then(|m| m.lock().ok())
        .map(|mut map| {
            let is_cur = map.get(local_id).map(|id| id == turn_id).unwrap_or(true);
            if is_cur {
                map.remove(local_id);
            }
            is_cur
        })
        .unwrap_or(true);
    if let Ok(Some(mut meta)) = storage.get_conversation(local_id) {
        if should_clear_running {
            meta.is_running = false;
        }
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
            tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv()).await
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
            tokio::time::timeout(std::time::Duration::from_secs(8), rx.recv()).await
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
            tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv()).await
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
            tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv()).await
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

    #[tokio::test]
    async fn test_multitask_two_conversations_run_concurrently_without_killing_each_other() {
        let dir = tempdir().unwrap();
        let script = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_multitask",
            r#"use std::io::{self, BufRead, Write};
use std::time::Duration;
fn main() {
    let mut out = io::stdout();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
    if line.contains("SLOW_A") {
        writeln!(out, "{{\"event\":\"init\",\"conversation_id\":\"agy-a\",\"init\":{{}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"ACTIVE\",\"step_type\":\"thinking\",\"thought_delta\":\"working A\"}}}}").unwrap();
        out.flush().unwrap();
        std::thread::sleep(Duration::from_millis(350));
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":2,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"Finished A\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-a\",\"status\":\"SUCCESS\",\"response\":\"Finished A\"}}}}").unwrap();
        out.flush().unwrap();
    } else {
        writeln!(out, "{{\"event\":\"init\",\"conversation_id\":\"agy-b\",\"init\":{{}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"Finished B\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-b\",\"status\":\"SUCCESS\",\"response\":\"Finished B\"}}}}").unwrap();
        out.flush().unwrap();
    }
    std::thread::sleep(Duration::from_millis(200));
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(script.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();

        let conv_a = store
            .create_conversation(None, "New Conversation", "gemini-4-carbon-low", "low", ExecutionMode::Turbo)
            .unwrap();
        let conv_b = store
            .create_conversation(None, "New Conversation", "gemini-4-carbon-low", "low", ExecutionMode::Turbo)
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store.clone(),
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );

        mgr.send_turn(conv_a.local_id.clone(), "SLOW_A task".into(), None).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        mgr.prewarm(conv_b.local_id.clone()).await.unwrap();
        mgr.send_turn(conv_b.local_id.clone(), "FAST_B task".into(), None).await.unwrap();

        let mut finished_ids = Vec::new();
        while finished_ids.len() < 2 {
            let ev = tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv())
                .await
                .expect("both concurrent turns must finish cleanly")
                .unwrap();
            if let FrontendStreamEvent::TurnFinished { local_id, status, .. } = ev {
                assert_eq!(status, "SUCCESS");
                finished_ids.push(local_id);
            }
        }
        assert!(finished_ids.contains(&conv_a.local_id));
        assert!(finished_ids.contains(&conv_b.local_id));
    }

    #[tokio::test]
    async fn test_stop_active_emits_interrupted_immediately_even_if_descendant_holds_pipe() {
        let dir = tempdir().unwrap();
        let script = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_hang_stop",
            r#"use std::io::{self, BufRead, Write};
fn main() {
    let mut out = io::stdout();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
    writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"ACTIVE\",\"step_type\":\"thinking\",\"thought_delta\":\"hanging\"}}}}").unwrap();
    out.flush().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(60));
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(script.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();

        let conv = store
            .create_conversation(None, "Hang", "gemini-4-carbon-low", "low", ExecutionMode::Turbo)
            .unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store,
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );
        mgr.send_turn(conv.local_id.clone(), "Hang forever".into(), None).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        mgr.stop_active(&conv.local_id).await.unwrap();

        let mut saw_interrupted = false;
        while let Ok(Some(ev)) =
            tokio::time::timeout(std::time::Duration::from_secs(6), rx.recv()).await
        {
            if let FrontendStreamEvent::TurnFinished { status, .. } = ev {
                assert_eq!(status, "INTERRUPTED");
                saw_interrupted = true;
                break;
            }
        }
        assert!(saw_interrupted, "stop_active must immediately finalize and emit INTERRUPTED");
        assert!(mgr.active_turn_id(&conv.local_id).await.is_none());
    }

    #[test]
    fn test_clean_generated_title_strips_quotes_prefixes_and_markdown() {
        assert_eq!(
            clean_generated_title("\"Fix Sidebar Stall Indicator.\""),
            Some("Fix Sidebar Stall Indicator".to_string())
        );
        assert_eq!(
            clean_generated_title("# Title: `Add Universal Right Drawer`"),
            Some("Add Universal Right Drawer".to_string())
        );
        assert_eq!(clean_generated_title("   "), None);
    }

    #[tokio::test]
    async fn test_ai_title_resolution_upgrades_provisional_without_overwriting_user_rename() {
        let dir = tempdir().unwrap();
        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let conv = store
            .create_conversation(
                None,
                "New Conversation",
                "gemini-4-carbon-low",
                "low",
                ExecutionMode::Turbo,
            )
            .unwrap();
        assert_eq!(conv.title_source, "new");

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let sink: EventSink = Arc::new(move |e| {
            let _ = tx.send(e);
        });

        let mut meta = store.get_conversation(&conv.local_id).unwrap().unwrap();
        meta.title = "Implementasi drawer kanan...".to_string();
        meta.title_source = "provisional".to_string();
        store.update_conversation(meta).unwrap();

        apply_ai_title(&store, &sink, &conv.local_id, "Right Drawer File Viewer".into());
        let updated = store.get_conversation(&conv.local_id).unwrap().unwrap();
        assert_eq!(updated.title, "Right Drawer File Viewer");
        assert_eq!(updated.title_source, "ai");
        let ev = rx.recv().await.unwrap();
        assert!(matches!(ev, FrontendStreamEvent::ConversationUpdated { .. }));

        // Manual user rename must not be overwritten later by apply_ai_title
        let mut manual = updated;
        manual.title = "My Custom Name".to_string();
        manual.title_source = "user".to_string();
        store.update_conversation(manual).unwrap();
        apply_ai_title(&store, &sink, &conv.local_id, "Should Ignore AI Title".into());
        let final_meta = store.get_conversation(&conv.local_id).unwrap().unwrap();
        assert_eq!(final_meta.title, "My Custom Name");
    }

    #[tokio::test]
    async fn test_evicts_excess_idle_and_reap_all_idle_preserves_busy_turn() {
        let dir = tempdir().unwrap();
        let script = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_idle_cap",
            r#"use std::io::{self, BufRead, Write};
fn main() {
    let mut out = io::stdout();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
    if line.contains("BUSY_HANG") {
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"ACTIVE\",\"step_type\":\"thinking\",\"thought_delta\":\"working\"}}}}").unwrap();
        out.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(60));
    } else {
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"ok\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-idle\",\"status\":\"SUCCESS\",\"response\":\"ok\"}}}}").unwrap();
        out.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(script.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();

        let c1 = store.create_conversation(None, "Idle 1", "m", "l", ExecutionMode::Turbo).unwrap();
        let c2 = store.create_conversation(None, "Idle 2", "m", "l", ExecutionMode::Turbo).unwrap();
        let c3 = store.create_conversation(None, "Busy 3", "m", "l", ExecutionMode::Turbo).unwrap();

        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(store, Arc::new(move |e| { let _ = tx.send(e); }));

        mgr.prewarm(c1.local_id.clone()).await.unwrap();
        assert!(mgr.active_pid(&c1.local_id).await.is_some());

        // With MAX_IDLE_SESSIONS = 1, prewarming a 2nd idle session evicts c1 immediately
        mgr.prewarm(c2.local_id.clone()).await.unwrap();
        assert!(mgr.active_pid(&c1.local_id).await.is_none());
        assert!(mgr.active_pid(&c2.local_id).await.is_some());

        // Start busy turn in c3, then reap_all_idle must drop c2 while keeping c3 alive
        mgr.send_turn(c3.local_id.clone(), "BUSY_HANG".into(), None).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        mgr.reap_all_idle().await;
        assert!(mgr.active_pid(&c2.local_id).await.is_none());
        assert!(mgr.active_pid(&c3.local_id).await.is_some());

        mgr.shutdown_all().await;
    }

    #[tokio::test]
    async fn test_schedule_hold_survives_eviction_and_reap_and_handles_autonomous_wakeup() {
        let dir = tempdir().unwrap();
        let script = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_timer_wakeup",
            r#"use std::io::{self, BufRead, Write};
fn main() {
    let mut out = io::stdout();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
    if line.contains("SCHEDULE_WAIT") {
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"ACTIVE\",\"step_type\":\"tool\",\"tool_name\":\"schedule\",\"tool_info\":{{\"name\":\"schedule\",\"parameters\":{{\"DurationSeconds\":180,\"Prompt\":\"Check CI\"}},\"output\":\"Tool is running as a background task with task id: conv/task-77\"}}}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":2,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"Waiting on 3m timer.\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-t1\",\"status\":\"SUCCESS\",\"response\":\"Waiting on 3m timer.\"}}}}").unwrap();
        out.flush().unwrap();

        std::thread::sleep(std::time::Duration::from_millis(220));

        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":3,\"state\":\"DONE\",\"step_type\":\"user_input\",\"text_delta\":\"[Message] timestamp=2027-01-01T12:00:00Z sender=conv/task-77 priority=HIGH content=Check CI\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":4,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"Timer fired: all checks passed.\"}}}}").unwrap();
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-t1\",\"status\":\"SUCCESS\",\"response\":\"Timer fired: all checks passed.\"}}}}").unwrap();
        out.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(15));
    } else {
        writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-other\",\"status\":\"SUCCESS\",\"response\":\"ok\"}}}}").unwrap();
        out.flush().unwrap();
    }
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(script.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();

        let c_timer = store
            .create_conversation(None, "Timer Conv", "m", "l", ExecutionMode::Turbo)
            .unwrap();
        let c_other = store
            .create_conversation(None, "Other Conv", "m", "l", ExecutionMode::Turbo)
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store.clone(),
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );

        mgr.send_turn(c_timer.local_id.clone(), "SCHEDULE_WAIT".into(), None)
            .await
            .unwrap();

        // Wait for Turn 1 completion
        let mut turn1_done = false;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await {
            if matches!(ev, FrontendStreamEvent::TurnFinished { ref local_id, .. } if local_id == &c_timer.local_id)
            {
                turn1_done = true;
                break;
            }
        }
        assert!(turn1_done, "initial schedule turn must finish");

        // Switch to another idle session & trigger reap_all_idle; c_timer MUST stay alive!
        mgr.prewarm(c_other.local_id.clone()).await.unwrap();
        mgr.reap_all_idle().await;
        assert!(
            mgr.active_pid(&c_timer.local_id).await.is_some(),
            "conversation with active schedule/background task must survive eviction and reap_all_idle"
        );

        // Wait for autonomous timer wakeup turn to stream & finish
        let mut saw_wakeup_start = false;
        let mut saw_wakeup_text = false;
        let mut saw_wakeup_done = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
        while tokio::time::Instant::now() < deadline {
            if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
                match ev {
                    FrontendStreamEvent::TurnStarted {
                        ref local_id,
                        ref user_text,
                        ..
                    } if local_id == &c_timer.local_id && user_text.is_some() => {
                        saw_wakeup_start = true;
                    }
                    FrontendStreamEvent::StepDelta {
                        ref local_id,
                        ref step,
                        ..
                    } if local_id == &c_timer.local_id
                        && step.text.contains("Timer fired: all checks passed.") =>
                    {
                        saw_wakeup_text = true;
                    }
                    FrontendStreamEvent::TurnFinished { ref local_id, .. }
                        if local_id == &c_timer.local_id =>
                    {
                        saw_wakeup_done = true;
                        break;
                    }
                    _ => {}
                }
            }
        }
        assert!(saw_wakeup_start, "autonomous timer wakeup must emit TurnStarted");
        assert!(saw_wakeup_text, "autonomous timer wakeup must stream assistant response");
        assert!(saw_wakeup_done, "autonomous timer wakeup must emit TurnFinished");

        let tr = store.load_transcript(&c_timer.local_id).unwrap();
        assert_eq!(tr.turns.len(), 2, "transcript must contain both original and timer wakeup turns");
        assert!(tr.turns[1].user_text.starts_with("⏱ "));

        mgr.shutdown_all().await;
    }

    #[test]
    fn test_should_flag_turn_stalled_suppresses_active_tools_and_bg_holds() {
        let active_cmd = vec![StepRecord {
            step_index: 1,
            kind: StepKind::Tool,
            status: StepStatus::Active,
            text: String::new(),
            tool_name: Some("run_command".into()),
            tool_params_json: Some("{\"CommandLine\":\"cargo build\"}".into()),
            tool_output: None,
            error_message: None,
            duration_seconds: None,
        }];
        assert!(
            !should_flag_turn_stalled(&active_cmd, false, 120),
            "active running command must never trigger false stall alert"
        );
        assert!(
            !should_flag_turn_stalled(&[], true, 120),
            "active background hold/timer must never trigger false stall alert"
        );
        let done_cmd = vec![StepRecord {
            step_index: 1,
            kind: StepKind::Tool,
            status: StepStatus::Done,
            text: String::new(),
            tool_name: Some("run_command".into()),
            tool_params_json: None,
            tool_output: None,
            error_message: None,
            duration_seconds: Some(1.0),
        }];
        assert!(
            should_flag_turn_stalled(&done_cmd, false, 75),
            "genuinely silent turn with no active tool or background hold still flags stalled after 60s"
        );
        assert!(!should_flag_turn_stalled(&done_cmd, false, 45));
    }

    #[tokio::test]
    async fn test_emits_background_activity_lifecycle_for_schedule_and_background_task() {
        let dir = tempdir().unwrap();
        let script = crate::test_support::compile_mock_agy(
            dir.path(),
            "fake_agy_bg_activity",
            r#"use std::io::{self, BufRead, Write};
fn main() {
    let mut out = io::stdout();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
    writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":1,\"state\":\"ACTIVE\",\"step_type\":\"tool\",\"tool_name\":\"schedule\",\"tool_info\":{{\"name\":\"schedule\",\"parameters\":{{\"DurationSeconds\":180,\"Prompt\":\"Check build status\"}},\"output\":\"Tool is running as a background task with task id: conv/timer-1\"}}}}}}").unwrap();
    writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":2,\"state\":\"DONE\",\"step_type\":\"tool\",\"tool_name\":\"run_command\",\"tool_info\":{{\"name\":\"run_command\",\"parameters\":{{\"CommandLine\":\"cargo build --release\"}},\"output\":\"Tool is running as a background task with task id: conv/cmd-2\"}}}}}}").unwrap();
    writeln!(out, "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":3,\"state\":\"DONE\",\"step_type\":\"agent_response\",\"text_delta\":\"Waiting for timer and build.\"}}}}").unwrap();
    writeln!(out, "{{\"event\":\"result\",\"result\":{{\"conversation_id\":\"agy-bg1\",\"status\":\"SUCCESS\",\"response\":\"Waiting for timer and build.\"}}}}").unwrap();
    out.flush().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(10));
}"#,
        );

        let store = Arc::new(Storage::new(dir.path().join("data")).unwrap());
        let mut s = store.load_settings().unwrap();
        s.agy_path = Some(script.to_string_lossy().to_string());
        store.save_settings(&s).unwrap();

        let conv = store
            .create_conversation(None, "BG Conv", "m", "l", ExecutionMode::Turbo)
            .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr = SessionManager::new(
            store,
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        );

        mgr.send_turn(conv.local_id.clone(), "START".into(), None)
            .await
            .unwrap();

        let mut saw_timer_hold = false;
        let mut saw_task_hold = false;
        let mut saw_turn_done = false;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await {
            match ev {
                FrontendStreamEvent::BackgroundActivity {
                    ref local_id,
                    ref timers,
                    ref tasks,
                    holding,
                } if local_id == &conv.local_id && holding => {
                    if timers
                        .iter()
                        .any(|t| t.duration_seconds == Some(180) && t.label.contains("Check build status"))
                    {
                        saw_timer_hold = true;
                    }
                    if tasks.iter().any(|t| t.task_id == "conv/cmd-2") {
                        saw_task_hold = true;
                    }
                }
                FrontendStreamEvent::TurnFinished { ref local_id, .. }
                    if local_id == &conv.local_id =>
                {
                    saw_turn_done = true;
                    break;
                }
                _ => {}
            }
        }
        assert!(saw_turn_done);
        assert!(saw_timer_hold, "schedule must emit BackgroundActivity with timer metadata");
        assert!(saw_task_hold, "background task must emit BackgroundActivity with task metadata");

        mgr.stop_active(&conv.local_id).await.unwrap();
        let mut saw_cleared = false;
        while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
            if let FrontendStreamEvent::BackgroundActivity {
                ref local_id,
                ref timers,
                ref tasks,
                holding,
            } = ev
            {
                if local_id == &conv.local_id && !holding && timers.is_empty() && tasks.is_empty() {
                    saw_cleared = true;
                    break;
                }
            }
        }
        assert!(saw_cleared, "stop_active must clear active BackgroundActivity");
    }
}
