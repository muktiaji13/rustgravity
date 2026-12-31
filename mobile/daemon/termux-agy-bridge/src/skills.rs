use crate::cli_parsers::discover_gemini_dirs;
use crate::fs_browse::{canonicalize_scoped_existing_path, is_within_roots};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read};
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;
use tokio::time::{timeout, Duration};

pub const SKILL_TOKEN_BUDGET: usize = 20_000;
const MAX_SKILL_ZIP_BYTES: usize = 10 * 1024 * 1024;
const MAX_SKILL_FILES: usize = 256;
const MAX_SKILL_MD_PREVIEW_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillDto {
    pub name: String,
    pub description: String,
    pub scope: String,
    pub path: String,
    pub estimated_tokens: usize,
    pub excluded: bool,
    pub removable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleDto {
    pub name: String,
    pub scope: String,
    pub path: String,
    pub preview: String,
    pub estimated_tokens: usize,
    pub removable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerDto {
    pub name: String,
    pub transport: String,
    pub target: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub enabled: bool,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDto {
    pub name: String,
    pub description: String,
    pub version: String,
    pub enabled: bool,
    pub source: String,
    pub install_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizationsSnapshot {
    pub rules_tokens: usize,
    pub skills_tokens: usize,
    pub mcp_tokens: usize,
    pub plugins_tokens: usize,
    pub token_budget: usize,
    pub rules: Vec<RuleDto>,
    pub skills: Vec<SkillDto>,
    pub mcp_servers: Vec<McpServerDto>,
    pub plugins: Vec<PluginDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillPreviewResponse {
    pub name: String,
    pub description: String,
    pub scope: String,
    pub path: String,
    pub content: String,
    pub size_bytes: u64,
    pub truncated: bool,
}

pub fn user_skills_dir(gemini_dirs: &[PathBuf]) -> Result<PathBuf, String> {
    let base = gemini_dirs.first().cloned().unwrap_or_else(|| {
        let home =
            std::env::var("HOME").unwrap_or_else(|_| "/data/data/com.termux/files/home".to_string());
        PathBuf::from(home).join(".gemini")
    });
    let dir = base.join("config").join("skills");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating skills dir: {e}"))?;
    Ok(dir)
}

pub fn validate_skill_slug(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("Skill name must be 1..64 characters".to_string());
    }
    if trimmed.starts_with('.')
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err(format!("Unsafe skill name rejected: {trimmed}"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!(
            "Skill name may only contain letters, digits, '-', '_', '.': {trimmed}"
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_plugin_spec(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 160 || trimmed.starts_with('-') {
        return Err("Invalid plugin identifier".to_string());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Plugin identifier cannot contain spaces or control chars".to_string());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | '/' | ':'))
    {
        return Err("Plugin identifier contains disallowed characters".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn parse_frontmatter(raw: &str, fallback_name: &str) -> (String, String) {
    let mut name = fallback_name.to_string();
    let mut desc_lines: Vec<String> = Vec::new();
    let trimmed = raw.trim_start_matches('\u{feff}');
    let mut lines = trimmed.lines();
    if lines.next().map(str::trim) == Some("---") {
        let mut in_desc = false;
        for line in lines {
            let t = line.trim();
            if t == "---" {
                break;
            }
            if let Some(rest) = line.strip_prefix("name:") {
                in_desc = false;
                let cleaned = rest.trim().trim_matches('"').trim_matches('\'').trim();
                if !cleaned.is_empty() {
                    name = cleaned.to_string();
                }
            } else if let Some(rest) = line.strip_prefix("description:") {
                let val = rest.trim();
                if val == "|" || val == ">" || val == "|-" || val == ">-" || val.is_empty() {
                    in_desc = true;
                } else {
                    in_desc = false;
                    desc_lines.push(val.trim_matches('"').trim_matches('\'').to_string());
                }
            } else if in_desc {
                if line.starts_with(' ') || line.starts_with('\t') {
                    let item = t;
                    if !item.is_empty() {
                        desc_lines.push(item.to_string());
                    }
                } else if t.is_empty() {
                    continue;
                } else {
                    in_desc = false;
                }
            }
        }
    }
    let desc = desc_lines.join(" ").trim().to_string();
    if desc.is_empty() {
        let body_line = trimmed
            .split("---")
            .nth(2)
            .unwrap_or(trimmed)
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
            .unwrap_or("Skill instructions")
            .to_string();
        return (name, body_line);
    }
    (name, desc)
}

fn estimate_tokens(byte_len: usize) -> usize {
    (byte_len + 3) / 4
}

/// Only the compact skill manifest (`- name (path): description`) enters system context,
/// matching Desktop `antigravity_sync` so 100+ skills fit inside the 20,000-token budget.
fn estimate_skill_manifest_tokens(name: &str, description: &str, skill_path: &Path) -> usize {
    let manifest_bytes = name.len() + description.len() + skill_path.to_string_lossy().len() + 6;
    estimate_tokens(manifest_bytes).max(1)
}

fn collect_skills_from_dir(
    root: &Path,
    scope: &str,
    removable: bool,
    seen: &mut HashSet<String>,
    out: &mut Vec<SkillDto>,
) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let skill_dir = entry.path();
        if !skill_dir.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        if validate_skill_slug(&folder_name).is_err() {
            continue;
        }
        let skill_md = skill_dir.join("SKILL.md");
        if !skill_md.is_file() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&skill_md) else {
            continue;
        };
        let (parsed_name, description) = parse_frontmatter(&raw, &folder_name);
        let dedup_key = parsed_name.to_ascii_lowercase();
        if !seen.insert(dedup_key) {
            continue;
        }
        let manifest_tokens = estimate_skill_manifest_tokens(&parsed_name, &description, &skill_md);
        out.push(SkillDto {
            name: parsed_name,
            description,
            scope: scope.to_string(),
            path: skill_md.to_string_lossy().to_string(),
            estimated_tokens: manifest_tokens,
            excluded: false,
            removable,
        });
    }
}

fn rule_preview_and_tokens(path: &Path) -> (String, usize) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (String::new(), 0);
    };
    let preview: String = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .take(180)
        .collect();
    (preview, estimate_tokens(raw.len()))
}

fn push_rule_if_new(
    path: &Path,
    display_name: &str,
    scope: &str,
    removable: bool,
    seen_paths: &mut HashSet<PathBuf>,
    rules: &mut Vec<RuleDto>,
) {
    if !path.is_file() {
        return;
    }
    let Ok(canon) = fs::canonicalize(path) else {
        return;
    };
    if !seen_paths.insert(canon.clone()) {
        return;
    }
    let (preview, estimated_tokens) = rule_preview_and_tokens(&canon);
    rules.push(RuleDto {
        name: display_name.to_string(),
        scope: scope.to_string(),
        path: canon.to_string_lossy().to_string(),
        preview,
        estimated_tokens,
        removable,
    });
}

fn collect_rules_from_dir(
    dir: &Path,
    scope: &str,
    removable: bool,
    seen_paths: &mut HashSet<PathBuf>,
    rules: &mut Vec<RuleDto>,
) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            let name = ent.file_name().to_string_lossy().to_string();
            push_rule_if_new(&p, &name, scope, removable, seen_paths, rules);
        }
    }
}

fn collect_rules_from_gemini_and_cwd(gemini_dirs: &[PathBuf], cwd: Option<&Path>) -> Vec<RuleDto> {
    let mut rules = Vec::new();
    let mut seen_paths = HashSet::new();
    if let Some(proj) = cwd {
        for rel in ["AGENTS.md", "GEMINI.md", ".gemini/AGENTS.md", ".agents/AGENTS.md"] {
            push_rule_if_new(&proj.join(rel), rel, "Workspace", false, &mut seen_paths, &mut rules);
        }
        for folder in [".gemini", ".agents", ".agent"] {
            collect_rules_from_dir(
                &proj.join(folder).join("rules"),
                "Workspace",
                false,
                &mut seen_paths,
                &mut rules,
            );
        }
    }
    for dir in gemini_dirs {
        for fname in ["AGENTS.md", "GEMINI.md"] {
            push_rule_if_new(&dir.join(fname), fname, "Global", false, &mut seen_paths, &mut rules);
        }
        collect_rules_from_dir(
            &dir.join("config").join("rules"),
            "Global",
            true,
            &mut seen_paths,
            &mut rules,
        );
    }
    rules
}

fn collect_disabled_mcp_names(gemini_dirs: &[PathBuf]) -> HashSet<String> {
    let mut disabled = HashSet::new();
    for dir in gemini_dirs {
        let cfg = dir.join("config").join("config.json");
        let Ok(raw) = fs::read_to_string(&cfg) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if let Some(arr) = val.get("disabledMcpServers").and_then(Value::as_array) {
            for name in arr.iter().filter_map(Value::as_str) {
                let clean = name.trim().to_ascii_lowercase();
                if !clean.is_empty() {
                    disabled.insert(clean);
                }
            }
        }
    }
    disabled
}

fn collect_mcp_servers_from_json(
    mcp_cfg_path: &Path,
    source: &str,
    disabled_mcp: &HashSet<String>,
    seen: &mut HashSet<String>,
    out: &mut Vec<McpServerDto>,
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
        out.push(McpServerDto {
            name: name.clone(),
            transport,
            target,
            args,
            enabled: !explicit_disabled,
            source: source.to_string(),
        });
    }
}

fn collect_all_mcp_servers(gemini_dirs: &[PathBuf], cwd: Option<&Path>) -> Vec<McpServerDto> {
    let disabled = collect_disabled_mcp_names(gemini_dirs);
    let mut seen = HashSet::new();
    let mut servers = Vec::new();
    if let Some(proj) = cwd {
        for rel in [".mcp.json", ".gemini/mcp.json"] {
            collect_mcp_servers_from_json(&proj.join(rel), "Workspace", &disabled, &mut seen, &mut servers);
        }
    }
    for dir in gemini_dirs {
        for candidate in [
            dir.join("config").join("mcp.json"),
            dir.join("mcp.json"),
            dir.join("antigravity-cli").join("mcp_config.json"),
            dir.join("antigravity").join("mcp_config.json"),
        ] {
            collect_mcp_servers_from_json(&candidate, "Global", &disabled, &mut seen, &mut servers);
        }
    }
    servers.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    servers
}

fn collect_plugins_from_gemini_dirs(gemini_dirs: &[PathBuf]) -> Vec<PluginDto> {
    let mut plugins = Vec::new();
    let mut seen = HashSet::new();
    let mut enabled_map: HashSet<String> = HashSet::new();
    let mut disabled_map: HashSet<String> = HashSet::new();

    for dir in gemini_dirs {
        let cfg = dir.join("config").join("config.json");
        if let Ok(raw) = fs::read_to_string(&cfg) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(obj) = val.get("enabledPlugins").and_then(Value::as_object) {
                    for (k, v) in obj {
                        if v.as_bool() == Some(true) {
                            enabled_map.insert(k.clone());
                        } else if v.as_bool() == Some(false) {
                            disabled_map.insert(k.clone());
                        }
                    }
                }
            }
        }
        let installed = dir.join("plugins").join("installed_plugins.json");
        if let Ok(raw) = fs::read_to_string(&installed) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(obj) = val.get("plugins").and_then(Value::as_object) {
                    for (name, arr) in obj {
                        if !seen.insert(name.clone()) {
                            continue;
                        }
                        let meta = arr.as_array().and_then(|a| a.first());
                        let install_path = meta
                            .and_then(|m| m.get("installPath").and_then(Value::as_str))
                            .unwrap_or_default()
                            .to_string();
                        let version = meta
                            .and_then(|m| m.get("version").and_then(Value::as_str))
                            .unwrap_or_default()
                            .to_string();
                        let enabled = !disabled_map.contains(name)
                            && (enabled_map.is_empty() || enabled_map.contains(name));
                        plugins.push(PluginDto {
                            name: name.clone(),
                            description: format!("Installed plugin ({version})"),
                            version,
                            enabled,
                            source: "plugins".to_string(),
                            install_path,
                        });
                    }
                }
            }
        }
    }
    plugins
}

