use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelOption {
    pub id: String,
    pub name: String,
    pub family_id: String,
    pub family_name: String,
    pub effort: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffortChoice {
    pub value: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelFamilyGroup {
    pub family_id: String,
    pub family_name: String,
    pub variants: Vec<ModelOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelsCatalog {
    pub families: Vec<ModelFamilyGroup>,
    pub flat_models: Vec<ModelOption>,
    pub effort_levels: Vec<EffortChoice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaBucketDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub window: String,
    pub remaining_fraction: f64,
    pub reset_time: Option<String>,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaGroupDto {
    pub name: String,
    pub description: String,
    pub buckets: Vec<QuotaBucketDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaSnapshot {
    pub fetched_at_ms: u64,
    pub description: String,
    pub groups: Vec<QuotaGroupDto>,
    pub raw_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenModelStatsDto {
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenAnalyticsSnapshot {
    pub last_24h_input: u64,
    pub last_24h_output: u64,
    pub last_24h_cache_read: u64,
    pub all_time_input: u64,
    pub all_time_output: u64,
    pub all_time_cache_read: u64,
    pub by_model: Vec<TokenModelStatsDto>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn strip_ansi_and_spinners(raw: &str) -> String {
    let mut no_ansi = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            while let Some(&c) = chars.peek() {
                chars.next();
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
            continue;
        }
        no_ansi.push(ch);
    }

    let mut out_lines = Vec::new();
    for line in no_ansi.split('\n') {
        let trimmed_cr = line.trim_end_matches('\r');
        let final_seg = match trimmed_cr.rfind('\r') {
            Some(idx) => &trimmed_cr[idx + 1..],
            None => trimmed_cr,
        };
        out_lines.push(final_seg);
    }
    out_lines.join("\n")
}

fn split_family_and_effort(display_name: &str) -> (String, Option<String>) {
    let trimmed = display_name.trim();
    if let Some(open_idx) = trimmed.rfind('(') {
        if trimmed.ends_with(')') && open_idx > 0 {
            let inside = trimmed[open_idx + 1..trimmed.len() - 1].trim();
            let lower = inside.to_ascii_lowercase();
            if matches!(lower.as_str(), "low" | "medium" | "high" | "xhigh" | "max") {
                return (trimmed[..open_idx].trim().to_string(), Some(lower));
            }
        }
    }
    (trimmed.to_string(), None)
}

fn derive_family_id(id: &str, effort: Option<&str>) -> String {
    if let Some(eff) = effort {
        let suffix = format!("-{eff}");
        if let Some(stripped) = id.strip_suffix(&suffix) {
            return stripped.to_string();
        }
    }
    id.to_string()
}

fn is_valid_model_id(token: &str) -> bool {
    let mut chars = token.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

pub fn parse_models_output(raw: &str) -> Vec<ModelOption> {
    let cleaned = strip_ansi_and_spinners(raw);
    let mut entries = Vec::new();
    for line in cleaned.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(pos) = trimmed.find('\t').or_else(|| trimmed.find("  ")) else {
            continue;
        };
        let id = trimmed[..pos].trim();
        let name = trimmed[pos..].trim();
        if !is_valid_model_id(id) || name.is_empty() {
            continue;
        }
        let (family_name, effort) = split_family_and_effort(name);
        let family_id = derive_family_id(id, effort.as_deref());
        entries.push(ModelOption {
            id: id.to_string(),
            name: name.to_string(),
            family_id,
            family_name,
            effort,
        });
    }
    entries
}

pub fn fallback_models() -> Vec<ModelOption> {
    let defaults = [
        ("gemini-4-neon-low", "Gemini Neon (Low)"),
        ("gemini-4-neon-medium", "Gemini Neon (Medium)"),
        ("gemini-4-neon-high", "Gemini Neon (High)"),
        ("gemini-4-neon-xhigh", "Gemini Neon (XHigh)"),
        ("gemini-4-carbon-low", "Gemini Carbon (Low)"),
        ("gemini-4-carbon-medium", "Gemini Carbon (Medium)"),
        ("gemini-4-carbon-high", "Gemini Carbon (High)"),
        ("gemini-helium-low", "Gemini Helium (Low)"),
        ("gemini-helium-medium", "Gemini Helium (Medium)"),
        ("gemini-helium-high", "Gemini Helium (High)"),
        ("gemini-helium-xhigh", "Gemini Helium (XHigh)"),
        ("gemini-4-hydrogen-low", "Gemini Hydrogen (Low)"),
        ("gemini-4-hydrogen-medium", "Gemini Hydrogen (Medium)"),
        ("gemini-4-hydrogen-high", "Gemini Hydrogen (High)"),
        ("gemini-4-hydrogen-xhigh", "Gemini Hydrogen (XHigh)"),
        ("gemini-pro-orchestrator-neon", "Orchestrator (Neon)"),
        ("gemini-pro-orchestrator", "Orchestrator (Carbon)"),
        ("claude-sonnet-5-5-high", "Claude Sonnet 5.5 (High)"),
        ("claude-opus-5-5-high", "Claude Opus 5.5 (High)"),
    ];
    defaults
        .into_iter()
        .map(|(id, name)| {
            let (family_name, effort) = split_family_and_effort(name);
            ModelOption {
                id: id.to_string(),
                name: name.to_string(),
                family_id: derive_family_id(id, effort.as_deref()),
                family_name,
                effort,
            }
        })
        .collect()
}

pub fn build_catalog_from_acp_or_cli(
    config_options: Option<&Value>,
    raw_models: Option<&str>,
) -> ModelsCatalog {
    let flat_models = raw_models
        .map(parse_models_output)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(fallback_models);

    let mut acp_efforts = Vec::new();
    let mut acp_families: Vec<(String, String)> = Vec::new();
    if let Some(arr) = config_options.and_then(Value::as_array) {
        for opt in arr {
            let id = opt.get("id").and_then(Value::as_str).unwrap_or_default();
            let Some(choices) = opt.get("options").and_then(Value::as_array) else {
                continue;
            };
            if id == "model" {
                for ch in choices {
                    if let (Some(v), Some(n)) = (
                        ch.get("value").and_then(Value::as_str),
                        ch.get("name").and_then(Value::as_str),
                    ) {
                        acp_families.push((v.to_string(), n.to_string()));
                    }
                }
            } else if id == "thought_level" {
                for ch in choices {
                    if let (Some(v), Some(n)) = (
                        ch.get("value").and_then(Value::as_str),
                        ch.get("name").and_then(Value::as_str),
                    ) {
                        acp_efforts.push(EffortChoice {
                            value: v.to_string(),
                            name: n.to_string(),
                        });
                    }
                }
            }
        }
    }

    let mut grouped: BTreeMap<String, ModelFamilyGroup> = BTreeMap::new();
    for m in &flat_models {
        let entry = grouped
            .entry(m.family_id.clone())
            .or_insert_with(|| ModelFamilyGroup {
                family_id: m.family_id.clone(),
                family_name: m.family_name.clone(),
                variants: Vec::new(),
            });
        entry.variants.push(m.clone());
    }

    let mut families = Vec::new();
    if !acp_families.is_empty() {
        for (fid, fname) in acp_families {
            if let Some(existing) = grouped.remove(&fid) {
                families.push(existing);
            } else {
                families.push(ModelFamilyGroup {
                    family_id: fid,
                    family_name: fname,
                    variants: Vec::new(),
                });
            }
        }
    }
    families.extend(grouped.into_values());

    let effort_levels = if acp_efforts.is_empty() {
        vec![
            EffortChoice {
                value: "low".into(),
                name: "Low".into(),
            },
            EffortChoice {
                value: "medium".into(),
                name: "Medium".into(),
            },
            EffortChoice {
                value: "high".into(),
                name: "High".into(),
            },
            EffortChoice {
                value: "xhigh".into(),
                name: "Extra".into(),
            },
        ]
    } else {
        acp_efforts
    };

    ModelsCatalog {
        families,
        flat_models,
        effort_levels,
    }
}

pub fn parse_usage_output(raw: &str, fetched_at_ms: u64) -> QuotaSnapshot {
    let cleaned = strip_ansi_and_spinners(raw);
    if let Some(idx) = cleaned.find('{') {
        if let Ok(val) = serde_json::from_str::<Value>(cleaned[idx..].trim()) {
            if let Some(cmd_data) = val.get("command").and_then(|c| c.get("data")) {
                let description = cmd_data
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let mut groups = Vec::new();
                if let Some(raw_groups) = cmd_data.get("groups").and_then(Value::as_array) {
                    for g in raw_groups {
                        let Some(name) = g.get("name").and_then(Value::as_str) else {
                            continue;
                        };
                        let g_desc = g
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string();
                        let mut buckets = Vec::new();
                        if let Some(raw_buckets) = g.get("buckets").and_then(Value::as_array) {
                            for b in raw_buckets {
                                let id = b
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string();
                                buckets.push(QuotaBucketDto {
                                    name: b
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or(&id)
                                        .to_string(),
                                    id,
                                    description: b
                                        .get("description")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string(),
                                    window: b
                                        .get("window")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string(),
                                    remaining_fraction: b
                                        .get("remaining_fraction")
                                        .and_then(Value::as_f64)
                                        .unwrap_or(0.0)
                                        .clamp(0.0, 1.0),
                                    reset_time: b
                                        .get("reset_time")
                                        .and_then(Value::as_str)
                                        .map(ToString::to_string),
                                    disabled: b
                                        .get("disabled")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false),
                                });
                            }
                        }
                        groups.push(QuotaGroupDto {
                            name: name.to_string(),
                            description: g_desc,
                            buckets,
                        });
                    }
                }
                let raw_text = val
                    .get("response")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                return QuotaSnapshot {
                    fetched_at_ms,
                    description,
                    groups,
                    raw_text,
                };
            }
        }
    }

    // Tab-delimited fallback if CLI emitted plain text.
    let mut groups_map: BTreeMap<String, Vec<QuotaBucketDto>> = BTreeMap::new();
    for line in cleaned.lines() {
        let cols: Vec<&str> = line.split('\t').map(str::trim).collect();
        if cols.len() >= 3 {
            let group_name = cols[0].to_string();
            let bucket_name = cols[1].to_string();
            let pct_raw = cols[2].trim();
            let disabled = pct_raw.eq_ignore_ascii_case("disabled");
            let frac = pct_raw
                .strip_suffix('%')
                .and_then(|s| s.parse::<f64>().ok())
                .map(|p| (p / 100.0).clamp(0.0, 1.0))
                .unwrap_or(0.0);
            let reset_time = cols
                .get(3)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let window = if bucket_name.to_ascii_lowercase().contains("five") {
                "5h".to_string()
            } else {
                "weekly".to_string()
            };
            groups_map
                .entry(group_name)
                .or_default()
                .push(QuotaBucketDto {
                    id: format!("{}-{window}", cols[0].to_ascii_lowercase().replace(' ', "_")),
                    name: bucket_name,
                    description: String::new(),
                    window,
                    remaining_fraction: frac,
                    reset_time,
                    disabled,
                });
        }
    }
    let groups = groups_map
        .into_iter()
        .map(|(name, buckets)| QuotaGroupDto {
            name,
            description: String::new(),
            buckets,
        })
        .collect();

    QuotaSnapshot {
        fetched_at_ms,
        description: String::new(),
        groups,
        raw_text: cleaned.trim().to_string(),
    }
}

/// Convert YYYY-MM-DDTHH:MM:SSZ (or offset) to approximate epoch ms without pulling chrono.
fn parse_iso_timestamp_ms(raw: &str) -> Option<u64> {
    let bytes = raw.trim().as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' {
        return None;
    }
    let y: i64 = std::str::from_utf8(&bytes[0..4]).ok()?.parse().ok()?;
    let m: i64 = std::str::from_utf8(&bytes[5..7]).ok()?.parse().ok()?;
    let d: i64 = std::str::from_utf8(&bytes[8..10]).ok()?.parse().ok()?;
    let hh: i64 = std::str::from_utf8(&bytes[11..13]).ok()?.parse().ok()?;
    let mm: i64 = std::str::from_utf8(&bytes[14..16]).ok()?.parse().ok()?;
    let ss: i64 = std::str::from_utf8(&bytes[17..19]).ok()?.parse().ok()?;

    // Howard Hinnant's civil-from-days formula inverted to days since 1970-01-01.
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + hh * 3600 + mm * 60 + ss;
    let tz_offset_secs = parse_tz_offset_secs(raw.trim()).unwrap_or(0);
    let utc_secs = secs - tz_offset_secs;
    u64::try_from(utc_secs.saturating_mul(1000)).ok()
}

fn parse_tz_offset_secs(raw: &str) -> Option<i64> {
    let tail = raw.get(19..)?;
    let offset_start = tail.find(['Z', 'z', '+', '-'])?;
    let tz = &tail[offset_start..];
    if tz.starts_with('Z') || tz.starts_with('z') {
        return Some(0);
    }
    let sign = if tz.starts_with('-') { -1i64 } else { 1i64 };
    let rest = tz.get(1..)?;
    let (oh, om) = if let Some((h, m)) = rest.split_once(':') {
        (h.get(..2)?.parse::<i64>().ok()?, m.get(..2)?.parse::<i64>().ok()?)
    } else if rest.len() >= 4 {
        (rest[..2].parse::<i64>().ok()?, rest[2..4].parse::<i64>().ok()?)
    } else {
        (rest.get(..2)?.parse::<i64>().ok()?, 0)
    };
    Some(sign * (oh * 3600 + om * 60))
}

pub fn discover_gemini_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        let candidate = PathBuf::from(home).join(".gemini");
        if candidate.is_dir() {
            dirs.push(candidate);
        }
    }
    dirs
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
    let mut seen_convs = HashSet::<String>::new();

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
                let Ok(text) = fs::read_to_string(&tr_path) else {
                    continue;
                };
                for line in text.lines() {
                    if !line.contains("\"input_tokens\"") && !line.contains("\"output_tokens\"") {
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
                        .and_then(parse_iso_timestamp_ms)
                        .unwrap_or(0);

                    all_in += it;
                    all_out += ot;
                    all_cache += ct;
                    if ts_ms >= cutoff_24h_ms {
                        day_in += it;
                        day_out += ot;
                        day_cache += ct;
                    }
                    let rec = by_model.entry(model_name).or_insert((0, 0, 0));
                    rec.0 += it;
                    rec.1 += ot;
                    rec.2 += ct;
                }
            }
        }
    }

    let mut model_rows: Vec<TokenModelStatsDto> = by_model
        .into_iter()
        .map(|(model, (input_tokens, output_tokens, cache_read_tokens))| TokenModelStatsDto {
            model,
            input_tokens,
            output_tokens,
            cache_read_tokens,
        })
        .collect();
    model_rows.sort_by(|a, b| {
        (b.input_tokens + b.output_tokens).cmp(&(a.input_tokens + a.output_tokens))
    });

    TokenAnalyticsSnapshot {
        last_24h_input: day_in,
        last_24h_output: day_out,
        last_24h_cache_read: day_cache,
        all_time_input: all_in,
        all_time_output: all_out,
        all_time_cache_read: all_cache,
        by_model: model_rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_parse_usage_json_and_token_analytics() {
        let sample_usage = r#"{"status":"SUCCESS","response":"Gemini Models\tWeekly Limit Remaining\t98%\t2026-12-26T22:01:42Z","command":{"name":"usage","data":{"description":"Quota description","groups":[{"name":"Gemini Models","description":"Gemini family","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","description":"1 day","window":"weekly","remaining_fraction":0.9789,"reset_time":"2026-12-26T22:01:42Z"},{"id":"gemini-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":0.987,"reset_time":"2026-12-25T09:53:46Z"}]},{"name":"Claude and GPT models","description":"3P","buckets":[{"id":"3p-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.462,"reset_time":"2026-12-31T12:25:24Z"},{"id":"3p-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":1.0}]}]}}}"#;
        let q = parse_usage_output(sample_usage, 1_700_000_000_000);
        assert_eq!(q.groups.len(), 2);
        assert_eq!(q.groups[0].name, "Gemini Models");
        assert_eq!(q.groups[0].buckets.len(), 2);
        assert!((q.groups[0].buckets[0].remaining_fraction - 0.9789).abs() < 1e-6);
        assert_eq!(
            q.groups[1].buckets[0].reset_time.as_deref(),
            Some("2026-12-31T12:25:24Z")
        );

        let dir = TempDir::new().unwrap();
        let tr_dir = dir
            .path()
            .join("antigravity-cli/brain/conv-1/.system_generated/logs");
        fs::create_dir_all(&tr_dir).unwrap();
        let now_iso = "2099-01-01T00:00:00Z";
        let old_iso = "2020-01-01T00:00:00Z";
        fs::write(
            tr_dir.join("transcript.jsonl"),
            format!(
                "{{\"created_at\":\"{now_iso}\",\"model\":\"gemini-4-carbon-high\",\"input_tokens\":1000,\"output_tokens\":250,\"cache_read_tokens\":5000}}\n{{\"created_at\":\"{old_iso}\",\"model\":\"claude-opus-5-5-high\",\"input_tokens\":400,\"output_tokens\":100,\"cache_read_tokens\":0}}\n"
            ),
        )
        .unwrap();

        let stats = compute_local_token_analytics(&[dir.path().to_path_buf()]);
        assert_eq!(stats.all_time_input, 1400);
        assert_eq!(stats.all_time_output, 350);
        assert_eq!(stats.all_time_cache_read, 5000);
        assert_eq!(stats.last_24h_input, 1000);
        assert_eq!(stats.last_24h_output, 250);
        assert_eq!(stats.by_model.len(), 2);
        assert_eq!(stats.by_model[0].model, "gemini-4-carbon-high");
    }

    #[test]
    fn test_parse_models_output_strips_spinner_and_splits_effort() {
        let raw = "\r\x1b[36m⠋\x1b[0m Fetching available models...\rgemini-4-neon-high\tGemini Neon (High)\ngemini-4-neon-xhigh\tGemini Neon (XHigh)\ngemini-pro-orchestrator\tOrchestrator (Carbon)\n";
        let models = parse_models_output(raw);
        assert_eq!(models.len(), 3);
        assert_eq!(models[0].id, "gemini-4-neon-high");
        assert_eq!(models[0].effort.as_deref(), Some("high"));
        assert_eq!(models[1].effort.as_deref(), Some("xhigh"));
        assert_eq!(models[2].family_name, "Orchestrator (Carbon)");
        assert_eq!(models[2].effort, None);
    }
}
