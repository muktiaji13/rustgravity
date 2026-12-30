use crate::models::{
    AgentItem, AgyHealth, AntigravityUpdateStatus, McpServerItem, ModelEntry, QuotaBucket,
    QuotaGroup, QuotaSnapshot, RemoteControlStatus,
};
use crate::storage::now_ms;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

pub fn configure_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        #[allow(unused_imports)]
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(target_os = "linux")]
    {
        // Inside a Linux chroot (where unshare/bwrap is blocked), gnome-keyring-daemon is not
        // unlocked by LightDM/GDM PAM, so D-Bus keyring tokens either time out or land in the
        // volatile RAM session collection lost on reboot. Unsetting DBUS_SESSION_BUS_ADDRESS
        // switches `agy` to its built-in persistent file-based token storage.
        if crate::linux_env::is_bwrap_sandbox_blocked() {
            cmd.env_remove("DBUS_SESSION_BUS_ADDRESS");
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = cmd;
    }
}

pub fn strip_ansi_and_spinners(raw: &str) -> String {
    // Strip ANSI CSI sequences: ESC [ ... final_byte
    let mut no_ansi = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&c) = chars.peek() {
                    chars.next();
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
                continue;
            }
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
                let family = trimmed[..open_idx].trim().to_string();
                return (family, Some(lower));
            }
        }
    }
    (trimmed.to_string(), None)
}

fn is_valid_model_id(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let mut chars = token.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

pub fn parse_models_output(raw: &str) -> Vec<ModelEntry> {
    let cleaned = strip_ansi_and_spinners(raw);
    let mut entries = Vec::new();
    for line in cleaned.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Expect "<id>  +<display_name>" (at least two spaces or tab separating columns)
        let split_pos = trimmed
            .find("  ")
            .or_else(|| trimmed.find('\t'));
        let Some(pos) = split_pos else {
            continue;
        };
        let id = trimmed[..pos].trim();
        let display_name = trimmed[pos..].trim();
        if !is_valid_model_id(id) || display_name.is_empty() {
            continue;
        }
        let (family_label, effort) = split_family_and_effort(display_name);
        entries.push(ModelEntry {
            id: id.to_string(),
            display_name: display_name.to_string(),
            family_label,
            effort,
        });
    }
    entries
}

pub fn fallback_models() -> Vec<ModelEntry> {
    let defaults = [
        ("gemini-4-neon-high", "Gemini Neon (High)"),
        ("gemini-4-neon-xhigh", "Gemini Neon (XHigh)"),
        ("gemini-4-neon-medium", "Gemini Neon (Medium)"),
        ("gemini-4-neon-low", "Gemini Neon (Low)"),
        ("gemini-4-carbon-medium", "Gemini Carbon (Medium)"),
        ("gemini-4-carbon-high", "Gemini Carbon (High)"),
        ("gemini-4-carbon-low", "Gemini Carbon (Low)"),
        ("gemini-helium-high", "Gemini Helium (High)"),
        ("gemini-helium-xhigh", "Gemini Helium (XHigh)"),
        ("gemini-helium-medium", "Gemini Helium (Medium)"),
        ("gemini-helium-low", "Gemini Helium (Low)"),
        ("gemini-4-hydrogen-high", "Gemini Hydrogen (High)"),
        ("gemini-4-hydrogen-xhigh", "Gemini Hydrogen (XHigh)"),
        ("gemini-4-hydrogen-medium", "Gemini Hydrogen (Medium)"),
        ("gemini-4-hydrogen-low", "Gemini Hydrogen (Low)"),
        ("gemini-pro-orchestrator-neon", "Orchestrator (Neon)"),
        ("gemini-pro-orchestrator", "Orchestrator (Carbon)"),
        ("claude-opus-5-5-low", "Claude Opus 5.5 (Low)"),
        ("claude-opus-5-5-medium", "Claude Opus 5.5 (Medium)"),
        ("claude-opus-5-5-high", "Claude Opus 5.5 (High)"),
        ("claude-sonnet-5-5-low", "Claude Sonnet 5.5 (Low)"),
        ("claude-sonnet-5-5-medium", "Claude Sonnet 5.5 (Medium)"),
        ("claude-sonnet-5-5-high", "Claude Sonnet 5.5 (High)"),
    ];
    defaults
        .into_iter()
        .map(|(id, disp)| {
            let (family_label, effort) = split_family_and_effort(disp);
            ModelEntry {
                id: id.to_string(),
                display_name: disp.to_string(),
                family_label,
                effort,
            }
        })
        .collect()
}

pub fn locate_agy_binary(explicit_path: Option<&str>) -> Option<PathBuf> {
    if let Some(raw) = explicit_path {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let candidate = PathBuf::from(trimmed);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let bin_names: &[&str] = if cfg!(windows) {
        &["agy.exe", "agy.cmd", "agy"]
    } else {
        &["agy"]
    };

    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            for name in bin_names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    let mut well_known = Vec::new();
    if let Some(home) = dirs::home_dir() {
        if cfg!(windows) {
            well_known.push(home.join(".gemini").join("bin").join("agy.exe"));
        } else {
            well_known.push(home.join(".gemini").join("bin").join("agy"));
            well_known.push(home.join(".local").join("bin").join("agy"));
        }
    }
    if cfg!(windows) {
        if let Some(local_app) = dirs::data_local_dir() {
            well_known.push(local_app.join("Programs").join("agy").join("agy.exe"));
        }
    } else {
        well_known.push(PathBuf::from("/usr/local/bin/agy"));
        well_known.push(PathBuf::from("/usr/bin/agy"));
    }

    well_known.into_iter().find(|p| p.is_file())
}

fn default_install_hint() -> String {
    if cfg!(windows) {
        "irm https://antigravity.google/cli/install.ps1 | iex".to_string()
    } else {
        "curl -fsSL https://antigravity.google/cli/install.sh | bash".to_string()
    }
}

async fn run_agy_short(bin: &Path, args: &[&str], timeout_secs: u64) -> Result<String, String> {
    let mut cmd = Command::new(bin);
    cmd.args(args).kill_on_drop(true);
    configure_no_window(&mut cmd);

    let output = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| format!("agy {:?} timed out after {timeout_secs}s", args))?
        .map_err(|e| format!("Failed spawning {}: {e}", bin.display()))?;

    let stdout_clean = strip_ansi_and_spinners(&String::from_utf8_lossy(&output.stdout))
        .trim()
        .to_string();
    let stderr_clean = strip_ansi_and_spinners(&String::from_utf8_lossy(&output.stderr))
        .trim()
        .to_string();

    if !output.status.success() {
        let detail = if !stderr_clean.is_empty() {
            stderr_clean
        } else if !stdout_clean.is_empty() {
            stdout_clean
        } else {
            format!("exited with {}", output.status)
        };
        return Err(format!("agy {:?} failed: {detail}", args));
    }

    if !stdout_clean.is_empty() {
        Ok(stdout_clean)
    } else {
        Ok(stderr_clean)
    }
}

pub fn check_agy_health_fast(explicit_path: Option<&str>) -> AgyHealth {
    let install_hint = default_install_hint();
    match locate_agy_binary(explicit_path) {
        Some(bin) => AgyHealth {
            found: true,
            binary_path: Some(bin.to_string_lossy().to_string()),
            version: None,
            install_hint,
            authenticated: true,
            account_email: None,
            detected_name: None,
            avatar_url: None,
            plan_label: None,
        },
        None => AgyHealth {
            found: false,
            binary_path: None,
            version: None,
            install_hint,
            authenticated: false,
            account_email: None,
            detected_name: None,
            avatar_url: None,
            plan_label: None,
        },
    }
}