pub fn scan_customizations(gemini_dirs: &[PathBuf], cwd: Option<&Path>) -> CustomizationsSnapshot {
    let mut skills = Vec::new();
    let mut seen = HashSet::new();

    if let Some(proj) = cwd {
        collect_skills_from_dir(&proj.join(".gemini").join("skills"), "Workspace", false, &mut seen, &mut skills);
        collect_skills_from_dir(&proj.join(".agents").join("skills"), "Workspace", false, &mut seen, &mut skills);
        collect_skills_from_dir(&proj.join(".agent").join("skills"), "Workspace", false, &mut seen, &mut skills);
    }
    for dir in gemini_dirs {
        collect_skills_from_dir(&dir.join("config").join("skills"), "User", true, &mut seen, &mut skills);
        collect_skills_from_dir(&dir.join("antigravity").join("skills"), "Global", false, &mut seen, &mut skills);
        collect_skills_from_dir(
            &dir.join("antigravity-cli").join("builtin").join("skills"),
            "Built-in",
            false,
            &mut seen,
            &mut skills,
        );
    }
    skills.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));

    let rules = collect_rules_from_gemini_and_cwd(gemini_dirs, cwd);
    let mcp_servers = collect_all_mcp_servers(gemini_dirs, cwd);
    let plugins = collect_plugins_from_gemini_dirs(gemini_dirs);

    let rules_tokens: usize = rules.iter().map(|r| r.estimated_tokens).sum();
    let mcp_tokens: usize = mcp_servers.iter().filter(|m| m.enabled).count() * 120;
    let mut budget_used = mcp_tokens;
    let mut skills_tokens = 0usize;
    for sk in &mut skills {
        if budget_used + sk.estimated_tokens <= SKILL_TOKEN_BUDGET {
            budget_used += sk.estimated_tokens;
            skills_tokens += sk.estimated_tokens;
        } else {
            sk.excluded = true;
        }
    }
    let plugins_tokens = plugins.iter().filter(|p| p.enabled).count() * 120;

    CustomizationsSnapshot {
        rules_tokens,
        skills_tokens,
        mcp_tokens,
        plugins_tokens,
        token_budget: SKILL_TOKEN_BUDGET,
        rules,
        skills,
        mcp_servers,
        plugins,
    }
}

