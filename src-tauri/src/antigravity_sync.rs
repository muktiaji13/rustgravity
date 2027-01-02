use crate::models::{
    BrainArtifactItem, BrainTaskLogItem, ConversationMeta, ConversationOverview,
    CustomizationPluginItem, CustomizationRuleItem, CustomizationSkillItem,
    CustomizationWorkflowItem, CustomizationsSnapshot, ExecutionMode, FilePreviewContent,
    McpServerItem, ModelTokenRow, Project, StepKind, StepRecord, StepStatus, SubagentSummaryItem,
    TokenAnalyticsSnapshot, TokenWindowTotals, Transcript, TurnRecord, UsageStats,
};
use crate::storage::{normalize_canonical_path, now_ms, Storage};
use rusqlite::{backup::Backup, Connection, OpenFlags};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

const TAIL_WINDOW_BYTES: u64 = 2 * 1024 * 1024;
const FULL_TRANSCRIPT_SCAN_TAIL_BYTES: u64 = 24 * 1024 * 1024;
const SNAPSHOT_TRANSCRIPT_TAIL_BYTES: u64 = 32 * 1024 * 1024;
const MAX_BRAIN_PREVIEW_BYTES: usize = 256 * 1024;
const MAX_SNAPSHOT_ARTIFACT_BYTES: u64 = 4 * 1024 * 1024;
const CUSTOMIZATIONS_CACHE_TTL: Duration = Duration::from_secs(15);
const MAX_REGULAR_STEPS_PER_TURN: usize = 48;

#[derive(Default)]
struct LivePollStampCache {
    summary_stamps: Vec<(PathBuf, u64, u64, u64, u64)>,
    transcript_stamp: Option<(String, Vec<(PathBuf, u64, u64)>)>,
}

fn live_poll_cache() -> &'static Mutex<LivePollStampCache> {
    static CACHE: OnceLock<Mutex<LivePollStampCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(LivePollStampCache::default()))
}

#[derive(Clone)]
struct FileTokenRecord {
    len: u64,
    mtime_ms: u64,
    entries: Vec<(u64, String, u64, u64, u64)>,
}

#[derive(Clone)]
struct CachedBrainTranscript {
    compact_stamp: (u64, u64),
    full_stamp: (u64, u64),
    db_max_step: Option<Option<usize>>,
    is_complete: bool,
    has_older_before_tail: bool,
    turns: Vec<TurnRecord>,
}

fn transcript_cache() -> &'static Mutex<HashMap<PathBuf, CachedBrainTranscript>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedBrainTranscript>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn token_usage_cache() -> &'static Mutex<HashMap<PathBuf, FileTokenRecord>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, FileTokenRecord>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn customizations_cache(
) -> &'static Mutex<Option<(Instant, Vec<PathBuf>, Option<PathBuf>, CustomizationsSnapshot)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Vec<PathBuf>, Option<PathBuf>, CustomizationsSnapshot)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn invalidate_customizations_cache() {
    if let Ok(mut guard) = customizations_cache().lock() {
        *guard = None;
    }
}

fn file_len_and_mtime_ms(meta: &fs::Metadata) -> (u64, u64) {
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    (meta.len(), mtime_ms)
}

pub fn discover_gemini_dirs() -> Vec<PathBuf> {
    let mut dirs_out = Vec::new();
    if let Some(home) = dirs::home_dir() {
        let primary = home.join(".gemini");
        if primary.is_dir() {
            dirs_out.push(primary);
        }
        #[cfg(target_os = "linux")]
        if let Some(user_name) = home.file_name() {
            for prefix in ["/mnt/arch/home", "/mnt/hdd/home"] {
                let candidate = Path::new(prefix).join(user_name).join(".gemini");
                if candidate.is_dir() && !dirs_out.contains(&candidate) {
                    dirs_out.push(candidate);
                }
            }
        }
    }
    dirs_out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn percent_decode_file_uri(uri: &str) -> Option<String> {
    let trimmed = uri.trim();
    let rest = trimmed.strip_prefix("file://")?;
    if rest.is_empty() {
        return None;
    }

    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                decoded.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }

    let mut path_str = String::from_utf8(decoded).ok()?;
    // Handle Windows file:///C:/Users/... URIs
    let pb = path_str.as_bytes();
    if pb.len() >= 3 && pb[0] == b'/' && pb[1].is_ascii_alphabetic() && pb[2] == b':' {
        path_str.remove(0);
    }
    Some(normalize_canonical_path(&path_str))
}

/// Converts an ISO-8601 / SQLite timestamp like `"2026-12-15 15:02:06.023542193+00:00"`
/// or `"2026-12-15T10:00:03Z"` to Unix epoch milliseconds using proleptic Gregorian arithmetic.
pub fn parse_timestamp_ms(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.len() < 19 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;

    let tail = &s[19..];
    let mut millis: i64 = 0;
    let mut tz_part = tail;
    if let Some(after_dot) = tail.strip_prefix('.') {
        let digit_len = after_dot
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let frac = &after_dot[..digit_len];
        if !frac.is_empty() {
            let mut padded = [b'0'; 3];
            for (idx, b) in frac.bytes().take(3).enumerate() {
                padded[idx] = b;
            }
            millis = std::str::from_utf8(&padded).ok()?.parse().unwrap_or(0);
        }
        tz_part = &after_dot[digit_len..];
    }

    let mut tz_offset_secs: i64 = 0;
    let tz_trimmed = tz_part.trim();
    if tz_trimmed.len() >= 6 && (tz_trimmed.starts_with('+') || tz_trimmed.starts_with('-')) {
        let sign: i64 = if tz_trimmed.starts_with('-') { -1 } else { 1 };
        let tzh: i64 = tz_trimmed.get(1..3).and_then(|v| v.parse().ok()).unwrap_or(0);
        let tzm: i64 = tz_trimmed.get(4..6).and_then(|v| v.parse().ok()).unwrap_or(0);
        tz_offset_secs = sign * (tzh * 3600 + tzm * 60);
    }

    // Howard Hinnant's civil_from_days / days_from_civil
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;

    let utc_secs = days * 86400 + hour * 3600 + min * 60 + sec - tz_offset_secs;
    if utc_secs <= 0 {
        return None;
    }
    Some((utc_secs as u64) * 1000 + (millis as u64))
}

#[derive(Deserialize)]
struct RawResource {
    #[serde(rename = "folderUri", default)]
    folder_uri: String,
}

#[derive(Deserialize, Default)]
struct RawProjectResources {
    #[serde(default)]
    resources: Vec<RawResource>,
}

#[derive(Deserialize)]
struct RawAgProject {
    id: String,
    name: String,
    #[serde(rename = "projectResources", default)]
    project_resources: RawProjectResources,
}

fn parse_first_workspace_uri(raw_json: &str) -> Option<String> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(arr) = serde_json::from_str::<Vec<String>>(trimmed) {
        for item in arr {
            if let Some(decoded) = percent_decode_file_uri(&item) {
                return Some(decoded);
            }
        }
    }
    percent_decode_file_uri(trimmed)
}

pub fn collect_from_gemini_dir(
    gemini_dir: &Path,
    default_model: &str,
    default_effort: &str,
    default_mode: ExecutionMode,
) -> (Vec<Project>, Vec<ConversationMeta>) {
    let mut raw_projects: HashMap<String, (String, Option<String>)> = HashMap::new();
    let proj_dir = gemini_dir.join("config").join("projects");
    if let Ok(entries) = fs::read_dir(&proj_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_slice::<RawAgProject>(&bytes) else {
                continue;
            };
            if parsed.id == "default-cli-project" || parsed.name.starts_with("swarm/") {
                continue;
            }
            let decoded_uri = parsed
                .project_resources
                .resources
                .iter()
                .find_map(|r| percent_decode_file_uri(&r.folder_uri));
            raw_projects.insert(parsed.id, (parsed.name, decoded_uri));
        }
    }

    let mut conv_map: HashMap<String, (ConversationMeta, Option<String>)> = HashMap::new();
    for subdir in ["antigravity", "antigravity-cli"] {
        let db_path = gemini_dir.join(subdir).join("conversation_summaries.db");
        if !db_path.is_file() {
            continue;
        }
        let Ok(conn) = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            continue;
        };
        let mut col_names = HashSet::<String>::new();
        if let Ok(mut p_stmt) = conn.prepare("PRAGMA table_info(conversation_summaries)") {
            if let Ok(p_rows) = p_stmt.query_map([], |r| r.get::<_, String>(1)) {
                for name in p_rows.flatten() {
                    col_names.insert(name);
                }
            }
        }
        let status_expr = if col_names.contains("status") {
            "status"
        } else {
            "''"
        };
        let idle_expr = if col_names.contains("not_fully_idle") {
            "not_fully_idle"
        } else {
            "0"
        };
        let query_sql = format!(
            "SELECT conversation_id, title, preview, last_modified_time, workspace_uris, project_id, step_count, {status_expr}, {idle_expr}
             FROM conversation_summaries
             WHERE parent_conversation_id = '' AND killed = 0
             ORDER BY last_modified_time DESC"
        );
        let Ok(mut stmt) = conn.prepare(&query_sql) else {
            continue;
        };

        let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1).unwrap_or_default(),
                row.get::<_, String>(2).unwrap_or_default(),
                row.get::<_, String>(3).unwrap_or_default(),
                row.get::<_, String>(4).unwrap_or_default(),
                row.get::<_, String>(5).unwrap_or_default(),
                row.get::<_, i64>(6).unwrap_or(0),
                row.get::<_, String>(7).unwrap_or_default(),
                row.get::<_, i64>(8).unwrap_or(0),
            ))
        }) else {
            continue;
        };

        for row in rows.flatten() {
            let (
                conv_id,
                raw_title,
                raw_preview,
                last_mod,
                ws_uris,
                proj_id,
                step_count,
                run_status,
                not_fully_idle,
            ) = row;
            if conv_id.trim().is_empty() {
                continue;
            }
            if step_count <= 0 && raw_title.trim().is_empty() && raw_preview.trim().is_empty() {
                continue;
            }
            let ws_path = parse_first_workspace_uri(&ws_uris);
            if !proj_id.is_empty() && proj_id != "outside-of-project" {
                if let Some(entry) = raw_projects.get_mut(&proj_id) {
                    if entry.1.is_none() && ws_path.is_some() {
                        entry.1 = ws_path.clone();
                    }
                }
            }

            let ts_ms = parse_timestamp_ms(&last_mod).unwrap_or(0);
            let title = if !raw_title.trim().is_empty() {
                raw_title.trim().to_string()
            } else if !raw_preview.trim().is_empty() {
                raw_preview.trim().chars().take(56).collect()
            } else {
                "Conversation".to_string()
            };

            let normalized_proj = if proj_id.is_empty()
                || proj_id == "outside-of-project"
                || proj_id == "default-cli-project"
            {
                None
            } else {
                Some(proj_id)
            };

            let is_running =
                run_status == "CASCADE_RUN_STATUS_RUNNING" || not_fully_idle != 0;

            let title_source = if !raw_title.trim().is_empty() && raw_title.trim() != raw_preview.trim() {
                "ai".to_string()
            } else if title == "Conversation" {
                "new".to_string()
            } else {
                "provisional".to_string()
            };

            let meta = ConversationMeta {
                local_id: format!("agy-{conv_id}"),
                agy_conversation_id: Some(conv_id.clone()),
                project_id: normalized_proj,
                title,
                pinned: false,
                created_at_ms: ts_ms,
                updated_at_ms: ts_ms,
                model: default_model.to_string(),
                effort: default_effort.to_string(),
                mode: default_mode,
                last_usage: None,
                is_running,
                title_source,
                additional_dirs: Vec::new(),
                agent: None,
            };

            let prev_running = conv_map
                .get(&conv_id)
                .map(|(existing, _)| existing.is_running)
                .unwrap_or(false);
            match conv_map.get_mut(&conv_id) {
                Some((existing, _)) if existing.updated_at_ms >= meta.updated_at_ms => {
                    existing.is_running = prev_running || is_running;
                }
                _ => {
                    let mut chosen = meta;
                    chosen.is_running = prev_running || is_running;
                    conv_map.insert(conv_id, (chosen, ws_path));
                }
            }
        }
    }

    let ts_now = now_ms();
    let mut projects_out = Vec::new();
    let mut path_to_proj_id = HashMap::new();
    for (id, (name, opt_path)) in raw_projects {
        if let Some(path) = opt_path.filter(|p| !p.trim().is_empty()) {
            path_to_proj_id.insert(path.clone(), id.clone());
            projects_out.push(Project {
                id,
                name,
                path,
                created_at_ms: ts_now,
            });
        }
    }
    projects_out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    let valid_proj_ids: std::collections::HashSet<&str> =
        projects_out.iter().map(|p| p.id.as_str()).collect();

    let mut convs_out = Vec::with_capacity(conv_map.len());
    for (_, (mut meta, ws_path)) in conv_map {
        let has_valid = meta
            .project_id
            .as_deref()
            .map(|pid| valid_proj_ids.contains(pid))
            .unwrap_or(false);
        if !has_valid {
            meta.project_id = ws_path
                .as_deref()
                .and_then(|p| path_to_proj_id.get(p).cloned());
        }
        convs_out.push(meta);
    }
    convs_out.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms));
    (projects_out, convs_out)
}

pub fn sync_local_antigravity_state(
    storage: &Storage,
    gemini_dirs: &[PathBuf],
) -> Result<(), String> {
    if gemini_dirs.is_empty() {
        return Ok(());
    }
    let settings = storage.load_settings()?;
    let mut all_projects = Vec::new();
    let mut all_convs = Vec::new();
    for dir in gemini_dirs {
        let (p, c) = collect_from_gemini_dir(
            dir,
            &settings.default_model,
            &settings.default_effort,
            settings.default_mode,
        );
        all_projects.extend(p);
        all_convs.extend(c);
    }
    storage.merge_imported_state(all_projects, all_convs)
}

/// Returns the IDE-synthesized title from `conversation_summaries.db` for `agy_id`
/// if present and distinct from the truncated raw preview prompt.
pub fn lookup_agy_summary_title(gemini_dirs: &[PathBuf], agy_id: &str) -> Option<String> {
    if !is_safe_segment(agy_id) {
        return None;
    }
    for dir in gemini_dirs {
        for sub in ["antigravity", "antigravity-cli"] {
            let db_path = dir.join(sub).join("conversation_summaries.db");
            if !db_path.is_file() {
                continue;
            }
            let Ok(conn) = Connection::open_with_flags(
                &db_path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) else {
                continue;
            };
            let Ok((raw_title, raw_preview)) = conn.query_row(
                "SELECT title, preview FROM conversation_summaries WHERE conversation_id = ?1 LIMIT 1",
                [agy_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0).unwrap_or_default(),
                        row.get::<_, String>(1).unwrap_or_default(),
                    ))
                },
            ) else {
                continue;
            };
            let trimmed = raw_title.trim();
            if !trimmed.is_empty() && trimmed != raw_preview.trim() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn stat_pair(path: &Path) -> (u64, u64) {
    fs::metadata(path)
        .map(|m| file_len_and_mtime_ms(&m))
        .unwrap_or((0, 0))
}

/// Fast mtime/size-gated live monitor for Antigravity IDE conversation status & open transcripts.
/// Issues zero SQLite or JSON parsing work unless underlying DB, WAL, or transcript files changed.
pub fn poll_ide_live_state(
    storage: &Storage,
    gemini_dirs: &[PathBuf],
    active_agy_id: Option<&str>,
) -> Result<(bool, bool), String> {
    let mut next_summary_stamps = Vec::new();
    for dir in gemini_dirs {
        for sub in ["antigravity", "antigravity-cli"] {
            let db_path = dir.join(sub).join("conversation_summaries.db");
            let wal_path = dir.join(sub).join("conversation_summaries.db-wal");
            let (db_len, db_mtime) = stat_pair(&db_path);
            let (wal_len, wal_mtime) = stat_pair(&wal_path);
            next_summary_stamps.push((db_path, db_len, db_mtime, wal_len, wal_mtime));
        }
    }

    let mut summary_changed = false;
    {
        let mut cache = live_poll_cache()
            .lock()
            .map_err(|_| "Live poll cache lock poisoned".to_string())?;
        if cache.summary_stamps != next_summary_stamps {
            summary_changed = true;
            cache.summary_stamps = next_summary_stamps;
        }
    }

    if summary_changed {
        sync_local_antigravity_state(storage, gemini_dirs)?;
    }

    let mut transcript_changed = false;
    if let Some(agy_id) = active_agy_id.filter(|id| is_safe_segment(id)) {
        let mut tr_stamps = Vec::new();
        for dir in gemini_dirs {
            for sub in ["antigravity", "antigravity-cli"] {
                let logs_dir = dir
                    .join(sub)
                    .join("brain")
                    .join(agy_id)
                    .join(".system_generated")
                    .join("logs");
                for fname in ["transcript.jsonl", "transcript_full.jsonl"] {
                    let tr = logs_dir.join(fname);
                    let (len, mtime) = stat_pair(&tr);
                    tr_stamps.push((tr, len, mtime));
                }
            }
        }
        let mut cache = live_poll_cache()
            .lock()
            .map_err(|_| "Live poll cache lock poisoned".to_string())?;
        let key = agy_id.to_string();
        match &cache.transcript_stamp {
            Some((prev_id, prev_stamps)) if prev_id == &key && prev_stamps == &tr_stamps => {}
            Some((prev_id, _)) if prev_id == &key => {
                transcript_changed = true;
                cache.transcript_stamp = Some((key, tr_stamps));
            }
            _ => {
                cache.transcript_stamp = Some((key, tr_stamps));
            }
        }
    }

    Ok((summary_changed, transcript_changed))
}

