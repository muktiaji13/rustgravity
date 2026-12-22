use crate::models::{AgyHealth, ModelEntry, QuotaBucket, QuotaGroup, QuotaSnapshot, RemoteControlStatus};
use crate::storage::now_ms;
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
        ("gemini-4-carbon-high", "Gemini 4 Carbon (High)"),
        ("gemini-4-carbon-medium", "Gemini 4 Carbon (Medium)"),
        ("gemini-4-carbon-low", "Gemini 4 Carbon (Low)"),
        ("gemini-4-hydrogen-xhigh", "Gemini 4 Hydrogen (XHigh)"),
        ("gemini-4-hydrogen-high", "Gemini 4 Hydrogen (High)"),
        ("gemini-4-neon-high", "Gemini 4 Neon (High)"),
        ("claude-sonnet-5-5-high", "Claude Sonnet 5.5 (High)"),
        ("claude-opus-5-5-high", "Claude Opus 5.5 (High)"),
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
    let mut cmd = Command::new("git");
    cmd.args(["config", "--global", "user.name"]).kill_on_drop(true);
    configure_no_window(&mut cmd);
    if let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(2), cmd.output()).await {
        if out.status.success() {
            let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !name.is_empty() {
                return Some(name);
            }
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
    fallback_email
        .and_then(|e| e.split('@').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

pub async fn check_agy_health(explicit_path: Option<&str>) -> AgyHealth {
    let mut fast = check_agy_health_fast(explicit_path);
    if let Some(ref bin_str) = fast.binary_path {
        let bin_path = Path::new(bin_str);
        fast.version = run_agy_short(bin_path, &["--version"], 5).await.ok();
        match run_agy_short(bin_path, &["login", "--status"], 8).await {
            Ok(status_out) => {
                fast.authenticated = true;
                let email = parse_email_from_cli_output(&status_out);
                fast.detected_name = detect_local_display_name(email.as_deref()).await;
                fast.account_email = email;
                fast.plan_label = Some("Google Antigravity (Google OAuth)".to_string());
            }
            Err(_) => {
                fast.authenticated = false;
                fast.account_email = None;
                fast.plan_label = None;
                fast.detected_name = detect_local_display_name(None).await;
            }
        }
    }
    fast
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
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '@'))
    {
        return Err(format!("Invalid plugin name: {plugin_name}"));
    }
    let bin = locate_agy_binary(explicit_path)
        .ok_or_else(|| "Antigravity CLI (agy) binary not found".to_string())?;
    let verb = if enabled { "enable" } else { "disable" };
    run_agy_short(&bin, &["plugin", verb, trimmed], 15).await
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
    let raw_output = run_agy_short(&bin, &["remote-control", action], 10).await?;
    let lower = raw_output.to_ascii_lowercase();
    let running = (lower.contains("active") || lower.contains("running") || lower.contains("started"))
        && !lower.contains("inactive")
        && !lower.contains("stopped")
        && !lower.contains("failed");
    let instance_name = parse_remote_instance_name(&raw_output).or_else(read_configured_remote_hostname);
    let signed_in_email = parse_email_from_cli_output(&raw_output);
    Ok(RemoteControlStatus {
        running,
        raw_output,
        instance_name,
        signed_in_email,
    })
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
}