pub fn scan_default_customizations(cwd: Option<&Path>) -> CustomizationsSnapshot {
    let dirs = discover_gemini_dirs();
    scan_customizations(&dirs, cwd)
}

pub fn preview_skill(
    gemini_dirs: &[PathBuf],
    cwd: Option<&Path>,
    raw_name: &str,
) -> Result<SkillPreviewResponse, String> {
    let target_name = raw_name.trim().trim_start_matches('/');
    if target_name.is_empty() || target_name.contains('\0') {
        return Err("Skill name cannot be empty".to_string());
    }
    let snap = scan_customizations(gemini_dirs, cwd);
    let skill = snap
        .skills
        .into_iter()
        .find(|s| {
            s.name.eq_ignore_ascii_case(target_name)
                || Path::new(&s.path)
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .is_some_and(|dir_name| dir_name.eq_ignore_ascii_case(target_name))
        })
        .ok_or_else(|| format!("Skill `{target_name}` not found"))?;

    let canon_file = fs::canonicalize(&skill.path)
        .map_err(|e| format!("Failed resolving SKILL.md for `{target_name}`: {e}"))?;
    if !canon_file.is_file() {
        return Err("SKILL.md is not a regular file".to_string());
    }
    let meta = fs::metadata(&canon_file)
        .map_err(|e| format!("Failed reading metadata: {e}"))?;
    let mut raw = Vec::with_capacity(MAX_SKILL_MD_PREVIEW_BYTES.min(meta.len() as usize));
    let mut f = fs::File::open(&canon_file)
        .map_err(|e| format!("Failed opening SKILL.md: {e}"))?;
    f.by_ref()
        .take(MAX_SKILL_MD_PREVIEW_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| format!("Failed reading SKILL.md: {e}"))?;
    let truncated = raw.len() > MAX_SKILL_MD_PREVIEW_BYTES;
    if truncated {
        raw.truncate(MAX_SKILL_MD_PREVIEW_BYTES);
    }
    let content = String::from_utf8_lossy(&raw).to_string();
    Ok(SkillPreviewResponse {
        name: skill.name,
        description: skill.description,
        scope: skill.scope,
        path: canon_file.to_string_lossy().to_string(),
        content,
        size_bytes: meta.len(),
        truncated,
    })
}

fn ensure_safe_rel_components(rel: &str) -> Result<PathBuf, String> {
    if rel.contains('\\') || rel.contains('\0') {
        return Err(format!("Unsafe archive entry path: {rel}"));
    }
    let p = Path::new(rel);
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Path traversal rejected in archive: {rel}"));
            }
        }
    }
    Ok(clean)
}