fn extract_clean_user_request(raw: &str) -> Option<String> {
    if let Some(start) = raw.find("<USER_REQUEST>") {
        let after = &raw[start + "<USER_REQUEST>".len()..];
        let body = match after.find("</USER_REQUEST>") {
            Some(end) => &after[..end],
            None => after,
        };
        let trimmed = body.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("The following is a <SYSTEM_MESSAGE>")
        || trimmed.starts_with("<CONTEXT_SUMMARY>")
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push_str("…");
    out
}

fn read_db_max_step_idx(db_path: &Path) -> Option<Option<usize>> {
    if !db_path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(120));
    conn.query_row("SELECT MAX(idx) FROM steps", [], |row| {
        row.get::<_, Option<i64>>(0)
    })
    .ok()
    .map(|opt| opt.and_then(|v| usize::try_from(v).ok()))
}

fn normalize_progress_tool_args(name: &str, args: Option<&Value>) -> String {
    let Some(obj) = args else {
        return "{}".to_string();
    };
    if name == "update_steps" {
        if let Some(raw_steps) = obj.get("steps") {
            let parsed_arr = match raw_steps {
                Value::Array(arr) => Some(Value::Array(arr.clone())),
                Value::String(s) => serde_json::from_str::<Value>(s).ok().filter(|v| v.is_array()),
                _ => None,
            };
            if let Some(arr) = parsed_arr {
                return serde_json::json!({ "steps": arr }).to_string();
            }
        }
    }
    if name == "update_focus" {
        if let Some(raw_focus) = obj.get("focus") {
            let text = match raw_focus {
                Value::String(s) => serde_json::from_str::<String>(s)
                    .unwrap_or_else(|_| s.trim().trim_matches('"').to_string()),
                other => other.to_string(),
            };
            return serde_json::json!({ "focus": text.trim() }).to_string();
        }
    }
    truncate_chars(&obj.to_string(), 1400)
}

fn upsert_progress_tool_step(
    steps: &mut Vec<ParsedStep>,
    source_step_index: Option<usize>,
    created_at_ms: u64,
    name: &str,
    params_json: String,
) {
    if let Some(existing) = steps
        .iter_mut()
        .find(|s| s.record.tool_name.as_deref() == Some(name))
    {
        existing.source_step_index = source_step_index;
        existing.created_at_ms = created_at_ms;
        existing.record.tool_params_json = Some(params_json);
        return;
    }
    let idx = steps.len() + 1;
    steps.push(ParsedStep {
        source_step_index,
        created_at_ms,
        record: StepRecord {
            step_index: idx,
            kind: StepKind::Tool,
            status: StepStatus::Done,
            text: String::new(),
            tool_name: Some(name.to_string()),
            tool_params_json: Some(params_json),
            tool_output: None,
            error_message: None,
            duration_seconds: None,
        },
    });
}

fn is_progress_meta_tool(step: &StepRecord) -> bool {
    matches!(
        step.tool_name.as_deref(),
        Some("update_steps") | Some("update_focus")
    )
}

fn populate_parsed_step_durations(turn_created_ms: u64, steps: &mut [ParsedStep]) {
    const MAX_STEP_GAP_MS: u64 = 3 * 3600 * 1000;
    let max_ts = steps
        .iter()
        .map(|s| s.created_at_ms)
        .max()
        .unwrap_or(turn_created_ms);
    let mut prev_ms = turn_created_ms;
    let mut last_activity_idx: Option<usize> = None;
    let mut last_non_meta_idx: Option<usize> = None;

    for i in 0..steps.len() {
        if is_progress_meta_tool(&steps[i].record) {
            continue;
        }
        last_non_meta_idx = Some(i);
        let step_ts = steps[i].created_at_ms;
        let delta_sec = if step_ts > prev_ms {
            let gap_ms = (step_ts - prev_ms).min(MAX_STEP_GAP_MS);
            prev_ms = step_ts;
            Some(gap_ms as f64 / 1000.0)
        } else {
            None
        };

        if steps[i].record.kind == StepKind::AgentResponse {
            if let Some(d) = delta_sec {
                if let Some(act_idx) = last_activity_idx {
                    let prev_d = steps[act_idx].record.duration_seconds.unwrap_or(0.0);
                    steps[act_idx].record.duration_seconds = Some(prev_d + d);
                } else {
                    steps[i].record.duration_seconds = Some(d);
                }
            }
            last_activity_idx = None;
        } else {
            if let Some(d) = delta_sec {
                let prev_d = steps[i].record.duration_seconds.unwrap_or(0.0);
                steps[i].record.duration_seconds = Some(prev_d + d);
            }
            last_activity_idx = Some(i);
        }
    }

    if max_ts > prev_ms {
        let tail_sec = ((max_ts - prev_ms).min(MAX_STEP_GAP_MS)) as f64 / 1000.0;
        if let Some(target_idx) = last_activity_idx.or(last_non_meta_idx) {
            let prev_d = steps[target_idx].record.duration_seconds.unwrap_or(0.0);
            steps[target_idx].record.duration_seconds = Some(prev_d + tail_sec);
        }
    }
}

fn trim_turn_steps_tail_preserving_progress(steps: Vec<ParsedStep>) -> Vec<ParsedStep> {
    let regular_total = steps
        .iter()
        .filter(|s| s.record.kind != StepKind::AgentResponse && !is_progress_meta_tool(&s.record))
        .count();
    if regular_total <= MAX_REGULAR_STEPS_PER_TURN {
        return steps;
    }
    let keep_head = 4usize;
    let keep_tail = MAX_REGULAR_STEPS_PER_TURN - keep_head;
    let skip_end = regular_total.saturating_sub(keep_tail);
    let mut regular_seen = 0usize;
    let mut carry_dur = 0.0f64;
    let mut out = Vec::with_capacity(MAX_REGULAR_STEPS_PER_TURN + 4);
    for mut s in steps {
        if s.record.kind == StepKind::AgentResponse || is_progress_meta_tool(&s.record) {
            out.push(s);
            continue;
        }
        let cur = regular_seen;
        regular_seen += 1;
        if cur < keep_head || cur >= skip_end {
            if carry_dur > 0.0 {
                let existing = s.record.duration_seconds.unwrap_or(0.0);
                s.record.duration_seconds = Some(existing + carry_dur);
                carry_dur = 0.0;
            }
            out.push(s);
        } else if let Some(d) = s.record.duration_seconds {
            carry_dur += d;
        }
    }
    out
}

struct ParsedStep {
    source_step_index: Option<usize>,
    created_at_ms: u64,
    record: StepRecord,
}

struct ParsedTurn {
    turn_id: String,
    user_step_index: Option<usize>,
    user_text: String,
    created_at_ms: u64,
    steps: Vec<ParsedStep>,
    usage_entries: Vec<(Option<usize>, u64, u64, u64)>,
}

fn rollback_parsed_turns_to_step(
    turns: &mut Vec<ParsedTurn>,
    rewind_idx: usize,
    pop_equal_turn: bool,
) {
    while let Some(last) = turns.last() {
        let should_pop = last.user_step_index.is_some_and(|u| {
            if pop_equal_turn {
                u >= rewind_idx
            } else {
                u > rewind_idx
            }
        });
        if should_pop {
            turns.pop();
        } else {
            break;
        }
    }
    if let Some(last) = turns.last_mut() {
        last.steps
            .retain(|s| !s.source_step_index.is_some_and(|idx| idx >= rewind_idx));
        last.usage_entries
            .retain(|(idx_opt, _, _, _)| !idx_opt.is_some_and(|idx| idx >= rewind_idx));
    }
}

fn entry_has_truncated_payload(raw_line: &str, val: &Value) -> bool {
    if val
        .get("truncated_fields")
        .and_then(Value::as_array)
        .is_some_and(|arr| !arr.is_empty())
    {
        return true;
    }
    raw_line.contains("\n<truncated ") || raw_line.contains("\\n<truncated ")
}

fn collect_full_transcript_entries(
    full_path: &Path,
    wanted_steps: &HashSet<usize>,
    scan_full_file: bool,
) -> HashMap<usize, Value> {
    let mut out = HashMap::new();
    if wanted_steps.is_empty() {
        return out;
    }
    let Ok(meta) = fs::metadata(full_path) else {
        return out;
    };
    if !meta.is_file() || meta.len() == 0 {
        return out;
    }
    let Ok(mut file) = File::open(full_path) else {
        return out;
    };
    let len = meta.len();
    let mut skip_partial_first = false;
    if !scan_full_file && len > FULL_TRANSCRIPT_SCAN_TAIL_BYTES {
        if file
            .seek(SeekFrom::End(-(FULL_TRANSCRIPT_SCAN_TAIL_BYTES as i64)))
            .is_err()
        {
            return out;
        }
        skip_partial_first = true;
    }

    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut line_buf = String::new();
    if skip_partial_first {
        let _ = reader.read_line(&mut line_buf);
    }

    loop {
        line_buf.clear();
        let Ok(n) = reader.read_line(&mut line_buf) else {
            break;
        };
        if n == 0 {
            break;
        }
        let trimmed = line_buf.trim();
        if trimmed.is_empty()
            || !trimmed.contains("\"step_index\"")
            || (!trimmed.contains("USER_EXPLICIT")
                && !trimmed.contains("USER_INPUT")
                && !trimmed.contains("PLANNER_RESPONSE"))
            || trimmed.contains("\"truncated_fields\"")
        {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(si) = val
            .get("step_index")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
        else {
            continue;
        };
        if wanted_steps.contains(&si) {
            out.insert(si, val);
        }
    }
    out
}

pub fn slice_transcript_page(
    local_id: &str,
    turns: Vec<TurnRecord>,
    has_older_beyond_loaded: bool,
    limit: Option<usize>,
    before_turn_id: Option<&str>,
    before_created_at_ms: Option<u64>,
) -> Transcript {
    let total_turns = turns.len();
    let end_idx = if let Some(bid) = before_turn_id {
        turns
            .iter()
            .position(|t| t.turn_id == bid)
            .or_else(|| {
                before_created_at_ms.and_then(|ms| {
                    turns
                        .iter()
                        .rposition(|t| t.created_at_ms < ms)
                        .map(|pos| pos + 1)
                })
            })
            .unwrap_or(0)
    } else {
        total_turns
    };
    let start_idx = match limit {
        Some(n) if n > 0 => end_idx.saturating_sub(n),
        _ => 0,
    };
    let page_turns = turns[start_idx..end_idx].to_vec();
    Transcript {
        local_id: local_id.to_string(),
        turns: page_turns,
        has_more_older: has_older_beyond_loaded || start_idx > 0,
        total_turns,
        oldest_loaded_index: start_idx,
    }
}

fn collect_compact_entries_window(
    path: &Path,
    len: u64,
    window_bytes: Option<u64>,
    max_step_idx: Option<usize>,
) -> Option<(Vec<(Option<usize>, Value, bool)>, Vec<usize>, bool)> {
    let mut file = File::open(path).ok()?;
    let mut truncated_before_tail = false;
    if let Some(wb) = window_bytes {
        if len > wb {
            file.seek(SeekFrom::End(-(wb as i64))).ok()?;
            truncated_before_tail = true;
        }
    }
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut line_bytes = Vec::new();
    if truncated_before_tail {
        let _ = reader.read_until(b'\n', &mut line_bytes);
    }

    let mut raw_entries: Vec<(Option<usize>, Value, bool)> = Vec::new();
    let mut user_entry_indices: Vec<usize> = Vec::new();
    loop {
        line_bytes.clear();
        let Ok(n) = reader.read_until(b'\n', &mut line_bytes) else {
            break;
        };
        if n == 0 {
            break;
        }
        let line_cow = String::from_utf8_lossy(&line_bytes);
        let trimmed = line_cow.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !trimmed.contains("USER_EXPLICIT")
            && !trimmed.contains("USER_INPUT")
            && !trimmed.contains("PLANNER_RESPONSE")
        {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let step_idx = val
            .get("step_index")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok());
        if let (Some(max_idx), Some(si)) = (max_step_idx, step_idx) {
            if si > max_idx {
                continue;
            }
        }
        let source = val.get("source").and_then(Value::as_str).unwrap_or("");
        let step_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        let is_user_entry = source == "USER_EXPLICIT" || step_type == "USER_INPUT";
        let has_clean_req = is_user_entry
            && val
                .get("content")
                .and_then(Value::as_str)
                .and_then(extract_clean_user_request)
                .is_some();

        let needs_hydration = entry_has_truncated_payload(trimmed, &val);
        let pos = raw_entries.len();
        raw_entries.push((step_idx, val, needs_hydration));
        if has_clean_req {
            user_entry_indices.push(pos);
        }
    }
    Some((raw_entries, user_entry_indices, truncated_before_tail))
}

fn collect_compact_entries_with_budget(
    path: &Path,
    len: u64,
    ensure_full_history: bool,
    tail_turn_budget: Option<usize>,
    db_max_step: Option<Option<usize>>,
) -> Option<(Vec<(Option<usize>, Value, bool)>, HashSet<usize>, bool, bool)> {
    let max_step_idx = match db_max_step {
        Some(None) => Some(0),
        Some(Some(m)) => Some(m),
        None => None,
    };

    let (mut raw_entries, user_indices, truncated_before_tail) = if ensure_full_history {
        collect_compact_entries_window(path, len, None, max_step_idx)?
    } else if let Some(budget) = tail_turn_budget {
        let windows: &[Option<u64>] = &[
            Some(TAIL_WINDOW_BYTES),
            Some(6 * 1024 * 1024),
            None,
        ];
        let mut chosen = None;
        for &w in windows {
            if let Some(wb) = w {
                if len <= wb && w != windows[0] {
                    continue;
                }
            }
            let res = collect_compact_entries_window(path, len, w, max_step_idx)?;
            let enough = res.1.len() >= budget || !res.2;
            chosen = Some(res);
            if enough {
                break;
            }
        }
        chosen?
    } else {
        collect_compact_entries_window(path, len, Some(TAIL_WINDOW_BYTES), max_step_idx)?
    };

    let mut trimmed_older_in_window = false;
    if !ensure_full_history {
        if let Some(budget) = tail_turn_budget {
            if user_indices.len() > budget {
                let start_pos = user_indices[user_indices.len() - budget];
                raw_entries.drain(..start_pos);
                trimmed_older_in_window = true;
            } else if truncated_before_tail {
                if let Some(&first_user_pos) = user_indices.first() {
                    if first_user_pos > 0 {
                        raw_entries.drain(..first_user_pos);
                        trimmed_older_in_window = true;
                    }
                }
            }
        } else if truncated_before_tail {
            if let Some(&first_user_pos) = user_indices.first() {
                if first_user_pos > 0 {
                    raw_entries.drain(..first_user_pos);
                }
            }
        }
    }

    let wanted_full_steps: HashSet<usize> = raw_entries
        .iter()
        .filter_map(|(si, _, needs)| if *needs { *si } else { None })
        .collect();
    let is_complete = !truncated_before_tail && !trimmed_older_in_window;
    Some((raw_entries, wanted_full_steps, truncated_before_tail, is_complete))
}

pub fn load_brain_transcript_from_dirs(
    gemini_dirs: &[PathBuf],
    local_id: &str,
    agy_id: &str,
) -> Option<Transcript> {
    load_brain_transcript_with_mode(gemini_dirs, local_id, agy_id, false, None).map(|(tr, _)| tr)
}

pub fn load_brain_transcript_page_from_dirs(
    gemini_dirs: &[PathBuf],
    local_id: &str,
    agy_id: &str,
    limit: Option<usize>,
    before_turn_id: Option<&str>,
    before_created_at_ms: Option<u64>,
    ensure_full_history: bool,
) -> Option<Transcript> {
    let want_full = ensure_full_history || before_turn_id.is_some() || limit.is_none();
    let (loaded, has_older_beyond) = load_brain_transcript_with_mode(
        gemini_dirs,
        local_id,
        agy_id,
        want_full,
        if want_full { None } else { limit },
    )?;
    Some(slice_transcript_page(
        local_id,
        loaded.turns,
        has_older_beyond,
        limit,
        before_turn_id,
        before_created_at_ms,
    ))
}

pub fn load_brain_transcript_with_mode(
    gemini_dirs: &[PathBuf],
    local_id: &str,
    agy_id: &str,
    ensure_full_history: bool,
    tail_turn_budget: Option<usize>,
) -> Option<(Transcript, bool)> {
    if !is_safe_segment(agy_id) {
        return None;
    }
    let mut best_choice: Option<(PathBuf, PathBuf, &str, u64, u64)> = None;
    for dir in gemini_dirs {
        for sub in ["antigravity", "antigravity-cli"] {
            let candidate = dir
                .join(sub)
                .join("brain")
                .join(agy_id)
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            if let Ok(meta) = fs::metadata(&candidate) {
                if meta.is_file() && (meta.len() > 0 || sub == "antigravity-cli") {
                    let (len, mtime_ms) = file_len_and_mtime_ms(&meta);
                    let take = best_choice
                        .as_ref()
                        .map(|(_, _, prev_sub, _, t)| {
                            mtime_ms > *t
                                || (mtime_ms == *t
                                    && sub == "antigravity-cli"
                                    && *prev_sub != "antigravity-cli")
                        })
                        .unwrap_or(true);
                    if take {
                        best_choice = Some((candidate, dir.clone(), sub, len, mtime_ms));
                    }
                }
            }
        }
    }

    let (path, best_dir, best_sub, len, mtime_ms) = best_choice?;
    let full_path = path.with_file_name("transcript_full.jsonl");
    let full_stamp = fs::metadata(&full_path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| file_len_and_mtime_ms(&m))
        .unwrap_or((0, 0));
    let db_path = best_dir
        .join(best_sub)
        .join("conversations")
        .join(format!("{agy_id}.db"));
    let db_max_step = read_db_max_step_idx(&db_path);

    if let Ok(cache) = transcript_cache().lock() {
        if let Some(entry) = cache.get(&path) {
            if entry.compact_stamp == (len, mtime_ms)
                && entry.full_stamp == full_stamp
                && entry.db_max_step == db_max_step
                && (!ensure_full_history || entry.is_complete)
            {
                let mut tr = Transcript::from_turns(local_id, entry.turns.clone());
                let older_beyond = !entry.is_complete && entry.has_older_before_tail;
                tr.has_more_older = older_beyond;
                return Some((tr, older_beyond));
            }
        }
    }

    if best_sub == "antigravity-cli" && (len == 0 || db_max_step == Some(None)) {
        if let Ok(mut cache) = transcript_cache().lock() {
            cache.insert(
                path,
                CachedBrainTranscript {
                    compact_stamp: (len, mtime_ms),
                    full_stamp,
                    db_max_step,
                    is_complete: true,
                    has_older_before_tail: false,
                    turns: Vec::new(),
                },
            );
        }
        return Some((Transcript::from_turns(local_id, Vec::new()), false));
    }

    let (raw_entries, wanted_full_steps, truncated_before_tail, is_complete) =
        collect_compact_entries_with_budget(
            &path,
            len,
            ensure_full_history,
            if ensure_full_history { None } else { tail_turn_budget },
            db_max_step,
        )?;

    let full_entries = if !wanted_full_steps.is_empty() && full_stamp.0 > 0 {
        collect_full_transcript_entries(&full_path, &wanted_full_steps, ensure_full_history)
    } else {
        HashMap::new()
    };

    let mut parsed_turns: Vec<ParsedTurn> = Vec::new();
    let mut turn_seq: usize = 0;

    for (step_idx, compact_val, needs_hydration) in raw_entries {
        let val = if needs_hydration {
            step_idx
                .and_then(|si| full_entries.get(&si))
                .unwrap_or(&compact_val)
        } else {
            &compact_val
        };
        let source = val.get("source").and_then(Value::as_str).unwrap_or("");
        let step_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        let created_ms = val
            .get("created_at")
            .and_then(Value::as_str)
            .and_then(parse_timestamp_ms)
            .unwrap_or_else(now_ms);

        if source == "USER_EXPLICIT" || step_type == "USER_INPUT" {
            if let Some(raw_content) = val.get("content").and_then(Value::as_str) {
                if let Some(user_text) = extract_clean_user_request(raw_content) {
                    if let Some(si) = step_idx {
                        rollback_parsed_turns_to_step(&mut parsed_turns, si, true);
                    }
                    turn_seq += 1;
                    parsed_turns.push(ParsedTurn {
                        turn_id: step_idx
                            .map(|si| format!("imported-step-{si}"))
                            .unwrap_or_else(|| format!("imported-turn-{turn_seq}")),
                        user_step_index: step_idx,
                        user_text,
                        created_at_ms: created_ms,
                        steps: Vec::new(),
                        usage_entries: Vec::new(),
                    });
                }
            }
            continue;
        }

        if source == "MODEL" && step_type == "PLANNER_RESPONSE" {
            if let Some(si) = step_idx {
                rollback_parsed_turns_to_step(&mut parsed_turns, si, false);
            }
            if parsed_turns.is_empty() {
                turn_seq += 1;
                parsed_turns.push(ParsedTurn {
                    turn_id: format!("imported-turn-{turn_seq}"),
                    user_step_index: None,
                    user_text: "(Session started)".to_string(),
                    created_at_ms: created_ms,
                    steps: Vec::new(),
                    usage_entries: Vec::new(),
                });
            }
            let turn = parsed_turns.last_mut().unwrap();

            // Always preserve latest update_steps checklist & update_focus status regardless of step cap
            if let Some(tool_calls) = val.get("tool_calls").and_then(Value::as_array) {
                for tc in tool_calls {
                    let name = tc.get("name").and_then(Value::as_str).unwrap_or("tool");
                    if matches!(name, "update_focus" | "update_steps") {
                        let params_json = normalize_progress_tool_args(name, tc.get("args"));
                        upsert_progress_tool_step(
                            &mut turn.steps,
                            step_idx,
                            created_ms,
                            name,
                            params_json,
                        );
                    }
                }
            }

            if let Some(thinking) = val
                .get("thinking")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                let idx = turn.steps.len() + 1;
                turn.steps.push(ParsedStep {
                    source_step_index: step_idx,
                    created_at_ms: created_ms,
                    record: StepRecord {
                        step_index: idx,
                        kind: StepKind::Thinking,
                        status: StepStatus::Done,
                        text: truncate_chars(thinking.trim(), 2400),
                        tool_name: None,
                        tool_params_json: None,
                        tool_output: None,
                        error_message: None,
                        duration_seconds: None,
                    },
                });
            }

            if let Some(tool_calls) = val.get("tool_calls").and_then(Value::as_array) {
                for tc in tool_calls {
                    let name = tc.get("name").and_then(Value::as_str).unwrap_or("tool");
                    if matches!(name, "update_focus" | "update_steps") {
                        continue;
                    }
                    let args_str = tc
                        .get("args")
                        .map(|a| truncate_chars(&a.to_string(), 1400))
                        .unwrap_or_default();
                    let idx = turn.steps.len() + 1;
                    turn.steps.push(ParsedStep {
                        source_step_index: step_idx,
                        created_at_ms: created_ms,
                        record: StepRecord {
                            step_index: idx,
                            kind: StepKind::Tool,
                            status: StepStatus::Done,
                            text: String::new(),
                            tool_name: Some(name.to_string()),
                            tool_params_json: Some(args_str),
                            tool_output: None,
                            error_message: None,
                            duration_seconds: None,
                        },
                    });
                }
            }

            if let Some(resp_text) = val
                .get("content")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                let idx = turn.steps.len() + 1;
                turn.steps.push(ParsedStep {
                    source_step_index: step_idx,
                    created_at_ms: created_ms,
                    record: StepRecord {
                        step_index: idx,
                        kind: StepKind::AgentResponse,
                        status: StepStatus::Done,
                        text: resp_text.to_string(),
                        tool_name: None,
                        tool_params_json: None,
                        tool_output: None,
                        error_message: None,
                        duration_seconds: None,
                    },
                });
            }

            let in_tok = val.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
            let out_tok = val.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
            let cache_tok = val
                .get("cache_read_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if in_tok > 0 || out_tok > 0 {
                turn.usage_entries
                    .push((step_idx, in_tok, out_tok, cache_tok));
            }
        }
    }

    if let Some(max_opt) = db_max_step {
        match max_opt {
            None => parsed_turns.clear(),
            Some(max_idx) => {
                parsed_turns.retain(|t| !t.user_step_index.is_some_and(|u| u > max_idx));
                for t in &mut parsed_turns {
                    t.steps
                        .retain(|s| !s.source_step_index.is_some_and(|idx| idx > max_idx));
                    t.usage_entries
                        .retain(|(idx_opt, _, _, _)| !idx_opt.is_some_and(|idx| idx > max_idx));
                }
                parsed_turns.retain(|t| t.user_step_index.is_some() || !t.steps.is_empty());
            }
        }
    }

    if truncated_before_tail
        && parsed_turns
            .first()
            .is_some_and(|t| t.user_step_index.is_none())
    {
        parsed_turns.remove(0);
    }

    let turns: Vec<TurnRecord> = parsed_turns
        .into_iter()
        .map(|mut pt| {
            populate_parsed_step_durations(pt.created_at_ms, &mut pt.steps);
            let trimmed_steps = trim_turn_steps_tail_preserving_progress(pt.steps);
            let steps: Vec<StepRecord> = trimmed_steps
                .into_iter()
                .enumerate()
                .map(|(i, mut s)| {
                    s.record.step_index = i + 1;
                    s.record
                })
                .collect();
            let usage = if pt.usage_entries.is_empty() {
                None
            } else {
                let mut u = UsageStats::default();
                for (_, in_tok, out_tok, cache_tok) in pt.usage_entries {
                    u.input_tokens = in_tok;
                    u.output_tokens += out_tok;
                    u.cache_read_tokens = cache_tok;
                    u.total_tokens = u.input_tokens + u.output_tokens;
                }
                Some(u)
            };
            TurnRecord {
                turn_id: pt.turn_id,
                user_text: pt.user_text,
                created_at_ms: pt.created_at_ms,
                steps,
                usage,
                denied_actions: Vec::new(),
            }
        })
        .collect();

    let has_older = !is_complete;
    if let Ok(mut cache) = transcript_cache().lock() {
        cache.insert(
            path,
            CachedBrainTranscript {
                compact_stamp: (len, mtime_ms),
                full_stamp,
                db_max_step,
                is_complete,
                has_older_before_tail: has_older,
                turns: turns.clone(),
            },
        );
    }

    let mut tr = Transcript::from_turns(local_id, turns);
    tr.has_more_older = has_older;
    Some((tr, has_older))
}