pub fn load_cached_or_fallback_models(cache_dir: &Path) -> Vec<ModelEntry> {
    let cache_file = cache_dir.join("models_cache.json");
    if let Ok(bytes) = fs::read(&cache_file) {
        if let Ok(cached) = serde_json::from_slice::<Vec<ModelEntry>>(&bytes) {
            if !cached.is_empty() {
                return cached;
            }
        }
    }
    fallback_models()
}

pub fn parse_email_from_cli_output(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(pos) = lower.find("signed in as") {
            let after = line[pos + "signed in as".len()..]
                .trim_start_matches(|c: char| c == ':' || c.is_whitespace());
            if let Some(token) = after.split_whitespace().next() {
                let cleaned = token.trim_matches(|c: char| matches!(c, '.' | ',' | ';' | '(' | ')' | '<' | '>'));
                if cleaned.contains('@') && !cleaned.is_empty() {
                    return Some(cleaned.to_string());
                }
            }
        }
    }
    None
}

pub fn parse_remote_instance_name(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.to_ascii_lowercase().starts_with("instance name:") {
            let rest = trimmed["instance name:".len()..].trim();
            let before_paren = rest.split(" (").next().unwrap_or(rest).trim();
            if !before_paren.is_empty() {
                return Some(before_paren.to_string());
            }
        }
    }
    None
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedGoogleProfile {
    email: String,
    name: Option<String>,
    picture_url: Option<String>,
    avatar_data_url: Option<String>,
    fetched_at_ms: u64,
}

const GOOGLE_PROFILE_CACHE_FILE: &str = "google_profile_cache.json";
const GOOGLE_PROFILE_CACHE_TTL_MS: u64 = 3_600_000;
const MAX_AVATAR_BYTES: usize = 256 * 1024;

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((bytes.len() + 2) / 3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn percent_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

fn curl_binary_name() -> &'static str {
    if cfg!(windows) {
        "curl.exe"
    } else {
        "curl"
    }
}

fn read_google_profile_cache(cache_dir: &Path) -> Option<CachedGoogleProfile> {
    let path = cache_dir.join(GOOGLE_PROFILE_CACHE_FILE);
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_google_profile_cache(cache_dir: &Path, profile: &CachedGoogleProfile) {
    let path = cache_dir.join(GOOGLE_PROFILE_CACHE_FILE);
    if fs::create_dir_all(cache_dir).is_ok() {
        if let Ok(bytes) = serde_json::to_vec_pretty(profile) {
            let _ = fs::write(path, bytes);
        }
    }
}

fn read_local_oauth_tokens() -> Vec<(Option<String>, Option<String>)> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let candidates = [
        home.join(".gemini")
            .join("antigravity-cli")
            .join("antigravity-oauth-token"),
        home.join(".gemini")
            .join("antigravity")
            .join("antigravity-oauth-token"),
        home.join(".gemini").join("jetski-standalone-oauth-token"),
    ];
    let mut results = Vec::new();
    for path in candidates {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let email = val
            .get("id_token_email")
            .and_then(serde_json::Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let access_token = match val.get("token") {
            Some(serde_json::Value::Object(map)) => map
                .get("access_token")
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            Some(serde_json::Value::String(s)) => serde_json::from_str::<serde_json::Value>(s)
                .ok()
                .and_then(|inner| {
                    inner
                        .get("access_token")
                        .and_then(serde_json::Value::as_str)
                        .map(|t| t.trim().to_string())
                })
                .filter(|t| !t.is_empty()),
            _ => None,
        };
        if email.is_some() || access_token.is_some() {
            results.push((email, access_token));
        }
    }
    results
}

fn is_safe_googleusercontent_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if !trimmed.starts_with("https://")
        || trimmed.chars().any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | '\0'))
    {
        return false;
    }
    let after_scheme = &trimmed["https://".len()..];
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = authority.split(':').next().unwrap_or_default();
    let lower = host.to_ascii_lowercase();
    lower.ends_with(".googleusercontent.com") && lower.len() > ".googleusercontent.com".len()
}

fn find_avatar_url_in_cli_logs() -> Option<String> {
    let home = dirs::home_dir()?;
    let log_paths = [
        home.join(".gemini").join("antigravity").join("cli.log"),
        home.join(".gemini").join("antigravity-cli").join("cli.log"),
    ];
    for p in log_paths {
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        for line in raw.lines().rev() {
            if let Some(pos) = line.find("https://") {
                let tail = &line[pos..];
                let url = tail
                    .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')'))
                    .next()
                    .unwrap_or_default();
                if is_safe_googleusercontent_url(url) {
                    return Some(url.to_string());
                }
            }
        }
    }
    None
}