pub fn import_skill_bytes(
    user_skills_dir: &Path,
    filename: &str,
    bytes: &[u8],
    overwrite: bool,
) -> Result<SkillDto, String> {
    if bytes.is_empty() {
        return Err("Uploaded skill file is empty".to_string());
    }
    fs::create_dir_all(user_skills_dir)
        .map_err(|e| format!("Failed preparing user skills directory: {e}"))?;
    let canon_root = fs::canonicalize(user_skills_dir)
        .map_err(|e| format!("Failed resolving user skills directory: {e}"))?;

    let lower = filename.trim().to_ascii_lowercase();
    if lower.ends_with(".md") || lower.ends_with(".markdown") {
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("Markdown skill exceeds 2 MiB limit".to_string());
        }
        let text = String::from_utf8(bytes.to_vec())
            .map_err(|_| "SKILL.md must be valid UTF-8".to_string())?;
        let stem = Path::new(filename.trim())
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom-skill");
        let fallback = if stem.eq_ignore_ascii_case("skill") {
            "custom-skill"
        } else {
            stem
        };
        let (parsed_name, description) = parse_frontmatter(&text, fallback);
        let slug = validate_skill_slug(&parsed_name)
            .or_else(|_| validate_skill_slug(fallback))?;
        return install_single_md_skill(&canon_root, &slug, &parsed_name, &description, &text, overwrite);
    }

    if !lower.ends_with(".zip") {
        return Err("Only `.zip` archives or `.md` (`SKILL.md`) files are supported".to_string());
    }
    if bytes.len() > MAX_SKILL_ZIP_BYTES {
        return Err("Skill zip exceeds 10 MiB compressed limit".to_string());
    }

    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| format!("Invalid zip archive: {e}"))?;
    if archive.len() == 0 || archive.len() > MAX_SKILL_FILES {
        return Err(format!(
            "Zip must contain 1..={MAX_SKILL_FILES} entries (found {})",
            archive.len()
        ));
    }

    let mut clean_entries: Vec<(usize, PathBuf, bool)> = Vec::with_capacity(archive.len());
    let mut declared_total: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("Corrupt zip entry #{i}: {e}"))?;
        let is_sym_mode = entry
            .unix_mode()
            .is_some_and(|mode| (mode & 0o170000) == 0o120000);
        if entry.is_symlink() || is_sym_mode {
            return Err(format!("Symlinks are forbidden in skill zips ({})", entry.name()));
        }
        let clean_rel = ensure_safe_rel_components(entry.name())?;
        if clean_rel.as_os_str().is_empty() {
            continue;
        }
        if !entry.is_dir() {
            declared_total = declared_total.saturating_add(entry.size());
            if declared_total > MAX_SKILL_ZIP_BYTES as u64 {
                return Err("Uncompressed zip content exceeds 10 MiB limit".to_string());
            }
        }
        clean_entries.push((i, clean_rel, entry.is_dir()));
    }

    // Check whether all files live under a single wrapper folder (e.g. `my-skill/SKILL.md`).
    let first_top = clean_entries
        .iter()
        .filter(|(_, p, is_d)| !*is_d || p.components().count() > 1)
        .filter_map(|(_, p, _)| p.components().next())
        .next()
        .map(|c| c.as_os_str().to_os_string());
    let all_share_top = first_top.as_ref().is_some_and(|top| {
        clean_entries
            .iter()
            .all(|(_, p, _)| p.components().next().is_some_and(|c| c.as_os_str() == top))
    });
    let has_root_skill_md = clean_entries
        .iter()
        .any(|(_, p, is_d)| !*is_d && p == Path::new("SKILL.md"));
    let strip_top = all_share_top && !has_root_skill_md;

    let mut normalized_entries: Vec<(usize, PathBuf, bool)> = Vec::new();
    for (idx, p, is_d) in clean_entries {
        let rel = if strip_top {
            let mut comps = p.components();
            comps.next();
            comps.as_path().to_path_buf()
        } else {
            p
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        normalized_entries.push((idx, rel, is_d));
    }

    let skill_md_idx = normalized_entries
        .iter()
        .find(|(_, p, is_d)| !*is_d && p == Path::new("SKILL.md"))
        .map(|(i, _, _)| *i)
        .ok_or_else(|| "Zip archive must contain SKILL.md at root or inside top folder".to_string())?;

    let mut skill_md_raw = Vec::new();
    {
        let entry = archive
            .by_index(skill_md_idx)
            .map_err(|e| format!("Failed reading SKILL.md: {e}"))?;
        entry
            .take(MAX_SKILL_MD_PREVIEW_BYTES as u64)
            .read_to_end(&mut skill_md_raw)
            .map_err(|e| format!("Failed reading SKILL.md: {e}"))?;
    }
    let skill_md_text = String::from_utf8(skill_md_raw)
        .map_err(|_| "SKILL.md inside zip must be UTF-8".to_string())?;

    let top_fallback = first_top
        .as_ref()
        .and_then(|s| s.to_str())
        .or_else(|| Path::new(filename).file_stem().and_then(|s| s.to_str()))
        .unwrap_or("imported-skill");
    let (parsed_name, description) = parse_frontmatter(&skill_md_text, top_fallback);
    let slug = validate_skill_slug(&parsed_name)
        .or_else(|_| validate_skill_slug(top_fallback))?;

    let final_dir = canon_root.join(&slug);
    if final_dir.exists() && !overwrite {
        return Err(format!("Skill `{slug}` already exists"));
    }

    let staging_dir = canon_root.join(format!(".tmp-import-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&staging_dir)
        .map_err(|e| format!("Failed creating staging dir: {e}"))?;

    let mut actual_total: usize = 0;
    let extract_res: Result<(), String> = (|| {
        for (idx, rel, is_d) in &normalized_entries {
            let dest = staging_dir.join(rel);
            if *is_d {
                fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
                continue;
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let entry = archive.by_index(*idx).map_err(|e| e.to_string())?;
            let remaining = MAX_SKILL_ZIP_BYTES.saturating_sub(actual_total) as u64;
            let mut buf = Vec::new();
            entry
                .take(remaining + 1)
                .read_to_end(&mut buf)
                .map_err(|e| e.to_string())?;
            actual_total = actual_total.saturating_add(buf.len());
            if actual_total > MAX_SKILL_ZIP_BYTES {
                return Err("Actual extracted bytes exceed 10 MiB limit".to_string());
            }
            fs::write(&dest, &buf).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();

    if let Err(err) = extract_res {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(err);
    }

    if final_dir.exists() {
        fs::remove_dir_all(&final_dir)
            .map_err(|e| format!("Failed replacing existing skill `{slug}`: {e}"))?;
    }
    fs::rename(&staging_dir, &final_dir).map_err(|e| {
        let _ = fs::remove_dir_all(&staging_dir);
        format!("Failed activating skill `{slug}`: {e}")
    })?;

    let skill_md_path = final_dir.join("SKILL.md");
    let manifest_tokens = estimate_skill_manifest_tokens(&parsed_name, &description, &skill_md_path);
    Ok(SkillDto {
        name: parsed_name,
        description,
        scope: "User".to_string(),
        path: skill_md_path.to_string_lossy().to_string(),
        estimated_tokens: manifest_tokens,
        excluded: false,
        removable: true,
    })
}

fn install_single_md_skill(
    canon_root: &Path,
    slug: &str,
    parsed_name: &str,
    description: &str,
    text: &str,
    overwrite: bool,
) -> Result<SkillDto, String> {
    let target_dir = canon_root.join(slug);
    if target_dir.exists() && !overwrite {
        return Err(format!("Skill `{slug}` already exists"));
    }
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed creating skill dir `{slug}`: {e}"))?;
    let canon_target = fs::canonicalize(&target_dir)
        .map_err(|e| format!("Failed resolving skill dir: {e}"))?;
    if !canon_target.starts_with(canon_root) {
        return Err("Skill directory escapes skills root".to_string());
    }
    let skill_md = canon_target.join("SKILL.md");
    fs::write(&skill_md, text).map_err(|e| format!("Failed writing SKILL.md: {e}"))?;
    let manifest_tokens = estimate_skill_manifest_tokens(parsed_name, description, &skill_md);
    Ok(SkillDto {
        name: parsed_name.to_string(),
        description: description.to_string(),
        scope: "User".to_string(),
        path: skill_md.to_string_lossy().to_string(),
        estimated_tokens: manifest_tokens,
        excluded: false,
        removable: true,
    })
}

fn copy_dir_safe(
    src: &Path,
    dst: &Path,
    depth: usize,
    total_files: &mut usize,
    total_bytes: &mut usize,
) -> Result<(), String> {
    if depth > 6 {
        return Err("Skill directory nesting exceeds limit".to_string());
    }
    fs::create_dir_all(dst).map_err(|e| format!("Failed creating directory: {e}"))?;
    for entry in fs::read_dir(src).map_err(|e| format!("Failed reading directory: {e}"))? {
        let ent = entry.map_err(|e| e.to_string())?;
        let sp = ent.path();
        let meta = fs::symlink_metadata(&sp).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = ent.file_name();
        if name == ".git" {
            continue;
        }
        let dp = dst.join(name);
        if meta.is_dir() {
            copy_dir_safe(&sp, &dp, depth + 1, total_files, total_bytes)?;
        } else if meta.is_file() {
            *total_files += 1;
            if *total_files > MAX_SKILL_FILES {
                return Err("Skill folder exceeds 256 files limit".to_string());
            }
            let fsize = meta.len() as usize;
            *total_bytes = total_bytes.saturating_add(fsize);
            if *total_bytes > MAX_SKILL_ZIP_BYTES {
                return Err("Skill folder exceeds 10 MiB limit".to_string());
            }
            fs::copy(&sp, &dp).map_err(|e| format!("Failed copying skill file: {e}"))?;
        }
    }
    Ok(())
}

pub fn install_skill_from_path(
    user_skills_dir: &Path,
    raw_path: &str,
    allowed_roots: &[PathBuf],
    overwrite: bool,
) -> Result<SkillDto, String> {
    let canon_src = canonicalize_scoped_existing_path(raw_path, allowed_roots)
        .map_err(|e| e.message)?;

    if canon_src.is_file() {
        let fname = canon_src
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("skill.zip")
            .to_string();
        let bytes = fs::read(&canon_src)
            .map_err(|e| format!("Failed reading skill file: {e}"))?;
        return import_skill_bytes(user_skills_dir, &fname, &bytes, overwrite);
    }

    if !canon_src.is_dir() {
        return Err("Source path must be a skill directory, .zip, or SKILL.md".to_string());
    }
    let skill_md = canon_src.join("SKILL.md");
    if !skill_md.is_file() {
        return Err("Selected directory does not contain SKILL.md".to_string());
    }
    let text = fs::read_to_string(&skill_md)
        .map_err(|e| format!("Failed reading SKILL.md: {e}"))?;
    let dir_name = canon_src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("imported-skill");
    let (parsed_name, description) = parse_frontmatter(&text, dir_name);
    let slug = validate_skill_slug(&parsed_name).or_else(|_| validate_skill_slug(dir_name))?;

    fs::create_dir_all(user_skills_dir)
        .map_err(|e| format!("Failed preparing user skills directory: {e}"))?;
    let canon_root = fs::canonicalize(user_skills_dir)
        .map_err(|e| format!("Failed resolving user skills directory: {e}"))?;
    let final_dir = canon_root.join(&slug);
    if final_dir.exists() && !overwrite {
        return Err(format!("Skill `{slug}` already exists"));
    }

    let staging = canon_root.join(format!(".tmp-dir-{}", uuid::Uuid::new_v4()));
    let mut files = 0usize;
    let mut bytes = 0usize;
    if let Err(err) = copy_dir_safe(&canon_src, &staging, 0, &mut files, &mut bytes) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }
    if final_dir.exists() {
        fs::remove_dir_all(&final_dir)
            .map_err(|e| format!("Failed replacing existing skill: {e}"))?;
    }
    fs::rename(&staging, &final_dir).map_err(|e| {
        let _ = fs::remove_dir_all(&staging);
        format!("Failed activating skill `{slug}`: {e}")
    })?;
    let dest_md = final_dir.join("SKILL.md");
    let manifest_tokens = estimate_skill_manifest_tokens(&parsed_name, &description, &dest_md);
    Ok(SkillDto {
        name: parsed_name,
        description,
        scope: "User".to_string(),
        path: dest_md.to_string_lossy().to_string(),
        estimated_tokens: manifest_tokens,
        excluded: false,
        removable: true,
    })
}

pub fn remove_user_skill(user_skills_dir: &Path, raw_name: &str) -> Result<(), String> {
    let target_name = raw_name.trim().trim_start_matches('/');
    let slug = validate_skill_slug(target_name)?;
    let canon_root = fs::canonicalize(user_skills_dir)
        .map_err(|_| "User skills directory does not exist".to_string())?;
    let candidate = canon_root.join(&slug);
    let canon_target = fs::canonicalize(&candidate)
        .map_err(|_| format!("User skill `{slug}` not found"))?;
    if !is_within_roots(&canon_target, &[canon_root.clone()]) || canon_target == canon_root {
        return Err("Refusing to remove path outside user skills root".to_string());
    }
    fs::remove_dir_all(&canon_target)
        .map_err(|e| format!("Failed removing skill `{slug}`: {e}"))
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let oct = v4.octets();
            let is_cgnat = oct[0] == 100 && (64..=127).contains(&oct[1]);
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || is_cgnat)
        }
        IpAddr::V6(v6) => {
            let is_ula = (v6.segments()[0] & 0xfe00) == 0xfc00;
            let is_link_local = (v6.segments()[0] & 0xffc0) == 0xfe80;
            !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() || is_ula || is_link_local)
        }
    }
}

/// Validate HTTPS skill URL statically against SSRF targets (`localhost`, private IPs, credentials).
pub fn validate_skill_https_url(raw_url: &str) -> Result<(String, String, u16), String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Invalid URL".to_string());
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err("Only https:// skill URLs are allowed".to_string());
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err("Invalid URL host".to_string());
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let end = bracketed
            .find(']')
            .ok_or_else(|| "Malformed IPv6 host".to_string())?;
        let h = &bracketed[..end];
        let tail = &bracketed[end + 1..];
        let port = if let Some(pstr) = tail.strip_prefix(':') {
            pstr.parse::<u16>().map_err(|_| "Invalid port".to_string())?
        } else {
            443
        };
        (h.to_ascii_lowercase(), port)
    } else if let Some((h, pstr)) = authority.split_once(':') {
        let port = pstr.parse::<u16>().map_err(|_| "Invalid port".to_string())?;
        (h.to_ascii_lowercase(), port)
    } else {
        (authority.to_ascii_lowercase(), 443)
    };

    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Err("Local/internal URL hosts are blocked".to_string());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err("Private or loopback IP targets are blocked".to_string());
        }
    }
    Ok((trimmed.to_string(), host, port))
}