fn copy_tail_file_aligned(src: &Path, dst: &Path, max_bytes: u64) -> Result<(), String> {
    let meta = fs::metadata(src)
        .map_err(|e| format!("Failed inspecting {}: {e}", src.display()))?;
    let len = meta.len();
    let mut file = File::open(src)
        .map_err(|e| format!("Failed opening {}: {e}", src.display()))?;
    let mut truncated = false;
    if len > max_bytes {
        file.seek(SeekFrom::End(-(max_bytes as i64)))
            .map_err(|e| format!("Failed seeking {}: {e}", src.display()))?;
        truncated = true;
    }
    let mut buf = Vec::with_capacity(len.min(max_bytes) as usize);
    file.read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading {}: {e}", src.display()))?;
    let slice = if truncated {
        match buf.iter().position(|&b| b == b'\n') {
            Some(pos) => &buf[pos + 1..],
            None => &buf[..],
        }
    } else {
        &buf[..]
    };

    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
    }
    let tmp = dst.with_extension("jsonl.tmp");
    {
        let mut out = File::create(&tmp)
            .map_err(|e| format!("Failed creating {}: {e}", tmp.display()))?;
        out.write_all(slice)
            .map_err(|e| format!("Failed writing {}: {e}", tmp.display()))?;
    }
    fs::rename(&tmp, dst).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed renaming {}: {e}", dst.display())
    })
}

fn seed_lightweight_brain_snapshot(src_brain: &Path, dst_brain: &Path, force: bool) {
    if !src_brain.is_dir() {
        return;
    }
    let _ = fs::create_dir_all(dst_brain);
    if let Ok(entries) = fs::read_dir(src_brain) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let fname = entry.file_name();
            let dst_file = dst_brain.join(&fname);
            if !force && dst_file.exists() {
                continue;
            }
            if fs::metadata(&p)
                .map(|m| m.len() <= MAX_SNAPSHOT_ARTIFACT_BYTES)
                .unwrap_or(false)
            {
                let _ = fs::copy(&p, &dst_file);
            }
        }
    }
    for fname in ["transcript.jsonl", "transcript_full.jsonl"] {
        let src_tr = src_brain
            .join(".system_generated")
            .join("logs")
            .join(fname);
        let dst_tr = dst_brain
            .join(".system_generated")
            .join("logs")
            .join(fname);
        if src_tr.is_file() && (force || !dst_tr.exists()) {
            let _ = copy_tail_file_aligned(&src_tr, &dst_tr, SNAPSHOT_TRANSCRIPT_TAIL_BYTES);
        }
    }
}

pub fn invalidate_transcript_cache_for_conv(agy_id: &str) {
    if let Ok(mut cache) = transcript_cache().lock() {
        let needle = format!("/{agy_id}/");
        let needle_win = format!("\\{agy_id}\\");
        cache.retain(|path, _| {
            let s = path.to_string_lossy();
            !s.contains(&needle) && !s.contains(&needle_win)
        });
    }
}

/// Snapshots an Antigravity IDE conversation (`~/.gemini/antigravity/conversations/<id>.db`)
/// into `~/.gemini/antigravity-cli/` via SQLite online backup so `agy --conversation <id>` can
/// continue the exact thread without corrupting or locking the live IDE database.
pub fn sync_ide_snapshot_to_cli(
    gemini_dirs: &[PathBuf],
    agy_id: &str,
    force_overwrite: bool,
) -> Result<bool, String> {
    if !is_safe_segment(agy_id) {
        return Err("Invalid Antigravity conversation ID".to_string());
    }
    let Some(primary_gemini) = gemini_dirs.first() else {
        return Ok(false);
    };
    let cli_root = primary_gemini.join("antigravity-cli");
    let dst_db = cli_root
        .join("conversations")
        .join(format!("{agy_id}.db"));
    if !force_overwrite && dst_db.is_file() {
        return Ok(false);
    }

    let mut best_src: Option<(u64, PathBuf, PathBuf)> = None;
    for dir in gemini_dirs {
        let app_root = dir.join("antigravity");
        let candidate_db = app_root
            .join("conversations")
            .join(format!("{agy_id}.db"));
        if let Ok(meta) = fs::metadata(&candidate_db) {
            if meta.is_file() {
                let (_, mtime_ms) = file_len_and_mtime_ms(&meta);
                if best_src.as_ref().map(|(t, _, _)| mtime_ms > *t).unwrap_or(true) {
                    best_src = Some((mtime_ms, app_root, candidate_db));
                }
            }
        }
    }

    let Some((_, src_app_root, src_db)) = best_src else {
        if force_overwrite {
            return Err("No Antigravity IDE database found for this conversation".to_string());
        }
        return Ok(false);
    };

    if let Some(parent) = dst_db.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating CLI conversations dir: {e}"))?;
    }

    let tmp_db = cli_root
        .join("conversations")
        .join(format!(".{agy_id}.snapshot.tmp"));
    let _ = fs::remove_file(&tmp_db);
    {
        let src_conn = Connection::open_with_flags(
            &src_db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| format!("Failed opening Antigravity IDE database: {e}"))?;
        let _ = src_conn.busy_timeout(Duration::from_millis(1500));
        let mut dst_conn = Connection::open(&tmp_db)
            .map_err(|e| format!("Failed creating temporary snapshot database: {e}"))?;
        let backup = Backup::new(&src_conn, &mut dst_conn)
            .map_err(|e| format!("Failed initializing SQLite snapshot backup: {e}"))?;
        backup
            .run_to_completion(256, Duration::from_millis(5), None)
            .map_err(|e| format!("Failed copying IDE conversation snapshot: {e}"))?;
    }

    if force_overwrite {
        for suffix in ["-wal", "-shm"] {
            let side = cli_root
                .join("conversations")
                .join(format!("{agy_id}.db{suffix}"));
            let _ = fs::remove_file(side);
        }
    }
    fs::rename(&tmp_db, &dst_db).map_err(|e| {
        let _ = fs::remove_file(&tmp_db);
        format!("Failed activating CLI conversation snapshot: {e}")
    })?;

    let src_ann = src_app_root
        .join("annotations")
        .join(format!("{agy_id}.pbtxt"));
    if src_ann.is_file() {
        let dst_ann_dir = cli_root.join("annotations");
        let _ = fs::create_dir_all(&dst_ann_dir);
        let dst_ann = dst_ann_dir.join(format!("{agy_id}.pbtxt"));
        if force_overwrite || !dst_ann.exists() {
            let _ = fs::copy(&src_ann, &dst_ann);
        }
    }

    let src_brain = src_app_root.join("brain").join(agy_id);
    let dst_brain = cli_root.join("brain").join(agy_id);
    seed_lightweight_brain_snapshot(&src_brain, &dst_brain, force_overwrite);
    invalidate_transcript_cache_for_conv(agy_id);

    Ok(true)
}