async fn fetch_avatar_data_url(picture_url: &str) -> Option<String> {
    if !is_safe_googleusercontent_url(picture_url) {
        return None;
    }
    let mut cmd = Command::new(curl_binary_name());
    cmd.args(["-sS", "-fL", "-m", "5", picture_url.trim()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    configure_no_window(&mut cmd);

    let out = tokio::time::timeout(Duration::from_secs(6), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() || out.stdout.len() > MAX_AVATAR_BYTES {
        return None;
    }
    let bytes = &out.stdout;
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"\xFF\xD8") {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", encode_base64(bytes)))
}

async fn fetch_google_userinfo_and_avatar(
    access_token: &str,
) -> Option<(Option<String>, Option<String>, Option<String>, Option<String>)> {
    let trimmed = access_token.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| matches!(c, '\r' | '\n' | '"' | '\\' | '\0'))
    {
        return None;
    }
    let mut cmd = Command::new(curl_binary_name());
    cmd.args([
        "-sS",
        "-fL",
        "-m",
        "5",
        "--config",
        "-",
        "https://www.googleapis.com/oauth2/v2/userinfo",
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);
    configure_no_window(&mut cmd);

    let mut child = cmd.spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let cfg_line = format!("header = \"Authorization: Bearer {trimmed}\"\n");
        let _ = stdin.write_all(cfg_line.as_bytes()).await;
        let _ = stdin.flush().await;
    }
    let out = tokio::time::timeout(Duration::from_secs(6), child.wait_with_output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let email = val
        .get("email")
        .and_then(serde_json::Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let name = val
        .get("name")
        .or_else(|| val.get("given_name"))
        .and_then(serde_json::Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let picture = val
        .get("picture")
        .and_then(serde_json::Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| is_safe_googleusercontent_url(s));
    let data_url = match picture.as_deref() {
        Some(pic) => fetch_avatar_data_url(pic).await,
        None => None,
    };
    Some((email, name, picture, data_url))
}

pub fn enrich_health_from_profile_cache(health: &mut AgyHealth, cache_dir: &Path) {
    if !health.found {
        return;
    }
    let oauth_tokens = read_local_oauth_tokens();
    if health.account_email.is_none() {
        health.account_email = oauth_tokens.iter().find_map(|(em, _)| em.clone());
    }
    if let Some(cached) = read_google_profile_cache(cache_dir) {
        let email_matches = match health.account_email.as_deref() {
            Some(em) => em.eq_ignore_ascii_case(&cached.email),
            None => !cached.email.is_empty(),
        };
        if email_matches {
            if health.account_email.is_none() && !cached.email.is_empty() {
                health.account_email = Some(cached.email);
            }
            if health.detected_name.is_none() {
                health.detected_name = cached.name;
            }
            if health.avatar_url.is_none() {
                health.avatar_url = cached.avatar_data_url.or(cached.picture_url);
            }
        }
    }
    if health.detected_name.is_none() {
        health.detected_name = health
            .account_email
            .as_deref()
            .and_then(|e| e.split('@').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
    }
    if health.avatar_url.is_none() {
        health.avatar_url = find_avatar_url_in_cli_logs();
    }
}

pub fn parse_pbtxt_installation_uuid(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("installation_uuid") {
            let first_quote = trimmed.find('"')?;
            let rest = &trimmed[first_quote + 1..];
            let end_quote = rest.find('"')?;
            let uuid = rest[..end_quote].trim();
            if !uuid.is_empty()
                && uuid
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return Some(uuid.to_string());
            }
        }
    }
    None
}

fn parse_remote_id_from_cli_log(raw: &str) -> Option<String> {
    for line in raw.lines().rev() {
        if let Some(pos) = line.find("[remote-control-") {
            let after = &line[pos + "[remote-control-".len()..];
            if let Some(end) = after.find(']') {
                let candidate = after[..end].trim();
                if !candidate.is_empty()
                    && candidate
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                {
                    return Some(candidate.to_string());
                }
            }
        }
    }
    None
}

fn resolve_remote_installation_id() -> Option<String> {
    let home = dirs::home_dir()?;
    let cli_pbtxt = home
        .join(".gemini")
        .join("antigravity-cli")
        .join("antigravity_state.pbtxt");
    if let Ok(raw) = fs::read_to_string(&cli_pbtxt) {
        if let Some(uuid) = parse_pbtxt_installation_uuid(&raw) {
            return Some(format!("{uuid}-v2"));
        }
    }
    let cli_log = home.join(".gemini").join("antigravity-cli").join("cli.log");
    if let Ok(raw) = fs::read_to_string(&cli_log) {
        if let Some(rid) = parse_remote_id_from_cli_log(&raw) {
            return Some(rid);
        }
    }
    let app_pbtxt = home
        .join(".gemini")
        .join("antigravity")
        .join("antigravity_state.pbtxt");
    if let Ok(raw) = fs::read_to_string(&app_pbtxt) {
        if let Some(uuid) = parse_pbtxt_installation_uuid(&raw) {
            return Some(format!("{uuid}-v2"));
        }
    }
    None
}

pub fn build_remote_control_url(email: Option<&str>, remote_id: Option<&str>) -> String {
    let target = match remote_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(rid) => format!("https://antigravity.google.com/r/{rid}"),
        None => "https://antigravity.google.com".to_string(),
    };
    match email.map(str::trim).filter(|s| !s.is_empty()) {
        Some(em) => format!(
            "https://accounts.google.com/AccountChooser?Email={}&continue={}",
            percent_encode_component(em),
            percent_encode_component(&target),
        ),
        None => target,
    }
}

pub fn validate_remote_device_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("Device name must be 1 to 64 characters.".to_string());
    }
    let Some(first) = trimmed.chars().next() else {
        return Err("Device name cannot be empty.".to_string());
    };
    if !first.is_ascii_alphanumeric() {
        return Err("Device name must start with a letter or digit.".to_string());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err("Device name may only contain letters, digits, '-' and '_'.".to_string());
    }
    Ok(trimmed.to_string())
}

fn read_configured_remote_hostname() -> Option<String> {
    let home = dirs::home_dir()?;
    let cfg_path = home.join(".gemini").join("config").join("config.json");
    let bytes = fs::read(cfg_path).ok()?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let user_settings = val.get("userSettings")?;
    for key in ["remoteControlHostname", "cliRemoteControlHostname"] {
        if let Some(s) = user_settings.get(key).and_then(serde_json::Value::as_str) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

async fn detect_local_display_name(fallback_email: Option<&str>) -> Option<String> {
    if let Some(em) = fallback_email {
        if let Some(local_part) = em.split('@').next().map(str::trim).filter(|s| !s.is_empty()) {
            return Some(local_part.to_string());
        }
    }
    for key in ["USER", "USERNAME"] {
        if let Ok(v) = env::var(key) {
            let t = v.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn is_explicit_unauthenticated_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("not signed in")
        || lower.contains("not logged in")
        || lower.contains("unauthenticated")
        || lower.contains("authentication required")
        || lower.contains("no active account")
}

pub async fn check_agy_health_with_cache(
    explicit_path: Option<&str>,
    cache_dir: Option<&Path>,
) -> AgyHealth {
    let mut fast = check_agy_health_fast(explicit_path);
    if let Some(ref bin_str) = fast.binary_path {
        let bin_path = Path::new(bin_str);
        fast.version = run_agy_short(bin_path, &["--version"], 5).await.ok();
        let oauth_tokens = read_local_oauth_tokens();
        let cached = cache_dir.and_then(read_google_profile_cache);
        let status_res = run_agy_short(bin_path, &["login", "--status"], 15).await;
        let signed_in_via_local_fallback = match &status_res {
            Ok(_) => false,
            Err(err) => !is_explicit_unauthenticated_error(err) && !oauth_tokens.is_empty(),
        };

        if status_res.is_ok() || signed_in_via_local_fallback {
            fast.authenticated = true;
            let mut email = status_res
                .as_deref()
                .ok()
                .and_then(parse_email_from_cli_output)
                .or_else(|| oauth_tokens.iter().find_map(|(em, _)| em.clone()));
            let cache_usable = cached.as_ref().is_some_and(|c| {
                let email_ok = email
                    .as_deref()
                    .map(|em| em.eq_ignore_ascii_case(&c.email))
                    .unwrap_or(!c.email.is_empty());
                let fresh = now_ms().saturating_sub(c.fetched_at_ms) < GOOGLE_PROFILE_CACHE_TTL_MS;
                email_ok && fresh && c.name.is_some() && c.avatar_data_url.is_some()
            });

            if cache_usable {
                if let Some(ref c) = cached {
                    if email.is_none() && !c.email.is_empty() {
                        email = Some(c.email.clone());
                    }
                    fast.detected_name = c.name.clone();
                    fast.avatar_url = c.avatar_data_url.clone().or_else(|| c.picture_url.clone());
                }
            } else {
                let mut live_profile: Option<(Option<String>, Option<String>, Option<String>, Option<String>)> = None;
                for (tok_email, tok_access) in &oauth_tokens {
                    let Some(ref at) = tok_access else {
                        continue;
                    };
                    let matches_priority = match (&email, tok_email) {
                        (Some(e1), Some(e2)) => e1.eq_ignore_ascii_case(e2),
                        _ => true,
                    };
                    if !matches_priority {
                        continue;
                    }
                    if let Some(info) = fetch_google_userinfo_and_avatar(at).await {
                        live_profile = Some(info);
                        break;
                    }
                }
                if let Some((u_email, u_name, u_pic, u_data_url)) = live_profile {
                    if let Some(em) = u_email.or(email.clone()) {
                        email = Some(em);
                    }
                    let cached_same_email = cached.as_ref().filter(|c| {
                        email
                            .as_deref()
                            .map(|em| em.eq_ignore_ascii_case(&c.email))
                            .unwrap_or(false)
                    });
                    let final_name = u_name.or_else(|| cached_same_email.and_then(|c| c.name.clone()));
                    let final_pic = u_pic.or_else(|| cached_same_email.and_then(|c| c.picture_url.clone()));
                    let final_data_url =
                        u_data_url.or_else(|| cached_same_email.and_then(|c| c.avatar_data_url.clone()));
                    fast.detected_name = final_name.clone();
                    fast.avatar_url = final_data_url.clone().or_else(|| final_pic.clone());
                    if let (Some(dir), Some(em)) = (cache_dir, email.as_deref()) {
                        write_google_profile_cache(
                            dir,
                            &CachedGoogleProfile {
                                email: em.to_string(),
                                name: final_name,
                                picture_url: final_pic,
                                avatar_data_url: final_data_url,
                                fetched_at_ms: now_ms(),
                            },
                        );
                    }
                } else if let Some(ref c) = cached {
                    let email_ok = email
                        .as_deref()
                        .map(|em| em.eq_ignore_ascii_case(&c.email))
                        .unwrap_or(!c.email.is_empty());
                    if email_ok {
                        fast.detected_name = c.name.clone();
                        fast.avatar_url = c.avatar_data_url.clone().or_else(|| c.picture_url.clone());
                    }
                }
            }

            if fast.avatar_url.is_none() {
                if let Some(log_pic) = find_avatar_url_in_cli_logs() {
                    fast.avatar_url = fetch_avatar_data_url(&log_pic).await.or(Some(log_pic));
                }
            }
            if fast.detected_name.is_none() {
                fast.detected_name = detect_local_display_name(email.as_deref()).await;
            }
            fast.account_email = email;
            fast.plan_label = Some("Google Antigravity (Google OAuth)".to_string());
        } else {
            fast.authenticated = false;
            fast.account_email = None;
            fast.avatar_url = None;
            fast.plan_label = None;
            fast.detected_name = detect_local_display_name(None).await;
        }
    }
    fast
}

pub async fn check_agy_health(explicit_path: Option<&str>) -> AgyHealth {
    check_agy_health_with_cache(explicit_path, None).await
}

pub async fn logout_agy(explicit_path: Option<&str>) -> Result<AgyHealth, String> {
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    let _ = run_agy_short(&bin, &["logout"], 10).await?;
    Ok(check_agy_health(explicit_path).await)
}

pub async fn toggle_agy_plugin(
    explicit_path: Option<&str>,
    plugin_name: &str,
    enabled: bool,
) -> Result<String, String> {
    let trimmed = plugin_name.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '@'))
    {
        return Err(format!("Invalid plugin name: {plugin_name}"));
    }
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    let verb = if enabled { "enable" } else { "disable" };
    let res = run_agy_short(&bin, &["plugin", verb, "--", trimmed], 15).await?;
    crate::antigravity_sync::invalidate_customizations_cache();
    Ok(res)
}

fn validate_cli_token_arg(raw: &str, label: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_control() || matches!(c, ';' | '&' | '|' | '`'))
    {
        return Err(format!("Invalid {label}: {raw}"));
    }
    Ok(trimmed.to_string())
}

pub async fn manage_agy_plugin(
    explicit_path: Option<&str>,
    op: &str,
    target: &str,
) -> Result<String, String> {
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    let clean = validate_cli_token_arg(target, "plugin target")?;
    let res = match op {
        "install" => run_agy_short(&bin, &["plugin", "install", "--", &clean], 45).await?,
        "uninstall" => run_agy_short(&bin, &["plugin", "uninstall", "--", &clean], 25).await?,
        "validate" => run_agy_short(&bin, &["plugin", "validate", "--json", "--", &clean], 30).await?,
        other => return Err(format!("Unsupported plugin operation: {other}")),
    };
    crate::antigravity_sync::invalidate_customizations_cache();
    Ok(res)
}

pub async fn manage_agy_mcp(
    explicit_path: Option<&str>,
    op: &str,
    name: &str,
    transport: Option<&str>,
    target: Option<&str>,
    args: &[String],
    env_vars: &[String],
) -> Result<String, String> {
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    let clean_name = validate_cli_token_arg(name, "MCP server name")?;
    let res = match op {
        "remove" => run_agy_short(&bin, &["mcp", "remove", "--", &clean_name], 15).await?,
        "enable" => run_agy_short(&bin, &["mcp", "enable", "--", &clean_name], 15).await?,
        "disable" => run_agy_short(&bin, &["mcp", "disable", "--", &clean_name], 15).await?,
        "add" => {
            let cmd_or_url = target
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "MCP command or URL cannot be empty".to_string())?;
            if cmd_or_url.starts_with('-') || cmd_or_url.chars().any(char::is_control) {
                return Err("Unsafe MCP command or URL rejected".to_string());
            }
            let mode = transport.unwrap_or("stdio").trim().to_ascii_lowercase();
            let mut cli_args = vec!["mcp".to_string(), "add".to_string()];
            if mode == "http" {
                if !cmd_or_url.starts_with("http://") && !cmd_or_url.starts_with("https://") {
                    return Err("HTTP MCP server URL must start with http:// or https://".to_string());
                }
                cli_args.push("--type".to_string());
                cli_args.push("http".to_string());
            } else {
                cli_args.push("--type".to_string());
                cli_args.push("stdio".to_string());
            }
            for e in env_vars {
                let clean_e = e.trim();
                if clean_e.contains('=')
                    && !clean_e.starts_with('-')
                    && !clean_e.chars().any(char::is_control)
                {
                    cli_args.push("--env".to_string());
                    cli_args.push(clean_e.to_string());
                }
            }
            cli_args.push("--".to_string());
            cli_args.push(clean_name);
            cli_args.push(cmd_or_url.to_string());
            for a in args {
                let clean_a = a.trim();
                if !clean_a.is_empty() && !clean_a.chars().any(char::is_control) {
                    cli_args.push(clean_a.to_string());
                }
            }
            let arg_refs: Vec<&str> = cli_args.iter().map(String::as_str).collect();
            run_agy_short(&bin, &arg_refs, 20).await?
        }
        other => return Err(format!("Unsupported MCP action: {other}")),
    };
    crate::antigravity_sync::invalidate_customizations_cache();
    Ok(res)
}

pub fn parse_mcp_list_output(raw: &str) -> Vec<McpServerItem> {
    let cleaned = strip_ansi_and_spinners(raw);
    let mut out = Vec::new();
    for line in cleaned.lines() {
        let t = line.trim().trim_start_matches('-').trim();
        if t.is_empty() || t.to_ascii_lowercase().starts_with("configured mcp") || t.to_ascii_lowercase().starts_with("no mcp") {
            continue;
        }
        if let Some((left, right)) = t.split_once(':') {
            let l = left.trim();
            let (name, transport) = if let Some((n, rest)) = l.split_once('(') {
                (n.trim().to_string(), rest.trim_end_matches(')').trim().to_ascii_lowercase())
            } else {
                (l.to_string(), "stdio".to_string())
            };
            if name.is_empty() {
                continue;
            }
            let enabled = !right.to_ascii_lowercase().contains("[disabled]");
            let target_clean = right
                .replace("[enabled]", "")
                .replace("[disabled]", "")
                .trim()
                .to_string();
            out.push(McpServerItem {
                name,
                transport,
                target: target_clean,
                args: Vec::new(),
                enabled,
                source: "CLI".to_string(),
                config_path: String::new(),
            });
        }
    }
    out
}

pub fn parse_agents_output(raw: &str) -> Vec<AgentItem> {
    let cleaned = strip_ansi_and_spinners(raw);
    let mut out = Vec::new();
    for line in cleaned.lines() {
        let t = line.trim();
        if t.is_empty() || t.to_ascii_lowercase().starts_with("available agent") {
            continue;
        }
        let split_pos = t.find("  ").or_else(|| t.find('\t'));
        let (name, desc) = match split_pos {
            Some(pos) => (t[..pos].trim().to_string(), t[pos..].trim().to_string()),
            None => (t.to_string(), String::new()),
        };
        if !name.is_empty() && !name.contains(' ') {
            out.push(AgentItem {
                name,
                description: desc,
            });
        }
    }
    out
}

pub async fn list_agy_agents(explicit_path: Option<&str>) -> Vec<AgentItem> {
    let Some(bin) = locate_agy_binary(explicit_path) else {
        return Vec::new();
    };
    match run_agy_short(&bin, &["agent"], 8).await {
        Ok(raw) => parse_agents_output(&raw),
        Err(_) => Vec::new(),
    }
}

fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let maj: u64 = parts.next()?.parse().ok()?;
    let min: u64 = parts.next().unwrap_or("0").parse().ok()?;
    let pat: u64 = parts.next().unwrap_or("0").parse().ok()?;
    Some((maj, min, pat))
}

