use crate::models::{
    ConversationMeta, ExecutionMode, Project, StepKind, StepRecord, StepStatus, Transcript,
    TurnRecord, UsageStats,
};
use crate::storage::{normalize_canonical_path, now_ms, Storage};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

const TAIL_WINDOW_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone)]
struct FileTokenRecord {
    len: u64,
    mtime_ms: u64,
    entries: Vec<(u64, String, u64, u64, u64)>,
}

fn transcript_cache() -> &'static Mutex<HashMap<PathBuf, (u64, u64, Vec<TurnRecord>)>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, u64, Vec<TurnRecord>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn token_usage_cache() -> &'static Mutex<HashMap<PathBuf, FileTokenRecord>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, FileTokenRecord>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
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

fn read_tail_window_string(path: &Path, len: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut truncated = false;
    if len > TAIL_WINDOW_BYTES {
        file.seek(SeekFrom::End(-(TAIL_WINDOW_BYTES as i64))).ok()?;
        truncated = true;
    }
    let cap = len.min(TAIL_WINDOW_BYTES) as usize;
    let mut buf = Vec::with_capacity(cap);
    file.read_to_end(&mut buf).ok()?;
    let mut owned = String::from_utf8_lossy(&buf).into_owned();
    if truncated {
        if let Some(first_nl) = owned.find('\n') {
            owned.drain(..first_nl + 1);
        }
    }
    Some(owned)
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
        let Ok(mut stmt) = conn.prepare(
            "SELECT conversation_id, title, preview, last_modified_time, workspace_uris, project_id, step_count
             FROM conversation_summaries
             WHERE parent_conversation_id = '' AND killed = 0
             ORDER BY last_modified_time DESC",
        ) else {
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
            ))
        }) else {
            continue;
        };

        for row in rows.flatten() {
            let (conv_id, raw_title, raw_preview, last_mod, ws_uris, proj_id, step_count) = row;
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
            };

            match conv_map.get(&conv_id) {
                Some((existing, _)) if existing.updated_at_ms >= meta.updated_at_ms => {}
                _ => {
                    conv_map.insert(conv_id, (meta, ws_path));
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

pub fn load_brain_transcript_from_dirs(
    gemini_dirs: &[PathBuf],
    local_id: &str,
    agy_id: &str,
) -> Option<Transcript> {
    if agy_id.contains('/') || agy_id.contains('\\') || agy_id.contains("..") {
        return None;
    }
    let mut best_path: Option<(PathBuf, u64, u64)> = None;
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
                if meta.is_file() && meta.len() > 0 {
                    let (len, mtime_ms) = file_len_and_mtime_ms(&meta);
                    if best_path.as_ref().map(|(_, _, t)| mtime_ms > *t).unwrap_or(true) {
                        best_path = Some((candidate, len, mtime_ms));
                    }
                }
            }
        }
    }

    let (path, len, mtime_ms) = best_path?;
    if let Ok(cache) = transcript_cache().lock() {
        if let Some((c_len, c_mtime, turns)) = cache.get(&path) {
            if *c_len == len && *c_mtime == mtime_ms {
                return Some(Transcript {
                    local_id: local_id.to_string(),
                    turns: turns.clone(),
                });
            }
        }
    }

    let content = read_tail_window_string(&path, len)?;

    let mut turns: Vec<TurnRecord> = Vec::new();
    let mut turn_seq: usize = 0;

    for line in content.lines() {
        let trimmed = line.trim();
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
                    turn_seq += 1;
                    turns.push(TurnRecord {
                        turn_id: format!("imported-turn-{turn_seq}"),
                        user_text,
                        created_at_ms: created_ms,
                        steps: Vec::new(),
                        usage: None,
                        denied_actions: Vec::new(),
                    });
                }
            }
            continue;
        }

        if source == "MODEL" && step_type == "PLANNER_RESPONSE" {
            if turns.is_empty() {
                turn_seq += 1;
                turns.push(TurnRecord {
                    turn_id: format!("imported-turn-{turn_seq}"),
                    user_text: "(Session started)".to_string(),
                    created_at_ms: created_ms,
                    steps: Vec::new(),
                    usage: None,
                    denied_actions: Vec::new(),
                });
            }
            let turn = turns.last_mut().unwrap();

            // Cap intermediate thinking/tool cards per turn so 700-step sessions render instantly
            let non_response_count = turn
                .steps
                .iter()
                .filter(|s| s.kind != StepKind::AgentResponse)
                .count();

            if non_response_count < 16 {
                if let Some(thinking) = val
                    .get("thinking")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                {
                    let idx = turn.steps.len() + 1;
                    turn.steps.push(StepRecord {
                        step_index: idx,
                        kind: StepKind::Thinking,
                        status: StepStatus::Done,
                        text: truncate_chars(thinking.trim(), 2400),
                        tool_name: None,
                        tool_params_json: None,
                        tool_output: None,
                        error_message: None,
                        duration_seconds: None,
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
                        turn.steps.push(StepRecord {
                            step_index: idx,
                            kind: StepKind::Tool,
                            status: StepStatus::Done,
                            text: String::new(),
                            tool_name: Some(name.to_string()),
                            tool_params_json: Some(args_str),
                            tool_output: None,
                            error_message: None,
                            duration_seconds: None,
                        });
                    }
                }
            }

            if let Some(resp_text) = val
                .get("content")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                let idx = turn.steps.len() + 1;
                turn.steps.push(StepRecord {
                    step_index: idx,
                    kind: StepKind::AgentResponse,
                    status: StepStatus::Done,
                    text: resp_text.to_string(),
                    tool_name: None,
                    tool_params_json: None,
                    tool_output: None,
                    error_message: None,
                    duration_seconds: None,
                });
            }

            let in_tok = val.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
            let out_tok = val.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
            let cache_tok = val
                .get("cache_read_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if in_tok > 0 || out_tok > 0 {
                let u = turn.usage.get_or_insert_with(UsageStats::default);
                u.input_tokens = in_tok;
                u.output_tokens += out_tok;
                u.cache_read_tokens = cache_tok;
                u.total_tokens = u.input_tokens + u.output_tokens;
            }
        }
    }

    // Keep most recent 60 turns to preserve snappy DOM memory footprint on Celeron N4020
    if turns.len() > 60 {
        let drain_count = turns.len() - 60;
        turns.drain(0..drain_count);
    }

    if let Ok(mut cache) = transcript_cache().lock() {
        cache.insert(path, (len, mtime_ms, turns.clone()));
    }

    Some(Transcript {
        local_id: local_id.to_string(),
        turns,
    })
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