fn find_rollback_step_idx(
    cli_root: &Path,
    gemini_dirs: &[PathBuf],
    agy_id: &str,
    cli_db: &Path,
    target_user_text: &str,
    target_created_at_ms: u64,
) -> Option<i64> {
    let wanted = target_user_text.trim();

    let mut transcript_candidates = vec![cli_root
        .join("brain")
        .join(agy_id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl")];
    for dir in gemini_dirs {
        for sub in ["antigravity-cli", "antigravity"] {
            let p = dir
                .join(sub)
                .join("brain")
                .join(agy_id)
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            if !transcript_candidates.contains(&p) {
                transcript_candidates.push(p);
            }
        }
    }

    for tr_path in transcript_candidates {
        let Ok(file) = File::open(&tr_path) else {
            continue;
        };
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut line_bytes = Vec::new();
        let mut active_turns: Vec<(usize, String, u64)> = Vec::new();
        loop {
            line_bytes.clear();
            let Ok(n) = reader.read_until(b'\n', &mut line_bytes) else {
                break;
            };
            if n == 0 {
                break;
            }
            let line_cow = String::from_utf8_lossy(&line_bytes);
            let trimmed = line_cow.trim();
            if trimmed.is_empty()
                || (!trimmed.contains("USER_EXPLICIT") && !trimmed.contains("USER_INPUT"))
            {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let source = val.get("source").and_then(Value::as_str).unwrap_or("");
            let step_type = val.get("type").and_then(Value::as_str).unwrap_or("");
            if source != "USER_EXPLICIT" && step_type != "USER_INPUT" {
                continue;
            }
            let Some(step_idx) = val
                .get("step_index")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
            else {
                continue;
            };
            let Some(raw_content) = val.get("content").and_then(Value::as_str) else {
                continue;
            };
            let Some(clean_text) = extract_clean_user_request(raw_content) else {
                continue;
            };
            let created_ms = val
                .get("created_at")
                .and_then(Value::as_str)
                .and_then(parse_timestamp_ms)
                .unwrap_or(0);
            while let Some((prev_idx, _, _)) = active_turns.last() {
                if *prev_idx >= step_idx {
                    active_turns.pop();
                } else {
                    break;
                }
            }
            active_turns.push((step_idx, clean_text, created_ms));
        }

        if let Some((idx, _, _)) = active_turns
            .iter()
            .filter(|(_, txt, _)| txt.trim() == wanted)
            .min_by_key(|(idx, _, ts)| {
                let diff = if target_created_at_ms > 0 && *ts > 0 {
                    ts.abs_diff(target_created_at_ms)
                } else {
                    u64::MAX / 2
                };
                // Prefer closest timestamp; break ties toward later occurrences
                (diff, usize::MAX - *idx)
            })
        {
            return i64::try_from(*idx).ok();
        }
    }

    if !wanted.is_empty() && cli_db.is_file() {
        if let Ok(conn) = Connection::open_with_flags(
            cli_db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) {
            let _ = conn.busy_timeout(Duration::from_millis(1000));
            if let Ok(mut stmt) =
                conn.prepare("SELECT idx, step_payload FROM steps WHERE step_type = 14 ORDER BY idx DESC")
            {
                if let Ok(rows) = stmt.query_map([], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
                }) {
                    for (idx, payload) in rows.flatten() {
                        let text = String::from_utf8_lossy(&payload);
                        if text.contains(wanted) {
                            return Some(idx);
                        }
                    }
                }
            }
        }
    }

    None
}

fn trim_jsonl_file_from_step(path: &Path, rollback_idx: i64) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let src_file = File::open(path)
        .map_err(|e| format!("Failed opening {} for rollback trim: {e}", path.display()))?;
    let mut reader = BufReader::with_capacity(64 * 1024, src_file);
    let tmp = path.with_extension("jsonl.tmp");
    {
        let out_file = File::create(&tmp)
            .map_err(|e| format!("Failed creating trimmed CLI transcript: {e}"))?;
        let mut writer = BufWriter::with_capacity(64 * 1024, out_file);
        let mut line_bytes = Vec::new();
        loop {
            line_bytes.clear();
            let n = reader
                .read_until(b'\n', &mut line_bytes)
                .map_err(|e| format!("Failed reading {} during rollback trim: {e}", path.display()))?;
            if n == 0 {
                break;
            }
            let line_cow = String::from_utf8_lossy(&line_bytes);
            let trimmed = line_cow.trim();
            if trimmed.is_empty() {
                continue;
            }
            let drop_line = serde_json::from_str::<Value>(trimmed)
                .ok()
                .and_then(|v| v.get("step_index").and_then(Value::as_i64))
                .is_some_and(|si| si >= rollback_idx);
            if !drop_line {
                let raw_line = line_cow.trim_end_matches(['\r', '\n']);
                writer
                    .write_all(raw_line.as_bytes())
                    .and_then(|_| writer.write_all(b"\n"))
                    .map_err(|e| format!("Failed writing trimmed CLI transcript: {e}"))?;
            }
        }
        writer
            .flush()
            .map_err(|e| format!("Failed flushing trimmed CLI transcript: {e}"))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed activating trimmed CLI transcript: {e}")
    })
}

fn rewrite_trimmed_cli_transcript(
    cli_root: &Path,
    gemini_dirs: &[PathBuf],
    agy_id: &str,
    rollback_idx: i64,
) -> Result<(), String> {
    let logs_dir = cli_root
        .join("brain")
        .join(agy_id)
        .join(".system_generated")
        .join("logs");
    let cli_tr = logs_dir.join("transcript.jsonl");

    if !cli_tr.is_file() {
        for dir in gemini_dirs {
            let ide_tr = dir
                .join("antigravity")
                .join("brain")
                .join(agy_id)
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            if ide_tr.is_file() {
                copy_tail_file_aligned(&ide_tr, &cli_tr, SNAPSHOT_TRANSCRIPT_TAIL_BYTES)?;
                break;
            }
        }
    }

    trim_jsonl_file_from_step(&cli_tr, rollback_idx)?;
    trim_jsonl_file_from_step(&logs_dir.join("transcript_full.jsonl"), rollback_idx)
}

/// Rolls back an Antigravity CLI conversation snapshot to before the step index of
/// `target_user_text` without modifying the live IDE database under `~/.gemini/antigravity/`.
pub fn rollback_cli_conversation_to_turn(
    gemini_dirs: &[PathBuf],
    agy_id: &str,
    target_user_text: &str,
    target_created_at_ms: u64,
) -> Result<bool, String> {
    if !is_safe_segment(agy_id) {
        return Err("Invalid Antigravity conversation ID".to_string());
    }
    let _ = sync_ide_snapshot_to_cli(gemini_dirs, agy_id, false);
    let Some(primary_gemini) = gemini_dirs.first() else {
        return Ok(false);
    };
    let cli_root = primary_gemini.join("antigravity-cli");
    let cli_db = cli_root
        .join("conversations")
        .join(format!("{agy_id}.db"));

    let Some(rollback_idx) = find_rollback_step_idx(
        &cli_root,
        gemini_dirs,
        agy_id,
        &cli_db,
        target_user_text,
        target_created_at_ms,
    ) else {
        return Ok(false);
    };

    if cli_db.is_file() {
        let mut conn = Connection::open(&cli_db)
            .map_err(|e| format!("Failed opening CLI DB for rollback: {e}"))?;
        let _ = conn.busy_timeout(Duration::from_millis(2000));

        let mut existing_tables = std::collections::HashSet::<String>::new();
        {
            let mut stmt = conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
                .map_err(|e| format!("Failed inspecting SQLite tables: {e}"))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| format!("Failed listing SQLite tables: {e}"))?;
            for name in rows.flatten() {
                existing_tables.insert(name);
            }
        }

        let tx = conn
            .transaction()
            .map_err(|e| format!("Failed starting rollback transaction: {e}"))?;
        for tbl in [
            "steps",
            "gen_metadata",
            "executor_metadata",
            "parent_references",
            "battle_mode_infos",
        ] {
            if existing_tables.contains(tbl) {
                let sql = format!("DELETE FROM {tbl} WHERE idx >= ?1");
                tx.execute(&sql, [rollback_idx])
                    .map_err(|e| format!("Failed rolling back {tbl}: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Failed committing rollback transaction: {e}"))?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }

    rewrite_trimmed_cli_transcript(&cli_root, gemini_dirs, agy_id, rollback_idx)?;
    invalidate_transcript_cache_for_conv(agy_id);
    Ok(true)
}

fn format_num(mut n: u64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut groups = Vec::new();
    while n > 0 {
        groups.push((n % 1000) as u16);
        n /= 1000;
    }
    groups.reverse();
    let mut out = groups[0].to_string();
    for g in &groups[1..] {
        out.push_str(&format!(",{g:03}"));
    }
    out
}

pub fn compute_local_token_analytics(gemini_dirs: &[PathBuf]) -> TokenAnalyticsSnapshot {
    let cutoff_24h_ms = now_ms().saturating_sub(24 * 3600 * 1000);
    let mut day_in: u64 = 0;
    let mut day_out: u64 = 0;
    let mut day_cache: u64 = 0;
    let mut all_in: u64 = 0;
    let mut all_out: u64 = 0;
    let mut all_cache: u64 = 0;
    let mut by_model: HashMap<String, (u64, u64, u64)> = HashMap::new();
    let mut seen_convs = std::collections::HashSet::<String>::new();

    for dir in gemini_dirs {
        for sub in ["antigravity", "antigravity-cli"] {
            let brain_root = dir.join(sub).join("brain");
            let Ok(entries) = fs::read_dir(&brain_root) else {
                continue;
            };
            for entry in entries.flatten() {
                let conv_name = entry.file_name().to_string_lossy().to_string();
                let tr_path = entry
                    .path()
                    .join(".system_generated")
                    .join("logs")
                    .join("transcript.jsonl");
                if !tr_path.is_file() || !seen_convs.insert(conv_name) {
                    continue;
                }
                let Ok(meta) = fs::metadata(&tr_path) else {
                    continue;
                };
                let (len, mtime_ms) = file_len_and_mtime_ms(&meta);

                let cached_rec = token_usage_cache().lock().ok().and_then(|cache| {
                    cache
                        .get(&tr_path)
                        .filter(|r| r.len == len && r.mtime_ms == mtime_ms)
                        .cloned()
                });

                let rec = match cached_rec {
                    Some(existing) => existing,
                    None => {
                        let Ok(text) = fs::read_to_string(&tr_path) else {
                            continue;
                        };
                        let mut entries = Vec::new();
                        for line in text.lines() {
                            if !line.contains("\"input_tokens\"")
                                && !line.contains("\"output_tokens\"")
                            {
                                continue;
                            }
                            let Ok(val) = serde_json::from_str::<Value>(line) else {
                                continue;
                            };
                            let it = val.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                            let ot = val.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
                            let ct = val
                                .get("cache_read_tokens")
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            if it == 0 && ot == 0 && ct == 0 {
                                continue;
                            }
                            let model_name = val
                                .get("model")
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .unwrap_or("other")
                                .to_string();
                            let ts_ms = val
                                .get("created_at")
                                .and_then(Value::as_str)
                                .and_then(parse_timestamp_ms)
                                .unwrap_or(0);
                            entries.push((ts_ms, model_name, it, ot, ct));
                        }
                        let built = FileTokenRecord {
                            len,
                            mtime_ms,
                            entries,
                        };
                        if let Ok(mut cache) = token_usage_cache().lock() {
                            cache.insert(tr_path, built.clone());
                        }
                        built
                    }
                };

                for (ts_ms, model_name, it, ot, ct) in rec.entries {
                    all_in += it;
                    all_out += ot;
                    all_cache += ct;

                    let m_rec = by_model.entry(model_name).or_insert((0, 0, 0));
                    m_rec.0 += it;
                    m_rec.1 += ot;
                    m_rec.2 += ct;

                    if ts_ms >= cutoff_24h_ms {
                        day_in += it;
                        day_out += ot;
                        day_cache += ct;
                    }
                }
            }
        }
    }

    let all_direct = all_in + all_out;
    let mut models_vec: Vec<(String, (u64, u64, u64))> = by_model.into_iter().collect();
    models_vec.sort_by(|a, b| (b.1 .0 + b.1 .1).cmp(&(a.1 .0 + a.1 .1)));
    let models = models_vec
        .into_iter()
        .take(15)
        .map(|(model, (i, o, c))| {
            let direct = i + o;
            let share_fraction = if all_direct > 0 {
                direct as f64 / all_direct as f64
            } else {
                0.0
            };
            ModelTokenRow {
                model,
                input_tokens: i,
                output_tokens: o,
                cache_read_tokens: c,
                direct_io_tokens: direct,
                share_fraction,
            }
        })
        .collect();

    TokenAnalyticsSnapshot {
        fetched_at_ms: now_ms(),
        scanned_conversations: seen_convs.len(),
        last_24h: TokenWindowTotals {
            input_tokens: day_in,
            output_tokens: day_out,
            cache_read_tokens: day_cache,
            direct_io_tokens: day_in + day_out,
        },
        all_time: TokenWindowTotals {
            input_tokens: all_in,
            output_tokens: all_out,
            cache_read_tokens: all_cache,
            direct_io_tokens: all_direct,
        },
        models,
    }
}

pub fn summarize_local_token_usage(gemini_dirs: &[PathBuf]) -> String {
    let snap = compute_local_token_analytics(gemini_dirs);
    let mut lines = vec![
        "=== Local Token Usage (from ~/.gemini transcripts) ===".to_string(),
        format!(
            "Last 24h : {} input | {} output | {} cache_read ({} direct I/O)",
            format_num(snap.last_24h.input_tokens),
            format_num(snap.last_24h.output_tokens),
            format_num(snap.last_24h.cache_read_tokens),
            format_num(snap.last_24h.direct_io_tokens)
        ),
        format!(
            "All-Time : {} input | {} output | {} cache_read ({} direct I/O)",
            format_num(snap.all_time.input_tokens),
            format_num(snap.all_time.output_tokens),
            format_num(snap.all_time.cache_read_tokens),
            format_num(snap.all_time.direct_io_tokens)
        ),
    ];

    if !snap.models.is_empty() {
        lines.push("Top Models (Direct Input + Output):".to_string());
        for m in snap.models.iter().take(6) {
            lines.push(format!(
                "  {:<32} in: {:>11} | out: {:>10} | cache: {:>13}",
                m.model,
                format_num(m.input_tokens),
                format_num(m.output_tokens),
                format_num(m.cache_read_tokens)
            ));
        }
    }
    lines.join("\n")
}

fn estimate_antigravity_tokens(byte_len: usize) -> usize {
    if byte_len == 0 {
        0
    } else {
        (byte_len + 2) / 3
    }
}

fn parse_skill_frontmatter(raw: &str, fallback_name: &str) -> (String, String) {
    let mut name = fallback_name.to_string();
    let mut desc = String::new();
    let normalized = raw.replace("\r\n", "\n");
    if let Some(after_start) = normalized.strip_prefix("---\n") {
        if let Some(end_idx) = after_start.find("\n---") {
            let fm = &after_start[..end_idx];
            let lines: Vec<&str> = fm.lines().collect();
            let mut i = 0;
            while i < lines.len() {
                let line = lines[i];
                if !line.starts_with([' ', '\t']) {
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val_trimmed = v.trim();
                        if matches!(val_trimmed, "|" | ">" | "|-" | ">-") {
                            let mut parts = Vec::new();
                            i += 1;
                            while i < lines.len()
                                && (lines[i].starts_with([' ', '\t']) || lines[i].trim().is_empty())
                            {
                                let t = lines[i].trim();
                                if !t.is_empty() {
                                    parts.push(t);
                                }
                                i += 1;
                            }
                            let joined = parts.join(" ");
                            if !joined.is_empty() {
                                if key == "name" {
                                    name = joined;
                                } else if key == "description" {
                                    desc = joined;
                                }
                            }
                            continue;
                        }
                        let cleaned = val_trimmed.trim_matches('"').trim_matches('\'').to_string();
                        if !cleaned.is_empty() {
                            if key == "name" {
                                name = cleaned;
                            } else if key == "description" {
                                desc = cleaned;
                            }
                        }
                    }
                }
                i += 1;
            }
            if desc.is_empty() {
                let body = &after_start[end_idx + 4..];
                desc = body
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty() && !l.starts_with('#'))
                    .unwrap_or("")
                    .to_string();
            }
            return (name, desc);
        }
    }
    desc = normalized
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or("")
        .to_string();
    (name, desc)
}

fn collect_skills_from_root(
    skills_dir: &Path,
    scope: &str,
    seen: &mut std::collections::HashSet<String>,
    out_skills: &mut Vec<CustomizationSkillItem>,
) {
    let Ok(entries) = fs::read_dir(skills_dir) else {
        return;
    };
    let mut subdirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    subdirs.sort();
    for p in subdirs {
        let skill_md = p.join("SKILL.md");
        if !skill_md.is_file() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&skill_md) else {
            continue;
        };
        let fallback_name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("skill");
        let (name, full_desc) = parse_skill_frontmatter(&raw, fallback_name);
        if !seen.insert(name.to_ascii_lowercase()) {
            continue;
        }
        // Antigravity injects only the manifest index line into the system prompt, not the SKILL.md body
        let manifest_line = format!("- {name} ({}): {full_desc}\n", skill_md.display());
        let est = estimate_antigravity_tokens(manifest_line.len());
        out_skills.push(CustomizationSkillItem {
            name,
            description: truncate_chars(&full_desc, 220),
            scope: scope.to_string(),
            estimated_tokens: est,
            excluded: false,
            path: skill_md.to_string_lossy().to_string(),
        });
    }
}