async fn resolve_public_host(host: &str, port: u16) -> Result<(), String> {
    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| format!("Failed resolving host `{host}`: {e}"))?;
    let mut found = false;
    for addr in addrs {
        found = true;
        if !is_public_ip(addr.ip()) {
            return Err("URL resolves to private or loopback IP address".to_string());
        }
    }
    if !found {
        return Err("URL host resolved to no addresses".to_string());
    }
    Ok(())
}

pub async fn install_skill_from_url(
    user_skills_dir: &Path,
    raw_url: &str,
    overwrite: bool,
) -> Result<SkillDto, String> {
    let (clean_url, host, port) = validate_skill_https_url(raw_url)?;
    resolve_public_host(&host, port).await?;

    struct TempDirGuard(PathBuf);
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let tmp_root = std::env::temp_dir().join(format!("rg-skill-dl-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp_root).map_err(|e| format!("Failed creating tempdir: {e}"))?;
    let tmp = TempDirGuard(tmp_root);
    let lower = clean_url.to_ascii_lowercase();

    // Support direct .md / raw SKILL.md / .zip downloads, or GitHub repository/tree URLs.
    if lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".zip") {
        let fname = clean_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("skill.zip");
        let dest = tmp.0.join(fname);
        let mut cmd = Command::new("curl");
        cmd.args([
            "-fsSL",
            "--proto",
            "=https",
            "--max-filesize",
            "10485760",
            "--max-time",
            "30",
            "-o",
        ])
        .arg(&dest)
        .arg(&clean_url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        let out = timeout(Duration::from_secs(35), cmd.output())
            .await
            .map_err(|_| "Timed out downloading skill".to_string())?
            .map_err(|e| format!("Failed invoking curl: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("Failed downloading skill: {}", err.trim()));
        }
        let bytes = fs::read(&dest).map_err(|e| format!("Failed reading download: {e}"))?;
        return import_skill_bytes(user_skills_dir, fname, &bytes, overwrite);
    }

    // Parse optional GitHub `/tree/<branch>/<subdir>` URL.
    let (repo_url, subpath): (String, Option<String>) = if clean_url.starts_with("https://github.com/") {
        if let Some((base, rest)) = clean_url.split_once("/tree/") {
            let mut parts = rest.splitn(2, '/');
            let _branch = parts.next();
            let sub = parts.next().map(|s| s.trim_matches('/').to_string()).filter(|s| !s.is_empty());
            (base.trim_end_matches('/').to_string(), sub)
        } else {
            (clean_url.trim_end_matches('/').to_string(), None)
        }
    } else {
        (clean_url.clone(), None)
    };

    let clone_dir = tmp.0.join("repo");
    let mut cmd = Command::new("git");
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "core.symlinks=false",
            "-c",
            "protocol.allow=user",
            "-c",
            "protocol.https.allow=always",
            "clone",
            "--depth",
            "1",
            "--",
        ])
        .arg(&repo_url)
        .arg(&clone_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = timeout(Duration::from_secs(45), cmd.output())
        .await
        .map_err(|_| "Timed out cloning skill repository".to_string())?
        .map_err(|e| format!("Failed invoking git: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Failed cloning skill repo: {}", err.trim()));
    }

    let skill_src = if let Some(sub) = subpath {
        let joined = clone_dir.join(ensure_safe_rel_components(&sub)?);
        let canon_repo = fs::canonicalize(&clone_dir).map_err(|e| e.to_string())?;
        let canon_sub = fs::canonicalize(&joined).map_err(|e| format!("Subpath missing: {e}"))?;
        if !canon_sub.starts_with(&canon_repo) {
            return Err("Subpath escapes cloned repo".to_string());
        }
        canon_sub
    } else {
        clone_dir.clone()
    };

    install_skill_from_path(user_skills_dir, &skill_src.to_string_lossy(), &[tmp.0.clone()], overwrite)
}

pub fn user_rules_dir(gemini_dirs: &[PathBuf]) -> Result<PathBuf, String> {
    let base = gemini_dirs.first().cloned().unwrap_or_else(|| {
        let home =
            std::env::var("HOME").unwrap_or_else(|_| "/data/data/com.termux/files/home".to_string());
        PathBuf::from(home).join(".gemini")
    });
    let dir = base.join("config").join("rules");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating rules dir: {e}"))?;
    Ok(dir)
}

pub fn save_user_rule(rules_dir: &Path, raw_name: &str, content: &str) -> Result<RuleDto, String> {
    let stripped = raw_name.trim().trim_end_matches(".md").trim_end_matches(".MD");
    let slug = validate_skill_slug(stripped)?;
    let clean_body = content.trim();
    if clean_body.is_empty() {
        return Err("Rule content cannot be empty".to_string());
    }
    if clean_body.len() > MAX_SKILL_MD_PREVIEW_BYTES {
        return Err("Rule content exceeds 256 KiB limit".to_string());
    }
    fs::create_dir_all(rules_dir).map_err(|e| format!("Failed preparing rules dir: {e}"))?;
    let canon_root = fs::canonicalize(rules_dir)
        .map_err(|e| format!("Failed resolving rules dir: {e}"))?;
    let file_name = format!("{slug}.md");
    let dest = canon_root.join(&file_name);
    let tmp = canon_root.join(format!(".tmp-rule-{}", uuid::Uuid::new_v4()));
    fs::write(&tmp, format!("{clean_body}\n").as_bytes())
        .map_err(|e| format!("Failed writing rule file: {e}"))?;
    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed saving rule `{file_name}`: {e}")
    })?;
    let (preview, estimated_tokens) = rule_preview_and_tokens(&dest);
    Ok(RuleDto {
        name: file_name,
        scope: "Global".to_string(),
        path: dest.to_string_lossy().to_string(),
        preview,
        estimated_tokens,
        removable: true,
    })
}