pub fn parse_github_latest_release(
    raw_json: &str,
    current_version: &str,
) -> Option<(String, String, bool)> {
    let val: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    let tag = val.get("tag_name").and_then(serde_json::Value::as_str)?;
    let url = val
        .get("html_url")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("https://github.com/muktiaji13/rustgravity/releases/latest")
        .to_string();
    let clean_tag = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let newer = match (parse_semver_tuple(&clean_tag), parse_semver_tuple(current_version)) {
        (Some(latest), Some(cur)) => latest > cur,
        _ => !clean_tag.is_empty() && clean_tag != current_version.trim().trim_start_matches('v'),
    };
    Some((clean_tag, url, newer))
}

async fn fetch_rustgravity_latest_release(current_version: &str) -> Option<(String, String, bool)> {
    let mut cmd = Command::new(curl_binary_name());
    cmd.args([
        "-sS",
        "-fL",
        "-m",
        "6",
        "-H",
        "User-Agent: RustGravity",
        "-H",
        "Accept: application/vnd.github+json",
        "https://api.github.com/repos/muktiaji13/rustgravity/releases/latest",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);
    configure_no_window(&mut cmd);

    let out = tokio::time::timeout(Duration::from_secs(7), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let body = String::from_utf8_lossy(&out.stdout);
    parse_github_latest_release(&body, current_version)
}

fn read_cli_updater_status_note() -> Option<(bool, String)> {
    let home = dirs::home_dir()?;
    for sub in ["antigravity-cli", "antigravity"] {
        let p = home.join(".gemini").join(sub).join("updater").join("update_status.json");
        let Ok(bytes) = fs::read(&p) else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let msg = val
            .get("message")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if !msg.is_empty() {
            let lower = msg.to_ascii_lowercase();
            let avail = lower.contains("available") && !lower.contains("already on the latest");
            return Some((avail, msg));
        }
    }
    None
}

fn parse_server_status_fields(raw: &str) -> (bool, Option<String>, bool) {
    let cleaned = strip_ansi_and_spinners(raw);
    let lower = cleaned.to_ascii_lowercase();
    let running = lower.contains("status: running") || lower.contains("running");
    let mut version = None;
    let mut needs_restart = lower.contains("older than cli");
    for line in cleaned.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Version:") {
            let v = rest.trim();
            if !v.is_empty() {
                version = Some(v.to_string());
            }
        }
        if l.starts_with("Update:") && l.to_ascii_lowercase().contains("older than cli") {
            needs_restart = true;
        }
    }
    (running, version, needs_restart)
}