pub fn summarize_local_token_usage(gemini_dirs: &[PathBuf]) -> String {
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

    let mut models_vec: Vec<(String, (u64, u64, u64))> = by_model.into_iter().collect();
    models_vec.sort_by(|a, b| (b.1 .0 + b.1 .1).cmp(&(a.1 .0 + a.1 .1)));

    let mut lines = vec![
        "=== Local Token Usage (from ~/.gemini transcripts) ===".to_string(),
        format!(
            "Last 24h : {} input | {} output | {} cache_read ({} direct I/O)",
            format_num(day_in),
            format_num(day_out),
            format_num(day_cache),
            format_num(day_in + day_out)
        ),
        format!(
            "All-Time : {} input | {} output | {} cache_read ({} direct I/O)",
            format_num(all_in),
            format_num(all_out),
            format_num(all_cache),
            format_num(all_in + all_out)
        ),
    ];

    if !models_vec.is_empty() {
        lines.push("Top Models (Direct Input + Output):".to_string());
        for (m, (i, o, c)) in models_vec.into_iter().take(6) {
            lines.push(format!(
                "  {:<32} in: {:>11} | out: {:>10} | cache: {:>13}",
                m,
                format_num(i),
                format_num(o),
                format_num(c)
            ));
        }
    }
    lines.join("\n")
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
}