fn collect_workflows_from_root(
    wf_dir: &Path,
    scope: &str,
    seen: &mut std::collections::HashSet<String>,
    out_wfs: &mut Vec<CustomizationWorkflowItem>,
) {
    let Ok(entries) = fs::read_dir(wf_dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.sort();
    for p in files {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !ext.eq_ignore_ascii_case("md") && !ext.eq_ignore_ascii_case("markdown") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let fallback_name = p.file_stem().and_then(|n| n.to_str()).unwrap_or("workflow");
        let (name, desc) = parse_skill_frontmatter(&raw, fallback_name);
        if !seen.insert(name.to_ascii_lowercase()) {
            continue;
        }
        let est = estimate_antigravity_tokens(raw.len().min(400));
        out_wfs.push(CustomizationWorkflowItem {
            name,
            description: truncate_chars(&desc, 180),
            scope: scope.to_string(),
            path: p.to_string_lossy().to_string(),
            estimated_tokens: est,
        });
    }
}

fn collect_mcp_servers_from_json(
    mcp_cfg_path: &Path,
    source: &str,
    disabled_mcp: &HashSet<String>,
    seen: &mut HashSet<String>,
    out_servers: &mut Vec<McpServerItem>,
) {
    let Ok(bytes) = fs::read(mcp_cfg_path) else {
        return;
    };
    let Ok(val) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    let Some(map) = val.get("mcpServers").and_then(Value::as_object) else {
        return;
    };
    for (name, obj) in map {
        if !seen.insert(name.to_ascii_lowercase()) {
            continue;
        }
        let url_opt = obj
            .get("url")
            .or_else(|| obj.get("serverUrl"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let (transport, target, args) = if let Some(u) = url_opt {
            ("http".to_string(), u.to_string(), Vec::new())
        } else {
            let cmd = obj
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let args_vec = obj
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default();
            ("stdio".to_string(), cmd, args_vec)
        };
        let explicit_disabled = obj.get("disabled").and_then(Value::as_bool).unwrap_or(false)
            || disabled_mcp.contains(&name.to_ascii_lowercase());
        out_servers.push(McpServerItem {
            name: name.clone(),
            transport,
            target,
            args,
            enabled: !explicit_disabled,
            source: source.to_string(),
            config_path: mcp_cfg_path.to_string_lossy().to_string(),
        });
    }
}

pub fn scan_customizations(
    gemini_dirs: &[PathBuf],
    force_refresh: bool,
) -> CustomizationsSnapshot {
    scan_customizations_with_project(gemini_dirs, None, force_refresh)
}

pub fn scan_customizations_with_project(
    gemini_dirs: &[PathBuf],
    project_root: Option<&Path>,
    force_refresh: bool,
) -> CustomizationsSnapshot {
    let proj_opt = project_root.map(Path::to_path_buf);
    if !force_refresh {
        if let Ok(guard) = customizations_cache().lock() {
            if let Some((ts, ref cached_dirs, ref cached_proj, ref snap)) = *guard {
                if ts.elapsed() < CUSTOMIZATIONS_CACHE_TTL
                    && cached_dirs.as_slice() == gemini_dirs
                    && *cached_proj == proj_opt
                {
                    return snap.clone();
                }
            }
        }
    }

    let mut rules_tokens: usize = 0;
    let mut rules = Vec::new();
    let mut skills = Vec::new();
    let mut plugins = Vec::new();
    let mut workflows = Vec::new();
    let mut mcp_servers = Vec::new();
    let mut enabled_plugins = Vec::new();
    let mut disabled_plugins = std::collections::HashSet::<String>::new();
    let mut disabled_mcp = std::collections::HashSet::<String>::new();
    let mut seen_skills = std::collections::HashSet::<String>::new();
    let mut seen_rules = std::collections::HashSet::<String>::new();
    let mut seen_plugins = std::collections::HashSet::<String>::new();
    let mut seen_workflows = std::collections::HashSet::<String>::new();
    let mut seen_mcp_cfg = std::collections::HashSet::<String>::new();
    let mut seen_mcp_servers = std::collections::HashSet::<String>::new();
    let mut mcp_index_blocks = Vec::new();

    for dir in gemini_dirs {
        let cfg_path = dir.join("config").join("config.json");
        if let Ok(bytes) = fs::read(&cfg_path) {
            if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                if let Some(arr) = val.get("disabledMcpServers").and_then(Value::as_array) {
                    for item in arr.iter().filter_map(Value::as_str) {
                        disabled_mcp.insert(item.trim().to_ascii_lowercase());
                    }
                }
                if let Some(plugin_map) = val.get("plugins").and_then(Value::as_object) {
                    for (name, obj) in plugin_map {
                        if !seen_plugins.insert(name.clone()) {
                            continue;
                        }
                        let enabled = obj
                            .get("enabled")
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        if enabled {
                            enabled_plugins.push(name.clone());
                        } else {
                            disabled_plugins.insert(name.to_ascii_lowercase());
                        }
                        let version = obj
                            .get("installedFrom")
                            .and_then(|f| f.get("version"))
                            .and_then(Value::as_str)
                            .map(ToString::to_string);
                        let source = obj
                            .get("installedFrom")
                            .and_then(|f| f.get("marketplace"))
                            .and_then(Value::as_str)
                            .unwrap_or("Global")
                            .to_string();
                        let mut desc = format!("Antigravity plugin ({name})");
                        let manifest_candidates = [
                            dir.join("config").join("plugins").join(name).join(".claude-plugin").join("plugin.json"),
                            dir.join("config").join("plugins").join(name).join("plugin.json"),
                        ];
                        for mc in &manifest_candidates {
                            if let Ok(mb) = fs::read(mc) {
                                if let Ok(mv) = serde_json::from_slice::<Value>(&mb) {
                                    if let Some(d) = mv.get("description").and_then(Value::as_str) {
                                        if !d.trim().is_empty() {
                                            desc = truncate_chars(d.trim(), 180);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        plugins.push(CustomizationPluginItem {
                            name: name.clone(),
                            version,
                            description: desc,
                            source,
                            enabled,
                        });
                    }
                }
            }
        }
    }
    enabled_plugins.sort_by_key(|a| a.to_ascii_lowercase());

    if let Some(root) = proj_opt.as_deref().filter(|p| p.is_dir()) {
        for rname in ["AGENTS.md", "GEMINI.md"] {
            let rp = root.join(rname);
            if rp.is_file() && seen_rules.insert(format!("ws:{rname}")) {
                if let Ok(text) = fs::read_to_string(&rp) {
                    let est = estimate_antigravity_tokens(text.len());
                    rules_tokens += est;
                    let preview = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(rname);
                    rules.push(CustomizationRuleItem {
                        name: rname.to_string(),
                        scope: "Workspace".to_string(),
                        preview: truncate_chars(preview, 180),
                        estimated_tokens: est,
                        path: rp.to_string_lossy().to_string(),
                    });
                }
            }
        }
        for folder in [".agents", ".agent"] {
            let rdir = root.join(folder).join("rules");
            if let Ok(entries) = fs::read_dir(&rdir) {
                for entry in entries.flatten() {
                    let rp = entry.path();
                    if rp.is_file() && rp.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("md")).unwrap_or(false) {
                        let fname = entry.file_name().to_string_lossy().to_string();
                        if seen_rules.insert(format!("ws_rule:{fname}")) {
                            if let Ok(text) = fs::read_to_string(&rp) {
                                let est = estimate_antigravity_tokens(text.len());
                                rules_tokens += est;
                                let raw_preview = text
                                    .lines()
                                    .map(str::trim)
                                    .find(|l| !l.is_empty())
                                    .unwrap_or(&fname);
                                let preview = truncate_chars(raw_preview, 180);
                                rules.push(CustomizationRuleItem {
                                    name: fname,
                                    scope: "Workspace".to_string(),
                                    preview,
                                    estimated_tokens: est,
                                    path: rp.to_string_lossy().to_string(),
                                });
                            }
                        }
                    }
                }
            }
            collect_skills_from_root(&root.join(folder).join("skills"), "Workspace", &mut seen_skills, &mut skills);
            collect_workflows_from_root(&root.join(folder).join("workflows"), "Workspace", &mut seen_workflows, &mut workflows);
        }
    }

    for dir in gemini_dirs {
        let agents_md = dir.join("AGENTS.md");
        if agents_md.is_file() && seen_rules.insert("user_global".to_string()) {
            if let Ok(text) = fs::read_to_string(&agents_md) {
                let est = estimate_antigravity_tokens(text.len());
                rules_tokens += est;
                let preview = text
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("AGENTS.md workspace instructions");
                rules.push(CustomizationRuleItem {
                    name: "user_global".to_string(),
                    scope: "Global".to_string(),
                    preview: truncate_chars(preview, 180),
                    estimated_tokens: est,
                    path: agents_md.to_string_lossy().to_string(),
                });
            }
        }

        collect_skills_from_root(
            &dir.join("config").join("skills"),
            "Global",
            &mut seen_skills,
            &mut skills,
        );
        collect_workflows_from_root(
            &dir.join("config").join("global_workflows"),
            "Global",
            &mut seen_workflows,
            &mut workflows,
        );
        collect_workflows_from_root(
            &dir.join("config").join("workflows"),
            "Global",
            &mut seen_workflows,
            &mut workflows,
        );
        let builtin_app = dir.join("antigravity").join("builtin").join("skills");
        let builtin_cli = dir.join("antigravity-cli").join("builtin").join("skills");
        if builtin_app.is_dir() {
            collect_skills_from_root(&builtin_app, "Built-in", &mut seen_skills, &mut skills);
        } else {
            collect_skills_from_root(&builtin_cli, "Built-in", &mut seen_skills, &mut skills);
        }
        collect_mcp_servers_from_json(
            &dir.join("config").join("mcp_config.json"),
            "Global",
            &disabled_mcp,
            &mut seen_mcp_cfg,
            &mut mcp_servers,
        );
        for pname in &enabled_plugins {
            collect_skills_from_root(
                &dir.join("config").join("plugins").join(pname).join("skills"),
                "Plugin",
                &mut seen_skills,
                &mut skills,
            );
            collect_mcp_servers_from_json(
                &dir.join("config").join("plugins").join(pname).join("mcp_config.json"),
                &format!("Plugin ({pname})"),
                &disabled_mcp,
                &mut seen_mcp_cfg,
                &mut mcp_servers,
            );
        }

        // Antigravity injects `# <server>\nLazy:\n<tool_name>` indexes rather than raw .json tool schemas
        let cli_mcp_dir = dir.join("antigravity-cli").join("mcp");
        let app_mcp_dir = dir.join("antigravity").join("mcp");
        let mcp_dir = if cli_mcp_dir.is_dir() {
            cli_mcp_dir
        } else {
            app_mcp_dir
        };
        if let Ok(servers) = fs::read_dir(&mcp_dir) {
            let mut srv_paths: Vec<PathBuf> = servers
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            srv_paths.sort();
            for srv_path in srv_paths {
                let Some(srv_name) = srv_path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let srv_lower = srv_name.to_ascii_lowercase();
                let is_disabled = disabled_plugins.iter().any(|dp| {
                    srv_lower == *dp || srv_lower.starts_with(&format!("{dp}_"))
                });
                if is_disabled || !seen_mcp_servers.insert(srv_lower) {
                    continue;
                }
                if let Ok(files) = fs::read_dir(&srv_path) {
                    let mut tools: Vec<String> = files
                        .flatten()
                        .filter_map(|f| {
                            let name = f.file_name().to_string_lossy().to_string();
                            name.strip_suffix(".json").map(ToString::to_string)
                        })
                        .collect();
                    tools.sort();
                    if !tools.is_empty() {
                        mcp_index_blocks.push(format!("# {srv_name}\nLazy:\n{}", tools.join("\n")));
                    }
                }
            }
        }
    }

    let mcp_tokens = if mcp_index_blocks.is_empty() {
        0
    } else {
        estimate_antigravity_tokens(mcp_index_blocks.join("\n").len())
    };
    let token_budget: usize = 20_000;
    let avail_skills_budget = token_budget.saturating_sub(mcp_tokens);
    let mut by_size: Vec<usize> = (0..skills.len()).collect();
    by_size.sort_by(|&a, &b| {
        skills[a]
            .estimated_tokens
            .cmp(&skills[b].estimated_tokens)
            .then_with(|| skills[a].name.to_ascii_lowercase().cmp(&skills[b].name.to_ascii_lowercase()))
    });
    let mut skills_tokens: usize = 0;
    for idx in by_size {
        if skills_tokens + skills[idx].estimated_tokens <= avail_skills_budget {
            skills_tokens += skills[idx].estimated_tokens;
        } else {
            skills[idx].excluded = true;
        }
    }

    skills.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    plugins.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    workflows.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    mcp_servers.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    let snap = CustomizationsSnapshot {
        rules_tokens,
        skills_tokens,
        mcp_tokens,
        token_budget,
        skills,
        rules,
        plugins,
        workflows,
        mcp_servers,
        agents: Vec::new(),
    };
    if let Ok(mut guard) = customizations_cache().lock() {
        *guard = Some((Instant::now(), gemini_dirs.to_vec(), proj_opt, snap.clone()));
    }
    snap
}

fn validate_skill_slug(raw: &str) -> Result<String, String> {
    let slug: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else if c.is_whitespace() {
                '-'
            } else {
                '\0'
            }
        })
        .filter(|&c| c != '\0')
        .collect();
    if slug.is_empty() || slug == "." || slug == ".." || slug.len() > 64 {
        return Err(format!("Invalid skill name: {raw}"));
    }
    Ok(slug)
}

fn copy_dir_recursive_safe(src: &Path, dst: &Path, depth: usize) -> Result<(), String> {
    if depth > 6 {
        return Err("Skill directory nesting exceeds depth limit".to_string());
    }
    fs::create_dir_all(dst).map_err(|e| format!("Failed creating {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("Failed reading {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| format!("Dir entry error: {e}"))?;
        let p = entry.path();
        let meta = fs::symlink_metadata(&p)
            .map_err(|e| format!("Failed stating {}: {e}", p.display()))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_recursive_safe(&p, &target, depth + 1)?;
        } else if meta.is_file() && meta.len() <= 2 * 1024 * 1024 {
            fs::copy(&p, &target)
                .map_err(|e| format!("Failed copying {}: {e}", p.display()))?;
        }
    }
    Ok(())
}

pub fn import_user_skill_from_path(gemini_dir: &Path, source: &Path) -> Result<String, String> {
    let canon_src = fs::canonicalize(source)
        .map_err(|e| format!("Import source not found ({}): {e}", source.display()))?;
    let skills_root = gemini_dir.join("config").join("skills");
    fs::create_dir_all(&skills_root)
        .map_err(|e| format!("Failed creating skills directory: {e}"))?;

    if canon_src.is_dir() {
        let skill_md = canon_src.join("SKILL.md");
        if !skill_md.is_file() {
            return Err("Selected folder does not contain a SKILL.md file".to_string());
        }
        let raw = fs::read_to_string(&skill_md)
            .map_err(|e| format!("Failed reading SKILL.md: {e}"))?;
        let fallback = canon_src.file_name().and_then(|n| n.to_str()).unwrap_or("imported-skill");
        let (parsed_name, _) = parse_skill_frontmatter(&raw, fallback);
        let slug = validate_skill_slug(&parsed_name)?;
        let dst = skills_root.join(&slug);
        copy_dir_recursive_safe(&canon_src, &dst, 0)?;
        invalidate_customizations_cache();
        return Ok(slug);
    }

    let ext = canon_src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "md" || ext == "markdown" {
        let raw = fs::read_to_string(&canon_src)
            .map_err(|e| format!("Failed reading {}: {e}", canon_src.display()))?;
        let parent_or_stem = if canon_src
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"))
        {
            canon_src
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("custom-skill")
        } else {
            canon_src
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("custom-skill")
        };
        let (parsed_name, _) = parse_skill_frontmatter(&raw, parent_or_stem);
        let slug = validate_skill_slug(&parsed_name)?;
        let dst_dir = skills_root.join(&slug);
        fs::create_dir_all(&dst_dir)
            .map_err(|e| format!("Failed creating {}: {e}", dst_dir.display()))?;
        fs::write(dst_dir.join("SKILL.md"), raw.as_bytes())
            .map_err(|e| format!("Failed writing SKILL.md: {e}"))?;
        invalidate_customizations_cache();
        return Ok(slug);
    }

    if ext != "zip" {
        return Err("Skill import supports a folder, SKILL.md file, or .zip archive".to_string());
    }

    let file = File::open(&canon_src)
        .map_err(|e| format!("Failed opening zip archive: {e}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Invalid zip archive: {e}"))?;
    if archive.len() > 100 {
        return Err("Zip archive exceeds maximum 100-file skill limit".to_string());
    }

    let mut entries_buf: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut total_bytes: u64 = 0;
    let mut skill_md_idx: Option<usize> = None;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Corrupt zip entry: {e}"))?;
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                return Err("Symlinks inside skill zip archives are rejected".to_string());
            }
        }
        let Some(safe_rel) = entry.enclosed_name() else {
            return Err("Unsafe path traversal entry inside zip archive rejected".to_string());
        };
        if entry.is_dir() {
            continue;
        }
        let mut data = Vec::with_capacity((entry.size() as usize).min(2 * 1024 * 1024));
        let remaining_cap = (10 * 1024 * 1024u64).saturating_sub(total_bytes);
        entry
            .by_ref()
            .take(remaining_cap + 1)
            .read_to_end(&mut data)
            .map_err(|e| format!("Failed reading zip entry: {e}"))?;
        total_bytes = total_bytes.saturating_add(data.len() as u64);
        if total_bytes > 10 * 1024 * 1024 {
            return Err("Zip archive exceeds 10 MiB uncompressed limit".to_string());
        }
        if safe_rel
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"))
            && skill_md_idx.is_none()
        {
            skill_md_idx = Some(entries_buf.len());
        }
        entries_buf.push((safe_rel, data));
    }

    let idx = skill_md_idx.ok_or_else(|| "Zip archive does not contain a SKILL.md file".to_string())?;
    let (ref skill_rel, ref skill_bytes) = entries_buf[idx];
    let strip_prefix = skill_rel.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf);
    let raw_skill = String::from_utf8_lossy(skill_bytes);
    let fallback_slug = strip_prefix
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .or_else(|| canon_src.file_stem().and_then(|n| n.to_str()))
        .unwrap_or("imported-skill");
    let (parsed_name, _) = parse_skill_frontmatter(&raw_skill, fallback_slug);
    let slug = validate_skill_slug(&parsed_name)?;
    let dst_root = skills_root.join(&slug);
    fs::create_dir_all(&dst_root)
        .map_err(|e| format!("Failed creating {}: {e}", dst_root.display()))?;

    for (rel, data) in entries_buf {
        let final_rel = match &strip_prefix {
            Some(pref) => match rel.strip_prefix(pref) {
                Ok(stripped) if !stripped.as_os_str().is_empty() => stripped.to_path_buf(),
                _ => continue,
            },
            None => rel,
        };
        let target = dst_root.join(&final_rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating skill subfolder: {e}"))?;
        }
        fs::write(&target, &data)
            .map_err(|e| format!("Failed writing extracted file {}: {e}", target.display()))?;
    }

    invalidate_customizations_cache();
    Ok(slug)
}