pub async fn check_antigravity_updates(
    explicit_path: Option<&str>,
    current_app_version: &str,
) -> AntigravityUpdateStatus {
    let install_hint = default_install_hint();
    let bin = locate_agy_binary(explicit_path);
    let agy_found = bin.is_some();
    let agy_path = bin.as_ref().map(|p| p.to_string_lossy().to_string());

    let agy_version = match bin.as_deref() {
        Some(b) => run_agy_short(b, &["--version"], 6).await.ok(),
        None => None,
    };

    let (server_running, server_version, server_needs_restart) = match bin.as_deref() {
        Some(b) => match run_agy_short(b, &["server", "status"], 6).await {
            Ok(out) => parse_server_status_fields(&out),
            Err(_) => (false, None, false),
        },
        None => (false, None, false),
    };

    let (agy_update_available, agy_update_message) = if !agy_found {
        (true, "Antigravity CLI (agy) is not installed on this machine.".to_string())
    } else if let Some((avail, msg)) = read_cli_updater_status_note() {
        (avail, msg)
    } else {
        (false, "Click 'Check & Update agy' to verify CLI upstream version.".to_string())
    };

    let gh_release = fetch_rustgravity_latest_release(current_app_version).await;
    let (rustgravity_latest, rustgravity_release_url, rustgravity_update_available) = match gh_release {
        Some((ver, url, newer)) => (Some(ver), Some(url), newer),
        None => (None, None, false),
    };

    AntigravityUpdateStatus {
        agy_found,
        agy_version,
        agy_path,
        agy_update_message,
        agy_update_available,
        server_running,
        server_version,
        server_needs_restart,
        rustgravity_current: current_app_version.to_string(),
        rustgravity_latest,
        rustgravity_update_available,
        rustgravity_release_url,
        install_hint,
    }
}

pub async fn run_antigravity_cli_update(
    explicit_path: Option<&str>,
    action: &str,
    current_app_version: &str,
) -> Result<AntigravityUpdateStatus, String> {
    match action {
        "install-cli" => {
            #[cfg(windows)]
            {
                let mut cmd = Command::new("powershell");
                cmd.args(["-NoProfile", "-Command", "irm https://antigravity.google/cli/install.ps1 | iex"])
                    .kill_on_drop(true);
                configure_no_window(&mut cmd);
                let out = tokio::time::timeout(Duration::from_secs(90), cmd.output())
                    .await
                    .map_err(|_| "agy install timed out".to_string())?
                    .map_err(|e| format!("Failed launching PowerShell installer: {e}"))?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
                }
            }
            #[cfg(not(windows))]
            {
                let mut cmd = Command::new("bash");
                cmd.args(["-lc", "curl -fsSL https://antigravity.google/cli/install.sh | bash"])
                    .kill_on_drop(true);
                let out = tokio::time::timeout(Duration::from_secs(90), cmd.output())
                    .await
                    .map_err(|_| "agy install timed out".to_string())?
                    .map_err(|e| format!("Failed launching shell installer: {e}"))?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
                }
            }
        }
        "update-cli" => {
            let bin = locate_agy_binary(explicit_path)
                .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
            let out = run_agy_short(&bin, &["update"], 45).await?;
            let mut st = check_antigravity_updates(explicit_path, current_app_version).await;
            if !out.is_empty() {
                st.agy_update_message = out;
            }
            return Ok(st);
        }
        "restart-server" => {
            let bin = locate_agy_binary(explicit_path)
                .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
            run_agy_short(&bin, &["server", "restart"], 20).await?;
        }
        other => return Err(format!("Unsupported Antigravity update action: {other}")),
    }

    Ok(check_antigravity_updates(explicit_path, current_app_version).await)
}

#[derive(Default)]
pub struct SleepInhibitorManager {
    child: Mutex<Option<Child>>,
}

impl SleepInhibitorManager {
    pub fn new() -> Self {
        Self {
            child: Mutex::new(None),
        }
    }

    pub async fn apply(&self, enable: bool) {
        let mut slot = self.child.lock().await;
        if !enable {
            if let Some(mut existing) = slot.take() {
                let _ = existing.kill().await;
            }
            return;
        }
        if slot.is_some() {
            return;
        }
        #[cfg(target_os = "linux")]
        {
            let mut cmd = Command::new("systemd-inhibit");
            cmd.args([
                "--what=idle:sleep",
                "--who=RustGravity",
                "--why=Prevent_sleep_while_RustGravity_is_running",
                "sleep",
                "2147483647",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
            if let Ok(child) = cmd.spawn() {
                *slot = Some(child);
            }
        }
    }

    pub async fn shutdown(&self) {
        self.apply(false).await;
    }
}

struct PendingLogin {
    child: Child,
    stdin: ChildStdin,
    stdout_reader: BufReader<ChildStdout>,
}

#[derive(Default)]
pub struct AgyLoginManager {
    pending: Mutex<Option<PendingLogin>>,
}

impl AgyLoginManager {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(None),
        }
    }