pub fn remove_user_rule(rules_dir: &Path, raw_name: &str) -> Result<(), String> {
    let trimmed = raw_name.trim().trim_end_matches(".md").trim_end_matches(".MD");
    let slug = validate_skill_slug(trimmed)?;
    let canon_root = fs::canonicalize(rules_dir)
        .map_err(|_| "User rules directory does not exist".to_string())?;
    let target = canon_root.join(format!("{slug}.md"));
    let canon_target = fs::canonicalize(&target)
        .map_err(|_| format!("Rule `{slug}.md` not found"))?;
    if !is_within_roots(&canon_target, &[canon_root.clone()]) || canon_target == canon_root {
        return Err("Refusing to remove outside ~/.gemini/config/rules".to_string());
    }
    fs::remove_file(&canon_target).map_err(|e| format!("Failed removing rule: {e}"))
}

pub fn preview_rule(
    gemini_dirs: &[PathBuf],
    cwd: Option<&Path>,
    raw_name_or_path: &str,
) -> Result<SkillPreviewResponse, String> {
    let target = raw_name_or_path.trim();
    if target.is_empty() || target.contains('\0') {
        return Err("Rule identifier cannot be empty".to_string());
    }
    let rules = collect_rules_from_gemini_and_cwd(gemini_dirs, cwd);
    let rule = rules
        .into_iter()
        .find(|r| r.path == target || r.name.eq_ignore_ascii_case(target))
        .ok_or_else(|| format!("Rule `{target}` not found"))?;
    let canon = fs::canonicalize(&rule.path)
        .map_err(|e| format!("Failed resolving rule `{target}`: {e}"))?;
    let meta = fs::metadata(&canon).map_err(|e| format!("Failed reading metadata: {e}"))?;
    let mut raw = Vec::with_capacity(MAX_SKILL_MD_PREVIEW_BYTES.min(meta.len() as usize));
    fs::File::open(&canon)
        .map_err(|e| format!("Failed opening rule: {e}"))?
        .take(MAX_SKILL_MD_PREVIEW_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| format!("Failed reading rule: {e}"))?;
    let truncated = raw.len() > MAX_SKILL_MD_PREVIEW_BYTES;
    if truncated {
        raw.truncate(MAX_SKILL_MD_PREVIEW_BYTES);
    }
    Ok(SkillPreviewResponse {
        name: rule.name,
        description: if rule.preview.is_empty() { "Antigravity Rule".into() } else { rule.preview },
        scope: rule.scope,
        path: canon.to_string_lossy().to_string(),
        content: String::from_utf8_lossy(&raw).to_string(),
        size_bytes: meta.len(),
        truncated,
    })
}