pub fn create_user_skill(
    gemini_dir: &Path,
    name: &str,
    description: &str,
    instructions: &str,
) -> Result<String, String> {
    let slug = validate_skill_slug(name)?;
    let clean_desc = description.trim();
    if clean_desc.is_empty() {
        return Err("Skill description cannot be empty".to_string());
    }
    let clean_body = if instructions.trim().is_empty() {
        format!("# {slug}\n\nFollow this skill carefully.")
    } else {
        instructions.trim().to_string()
    };
    let content = format!(
        "---\nname: {slug}\ndescription: {clean_desc}\n---\n\n{clean_body}\n"
    );
    let dst_dir = gemini_dir.join("config").join("skills").join(&slug);
    fs::create_dir_all(&dst_dir)
        .map_err(|e| format!("Failed creating skill folder {}: {e}", dst_dir.display()))?;
    fs::write(dst_dir.join("SKILL.md"), content.as_bytes())
        .map_err(|e| format!("Failed writing SKILL.md: {e}"))?;
    invalidate_customizations_cache();
    Ok(slug)
}

pub fn remove_user_skill(gemini_dir: &Path, name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if !is_safe_segment(trimmed) {
        return Err(format!("Invalid skill name: {name}"));
    }
    let skills_root = gemini_dir.join("config").join("skills");
    let direct = skills_root.join(trimmed);
    let target = if direct.is_dir() {
        direct
    } else {
        let mut found = None;
        if let Ok(entries) = fs::read_dir(&skills_root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let sm = p.join("SKILL.md");
                if let Ok(raw) = fs::read_to_string(&sm) {
                    let fb = entry.file_name().to_string_lossy().to_string();
                    let (parsed_name, _) = parse_skill_frontmatter(&raw, &fb);
                    if parsed_name.eq_ignore_ascii_case(trimmed) {
                        found = Some(p);
                        break;
                    }
                }
            }
        }
        found.ok_or_else(|| format!("User skill not found in ~/.gemini/config/skills: {trimmed}"))?
    };

    let canon_root = fs::canonicalize(&skills_root)
        .map_err(|e| format!("Failed resolving skills root: {e}"))?;
    let canon_target = fs::canonicalize(&target)
        .map_err(|e| format!("Failed resolving skill path: {e}"))?;
    if !canon_target.starts_with(&canon_root) || canon_target == canon_root {
        return Err("Refusing to remove outside ~/.gemini/config/skills".to_string());
    }
    fs::remove_dir_all(&canon_target)
        .map_err(|e| format!("Failed removing skill {}: {e}", canon_target.display()))?;
    invalidate_customizations_cache();
    Ok(())
}

fn is_safe_segment(s: &str) -> bool {
    !s.is_empty() && !s.contains('/') && !s.contains('\\') && !s.contains("..") && !s.contains('\0')
}

fn locate_newest_brain_dir(gemini_dirs: &[PathBuf], agy_id: &str) -> Option<PathBuf> {
    if !is_safe_segment(agy_id) {
        return None;
    }
    let mut best: Option<(u64, PathBuf)> = None;
    for dir in gemini_dirs {
        for sub in ["antigravity", "antigravity-cli"] {
            let candidate = dir.join(sub).join("brain").join(agy_id);
            if let Ok(meta) = fs::metadata(&candidate) {
                if meta.is_dir() {
                    let (_, mtime_ms) = file_len_and_mtime_ms(&meta);
                    if best.as_ref().map(|(t, _)| mtime_ms >= *t).unwrap_or(true) {
                        best = Some((mtime_ms, candidate));
                    }
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn format_artifact_display_title(filename: &str) -> String {
    let stem = filename
        .strip_suffix(".md")
        .or_else(|| filename.strip_suffix(".txt"))
        .unwrap_or(filename);
    stem.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn inspect_conversation_overview(
    gemini_dirs: &[PathBuf],
    agy_id: &str,
) -> ConversationOverview {
    if !is_safe_segment(agy_id) {
        return ConversationOverview::default();
    }

    let mut subagent_map: HashMap<String, SubagentSummaryItem> = HashMap::new();
    for dir in gemini_dirs {
        for sub in ["antigravity", "antigravity-cli"] {
            let db_path = dir.join(sub).join("conversation_summaries.db");
            if !db_path.is_file() {
                continue;
            }
            let Ok(conn) = Connection::open_with_flags(
                &db_path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) else {
                continue;
            };
            let Ok(mut stmt) = conn.prepare(
                "SELECT conversation_id, title, agent_name, status, last_modified_time
                 FROM conversation_summaries
                 WHERE parent_conversation_id = ?1 AND killed = 0
                 ORDER BY last_modified_time DESC LIMIT 40",
            ) else {
                continue;
            };
            let Ok(rows) = stmt.query_map([agy_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1).unwrap_or_default(),
                    row.get::<_, String>(2).unwrap_or_default(),
                    row.get::<_, String>(3).unwrap_or_default(),
                    row.get::<_, String>(4).unwrap_or_default(),
                ))
            }) else {
                continue;
            };
            for (cid, title, agent_name, status, last_mod) in rows.flatten() {
                let ts_ms = parse_timestamp_ms(&last_mod).unwrap_or(0);
                subagent_map.entry(cid.clone()).or_insert(SubagentSummaryItem {
                    conversation_id: cid,
                    title: if title.trim().is_empty() {
                        "Subagent".to_string()
                    } else {
                        title
                    },
                    agent_name,
                    status,
                    updated_at_ms: ts_ms,
                });
            }
        }
    }
    let mut subagents: Vec<SubagentSummaryItem> = subagent_map.into_values().collect();
    subagents.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms));

    let mut brain_tasks = Vec::new();
    let mut artifacts = Vec::new();
    if let Some(brain_dir) = locate_newest_brain_dir(gemini_dirs, agy_id) {
        let mut artifact_dirs = vec![
            (None, brain_dir.clone()),
            (Some(".tempmediaStorage".to_string()), brain_dir.join(".tempmediaStorage")),
            (Some("scratch".to_string()), brain_dir.join("scratch")),
        ];
        for (prefix, dir_path) in artifact_dirs.drain(..) {
            let Ok(entries) = fs::read_dir(&dir_path) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let raw_name = entry.file_name().to_string_lossy().to_string();
                if raw_name.starts_with('.') || raw_name.ends_with(".metadata.json") {
                    continue;
                }
                let fname = match &prefix {
                    Some(pref) => format!("{pref}/{raw_name}"),
                    None => raw_name.clone(),
                };
                let Ok(meta) = fs::metadata(&p) else {
                    continue;
                };
                let (_, mut mtime_ms) = file_len_and_mtime_ms(&meta);
                let mut summary = String::new();
                if prefix.is_none() {
                    let meta_sidecar = brain_dir.join(format!("{raw_name}.metadata.json"));
                    if let Ok(mbytes) = fs::read(&meta_sidecar) {
                        if let Ok(mval) = serde_json::from_slice::<Value>(&mbytes) {
                            if let Some(s) = mval.get("summary").and_then(Value::as_str) {
                                summary = truncate_chars(s.trim(), 160);
                            }
                            if let Some(upd) = mval.get("updatedAt").and_then(Value::as_str) {
                                if let Some(parsed) = parse_timestamp_ms(upd) {
                                    mtime_ms = parsed;
                                }
                            }
                        }
                    }
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let media_kind = match ext.as_str() {
                    "md" | "markdown" | "mdx" => "markdown",
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" => "image",
                    "mp4" | "webm" | "mov" | "mkv" | "m4v" => "video",
                    "mp3" | "wav" | "ogg" | "flac" => "audio",
                    "pdf" => "pdf",
                    _ => "text",
                };
                artifacts.push(BrainArtifactItem {
                    title: format_artifact_display_title(&raw_name),
                    is_markdown: media_kind == "markdown",
                    filename: fname,
                    summary,
                    updated_at_ms: mtime_ms,
                    full_path: p.to_string_lossy().to_string(),
                    media_kind: media_kind.to_string(),
                });
            }
        }
        artifacts.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms));

        let tasks_dir = brain_dir.join(".system_generated").join("tasks");
        if let Ok(entries) = fs::read_dir(&tasks_dir) {
            let mut raw_logs = Vec::new();
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let fname = entry.file_name().to_string_lossy().to_string();
                if !fname.ends_with(".log") && !fname.ends_with(".txt") {
                    continue;
                }
                if let Ok(meta) = fs::metadata(&p) {
                    let (len, mtime_ms) = file_len_and_mtime_ms(&meta);
                    raw_logs.push((mtime_ms, len, fname, p));
                }
            }
            raw_logs.sort_by(|a, b| b.0.cmp(&a.0));
            for (mtime_ms, size_bytes, fname, p) in raw_logs.into_iter().take(40) {
                let preview_line = File::open(&p)
                    .ok()
                    .and_then(|f| {
                        let mut buf = Vec::with_capacity(512);
                        f.take(512).read_to_end(&mut buf).ok()?;
                        let text = String::from_utf8_lossy(&buf);
                        text.lines()
                            .map(str::trim)
                            .find(|l| !l.is_empty())
                            .map(|l| truncate_chars(l, 120))
                    })
                    .unwrap_or_else(|| "Task log".to_string());
                let id = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&fname)
                    .to_string();
                brain_tasks.push(BrainTaskLogItem {
                    id,
                    filename: fname,
                    updated_at_ms: mtime_ms,
                    size_bytes,
                    preview_line,
                });
            }
        }
    }

    ConversationOverview {
        subagents,
        brain_tasks,
        artifacts,
    }
}

