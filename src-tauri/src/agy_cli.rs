use crate::models::{AgyHealth, ModelEntry, RemoteControlStatus};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

pub fn configure_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        #[allow(unused_imports)]
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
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
        },
        None => AgyHealth {
            found: false,
            binary_path: None,
            version: None,
            install_hint,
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

pub async fn check_agy_health(explicit_path: Option<&str>) -> AgyHealth {
    let mut fast = check_agy_health_fast(explicit_path);
    if let Some(ref bin_str) = fast.binary_path {
        fast.version = run_agy_short(Path::new(bin_str), &["--version"], 5)
            .await
            .ok();
    }
    fast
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
    Ok(RemoteControlStatus {
        running,
        raw_output,
    })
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
        let fake = tmp.path().join("fake-agy.sh");
        std::fs::write(
            &fake,
            b"#!/bin/sh\necho 'gemini-4-neon-low   Gemini 4 Neon (Low)'\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let res = fetch_models(fake.to_str(), tmp.path()).await;
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].id, "gemini-4-neon-low");
        assert!(tmp.path().join("models_cache.json").exists());
    }

    #[tokio::test]
    async fn test_nonzero_exit_returns_err_and_fast_bootstrap_skips_subprocess() {
        let tmp = tempfile::tempdir().unwrap();
        let fail_agy = tmp.path().join("fail-agy.sh");
        std::fs::write(
            &fail_agy,
            b"#!/bin/sh\necho 'spinner fragment'\necho 'fatal auth error' >&2\nexit 1\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fail_agy, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let err = fetch_usage(fail_agy.to_str()).await.unwrap_err();
        assert!(err.contains("fatal auth error"));

        // Fast bootstrap check never spawns the binary (returns version: None immediately)
        let fast = check_agy_health_fast(fail_agy.to_str());
        assert!(fast.found);
        assert!(fast.version.is_none());
        let cached = load_cached_or_fallback_models(tmp.path());
        assert!(!cached.is_empty());
    }
}