fn validate_mcp_name(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty()
        || clean.len() > 80
        || clean.starts_with('-')
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!("Invalid MCP server name: {raw}"));
    }
    Ok(clean.to_string())
}

pub fn build_mcp_cli_args(
    op: &str,
    name: &str,
    transport: Option<&str>,
    target: Option<&str>,
    args: &[String],
) -> Result<Vec<String>, String> {
    let clean_name = validate_mcp_name(name)?;
    match op {
        "remove" | "enable" | "disable" => Ok(vec!["mcp".into(), op.into(), "--".into(), clean_name]),
        "add" => {
            let cmd_or_url = target
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "MCP command or URL cannot be empty".to_string())?;
            if cmd_or_url.starts_with('-')
                || cmd_or_url
                    .chars()
                    .any(|c| c.is_control() || matches!(c, ';' | '&' | '|' | '`'))
            {
                return Err("Unsafe MCP command or URL rejected".to_string());
            }
            let mode = transport.unwrap_or("http").trim().to_ascii_lowercase();
            let mut out = vec!["mcp".into(), "add".into(), "--type".into()];
            if mode == "http" {
                if !cmd_or_url.starts_with("http://") && !cmd_or_url.starts_with("https://") {
                    return Err("HTTP MCP URL must start with https:// or http://".to_string());
                }
                out.push("http".into());
            } else if mode == "stdio" {
                out.push("stdio".into());
            } else {
                return Err(format!("Unsupported MCP transport: {mode}"));
            }
            out.push("--".into());
            out.push(clean_name);
            out.push(cmd_or_url.to_string());
            for a in args {
                let ca = a.trim();
                if !ca.is_empty() && !ca.chars().any(|c| c.is_control() || matches!(c, ';' | '&' | '|' | '`')) {
                    out.push(ca.to_string());
                }
            }
            Ok(out)
        }
        other => Err(format!("Unsupported MCP action: {other}")),
    }
}