    pub async fn cancel(&self) {
        if let Some(mut prev) = self.pending.lock().await.take() {
            let _ = prev.child.kill().await;
        }
    }

    pub async fn start_no_browser(&self, explicit_path: Option<&str>) -> Result<String, String> {
        self.cancel().await;
        let bin = locate_agy_binary(explicit_path)
            .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;

        let mut cmd = Command::new(&bin);
        cmd.args(["login", "--no-browser"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        configure_no_window(&mut cmd);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed spawning agy login: {e}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed capturing agy login stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed capturing agy login stdout".to_string())?;
        let mut reader = BufReader::new(stdout);

        let url = tokio::time::timeout(Duration::from_secs(10), async {
            let mut line = String::new();
            loop {
                line.clear();
                let n = reader
                    .read_line(&mut line)
                    .await
                    .map_err(|e| format!("Failed reading login URL from agy: {e}"))?;
                if n == 0 {
                    return Err("agy login exited before emitting an OAuth URL".to_string());
                }
                let cleaned = strip_ansi_and_spinners(&line);
                for tok in cleaned.split_whitespace() {
                    if tok.starts_with("https://") || tok.starts_with("http://") {
                        return Ok(tok.to_string());
                    }
                }
            }
        })
        .await
        .map_err(|_| "Timed out waiting for OAuth URL from agy login --no-browser".to_string())??;

        *self.pending.lock().await = Some(PendingLogin {
            child,
            stdin,
            stdout_reader: reader,
        });
        Ok(url)
    }

    pub async fn complete_no_browser(
        &self,
        explicit_path: Option<&str>,
        code: &str,
    ) -> Result<AgyHealth, String> {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            return Err("Paste the authorization code or callback URL first.".to_string());
        }
        let PendingLogin {
            mut child,
            mut stdin,
            mut stdout_reader,
        } = self
            .pending
            .lock()
            .await
            .take()
            .ok_or_else(|| "No active sign-in session. Click 'Sign In' again to generate a fresh link.".to_string())?;

        stdin
            .write_all(format!("{trimmed}\n").as_bytes())
            .await
            .map_err(|e| format!("Failed sending authorization code to agy: {e}"))?;
        let _ = stdin.flush().await;
        drop(stdin);

        let mut stderr_pipe = child.stderr.take();
        let wait_res = tokio::time::timeout(Duration::from_secs(25), async {
            let mut out_buf = String::new();
            let _ = stdout_reader.read_to_string(&mut out_buf).await;
            let mut err_buf = String::new();
            if let Some(ref mut se) = stderr_pipe {
                let _ = se.read_to_string(&mut err_buf).await;
            }
            let status = child
                .wait()
                .await
                .map_err(|e| format!("Failed waiting for agy login completion: {e}"))?;
            Ok::<(std::process::ExitStatus, String, String), String>((status, out_buf, err_buf))
        })
        .await
        .map_err(|_| "Timed out verifying Google authorization code".to_string())??;

        let (status, out_buf, err_buf) = wait_res;
        if !status.success() {
            let detail = strip_ansi_and_spinners(&format!("{err_buf}\n{out_buf}"))
                .trim()
                .to_string();
            return Err(if detail.is_empty() {
                format!("Sign-in failed ({status})")
            } else {
                detail
            });
        }

        Ok(check_agy_health(explicit_path).await)
    }
}

pub async fn fetch_models(explicit_path: Option<&str>, cache_dir: &Path) -> Vec<ModelEntry> {
    let cache_file = cache_dir.join("models_cache.json");
    if let Some(bin) = locate_agy_binary(explicit_path) {
        if let Ok(raw) = run_agy_short(&bin, &["models"], 15).await {
            let parsed = parse_models_output(&raw);
            if !parsed.is_empty() {
                if let Ok(bytes) = serde_json::to_vec_pretty(&parsed) {
                    let _ = fs::create_dir_all(cache_dir);
                    let _ = fs::write(&cache_file, bytes);
                }
                return parsed;
            }
        }
    }

    load_cached_or_fallback_models(cache_dir)
}

pub async fn manage_remote_control(
    explicit_path: Option<&str>,
    action: &str,
) -> Result<RemoteControlStatus, String> {
    if !matches!(action, "status" | "start" | "stop") {
        return Err(format!("Unsupported remote-control action: {action}"));
    }
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    let configured_name = read_configured_remote_hostname()
        .and_then(|n| validate_remote_device_name(&n).ok());
    let raw_output = if action == "start" {
        if let Some(ref name) = configured_name {
            run_agy_short(&bin, &["remote-control", "start", "--name", name], 12).await?
        } else {
            run_agy_short(&bin, &["remote-control", "start"], 12).await?
        }
    } else {
        run_agy_short(&bin, &["remote-control", action], 10).await?
    };
    let lower = raw_output.to_ascii_lowercase();
    let running = (lower.contains("active") || lower.contains("running") || lower.contains("started"))
        && !lower.contains("inactive")
        && !lower.contains("stopped")
        && !lower.contains("failed");
    let instance_name = parse_remote_instance_name(&raw_output).or(configured_name);
    let signed_in_email = parse_email_from_cli_output(&raw_output)
        .or_else(|| read_local_oauth_tokens().into_iter().find_map(|(em, _)| em));
    let remote_id = resolve_remote_installation_id();
    let remote_url = Some(build_remote_control_url(
        signed_in_email.as_deref(),
        remote_id.as_deref(),
    ));
    Ok(RemoteControlStatus {
        running,
        raw_output,
        instance_name,
        signed_in_email,
        remote_id,
        remote_url,
    })
}

pub async fn set_remote_device_name(
    explicit_path: Option<&str>,
    name: &str,
) -> Result<RemoteControlStatus, String> {
    let valid_name = validate_remote_device_name(name)?;
    let home = dirs::home_dir()
        .ok_or_else(|| "Home directory unavailable to save remote device name".to_string())?;
    let cfg_dir = home.join(".gemini").join("config");
    let cfg_path = cfg_dir.join("config.json");
    fs::create_dir_all(&cfg_dir)
        .map_err(|e| format!("Failed creating config dir {}: {e}", cfg_dir.display()))?;
    let mut root_val = fs::read(&cfg_path)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(root_obj) = root_val.as_object_mut() {
        let user_settings = root_obj
            .entry("userSettings")
            .or_insert_with(|| serde_json::json!({}));
        if !user_settings.is_object() {
            *user_settings = serde_json::json!({});
        }
        if let Some(us_obj) = user_settings.as_object_mut() {
            us_obj.insert(
                "remoteControlHostname".to_string(),
                serde_json::Value::String(valid_name.clone()),
            );
            us_obj.insert(
                "cliRemoteControlHostname".to_string(),
                serde_json::Value::String(valid_name.clone()),
            );
        }
    }
    let payload = serde_json::to_vec_pretty(&root_val)
        .map_err(|e| format!("Failed serializing config.json: {e}"))?;
    let tmp_path = cfg_dir.join(format!(".config.json.tmp.{}", now_ms()));
    fs::write(&tmp_path, &payload)
        .map_err(|e| format!("Failed writing {}: {e}", tmp_path.display()))?;
    fs::rename(&tmp_path, &cfg_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed updating {}: {e}", cfg_path.display())
    })?;