fn read_capped_brain_preview(path: &Path, display_path: &str) -> Result<FilePreviewContent, String> {
    let file = File::open(path).map_err(|e| format!("Failed opening {display_path}: {e}"))?;
    let size_bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut buf = Vec::with_capacity(MAX_BRAIN_PREVIEW_BYTES.min(size_bytes as usize + 1));
    file.take((MAX_BRAIN_PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading {display_path}: {e}"))?;
    let truncated = buf.len() > MAX_BRAIN_PREVIEW_BYTES;
    if truncated {
        buf.truncate(MAX_BRAIN_PREVIEW_BYTES);
    }
    if buf.iter().take(4096).any(|&b| b == 0) {
        return Ok(FilePreviewContent {
            path: display_path.to_string(),
            content: "[Binary file preview omitted]".to_string(),
            truncated: false,
            size_bytes,
        });
    }
    let mut content = String::from_utf8_lossy(&buf).into_owned();
    if truncated {
        content.push_str("\n\n... [Preview truncated at 256 KiB] ...");
    }
    Ok(FilePreviewContent {
        path: display_path.to_string(),
        content,
        truncated,
        size_bytes,
    })
}

pub fn read_skill_markdown_preview(
    gemini_dirs: &[PathBuf],
    skill_name: &str,
) -> Result<FilePreviewContent, String> {
    read_skill_markdown_preview_with_project(gemini_dirs, None, skill_name)
}

pub fn read_skill_markdown_preview_with_project(
    gemini_dirs: &[PathBuf],
    project_root: Option<&Path>,
    skill_name: &str,
) -> Result<FilePreviewContent, String> {
    let trimmed = skill_name.trim().trim_start_matches('/');
    if !is_safe_segment(trimmed) {
        return Err("Invalid skill name".to_string());
    }
    let lookup_lower = trimmed.to_ascii_lowercase();
    let mut snap = scan_customizations_with_project(gemini_dirs, project_root, false);
    let mut matched = snap
        .skills
        .into_iter()
        .find(|s| s.name.to_ascii_lowercase() == lookup_lower);
    if matched.is_none() {
        snap = scan_customizations_with_project(gemini_dirs, project_root, true);
        matched = snap
            .skills
            .into_iter()
            .find(|s| s.name.to_ascii_lowercase() == lookup_lower);
    }
    let item = matched.ok_or_else(|| format!("Skill not found: {trimmed}"))?;
    let target = PathBuf::from(&item.path);
    if !target.is_file() {
        return Err(format!("SKILL.md file not found for {}", item.name));
    }
    read_capped_brain_preview(&target, &item.path)
}

fn is_safe_brain_artifact_relpath(rel: &str) -> bool {
    if is_safe_segment(rel) {
        return true;
    }
    if let Some(sub) = rel
        .strip_prefix("scratch/")
        .or_else(|| rel.strip_prefix(".tempmediaStorage/"))
    {
        return is_safe_segment(sub);
    }
    false
}

pub fn read_brain_item_preview(
    gemini_dirs: &[PathBuf],
    agy_id: &str,
    kind: &str,
    filename: &str,
) -> Result<FilePreviewContent, String> {
    if !is_safe_segment(agy_id)
        || (kind == "artifact" && !is_safe_brain_artifact_relpath(filename))
        || (kind != "artifact" && !is_safe_segment(filename))
    {
        return Err("Invalid brain identifier or filename".to_string());
    }
    let brain_dir = locate_newest_brain_dir(gemini_dirs, agy_id)
        .ok_or_else(|| format!("Brain directory not found for {agy_id}"))?;
    let canon_brain = fs::canonicalize(&brain_dir)
        .map_err(|e| format!("Failed resolving brain directory: {e}"))?;
    let raw_target = match kind {
        "artifact" => brain_dir.join(filename),
        "task" => brain_dir.join(".system_generated").join("tasks").join(filename),
        other => return Err(format!("Unsupported brain item kind: {other}")),
    };
    let canon_target = fs::canonicalize(&raw_target)
        .map_err(|_| format!("Item not found: {filename}"))?;
    if !canon_target.starts_with(&canon_brain) || !canon_target.is_file() {
        return Err(format!("Item escapes brain directory: {filename}"));
    }
    read_capped_brain_preview(&canon_target, filename)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::StepKind;
    use rusqlite::Connection;
    use tempfile::tempdir;

    #[test]
    fn test_percent_decode_file_uri_handles_spaces_and_windows_drives() {
        assert_eq!(
            percent_decode_file_uri("file:///home/mukti/Projects/Script/paquito%20poweranger"),
            Some("/home/mukti/Projects/Script/paquito poweranger".to_string())
        );
        assert_eq!(
            percent_decode_file_uri("file:///C:/Users/Mukti/My%20Repo"),
            Some("C:/Users/Mukti/My Repo".to_string())
        );
        assert_eq!(percent_decode_file_uri(""), None);
        assert_eq!(percent_decode_file_uri("https://example.com"), None);
    }

    #[test]
    fn test_sync_imports_projects_backfills_missing_uri_and_imports_conversations() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let proj_cfg = gemini.join("config").join("projects");
        let ag_dir = gemini.join("antigravity");
        std::fs::create_dir_all(&proj_cfg).unwrap();
        std::fs::create_dir_all(&ag_dir).unwrap();

        std::fs::write(
            proj_cfg.join("p1.json"),
            r#"{
                "id": "proj-1",
                "name": "MuktOS",
                "projectResources": { "resources": [{ "folderUri": "file:///home/mukti/Projects/MuktOS" }] }
            }"#,
        )
        .unwrap();

        std::fs::write(
            proj_cfg.join("p2.json"),
            r#"{
                "id": "proj-2",
                "name": "MyBarangGweh",
                "projectResources": { "resources": [{ "folderUri": "" }] }
            }"#,
        )
        .unwrap();

        std::fs::write(
            proj_cfg.join("sidecar.json"),
            r#"{
                "id": "default-cli-project",
                "name": "CLI Project",
                "projectResources": { "resources": [] }
            }"#,
        )
        .unwrap();

        let db_path = ag_dir.join("conversation_summaries.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                preview TEXT NOT NULL DEFAULT '',
                step_count INTEGER NOT NULL DEFAULT 0,
                last_modified_time DATETIME NOT NULL,
                workspace_uris TEXT NOT NULL,
                project_id TEXT NOT NULL DEFAULT '',
                parent_conversation_id TEXT NOT NULL DEFAULT '',
                killed NUMERIC NOT NULL DEFAULT 0
            );",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            (
                "conv-muktos",
                "Custom Linux OS Brainstorming",
                "gw pengen bikin sebuah os",
                42,
                "2026-12-15 15:02:06.023542193+00:00",
                r#"["file:///home/mukti/Projects/MuktOS"]"#,
                "proj-1",
                "",
                0,
            ),
        )
        .unwrap();

        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            (
                "conv-barang",
                "Functional Document Creation",
                "buatkan functional document",
                18,
                "2026-12-15 02:08:25.539108188+00:00",
                r#"["file:///home/mukti/Projects/Node/MyBarangGweh"]"#,
                "proj-2",
                "",
                0,
            ),
        )
        .unwrap();

        conn.execute(
            "INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            (
                "conv-subagent",
                "Subagent Research",
                "subagent",
                5,
                "2026-12-15 15:05:00+00:00",
                r#"[]"#,
                "proj-1",
                "conv-muktos",
                0,
            ),
        )
        .unwrap();
        drop(conn);

        let store = Storage::new(dir.path().join("rg-data")).unwrap();
        sync_local_antigravity_state(&store, std::slice::from_ref(&gemini)).unwrap();

        let projects = store.list_projects().unwrap();
        assert_eq!(projects.len(), 2);
        assert!(projects
            .iter()
            .any(|p| p.name == "MuktOS" && p.path == "/home/mukti/Projects/MuktOS"));
        assert!(projects
            .iter()
            .any(|p| p.name == "MyBarangGweh"
                && p.path == "/home/mukti/Projects/Node/MyBarangGweh"));

        let convs = store.list_conversations().unwrap();
        assert_eq!(convs.len(), 2);
        assert_eq!(convs[0].title, "Custom Linux OS Brainstorming");
        assert_eq!(convs[0].agy_conversation_id.as_deref(), Some("conv-muktos"));
        assert_eq!(convs[0].project_id.as_deref(), Some("proj-1"));
        assert!(convs[0].updated_at_ms > convs[1].updated_at_ms);
    }

    #[test]
    fn test_load_brain_transcript_parses_user_request_thinking_tools_and_markdown() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let log_dir = gemini
            .join("antigravity")
            .join("brain")
            .join("conv-123")
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&log_dir).unwrap();
        std::fs::write(
            log_dir.join("transcript.jsonl"),
            concat!(
                r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-15T10:00:00Z","content":"<USER_REQUEST>\nbantu cek project ini\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\ntime\n</ADDITIONAL_METADATA>"}"#,
                "\n",
                r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-15T10:00:03Z","model":"gemini-4-carbon-high","input_tokens":100,"output_tokens":50,"thinking":"Inspecting files first.","tool_calls":[{"name":"read_file","args":{"Path":"/tmp/a.rs"}}]}"#,
                "\n",
                r#"{"step_index":2,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-15T10:00:06Z","model":"gemini-4-carbon-high","input_tokens":120,"output_tokens":80,"content":"Ini hasil pengecekannya."}"#,
                "\n"
            ),
        )
        .unwrap();

        let tr = load_brain_transcript_from_dirs(
            std::slice::from_ref(&gemini),
            "agy-conv-123",
            "conv-123",
        )
        .expect("transcript loaded");
        assert_eq!(tr.turns.len(), 1);
        assert_eq!(tr.turns[0].user_text, "bantu cek project ini");
        assert!(tr.turns[0]
            .steps
            .iter()
            .any(|s| s.kind == StepKind::Thinking && s.text.contains("Inspecting files")));
        assert!(tr.turns[0]
            .steps
            .iter()
            .any(|s| s.kind == StepKind::Tool && s.tool_name.as_deref() == Some("read_file")));
        assert!(tr.turns[0]
            .steps
            .iter()
            .any(|s| s.kind == StepKind::AgentResponse && s.text == "Ini hasil pengecekannya."));
    }

    #[test]
    fn test_load_brain_transcript_tail_window_handles_large_jsonl() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let log_dir = gemini
            .join("antigravity")
            .join("brain")
            .join("conv-huge")
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&log_dir).unwrap();

        let tr_path = log_dir.join("transcript.jsonl");
        let filler_payload = "é".repeat(4096);
        let filler_line = format!(
            "{{\"step_index\":0,\"source\":\"TOOL_OUTPUT\",\"type\":\"TOOL_RESULT\",\"content\":\"{}\"}}\n",
            filler_payload
        );
        let mut buf = String::with_capacity(2_350_000);
        // Push early turn before the 2 MiB window + enough multi-byte lines to push past 2.2 MiB
        buf.push_str(
            r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-15T09:00:00Z","content":"old early turn"}"#,
        );
        buf.push('\n');
        while buf.len() < 2_250_000 {
            buf.push_str(&filler_line);
        }
        buf.push_str(
            r#"{"step_index":1,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-15T12:00:00Z","content":"<USER_REQUEST>\nrecent tail turn\n</USER_REQUEST>"}"#,
        );
        buf.push('\n');
        buf.push_str(
            r#"{"step_index":2,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-15T12:00:05Z","content":"Tail answer loaded cleanly."}"#,
        );
        buf.push('\n');
        std::fs::write(&tr_path, buf.as_bytes()).unwrap();

        let tr = load_brain_transcript_from_dirs(
            std::slice::from_ref(&gemini),
            "agy-conv-huge",
            "conv-huge",
        )
        .expect("tail transcript loaded");
        assert!(tr.turns.iter().any(|t| t.user_text == "recent tail turn"));
        assert!(tr.turns.iter().any(|t| {
            t.steps
                .iter()
                .any(|s| s.kind == StepKind::AgentResponse && s.text == "Tail answer loaded cleanly.")
        }));
    }

    #[test]
    fn test_compute_analytics_customizations_and_brain_overview() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let cfg = gemini.join("config");
        let skill_dir = cfg.join("skills").join("code-humanizer");
        let brain_dir = gemini.join("antigravity").join("brain").join("conv-ov");
        let tasks_dir = brain_dir.join(".system_generated").join("tasks");
        let logs_dir = brain_dir.join(".system_generated").join("logs");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::create_dir_all(&tasks_dir).unwrap();
        std::fs::create_dir_all(&logs_dir).unwrap();

        std::fs::write(gemini.join("AGENTS.md"), "# Global Rules\nAlways test.").unwrap();
        let large_body = "Detailed body line.\n".repeat(5500);
        std::fs::write(
            skill_dir.join("SKILL.md"),
            format!("---\nname: code-humanizer\ndescription: >\n  Clean structural\n  refactors.\n---\n{large_body}"),
        )
        .unwrap();
        // Add an overflow skill with a massive frontmatter description to test budget exclusion
        let overflow_skill_dir = cfg.join("skills").join("huge-overflow");
        std::fs::create_dir_all(&overflow_skill_dir).unwrap();
        let huge_desc = "token ".repeat(11_000);
        std::fs::write(
            overflow_skill_dir.join("SKILL.md"),
            format!("---\nname: huge-overflow\ndescription: {huge_desc}\n---\nBody"),
        )
        .unwrap();
        std::fs::write(
            cfg.join("config.json"),
            r#"{"plugins":{"context7":{"enabled":true,"installedFrom":{"marketplace":"partners","version":"1.0.1"}}}}"#,
        )
        .unwrap();
        std::fs::write(
            logs_dir.join("transcript.jsonl"),
            r#"{"created_at":"2026-12-22T10:00:00Z","model":"gemini-4-carbon-high","input_tokens":500,"output_tokens":100,"cache_read_tokens":2000}"#,
        )
        .unwrap();
        std::fs::write(brain_dir.join("my-plan.md"), "# My Plan\nDetails").unwrap();
        std::fs::write(
            brain_dir.join("my-plan.md.metadata.json"),
            r#"{"summary":"Plan summary","updatedAt":"2026-12-22T12:00:00Z"}"#,
        )
        .unwrap();
        std::fs::write(tasks_dir.join("task-42.log"), "Running cargo test\nok 12 passed").unwrap();

        let analytics = compute_local_token_analytics(std::slice::from_ref(&gemini));
        assert_eq!(analytics.all_time.input_tokens, 500);
        assert_eq!(analytics.all_time.output_tokens, 100);
        assert_eq!(analytics.models.len(), 1);
        assert_eq!(analytics.models[0].model, "gemini-4-carbon-high");

        let custom = scan_customizations(std::slice::from_ref(&gemini), true);
        assert_eq!(custom.skills.len(), 2);
        let ch = custom.skills.iter().find(|s| s.name == "code-humanizer").unwrap();
        assert!(!ch.excluded);
        assert!(ch.estimated_tokens < 200, "body size must not inflate manifest tokens: {}", ch.estimated_tokens);
        assert_eq!(ch.description, "Clean structural refactors.");
        let expected_suffix = Path::new("code-humanizer").join("SKILL.md");
        assert!(
            Path::new(&ch.path).ends_with(&expected_suffix),
            "expected SKILL.md path on CustomizationSkillItem, got {:?}",
            ch.path
        );
        let skill_doc =
            read_skill_markdown_preview(std::slice::from_ref(&gemini), "code-humanizer")
                .expect("should read discovered SKILL.md preview");
        assert!(Path::new(&skill_doc.path).ends_with(&expected_suffix));
        assert!(skill_doc.content.contains("name: code-humanizer"));
        assert!(skill_doc.content.contains("Detailed body line."));
        assert!(read_skill_markdown_preview(std::slice::from_ref(&gemini), "../secret").is_err());
        let ov = custom.skills.iter().find(|s| s.name == "huge-overflow").unwrap();
        assert!(ov.excluded);
        assert!(custom.skills_tokens + custom.mcp_tokens <= 20_000);
        assert_eq!(custom.rules.len(), 1);
        assert_eq!(custom.plugins.len(), 1);
        assert_eq!(custom.plugins[0].name, "context7");

        let overview = inspect_conversation_overview(std::slice::from_ref(&gemini), "conv-ov");
        assert_eq!(overview.artifacts.len(), 1);
        assert_eq!(overview.artifacts[0].summary, "Plan summary");
        assert_eq!(overview.brain_tasks.len(), 1);
        assert_eq!(overview.brain_tasks[0].id, "task-42");

        let art = read_brain_item_preview(
            std::slice::from_ref(&gemini),
            "conv-ov",
            "artifact",
            "my-plan.md",
        )
        .unwrap();
        assert!(art.content.contains("# My Plan"));
        assert!(read_brain_item_preview(
            std::slice::from_ref(&gemini),
            "conv-ov",
            "artifact",
            "../secret.txt",
        )
        .is_err());
    }

    #[test]
    fn test_load_brain_transcript_handles_step_rewind_and_db_max_idx_undo() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let app_dir = gemini.join("antigravity");
        let log_dir = app_dir
            .join("brain")
            .join("conv-undo")
            .join(".system_generated")
            .join("logs");
        let conv_dir = app_dir.join("conversations");
        std::fs::create_dir_all(&log_dir).unwrap();
        std::fs::create_dir_all(&conv_dir).unwrap();

        let tr_path = log_dir.join("transcript.jsonl");
        std::fs::write(
            &tr_path,
            concat!(
                r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-27T01:00:00Z","content":"<USER_REQUEST>\nturn keep\n</USER_REQUEST>"}"#,
                "\n",
                r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-27T01:00:01Z","input_tokens":50,"output_tokens":10,"thinking":"first thought"}"#,
                "\n",
                r#"{"step_index":2,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-27T01:00:02Z","input_tokens":55,"output_tokens":15,"content":"old undone answer"}"#,
                "\n",
                r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-27T01:01:00Z","input_tokens":60,"output_tokens":20,"content":"rewound answer"}"#,
                "\n",
                r#"{"step_index":2,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-27T01:02:00Z","content":"<USER_REQUEST>\nprompt undone at tail\n</USER_REQUEST>"}"#,
                "\n",
                r#"{"step_index":3,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-27T01:02:05Z","input_tokens":70,"output_tokens":25,"content":"tail reply undone"}"#,
                "\n"
            ),
        )
        .unwrap();

        // DB shows max active idx == 1 (turns/steps 2 and 3 were undone without subsequent prompt)
        let db_path = conv_dir.join("conv-undo.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("CREATE TABLE steps (idx INTEGER PRIMARY KEY); INSERT INTO steps (idx) VALUES (0), (1);")
            .unwrap();
        drop(conn);

        let tr = load_brain_transcript_from_dirs(
            std::slice::from_ref(&gemini),
            "agy-conv-undo",
            "conv-undo",
        )
        .unwrap();
        assert_eq!(tr.turns.len(), 1);
        assert_eq!(tr.turns[0].user_text, "turn keep");
        assert_eq!(tr.turns[0].steps.len(), 1);
        assert_eq!(tr.turns[0].steps[0].text, "rewound answer");
        assert_eq!(tr.turns[0].usage.as_ref().unwrap().output_tokens, 20);
    }

    #[test]
    fn test_sync_ide_snapshot_to_cli_backups_wal_db_and_tail() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let ide_app = gemini.join("antigravity");
        let ide_conv_dir = ide_app.join("conversations");
        let ide_brain = ide_app.join("brain").join("conv-ide");
        let ide_logs = ide_brain.join(".system_generated").join("logs");
        std::fs::create_dir_all(&ide_conv_dir).unwrap();
        std::fs::create_dir_all(&ide_logs).unwrap();

        let src_db = ide_conv_dir.join("conv-ide.db");
        let conn = Connection::open(&src_db).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE steps (idx INTEGER PRIMARY KEY, val TEXT);
             INSERT INTO steps (idx, val) VALUES (0, 'hi'), (1, 'hello from wal');",
        )
        .unwrap();
        // Keep conn open while snapshotting to prove WAL-safe online backup works alongside IDE
        std::fs::write(ide_brain.join("plan.md"), "# Plan").unwrap();
        std::fs::write(
            ide_logs.join("transcript.jsonl"),
            r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-27T01:00:00Z","content":"hi"}"#,
        )
        .unwrap();

        let synced = sync_ide_snapshot_to_cli(std::slice::from_ref(&gemini), "conv-ide", false).unwrap();
        assert!(synced);
        drop(conn);

        let cli_db = gemini.join("antigravity-cli").join("conversations").join("conv-ide.db");
        assert!(cli_db.is_file());
        let check = Connection::open(&cli_db).unwrap();
        let count: i64 = check.query_row("SELECT COUNT(*) FROM steps", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 2);
        assert!(gemini.join("antigravity-cli").join("brain").join("conv-ide").join("plan.md").is_file());
        assert!(gemini
            .join("antigravity-cli")
            .join("brain")
            .join("conv-ide")
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl")
            .is_file());
    }

    #[test]
    fn test_rollback_cli_conversation_to_turn_rewinds_sqlite_and_transcript() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let cli_root = gemini.join("antigravity-cli");
        let conv_dir = cli_root.join("conversations");
        let logs = cli_root
            .join("brain")
            .join("conv-undo-exec")
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&conv_dir).unwrap();
        std::fs::create_dir_all(&logs).unwrap();

        let db_path = conv_dir.join("conv-undo-exec.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, step_payload BLOB);
             CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY);
             INSERT INTO steps VALUES (0, 14, X'7475726E2031'), (1, 15, X'616E7331'), (2, 14, X'7475726E2032'), (3, 15, X'616E7332');
             INSERT INTO gen_metadata VALUES (0), (1), (2), (3);",
        )
        .unwrap();
        drop(conn);

        std::fs::write(
            logs.join("transcript.jsonl"),
            [
                r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-27T01:00:00Z","content":"turn one"}"#,
                r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-27T01:00:02Z","content":"answer one"}"#,
                r#"{"step_index":2,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-27T01:01:00Z","content":"turn two to undo"}"#,
                r#"{"step_index":3,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-27T01:01:02Z","content":"answer two"}"#,
            ]
            .join("\n"),
        )
        .unwrap();

        let rolled = rollback_cli_conversation_to_turn(
            std::slice::from_ref(&gemini),
            "conv-undo-exec",
            "turn two to undo",
            parse_timestamp_ms("2026-12-27T01:01:00Z").unwrap(),
        )
        .unwrap();
        assert!(rolled);

        let check = Connection::open(&db_path).unwrap();
        let max_idx: Option<i64> = check.query_row("SELECT MAX(idx) FROM steps", [], |r| r.get(0)).unwrap();
        assert_eq!(max_idx, Some(1));
        let gen_cnt: i64 = check.query_row("SELECT COUNT(*) FROM gen_metadata", [], |r| r.get(0)).unwrap();
        assert_eq!(gen_cnt, 2);

        let tr = load_brain_transcript_from_dirs(
            std::slice::from_ref(&gemini),
            "agy-conv-undo-exec",
            "conv-undo-exec",
        )
        .unwrap();
        assert_eq!(tr.turns.len(), 1);
        assert_eq!(tr.turns[0].user_text, "turn one");
        assert_eq!(tr.turns[0].steps[0].text, "answer one");
    }

    #[test]
    fn test_load_brain_transcript_does_not_fallback_to_ide_after_turn_one_undo_zeros_cli_transcript() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let ide_logs = gemini
            .join("antigravity")
            .join("brain")
            .join("conv-undo-t1")
            .join(".system_generated")
            .join("logs");
        let cli_root = gemini.join("antigravity-cli");
        let conv_dir = cli_root.join("conversations");
        let cli_logs = cli_root
            .join("brain")
            .join("conv-undo-t1")
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&ide_logs).unwrap();
        std::fs::create_dir_all(&conv_dir).unwrap();
        std::fs::create_dir_all(&cli_logs).unwrap();

        let turn_one_lines = [
            r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-27T01:00:00Z","content":"turn one"}"#,
            r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-27T01:00:02Z","content":"answer one"}"#,
        ]
        .join("\n");
        std::fs::write(ide_logs.join("transcript.jsonl"), &turn_one_lines).unwrap();

        std::thread::sleep(std::time::Duration::from_millis(20));

        let db_path = conv_dir.join("conv-undo-t1.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, step_payload BLOB);
             CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY);
             INSERT INTO steps VALUES (0, 14, X'7475726E2031'), (1, 15, X'616E7331');
             INSERT INTO gen_metadata VALUES (0), (1);",
        )
        .unwrap();
        drop(conn);

        let cli_transcript = cli_logs.join("transcript.jsonl");
        std::fs::write(&cli_transcript, &turn_one_lines).unwrap();

        let rolled = rollback_cli_conversation_to_turn(
            std::slice::from_ref(&gemini),
            "conv-undo-t1",
            "turn one",
            parse_timestamp_ms("2026-12-27T01:00:00Z").unwrap(),
        )
        .unwrap();
        assert!(rolled);
        assert_eq!(std::fs::metadata(&cli_transcript).unwrap().len(), 0);

        let tr = load_brain_transcript_from_dirs(
            std::slice::from_ref(&gemini),
            "local-undo-t1",
            "conv-undo-t1",
        )
        .expect("should return empty transcript instead of falling back to stale IDE snapshot");
        assert!(
            tr.turns.is_empty(),
            "expected 0 turns after Turn 1 undo even with IDE snapshot present, got {}",
            tr.turns.len()
        );
    }

    #[test]
    fn test_sync_detects_running_ide_status_and_preserves_update_steps_and_focus() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let ide_dir = gemini.join("antigravity");
        let conv_dir = ide_dir.join("conversations");
        let logs_dir = ide_dir.join("brain").join("conv-live").join(".system_generated").join("logs");
        std::fs::create_dir_all(&conv_dir).unwrap();
        std::fs::create_dir_all(&logs_dir).unwrap();

        let sum_conn = Connection::open(ide_dir.join("conversation_summaries.db")).unwrap();
        sum_conn
            .execute_batch(
                "CREATE TABLE conversation_summaries (
                    conversation_id TEXT PRIMARY KEY,
                    title TEXT NOT NULL DEFAULT '',
                    preview TEXT NOT NULL DEFAULT '',
                    step_count INTEGER NOT NULL DEFAULT 0,
                    last_modified_time DATETIME NOT NULL,
                    workspace_uris TEXT NOT NULL,
                    project_id TEXT NOT NULL DEFAULT '',
                    parent_conversation_id TEXT NOT NULL DEFAULT '',
                    status TEXT NOT NULL DEFAULT '',
                    not_fully_idle INTEGER NOT NULL DEFAULT 0,
                    killed NUMERIC NOT NULL DEFAULT 0
                );
                INSERT INTO conversation_summaries VALUES
                  ('conv-live', 'Live IDE Task', 'Working...', 22, '2026-12-28 03:00:00Z', '[\"file:///tmp/demo\"]', 'proj-1', '', 'CASCADE_RUN_STATUS_RUNNING', 1, 0),
                  ('conv-done', 'Finished Task', 'Done', 4, '2026-12-28 02:50:00Z', '[\"file:///tmp/demo\"]', 'proj-1', '', 'CASCADE_RUN_STATUS_IDLE', 0, 0);",
            )
            .unwrap();
        drop(sum_conn);

        let (_projs, convs) = collect_from_gemini_dir(
            &gemini,
            "gemini-4-carbon-high",
            "high",
            ExecutionMode::RequestReview,
        );
        let live_meta = convs.iter().find(|c| c.agy_conversation_id.as_deref() == Some("conv-live")).unwrap();
        let done_meta = convs.iter().find(|c| c.agy_conversation_id.as_deref() == Some("conv-done")).unwrap();
        assert!(live_meta.is_running);
        assert!(!done_meta.is_running);

        // Include >18 tool calls plus update_steps (JSON stringified) & update_focus late in the turn
        let mut lines = vec![
            r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-28T03:00:00Z","content":"run release"}"#.to_string(),
        ];
        for i in 1..=20usize {
            lines.push(format!(
                r#"{{"step_index":{i},"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-28T03:00:{i:02}Z","tool_calls":[{{"name":"read_file","args":{{"Path":"/tmp/f{i}.ts"}}}}]}}"#
            ));
        }
        lines.push(
            r#"{"step_index":21,"source":"MODEL","type":"PLANNER_RESPONSE","created_at":"2026-12-28T03:00:25Z","tool_calls":[{"name":"update_steps","args":{"steps":"[{\"status\":\"done\",\"title\":\"Build project\"},{\"status\":\"in_progress\",\"title\":\"Push release tag\"}]"}},{"name":"update_focus","args":{"focus":"\"Pushing v0.2.6 tag to GitHub\""}}]}"#.to_string(),
        );
        std::fs::write(logs_dir.join("transcript.jsonl"), lines.join("\n")).unwrap();

        let tr = load_brain_transcript_from_dirs(
            std::slice::from_ref(&gemini),
            "agy-conv-live",
            "conv-live",
        )
        .unwrap();
        assert_eq!(tr.turns.len(), 1);
        let steps = &tr.turns[0].steps;
        let steps_tool = steps.iter().find(|s| s.tool_name.as_deref() == Some("update_steps")).expect("update_steps must be preserved");
        let focus_tool = steps.iter().find(|s| s.tool_name.as_deref() == Some("update_focus")).expect("update_focus must be preserved");
        assert!(steps_tool.tool_params_json.as_deref().unwrap_or("").contains("Push release tag"));
        assert!(focus_tool.tool_params_json.as_deref().unwrap_or("").contains("Pushing v0.2.6 tag to GitHub"));
        assert!(steps.iter().any(|s| s.tool_params_json.as_deref().unwrap_or("").contains("f20.ts")), "latest steps past 16 must not be silently truncated");
        let total_dur: f64 = steps.iter().filter_map(|s| s.duration_seconds).sum();
        assert!(
            (total_dur - 25.0).abs() < 0.01,
            "expected imported turn step durations to sum to 25s from transcript timestamps, got {total_dur}"
        );
    }

    #[test]
    fn test_skill_import_zip_slip_guard_and_remove_and_brain_media_and_ai_title_sync() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let cfg = gemini.join("config");
        std::fs::create_dir_all(&cfg).unwrap();

        // 1. Safe .zip import
        let good_zip = dir.path().join("my-skill.zip");
        {
            let file = std::fs::File::create(&good_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("my-skill/SKILL.md", opts).unwrap();
            std::io::Write::write_all(&mut zw, b"---\nname: my-skill\ndescription: Custom imported\n---\nInstructions").unwrap();
            zw.finish().unwrap();
        }
        let imported_name = import_user_skill_from_path(&gemini, &good_zip).unwrap();
        assert_eq!(imported_name, "my-skill");
        assert!(cfg.join("skills").join("my-skill").join("SKILL.md").is_file());

        // 2. Zip-Slip attack rejected
        let evil_zip = dir.path().join("evil.zip");
        {
            let file = std::fs::File::create(&evil_zip).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../../escape/SKILL.md", opts).unwrap();
            std::io::Write::write_all(&mut zw, b"evil").unwrap();
            zw.finish().unwrap();
        }
        assert!(import_user_skill_from_path(&gemini, &evil_zip).is_err());

        // 3. Remove user skill works while missing fails
        remove_user_skill(&gemini, "my-skill").unwrap();
        assert!(!cfg.join("skills").join("my-skill").exists());

        // 4. Brain media in .tempmediaStorage & scratch surfaced in overview
        let brain = gemini.join("antigravity-cli").join("brain").join("conv-media");
        std::fs::create_dir_all(brain.join(".tempmediaStorage")).unwrap();
        std::fs::create_dir_all(brain.join("scratch")).unwrap();
        std::fs::write(brain.join(".tempmediaStorage").join("shot.png"), b"png").unwrap();
        std::fs::write(brain.join("scratch").join("demo.webm"), b"webm").unwrap();
        let ov = inspect_conversation_overview(std::slice::from_ref(&gemini), "conv-media");
        assert!(ov.artifacts.iter().any(|a| a.media_kind == "image" && a.filename.contains("shot.png")));
        assert!(ov.artifacts.iter().any(|a| a.media_kind == "video" && a.filename.contains("demo.webm")));

        // 5. AI title adoption updates provisional title but preserves user rename
        let store = Storage::new(dir.path().join("rg-store")).unwrap();
        let mut c1 = store.create_conversation(None, "New Conversation", "m", "h", ExecutionMode::RequestReview).unwrap();
        c1.title = "some typed prompt...".to_string();
        c1.title_source = "provisional".to_string();
        c1.agy_conversation_id = Some("agy-t1".to_string());
        store.update_conversation(c1.clone()).unwrap();

        let mut c2 = store.create_conversation(None, "My Custom Name", "m", "h", ExecutionMode::RequestReview).unwrap();
        c2.title_source = "user".to_string();
        c2.agy_conversation_id = Some("agy-t2".to_string());
        store.update_conversation(c2.clone()).unwrap();

        let imported = vec![
            ConversationMeta {
                local_id: "agy-agy-t1".into(),
                agy_conversation_id: Some("agy-t1".into()),
                project_id: None,
                title: "AI Generated Feature Title".into(),
                pinned: false,
                created_at_ms: 100,
                updated_at_ms: 200,
                model: "m".into(),
                effort: "h".into(),
                mode: ExecutionMode::RequestReview,
                last_usage: None,
                is_running: false,
                title_source: "ai".into(),
                additional_dirs: vec![],
                agent: None,
            },
            ConversationMeta {
                local_id: "agy-agy-t2".into(),
                agy_conversation_id: Some("agy-t2".into()),
                project_id: None,
                title: "Should Not Clobber User".into(),
                pinned: false,
                created_at_ms: 100,
                updated_at_ms: 200,
                model: "m".into(),
                effort: "h".into(),
                mode: ExecutionMode::RequestReview,
                last_usage: None,
                is_running: false,
                title_source: "ai".into(),
                additional_dirs: vec![],
                agent: None,
            },
        ];
        store.merge_imported_state(vec![], imported).unwrap();
        assert_eq!(store.get_conversation(&c1.local_id).unwrap().unwrap().title, "AI Generated Feature Title");
        assert_eq!(store.get_conversation(&c2.local_id).unwrap().unwrap().title, "My Custom Name");
    }

    #[test]
    fn test_read_brain_item_preview_reads_scratch_and_blocks_symlink_escape() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let brain = gemini.join("antigravity-cli").join("brain").join("conv-brain");
        std::fs::create_dir_all(brain.join("scratch")).unwrap();
        let scratch_note = brain.join("scratch").join("notes.md");
        std::fs::write(&scratch_note, "# Scratch Notes\nOk").unwrap();

        let outside = dir.path().join("outside-secret.txt");
        std::fs::write(&outside, "top-secret").unwrap();

        let ok = read_brain_item_preview(std::slice::from_ref(&gemini), "conv-brain", "artifact", "scratch/notes.md").unwrap();
        assert!(ok.content.contains("Scratch Notes"));

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, brain.join("leak.md")).unwrap();
            assert!(read_brain_item_preview(std::slice::from_ref(&gemini), "conv-brain", "artifact", "leak.md").is_err());
        }
    }

    #[test]
    fn test_load_brain_transcript_hydrates_truncated_entries_from_transcript_full() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let logs = gemini
            .join("antigravity-cli")
            .join("brain")
            .join("conv-trunc")
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&logs).unwrap();

        let full_reply = "Lihat [main.c](file:///mnt/hdd/home/mukti/Projects/MuktOS/apps/mutara/main.c) di v0.5.1 — lengkap tanpa kepotong!";
        let compact_reply = "Lihat [main.c](file:///mnt/hdd/home/mukti/Projects/Mut\n<truncated 4368 bytes>\ndi v0.5.1 — lengkap tanpa kepotong!";

        let user_line = r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":"2026-12-30T10:00:00Z","content":"cek mutara"}"#;
        let compact_model = serde_json::json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-12-30T10:00:05Z",
            "content": compact_reply,
            "truncated_fields": ["content"]
        })
        .to_string();
        let full_model = serde_json::json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-12-30T10:00:05Z",
            "content": full_reply
        })
        .to_string();

        std::fs::write(logs.join("transcript.jsonl"), format!("{user_line}\n{compact_model}\n")).unwrap();
        std::fs::write(logs.join("transcript_full.jsonl"), format!("{user_line}\n{full_model}\n")).unwrap();

        let tr = load_brain_transcript_from_dirs(std::slice::from_ref(&gemini), "local-trunc", "conv-trunc").unwrap();
        assert_eq!(tr.turns.len(), 1);
        let resp = tr.turns[0]
            .steps
            .iter()
            .find(|s| s.kind == StepKind::AgentResponse)
            .expect("agent response must exist");
        assert!(!resp.text.contains("<truncated "), "must hydrate from transcript_full.jsonl");
        assert!(resp.text.contains("file:///mnt/hdd/home/mukti/Projects/MuktOS/apps/mutara/main.c"));
    }

    #[test]
    fn test_load_brain_transcript_page_paginates_past_2mb_and_60_turn_cap() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let logs = gemini
            .join("antigravity-cli")
            .join("brain")
            .join("conv-paged")
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&logs).unwrap();

        let filler = "x".repeat(45_000);
        let mut raw = String::new();
        // 75 turns totaling ~3.4 MiB (crosses BOTH 2 MiB tail window and old 60-turn drain cap)
        for i in 1..=75 {
            let u_step = (i - 1) * 2;
            let m_step = u_step + 1;
            let u_line = serde_json::json!({
                "step_index": u_step,
                "source": "USER_EXPLICIT",
                "type": "USER_INPUT",
                "created_at": format!("2026-12-30T10:{:02}:{:02}Z", i / 60, i % 60),
                "content": format!("prompt number {i}")
            });
            let m_line = serde_json::json!({
                "step_index": m_step,
                "source": "MODEL",
                "type": "PLANNER_RESPONSE",
                "created_at": format!("2026-12-30T10:{:02}:{:02}Z", (i + 1) / 60, (i + 1) % 60),
                "content": format!("reply {i} {filler}")
            });
            raw.push_str(&u_line.to_string());
            raw.push('\n');
            raw.push_str(&m_line.to_string());
            raw.push('\n');
        }
        let tr_path = logs.join("transcript.jsonl");
        std::fs::write(&tr_path, raw.as_bytes()).unwrap();
        assert!(std::fs::metadata(&tr_path).unwrap().len() > 2_500_000);

        let p0 = load_brain_transcript_page_from_dirs(
            std::slice::from_ref(&gemini),
            "local-paged",
            "conv-paged",
            Some(25),
            None,
            None,
            false,
        )
        .expect("page 0 loaded");
        assert_eq!(p0.turns.len(), 25);
        assert!(p0.has_more_older);
        assert_eq!(p0.turns.first().unwrap().user_text, "prompt number 51");
        assert_eq!(p0.turns.last().unwrap().user_text, "prompt number 75");

        let p1 = load_brain_transcript_page_from_dirs(
            std::slice::from_ref(&gemini),
            "local-paged",
            "conv-paged",
            Some(25),
            Some(&p0.turns[0].turn_id),
            Some(p0.turns[0].created_at_ms),
            true,
        )
        .expect("page 1 loaded");
        assert_eq!(p1.turns.len(), 25);
        assert!(p1.has_more_older);
        assert_eq!(p1.turns.first().unwrap().user_text, "prompt number 26");
        assert_eq!(p1.turns.last().unwrap().user_text, "prompt number 50");

        let p2 = load_brain_transcript_page_from_dirs(
            std::slice::from_ref(&gemini),
            "local-paged",
            "conv-paged",
            Some(25),
            Some(&p1.turns[0].turn_id),
            Some(p1.turns[0].created_at_ms),
            true,
        )
        .expect("page 2 loaded");
        assert_eq!(p2.turns.len(), 25);
        assert!(!p2.has_more_older);
        assert_eq!(p2.turns.first().unwrap().user_text, "prompt number 1");
        assert_eq!(p2.turns.last().unwrap().user_text, "prompt number 25");

        // Rollback trimming on >2.5 MiB transcript must preserve step 0 before 2 MiB tail
        trim_jsonl_file_from_step(&tr_path, 140).unwrap();
        let trimmed = std::fs::read_to_string(&tr_path).unwrap();
        assert!(trimmed.contains("prompt number 1"));
        assert!(!trimmed.contains("prompt number 75"));
    }

    #[test]
    fn test_tail_window_drops_leading_orphan_model_steps_without_boundary_duplication() {
        let dir = tempdir().unwrap();
        let gemini = dir.path().join(".gemini");
        let logs = gemini
            .join("antigravity-cli")
            .join("brain")
            .join("conv-orphan")
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&logs).unwrap();

        let tr_path = logs.join("transcript.jsonl");
        let mut raw = String::new();
        // Make turn 1 + turn 2 user > 2.2 MiB, while turn 2's model response + 24 subsequent ~70 KiB turns fit in < 2 MiB
        let big_pad = "p".repeat(1_400_000);
        raw.push_str(&serde_json::json!({
            "step_index": 0,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "created_at": "2026-12-30T10:00:00Z",
            "content": "early prompt 1"
        }).to_string());
        raw.push('\n');
        raw.push_str(&serde_json::json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-12-30T10:00:05Z",
            "content": format!("early reply {big_pad}")
        }).to_string());
        raw.push('\n');
        raw.push_str(&serde_json::json!({
            "step_index": 2,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "created_at": "2026-12-30T10:01:00Z",
            "content": format!("boundary prompt {big_pad}")
        }).to_string());
        raw.push('\n');
        raw.push_str(&serde_json::json!({
            "step_index": 3,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-12-30T10:01:05Z",
            "content": "boundary answer after cut"
        }).to_string());
        raw.push('\n');
        let turn_pad = "t".repeat(70_000);
        for i in 3..=26 {
            let u = (i - 1) * 2;
            raw.push_str(&serde_json::json!({
                "step_index": u,
                "source": "USER_EXPLICIT",
                "type": "USER_INPUT",
                "created_at": format!("2026-12-30T10:{:02}:00Z", i),
                "content": format!("tail prompt {i}")
            }).to_string());
            raw.push('\n');
            raw.push_str(&serde_json::json!({
                "step_index": u + 1,
                "source": "MODEL",
                "type": "PLANNER_RESPONSE",
                "created_at": format!("2026-12-30T10:{:02}:05Z", i),
                "content": format!("tail reply {i} {turn_pad}")
            }).to_string());
            raw.push('\n');
        }
        std::fs::write(&tr_path, raw.as_bytes()).unwrap();

        let p0 = load_brain_transcript_page_from_dirs(
            std::slice::from_ref(&gemini),
            "local-orphan",
            "conv-orphan",
            Some(25),
            None,
            None,
            false,
        )
        .unwrap();
        assert!(!p0.turns.iter().any(|t| t.user_text == "(Session started)"));
        assert!(!p0.turns.is_empty());

        let p1 = load_brain_transcript_page_from_dirs(
            std::slice::from_ref(&gemini),
            "local-orphan",
            "conv-orphan",
            Some(25),
            Some(&p0.turns[0].turn_id),
            Some(p0.turns[0].created_at_ms),
            true,
        )
        .unwrap();
        let all: Vec<_> = p1.turns.iter().chain(p0.turns.iter()).collect();
        assert_eq!(
            all.iter().filter(|t| t.turn_id == "imported-step-2").count(),
            1,
            "boundary turn must appear exactly once without phantom orphan"
        );
        assert!(!all.iter().any(|t| t.user_text == "(Session started)"));
    }
}