pub async fn run_agy_mcp_command(
    agy_bin: &Path,
    op: &str,
    name: &str,
    transport: Option<&str>,
    target: Option<&str>,
    args: &[String],
) -> Result<String, String> {
    let cli_args = build_mcp_cli_args(op, name, transport, target, args)?;
    let mut cmd = Command::new(agy_bin);
    cmd.args(&cli_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = timeout(Duration::from_secs(25), cmd.output())
        .await
        .map_err(|_| format!("Timed out running agy mcp {op}"))?
        .map_err(|e| format!("Failed spawning agy mcp: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(if stderr.trim().is_empty() { stdout } else { stderr })
    }
}

pub async fn run_agy_plugin_command(
    agy_bin: &Path,
    subcommand: &str,
    target: &str,
) -> Result<String, String> {
    let valid_target = validate_plugin_spec(target)?;
    let mut cmd = Command::new(agy_bin);
    cmd.arg("plugin")
        .arg(subcommand)
        .arg("--")
        .arg(&valid_target)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = timeout(Duration::from_secs(30), cmd.output())
        .await
        .map_err(|_| format!("Timed out running agy plugin {subcommand}"))?
        .map_err(|e| format!("Failed spawning agy plugin: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(if stderr.trim().is_empty() { stdout } else { stderr })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn test_scan_import_zip_slip_symlink_and_remove_guards() {
        let tmp = TempDir::new().unwrap();
        let gemini = tmp.path().join(".gemini");
        let user_skills = gemini.join("config").join("skills");
        fs::create_dir_all(&user_skills).unwrap();

        // 1. Safe zip import succeeds
        let mut zip_buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut zip_buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("cool-skill/SKILL.md", opts).unwrap();
            zw.write_all(b"---\nname: cool-skill\ndescription: Helps test skills\n---\n# Body")
                .unwrap();
            zw.finish().unwrap();
        }
        let imported = import_skill_bytes(&user_skills, "cool-skill.zip", zip_buf.get_ref(), false).unwrap();
        assert_eq!(imported.name, "cool-skill");
        assert!(user_skills.join("cool-skill/SKILL.md").is_file());

        // 2. Scan finds user skill and previews it
        let snap = scan_customizations(&[gemini.clone()], None);
        assert_eq!(snap.skills.len(), 1);
        let prev = preview_skill(&[gemini.clone()], None, "cool-skill").unwrap();
        assert!(prev.content.contains("# Body"));

        // 3. Zip-Slip attack is rejected
        let mut evil_buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut evil_buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../../escape/SKILL.md", opts).unwrap();
            zw.write_all(b"pwned").unwrap();
            zw.finish().unwrap();
        }
        assert!(import_skill_bytes(&user_skills, "evil.zip", evil_buf.get_ref(), false).is_err());

        // 4. Symlink entry in zip is rejected
        {
            let mut sym_buf = Cursor::new(Vec::new());
            {
                let mut zw = zip::ZipWriter::new(&mut sym_buf);
                let opts = zip::write::SimpleFileOptions::default();
                zw.add_symlink("sym-skill/SKILL.md", "/etc/passwd", opts).unwrap();
                zw.finish().unwrap();
            }
            assert!(import_skill_bytes(&user_skills, "sym.zip", sym_buf.get_ref(), false).is_err());
        }

        // 5. Remove works only on safe user skills
        remove_user_skill(&user_skills, "cool-skill").unwrap();
        assert!(!user_skills.join("cool-skill").exists());
        assert!(remove_user_skill(&user_skills, "../etc").is_err());
    }

    #[test]
    fn test_validate_skill_https_url_blocks_ssrf_and_schemes() {
        assert!(validate_skill_https_url("https://github.com/muktiaji13/rustgravity").is_ok());
        assert!(validate_skill_https_url("http://github.com/x/y").is_err());
        assert!(validate_skill_https_url("file:///etc/passwd").is_err());
        assert!(validate_skill_https_url("https://127.0.0.1/skill.zip").is_err());
        assert!(validate_skill_https_url("https://169.254.169.254/latest").is_err());
        assert!(validate_skill_https_url("https://localhost/skill.md").is_err());
        assert!(validate_skill_https_url("https://10.0.0.5/skill.zip").is_err());
        assert!(validate_skill_https_url("https://user@github.com/a/b").is_err());
    }

    #[test]
    fn test_manifest_token_budget_fits_over_100_skills_despite_large_bodies() {
        let tmp = TempDir::new().unwrap();
        let gemini = tmp.path().join(".gemini");
        let user_skills = gemini.join("config").join("skills");
        fs::create_dir_all(&user_skills).unwrap();

        let big_body = "Detailed procedural instructions line.\n".repeat(120); // ~4.4 KB per skill
        for idx in 0..120usize {
            let sd = user_skills.join(format!("skill-{idx:03}"));
            fs::create_dir_all(&sd).unwrap();
            fs::write(
                sd.join("SKILL.md"),
                format!("---\nname: skill-{idx:03}\ndescription: Concise manifest summary #{idx}.\n---\n{big_body}"),
            )
            .unwrap();
        }

        let snap = scan_customizations(&[gemini], None);
        assert_eq!(snap.skills.len(), 120);
        assert_eq!(
            snap.skills.iter().filter(|s| s.excluded).count(),
            0,
            "all 120 skills with large bodies must fit within 20K manifest budget (used={})",
            snap.skills_tokens
        );
        assert!(snap.skills_tokens < 12_000, "unexpectedly high manifest tokens: {}", snap.skills_tokens);
    }

    #[test]
    fn test_rules_crud_and_mcp_config_scanning_and_guards() {
        let tmp = TempDir::new().unwrap();
        let gemini = tmp.path().join(".gemini");
        let rules_dir = gemini.join("config").join("rules");
        let cfg_dir = gemini.join("config");
        fs::create_dir_all(&rules_dir).unwrap();

        let saved = save_user_rule(&rules_dir, "indonesian-style", "# Style\nJawab ringkas dan jelas.").unwrap();
        assert_eq!(saved.name, "indonesian-style.md");
        assert!(saved.removable);

        fs::write(
            cfg_dir.join("mcp.json"),
            r#"{"mcpServers":{"context7":{"url":"https://mcp.context7.com/mcp"},"local-fs":{"command":"npx","args":["-y","@modelcontextprotocol/server-filesystem","/tmp"]}}}"#,
        )
        .unwrap();
        fs::write(cfg_dir.join("config.json"), r#"{"disabledMcpServers":["local-fs"]}"#).unwrap();

        let snap = scan_customizations(&[gemini.clone()], None);
        assert_eq!(snap.rules.len(), 1);
        assert_eq!(snap.mcp_servers.len(), 2);
        let c7 = snap.mcp_servers.iter().find(|m| m.name == "context7").unwrap();
        assert!(c7.enabled);
        assert_eq!(c7.transport, "http");
        let lfs = snap.mcp_servers.iter().find(|m| m.name == "local-fs").unwrap();
        assert!(!lfs.enabled);
        assert_eq!(snap.mcp_tokens, 120);

        let prev = preview_rule(&[gemini.clone()], None, "indonesian-style.md").unwrap();
        assert!(prev.content.contains("Jawab ringkas"));

        remove_user_rule(&rules_dir, "indonesian-style.md").unwrap();
        assert!(!rules_dir.join("indonesian-style.md").exists());
        assert!(save_user_rule(&rules_dir, "../escape", "bad").is_err());

        assert!(build_mcp_cli_args("add", "ctx", Some("http"), Some("https://mcp.context7.com/mcp"), &[]).is_ok());
        assert!(build_mcp_cli_args("add", "--flag", Some("http"), Some("https://example.com"), &[]).is_err());
        assert!(build_mcp_cli_args("add", "evil", Some("stdio"), Some("npx; rm -rf /"), &[]).is_err());
    }
}
