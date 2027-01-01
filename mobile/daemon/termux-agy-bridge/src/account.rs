use crate::cli_parsers::{discover_gemini_dirs, now_ms, strip_ansi_and_spinners};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex;
use tokio::time::{timeout, Duration};

const PROFILE_CACHE_TTL_MS: u64 = 12 * 60 * 60 * 1000;
const MAX_AVATAR_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSnapshot {
    pub authenticated: bool,
    pub account_email: Option<String>,
    pub account_name: Option<String>,
    pub avatar_base64: Option<String>,
    pub plan_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedAccountProfile {
    pub email: String,
    pub name: Option<String>,
    pub picture_url: Option<String>,
    pub avatar_base64: Option<String>,
    pub fetched_at_ms: u64,
}

pub fn default_profile_cache_path() -> PathBuf {
    let home =
        std::env::var("HOME").unwrap_or_else(|_| "/data/data/com.termux/files/home".to_string());
    PathBuf::from(home)
        .join(".termux-agy")
        .join("account-profile-cache.json")
}

pub fn read_oauth_tokens_in(gemini_dirs: &[PathBuf]) -> Vec<(Option<String>, Option<String>)> {
    let mut candidates = Vec::new();
    for base in gemini_dirs {
        candidates.push(base.join("antigravity-oauth-token"));
        candidates.push(base.join("jetski-standalone-oauth-token"));
        candidates.push(base.join("antigravity-cli").join("antigravity-oauth-token"));
        candidates.push(base.join("antigravity").join("antigravity-oauth-token"));
    }

    let mut results = Vec::new();
    for path in candidates {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let email = val
            .get("id_token_email")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let access_token = match val.get("token") {
            Some(Value::Object(map)) => map
                .get("access_token")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string),
            Some(Value::String(raw)) => serde_json::from_str::<Value>(raw)
                .ok()
                .and_then(|inner| {
                    inner
                        .get("access_token")
                        .and_then(Value::as_str)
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

pub fn is_safe_googleusercontent_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if !trimmed.starts_with("https://")
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | '\0'))
    {
        return false;
    }
    let after = &trimmed["https://".len()..];
    let authority = after.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = authority.split(':').next().unwrap_or_default();
    let lower = host.to_ascii_lowercase();
    lower.ends_with(".googleusercontent.com") && lower.len() > ".googleusercontent.com".len()
}

fn read_profile_cache(cache_path: &Path) -> Option<CachedAccountProfile> {
    let bytes = fs::read(cache_path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_profile_cache(cache_path: &Path, profile: &CachedAccountProfile) {
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(profile) {
        let _ = fs::write(cache_path, bytes);
    }
}

pub fn clear_profile_cache(cache_path: &Path) {
    let _ = fs::remove_file(cache_path);
}

pub fn build_account_snapshot_from(
    gemini_dirs: &[PathBuf],
    cache_path: &Path,
    auth_tier: Option<&str>,
) -> AccountSnapshot {
    let tokens = read_oauth_tokens_in(gemini_dirs);
    let tier_clean = auth_tier
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let authenticated = !tokens.is_empty() || tier_clean.is_some();

    if !authenticated {
        return AccountSnapshot::default();
    }

    let mut email = tokens.iter().find_map(|(em, _)| em.clone());
    let cached = read_profile_cache(cache_path);
    let mut name: Option<String> = None;
    let mut avatar_base64: Option<String> = None;

    if let Some(c) = cached {
        let email_matches = match email.as_deref() {
            Some(em) => em.eq_ignore_ascii_case(&c.email),
            None => !c.email.is_empty(),
        };
        if email_matches {
            if email.is_none() && !c.email.is_empty() {
                email = Some(c.email);
            }
            name = c.name;
            avatar_base64 = c.avatar_base64;
        }
    }

    if name.is_none() {
        name = email
            .as_deref()
            .and_then(|e| e.split('@').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
    }

    AccountSnapshot {
        authenticated: true,
        account_email: email,
        account_name: name,
        avatar_base64,
        plan_label: tier_clean.or_else(|| Some("Google Antigravity (Google OAuth)".to_string())),
    }
}

pub fn collect_local_account_snapshot(auth_tier: Option<&str>) -> AccountSnapshot {
    let dirs = discover_gemini_dirs();
    build_account_snapshot_from(&dirs, &default_profile_cache_path(), auth_tier)
}

pub fn cache_needs_refresh(email_hint: Option<&str>) -> bool {
    let dirs = discover_gemini_dirs();
    let tokens = read_oauth_tokens_in(&dirs);
    if tokens.iter().all(|(_, at)| at.is_none()) {
        return false;
    }
    let Some(cached) = read_profile_cache(&default_profile_cache_path()) else {
        return true;
    };
    let email_ok = match email_hint {
        Some(em) => cached.email.eq_ignore_ascii_case(em),
        None => !cached.email.is_empty(),
    };
    let fresh = now_ms().saturating_sub(cached.fetched_at_ms) < PROFILE_CACHE_TTL_MS;
    !(email_ok && fresh && cached.name.is_some() && cached.avatar_base64.is_some())
}

async fn fetch_avatar_base64(picture_url: &str) -> Option<String> {
    if !is_safe_googleusercontent_url(picture_url) {
        return None;
    }
    let out = timeout(
        Duration::from_secs(6),
        Command::new("curl")
            .args(["-sS", "-fL", "-m", "5", picture_url.trim()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !out.status.success() || out.stdout.is_empty() || out.stdout.len() > MAX_AVATAR_BYTES {
        return None;
    }
    let bytes = &out.stdout;
    let valid_image = bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
        || bytes.starts_with(b"\xFF\xD8")
        || bytes.starts_with(b"GIF8");
    if !valid_image {
        return None;
    }
    Some(STANDARD.encode(bytes))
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
    let mut child = Command::new("curl")
        .args([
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
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let cfg = format!("header = \"Authorization: Bearer {trimmed}\"\n");
        let _ = stdin.write_all(cfg.as_bytes()).await;
        let _ = stdin.flush().await;
    }
    let out = timeout(Duration::from_secs(6), child.wait_with_output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: Value = serde_json::from_slice(&out.stdout).ok()?;
    let email = val
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let name = val
        .get("name")
        .or_else(|| val.get("given_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let picture = val
        .get("picture")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| is_safe_googleusercontent_url(s))
        .map(ToString::to_string);
    let avatar_b64 = match picture.as_deref() {
        Some(pic) => fetch_avatar_base64(pic).await,
        None => None,
    };
    Some((email, name, picture, avatar_b64))
}

fn find_avatar_url_in_cli_logs(gemini_dirs: &[PathBuf]) -> Option<String> {
    for dir in gemini_dirs {
        for sub in ["antigravity", "antigravity-cli"] {
            let log_path = dir.join(sub).join("cli.log");
            let Ok(raw) = fs::read_to_string(&log_path) else {
                continue;
            };
            for line in raw.lines().rev() {
                if let Some(pos) = line.find("https://") {
                    let url = line[pos..]
                        .split(|c: char| {
                            c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')')
                        })
                        .next()
                        .unwrap_or_default();
                    if is_safe_googleusercontent_url(url) {
                        return Some(url.to_string());
                    }
                }
            }
        }
    }
    None
}

pub async fn refresh_profile_cache() -> Option<CachedAccountProfile> {
    let dirs = discover_gemini_dirs();
    let tokens = read_oauth_tokens_in(&dirs);
    if tokens.is_empty() {
        return None;
    }
    let cache_path = default_profile_cache_path();
    let prev = read_profile_cache(&cache_path);
    let mut primary_email = tokens.iter().find_map(|(em, _)| em.clone());

    let mut fetched: Option<(Option<String>, Option<String>, Option<String>, Option<String>)> =
        None;
    for (tok_email, tok_access) in &tokens {
        let Some(ref at) = tok_access else {
            continue;
        };
        let matches_priority = match (&primary_email, tok_email) {
            (Some(e1), Some(e2)) => e1.eq_ignore_ascii_case(e2),
            _ => true,
        };
        if !matches_priority {
            continue;
        }
        if let Some(info) = fetch_google_userinfo_and_avatar(at).await {
            fetched = Some(info);
            break;
        }
    }

    if let Some((u_email, u_name, u_pic, u_b64)) = fetched {
        if let Some(em) = u_email.or(primary_email.clone()) {
            primary_email = Some(em);
        }
        let email = primary_email?;
        let cached_same = prev.filter(|c| c.email.eq_ignore_ascii_case(&email));
        let profile = CachedAccountProfile {
            email,
            name: u_name.or_else(|| cached_same.as_ref().and_then(|c| c.name.clone())),
            picture_url: u_pic
                .or_else(|| cached_same.as_ref().and_then(|c| c.picture_url.clone())),
            avatar_base64: u_b64
                .or_else(|| cached_same.as_ref().and_then(|c| c.avatar_base64.clone())),
            fetched_at_ms: now_ms(),
        };
        write_profile_cache(&cache_path, &profile);
        return Some(profile);
    }

    if let Some(log_url) = find_avatar_url_in_cli_logs(&dirs) {
        if let Some(b64) = fetch_avatar_base64(&log_url).await {
            if let Some(email) = primary_email {
                let profile = CachedAccountProfile {
                    email,
                    name: prev.and_then(|c| c.name),
                    picture_url: Some(log_url),
                    avatar_base64: Some(b64),
                    fetched_at_ms: now_ms(),
                };
                write_profile_cache(&cache_path, &profile);
                return Some(profile);
            }
        }
    }

    None
}

struct PendingBridgeLogin {
    child: Child,
    stdin: ChildStdin,
    stdout_reader: BufReader<tokio::process::ChildStdout>,
}

#[derive(Default)]
pub struct AgyBridgeLoginManager {
    pending: Mutex<Option<PendingBridgeLogin>>,
}

impl AgyBridgeLoginManager {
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

    pub async fn start_no_browser(&self, agy_bin: &Path) -> Result<String, String> {
        self.cancel().await;
        let mut child = Command::new(agy_bin)
            .args(["login", "--no-browser"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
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

        let url = timeout(Duration::from_secs(12), async {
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

        *self.pending.lock().await = Some(PendingBridgeLogin {
            child,
            stdin,
            stdout_reader: reader,
        });
        Ok(url)
    }

    pub async fn complete_no_browser(&self, code: &str) -> Result<(), String> {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            return Err("Paste the authorization code or callback URL first.".to_string());
        }
        let PendingBridgeLogin {
            mut child,
            mut stdin,
            mut stdout_reader,
        } = self
            .pending
            .lock()
            .await
            .take()
            .ok_or_else(|| "No active sign-in session. Tap Sign In first.".to_string())?;

        stdin
            .write_all(format!("{trimmed}\n").as_bytes())
            .await
            .map_err(|e| format!("Failed sending code to agy: {e}"))?;
        let _ = stdin.flush().await;
        drop(stdin);

        let mut stderr_pipe = child.stderr.take();
        let wait_res = timeout(Duration::from_secs(25), async {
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
        .map_err(|_| "Timed out waiting for agy login verification".to_string())??;

        let (status, out_buf, err_buf) = wait_res;
        if status.success() {
            Ok(())
        } else {
            let combined = strip_ansi_and_spinners(&format!("{err_buf}\n{out_buf}"))
                .trim()
                .to_string();
            Err(if combined.is_empty() {
                "Sign-in code verification failed.".to_string()
            } else {
                combined
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_is_safe_googleusercontent_url_filters_hosts_and_chars() {
        assert!(is_safe_googleusercontent_url(
            "https://lh3.googleusercontent.com/a/ACg8oc=s96-c"
        ));
        assert!(!is_safe_googleusercontent_url("http://lh3.googleusercontent.com/a"));
        assert!(!is_safe_googleusercontent_url("https://evil.com/lh3.googleusercontent.com"));
        assert!(!is_safe_googleusercontent_url("https://user@lh3.googleusercontent.com/a"));
        assert!(!is_safe_googleusercontent_url("https://googleusercontent.com/a"));
        assert!(!is_safe_googleusercontent_url("https://lh3.googleusercontent.com/a\"foo"));
    }

    #[test]
    fn test_oauth_token_and_profile_cache_build_account_snapshot() {
        let tmp = TempDir::new().unwrap();
        let gemini = tmp.path().join(".gemini");
        let cli_dir = gemini.join("antigravity-cli");
        fs::create_dir_all(&cli_dir).unwrap();
        fs::write(
            cli_dir.join("antigravity-oauth-token"),
            r#"{"auth_method":"oauth-personal","id_token_email":"mukti.dev@gmail.com","token":{"access_token":"tok_abc"}}"#,
        )
        .unwrap();

        let cache = tmp.path().join("cache.json");
        let snap1 = build_account_snapshot_from(&[gemini.clone()], &cache, None);
        assert!(snap1.authenticated);
        assert_eq!(snap1.account_email.as_deref(), Some("mukti.dev@gmail.com"));
        assert_eq!(snap1.account_name.as_deref(), Some("mukti.dev"));
        assert_eq!(
            snap1.plan_label.as_deref(),
            Some("Google Antigravity (Google OAuth)")
        );
        assert!(snap1.avatar_base64.is_none());

        write_profile_cache(
            &cache,
            &CachedAccountProfile {
                email: "mukti.dev@gmail.com".to_string(),
                name: Some("Mukti Aji".to_string()),
                picture_url: None,
                avatar_base64: Some("iVBORw0KGgo=".to_string()),
                fetched_at_ms: 1_700_000_000_000,
            },
        );
        let snap2 = build_account_snapshot_from(&[gemini], &cache, Some("Google AI Ultra"));
        assert_eq!(snap2.account_name.as_deref(), Some("Mukti Aji"));
        assert_eq!(snap2.avatar_base64.as_deref(), Some("iVBORw0KGgo="));
        assert_eq!(snap2.plan_label.as_deref(), Some("Google AI Ultra"));
    }
}