    let mut status = manage_remote_control(explicit_path, "status").await?;
    if status.running {
        if let Some(bin) = locate_agy_binary(explicit_path) {
            let _ = run_agy_short(&bin, &["remote-control", "start", "--name", &valid_name], 12).await?;
            status = manage_remote_control(explicit_path, "status").await?;
        }
    }
    status.instance_name = Some(valid_name);
    Ok(status)
}

pub fn fetch_usage_fallback_raw(raw_text: String) -> QuotaSnapshot {
    QuotaSnapshot {
        fetched_at_ms: now_ms(),
        description: String::new(),
        groups: Vec::new(),
        raw_text,
    }
}

pub fn parse_usage_json(raw: &str, fetched_at_ms: u64) -> Option<QuotaSnapshot> {
    let cleaned = strip_ansi_and_spinners(raw);
    let json_start = cleaned.find('{')?;
    let val: serde_json::Value = serde_json::from_str(cleaned[json_start..].trim()).ok()?;
    let cmd_data = val.get("command").and_then(|c| c.get("data"))?;
    let description = cmd_data
        .get("description")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();

    let mut groups = Vec::new();
    if let Some(raw_groups) = cmd_data.get("groups").and_then(serde_json::Value::as_array) {
        for g in raw_groups {
            let Some(name) = g.get("name").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let g_desc = g
                .get("description")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            let mut buckets = Vec::new();
            if let Some(raw_buckets) = g.get("buckets").and_then(serde_json::Value::as_array) {
                for b in raw_buckets {
                    let id = b
                        .get("id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    let b_name = b
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(&id)
                        .to_string();
                    let b_desc = b
                        .get("description")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    let window = b
                        .get("window")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    let remaining_fraction = b
                        .get("remaining_fraction")
                        .and_then(serde_json::Value::as_f64)
                        .unwrap_or(0.0);
                    let reset_time = b
                        .get("reset_time")
                        .and_then(serde_json::Value::as_str)
                        .map(ToString::to_string);
                    let disabled = b
                        .get("disabled")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    buckets.push(QuotaBucket {
                        id,
                        name: b_name,
                        description: b_desc,
                        window,
                        remaining_fraction,
                        reset_time,
                        disabled,
                    });
                }
            }
            groups.push(QuotaGroup {
                name: name.to_string(),
                description: g_desc,
                buckets,
            });
        }
    }

    let raw_text = val
        .get("response")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();

    Some(QuotaSnapshot {
        fetched_at_ms,
        description,
        groups,
        raw_text,
    })
}

pub fn load_cached_usage(cache_dir: &Path) -> Option<QuotaSnapshot> {
    let cache_file = cache_dir.join("usage_cache.json");
    let bytes = fs::read(cache_file).ok()?;
    serde_json::from_slice::<QuotaSnapshot>(&bytes).ok()
}

pub async fn fetch_usage_snapshot(
    explicit_path: Option<&str>,
    cache_dir: &Path,
) -> Result<QuotaSnapshot, String> {
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    let snapshot = match run_agy_short(&bin, &["usage", "--json"], 15).await {
        Ok(raw_json) => {
            if let Some(parsed) = parse_usage_json(&raw_json, now_ms()) {
                parsed
            } else {
                let raw_text = run_agy_short(&bin, &["usage"], 15).await?;
                fetch_usage_fallback_raw(raw_text)
            }
        }
        Err(_) => {
            let raw_text = run_agy_short(&bin, &["usage"], 15).await?;
            fetch_usage_fallback_raw(raw_text)
        }
    };
    if let Ok(bytes) = serde_json::to_vec(&snapshot) {
        let _ = fs::create_dir_all(cache_dir);
        let _ = fs::write(cache_dir.join("usage_cache.json"), bytes);
    }
    Ok(snapshot)
}

pub async fn fetch_usage(explicit_path: Option<&str>) -> Result<String, String> {
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    run_agy_short(&bin, &["usage"], 15).await
}

pub async fn run_conversations_maintenance(
    explicit_path: Option<&str>,
    action: &str,
) -> Result<String, String> {
    if !matches!(action, "list" | "compact") {
        return Err(format!("Unsupported conversations maintenance action: {action}"));
    }
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    run_agy_short(&bin, &["conversations", action], 20).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_models_strips_ansi_spinner() {
        let sample = "\r\x1b[36m⠋\x1b[0m Fetching available models...\r⠙ Fetching available models...\rgemini-4-carbon-high           Gemini 4 Carbon (High)\ngemini-4-hydrogen-xhigh        Gemini 4 Hydrogen (XHigh)\ngemini-pro-orchestrator        Orchestrator (Carbon)\n";
        let models = parse_models_output(sample);
        assert_eq!(models.len(), 3);
        assert_eq!(models[0].id, "gemini-4-carbon-high");
        assert_eq!(models[0].family_label, "Gemini 4 Carbon");
        assert_eq!(models[0].effort.as_deref(), Some("high"));
        assert_eq!(models[1].effort.as_deref(), Some("xhigh"));
        assert_eq!(models[2].family_label, "Orchestrator (Carbon)");
        assert_eq!(models[2].effort, None);
    }

    #[test]
    fn test_locate_agy_prefers_explicit_executable() {
        let tmp = tempfile::tempdir().unwrap();
        let fake = tmp.path().join("agy-custom");
        std::fs::write(&fake, b"#!/bin/sh\necho 1.5.22\n").unwrap();
        assert_eq!(locate_agy_binary(fake.to_str()), Some(fake));
    }

    #[tokio::test]
    async fn test_fetch_models_caches_and_falls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let fake = crate::test_support::compile_mock_agy(
            tmp.path(),
            "fake_agy_models",
            r#"fn main() { println!("gemini-4-neon-low   Gemini 4 Neon (Low)"); }"#,
        );
        let res = fetch_models(fake.to_str(), tmp.path()).await;
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].id, "gemini-4-neon-low");
        assert!(tmp.path().join("models_cache.json").exists());
    }

    #[tokio::test]
    async fn test_nonzero_exit_returns_err_and_fast_bootstrap_skips_subprocess() {
        let tmp = tempfile::tempdir().unwrap();
        let fail_agy = crate::test_support::compile_mock_agy(
            tmp.path(),
            "fail_agy_auth",
            r#"fn main() {
                println!("spinner fragment");
                eprintln!("fatal auth error");
                std::process::exit(1);
            }"#,
        );

        let err = fetch_usage(fail_agy.to_str()).await.unwrap_err();
        assert!(err.contains("fatal auth error"));

        // Fast bootstrap check never spawns the binary (returns version: None immediately)
        let fast = check_agy_health_fast(fail_agy.to_str());
        assert!(fast.found);
        assert!(fast.version.is_none());
        let cached = load_cached_or_fallback_models(tmp.path());
        assert!(!cached.is_empty());
    }

    #[tokio::test]
    async fn test_no_browser_login_flow_exchanges_code_via_stdin() {
        let tmp = tempfile::tempdir().unwrap();
        let login_agy = crate::test_support::compile_mock_agy(
            tmp.path(),
            "login_agy_mock",
            r#"use std::io::{self, BufRead, Write};
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version") {
        println!("1.5.31");
        return;
    }
    if args.iter().any(|a| a == "--status") {
        return; // exit 0 -> authenticated!
    }
    let mut out = io::stdout();
    writeln!(out, "Open this URL in a browser to sign in with Google:").unwrap();
    writeln!(out, "  https://accounts.google.com/o/oauth2/auth?client_id=test&state=xyz").unwrap();
    write!(out, "Paste the authorization code: ").unwrap();
    out.flush().unwrap();
    let mut code = String::new();
    io::stdin().lock().read_line(&mut code).unwrap();
    if code.trim() == "4/valid-oauth-code" {
        writeln!(out, "Signed in successfully!").unwrap();
        std::process::exit(0);
    } else {
        eprintln!("Invalid authorization code");
        std::process::exit(1);
    }
}"#,
        );

        let mgr = AgyLoginManager::new();
        let url = mgr
            .start_no_browser(login_agy.to_str())
            .await
            .expect("captured OAuth URL");
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/auth"));

        let health = mgr
            .complete_no_browser(login_agy.to_str(), "4/valid-oauth-code")
            .await
            .expect("completed OAuth sign-in");
        assert!(health.found);
        assert!(health.authenticated);
    }

    #[test]
    fn test_parse_usage_json_extracts_groups_and_buckets() {
        let sample = "\r⠋ Fetching usage...\r{\"status\":\"SUCCESS\",\"response\":\"Gemini Models\\tWeekly\\t63%\",\"command\":{\"name\":\"usage\",\"data\":{\"description\":\"Quota policy text\",\"groups\":[{\"name\":\"Gemini Models\",\"description\":\"Models within this group: Gemini Neon\",\"buckets\":[{\"id\":\"gemini-weekly\",\"name\":\"Weekly Limit Remaining\",\"description\":\"Refreshes in 4 days, 5 hours.\",\"window\":\"weekly\",\"remaining_fraction\":0.6278,\"reset_time\":\"2026-12-26T22:01:42Z\"},{\"id\":\"gemini-5h\",\"name\":\"Five Hour Limit Remaining\",\"description\":\"Refreshes in 2 hours.\",\"window\":\"5h\",\"remaining_fraction\":0.9013,\"reset_time\":\"2026-12-22T18:46:01Z\"}]},{\"name\":\"Claude and GPT models\",\"description\":\"3P models\",\"buckets\":[{\"id\":\"3p-5h\",\"name\":\"Five Hour Limit Remaining\",\"description\":\"Hit weekly limit.\",\"window\":\"5h\",\"disabled\":true,\"remaining_fraction\":1}]}]}}}";
        let snap = parse_usage_json(sample, 1700000000000).expect("parsed snapshot");
        assert_eq!(snap.fetched_at_ms, 1700000000000);
        assert_eq!(snap.groups.len(), 2);
        assert_eq!(snap.groups[0].name, "Gemini Models");
        assert_eq!(snap.groups[0].buckets.len(), 2);
        assert!((snap.groups[0].buckets[0].remaining_fraction - 0.6278).abs() < 1e-6);
        assert_eq!(
            snap.groups[0].buckets[0].reset_time.as_deref(),
            Some("2026-12-26T22:01:42Z")
        );
        assert!(snap.groups[1].buckets[0].disabled);
    }

    #[test]
    fn test_parse_email_and_remote_instance_name() {
        assert_eq!(
            parse_email_from_cli_output("Signed in as fikorahmadika@gmail.com (Google OAuth)."),
            Some("fikorahmadika@gmail.com".to_string())
        );
        let remote = "Daemon status: active\nInstance name: mukti-radiant (find it at https://antigravity.google.com)\nSigned in as: user@example.com";
        assert_eq!(
            parse_remote_instance_name(remote),
            Some("mukti-radiant".to_string())
        );
        assert_eq!(
            parse_email_from_cli_output(remote),
            Some("user@example.com".to_string())
        );
    }

    #[tokio::test]
    async fn test_toggle_agy_plugin_rejects_unsafe_names() {
        assert!(toggle_agy_plugin(None, "bad name; rm -rf", true).await.is_err());
        assert!(toggle_agy_plugin(None, "", false).await.is_err());
    }

    #[test]
    fn test_base64_percent_encode_remote_url_and_pbtxt_uuid() {
        assert_eq!(encode_base64(b"hello"), "aGVsbG8=");
        assert_eq!(encode_base64(&[0x89, b'P', b'N', b'G']), "iVBORw==");
        assert_eq!(
            percent_encode_component("fikorahmadika@gmail.com"),
            "fikorahmadika%40gmail.com"
        );
        let url = build_remote_control_url(
            Some("fikorahmadika@gmail.com"),
            Some("ddb23bf0-8b90-4e0b-a0dc-9e4952657081-v2"),
        );
        assert_eq!(
            url,
            "https://accounts.google.com/AccountChooser?Email=fikorahmadika%40gmail.com&continue=https%3A%2F%2Fantigravity.google.com%2Fr%2Fddb23bf0-8b90-4e0b-a0dc-9e4952657081-v2"
        );

        let sample_pbtxt = "agent_onboarding_completed: AGENT_ONBOARDING_STATE_COMPLETED\ninstallation_uuid:  \"ddb23bf0-8b90-4e0b-a0dc-9e4952657081\"\n";
        assert_eq!(
            parse_pbtxt_installation_uuid(sample_pbtxt).as_deref(),
            Some("ddb23bf0-8b90-4e0b-a0dc-9e4952657081")
        );

        assert_eq!(validate_remote_device_name("mukti-radiant").as_deref(), Ok("mukti-radiant"));
        assert!(validate_remote_device_name("--bad-flag").is_err());
        assert!(validate_remote_device_name("bad name").is_err());
        assert!(validate_remote_device_name("").is_err());
    }

    #[test]
    fn test_explicit_unauth_vs_transient_timeout() {
        assert!(is_explicit_unauthenticated_error("agy [\"login\", \"--status\"] failed: Not signed in."));
        assert!(is_explicit_unauthenticated_error("Authentication required"));
        assert!(!is_explicit_unauthenticated_error("agy [\"login\", \"--status\"] timed out after 15s"));
        assert!(!is_explicit_unauthenticated_error("connection reset by peer"));
    }

    #[test]
    fn test_fallback_models_include_gemini_neon_medium_and_full_catalog() {
        let models = fallback_models();
        let neon_med = models
            .iter()
            .find(|m| m.id == "gemini-4-neon-medium")
            .expect("gemini-4-neon-medium must exist in fallback models");
        assert_eq!(neon_med.effort.as_deref(), Some("medium"));
        for required_id in [
            "gemini-4-neon-low",
            "gemini-4-neon-high",
            "gemini-4-neon-xhigh",
            "gemini-helium-medium",
            "gemini-pro-orchestrator",
            "gemini-pro-orchestrator-neon",
        ] {
            assert!(
                models.iter().any(|m| m.id == required_id),
                "missing fallback model {required_id}"
            );
        }
    }

    #[test]
    fn test_parse_mcp_agents_and_release_json() {
        let mcp_raw = "Configured MCP servers:\n- context7 (http): https://mcp.context7.com/mcp [enabled]\n- fs (stdio): npx -y @modelcontextprotocol/server-filesystem /work\n";
        let mcps = parse_mcp_list_output(mcp_raw);
        assert_eq!(mcps.len(), 2);
        assert_eq!(mcps[0].name, "context7");
        assert_eq!(mcps[1].name, "fs");

        let agents_raw = "code-reviewer  Reviews code diffs\nsecurity-auditor  Checks security\n";
        let agents = parse_agents_output(agents_raw);
        assert_eq!(agents.len(), 2);
        assert_eq!(agents[0].name, "code-reviewer");

        let rel_json = r#"{"tag_name":"v0.3.0","html_url":"https://github.com/muktiaji13/rustgravity/releases/tag/v0.3.0"}"#;
        let (ver, url, newer) = parse_github_latest_release(rel_json, "0.2.8").unwrap();
        assert_eq!(ver, "0.3.0");
        assert!(url.contains("/tag/v0.3.0"));
        assert!(newer);

        let (_v2, _u2, same) = parse_github_latest_release(rel_json, "0.3.0").unwrap();
        assert!(!same);
    }
}
