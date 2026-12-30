use crate::agy_cli::configure_no_window;
use crate::models::{FilePreviewContent, GitDiffSummary, GitFileChange};
use ignore::WalkBuilder;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::process::Command;

const MAX_WORKSPACE_FILES_HARD_CAP: usize = 2000;
const MAX_DIFF_BYTES: usize = 128 * 1024;
const MAX_FILE_PREVIEW_BYTES: usize = 256 * 1024;
const WORKSPACE_CACHE_TTL: Duration = Duration::from_secs(15);

fn workspace_files_cache() -> &'static Mutex<HashMap<PathBuf, (Instant, Vec<String>)>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (Instant, Vec<String>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn scan_workspace_files_uncached(root: &Path) -> Vec<String> {
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .follow_links(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();

    let mut out = Vec::new();
    for result in walker {
        let Ok(entry) = result else {
            continue;
        };
        let Some(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        let normalized = rel.to_string_lossy().replace('\\', "/");
        if normalized.is_empty() {
            continue;
        }
        out.push(normalized);
        if out.len() >= MAX_WORKSPACE_FILES_HARD_CAP {
            break;
        }
    }
    out.sort();
    out
}

pub fn list_workspace_files(
    root: &Path,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<String>, String> {
    if !root.is_dir() {
        return Err(format!("Workspace directory does not exist: {}", root.display()));
    }
    let effective_limit = limit.clamp(1, MAX_WORKSPACE_FILES_HARD_CAP);
    let needle = query.map(|q| q.trim().to_ascii_lowercase()).filter(|q| !q.is_empty());

    let cached_all = {
        let guard = workspace_files_cache().lock().ok();
        guard.and_then(|map| {
            map.get(root)
                .filter(|(ts, _)| ts.elapsed() < WORKSPACE_CACHE_TTL)
                .map(|(_, files)| files.clone())
        })
    };

    let all_files = match cached_all {
        Some(list) => list,
        None => {
            let scanned = scan_workspace_files_uncached(root);
            if let Ok(mut map) = workspace_files_cache().lock() {
                map.insert(root.to_path_buf(), (Instant::now(), scanned.clone()));
            }
            scanned
        }
    };

    let mut out = Vec::with_capacity(effective_limit.min(all_files.len()));
    for path in all_files {
        if let Some(ref q) = needle {
            if !path.to_ascii_lowercase().contains(q) {
                continue;
            }
        }
        out.push(path);
        if out.len() >= effective_limit {
            break;
        }
    }
    Ok(out)
}

async fn run_git(root: &Path, args: &[&str]) -> Result<(bool, String), String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(root).kill_on_drop(true);
    configure_no_window(&mut cmd);
    let output = tokio::time::timeout(Duration::from_secs(8), cmd.output())
        .await
        .map_err(|_| "git command timed out".to_string())?
        .map_err(|e| format!("Failed running git: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    Ok((output.status.success(), text))
}

pub async fn inspect_git_changes(
    root: &Path,
    file_filter: Option<&str>,
) -> Result<GitDiffSummary, String> {
    if !root.is_dir() {
        return Err(format!("Project directory does not exist: {}", root.display()));
    }
    let (ok, status_out) = run_git(root, &["status", "--porcelain"]).await?;
    if !ok {
        return Ok(GitDiffSummary {
            files: Vec::new(),
            diff_text: String::new(),
            is_git_repo: false,
        });
    }

    let mut files = Vec::new();
    for line in status_out.lines() {
        if line.len() < 4 {
            continue;
        }
        let raw_xy = line[..2].to_string();
        let raw_path = line[3..].trim();
        let clean_path = match raw_path.split_once(" -> ") {
            Some((_, new_p)) => new_p.trim().trim_matches('"').to_string(),
            None => raw_path.trim_matches('"').to_string(),
        };
        files.push(GitFileChange {
            status: if raw_xy.trim().is_empty() { " M".to_string() } else { raw_xy },
            path: clean_path,
        });
    }

    let clean_filter = file_filter.map(str::trim).filter(|s| !s.is_empty());
    let mut head_args = vec!["diff", "HEAD"];
    if let Some(f) = clean_filter {
        head_args.push("--");
        head_args.push(f);
    }
    let (head_ok, mut diff_text) = run_git(root, &head_args).await?;
    if !head_ok {
        let mut fallback_args = vec!["diff"];
        if let Some(f) = clean_filter {
            fallback_args.push("--");
            fallback_args.push(f);
        }
        let (_, unstaged) = run_git(root, &fallback_args).await?;
        diff_text = unstaged;
    }
    if diff_text.len() > MAX_DIFF_BYTES {
        let mut cut = MAX_DIFF_BYTES;
        while !diff_text.is_char_boundary(cut) {
            cut -= 1;
        }
        diff_text.truncate(cut);
        diff_text.push_str("\n\n... [Diff truncated at 128 KiB for responsiveness] ...\n");
    }

    Ok(GitDiffSummary {
        files,
        diff_text,
        is_git_repo: true,
    })
}

pub fn read_workspace_file_preview(root: &Path, rel_path: &str) -> Result<FilePreviewContent, String> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty() {
        return Err("File path cannot be empty".to_string());
    }
    let rel = Path::new(trimmed);
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Unsafe relative file path rejected: {trimmed}"));
            }
        }
    }

    let canon_root = fs::canonicalize(root)
        .map_err(|e| format!("Failed resolving workspace root: {e}"))?;
    let canon_target = fs::canonicalize(canon_root.join(rel))
        .map_err(|e| format!("File not found ({trimmed}): {e}"))?;
    if !canon_target.starts_with(&canon_root) || !canon_target.is_file() {
        return Err(format!("File access outside workspace rejected: {trimmed}"));
    }

    let size_bytes = fs::metadata(&canon_target).map(|m| m.len()).unwrap_or(0);
    let file = File::open(&canon_target)
        .map_err(|e| format!("Failed opening {trimmed}: {e}"))?;
    let mut buf = Vec::with_capacity(MAX_FILE_PREVIEW_BYTES.min(size_bytes as usize + 1));
    file.take((MAX_FILE_PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading {trimmed}: {e}"))?;

    let truncated = buf.len() > MAX_FILE_PREVIEW_BYTES;
    if truncated {
        buf.truncate(MAX_FILE_PREVIEW_BYTES);
    }
    if buf.iter().take(4096).any(|&b| b == 0) {
        return Ok(FilePreviewContent {
            path: trimmed.to_string(),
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
        path: trimmed.to_string(),
        content,
        truncated,
        size_bytes,
    })
}

fn validate_safe_repo_rel_path(root: &Path, raw_rel: &str) -> Result<String, String> {
    let trimmed = raw_rel.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return Err(format!("Unsafe or empty file path rejected: {trimmed}"));
    }
    let rel = Path::new(trimmed);
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Path traversal rejected: {trimmed}"));
            }
        }
    }
    let canon_root = fs::canonicalize(root)
        .map_err(|e| format!("Failed resolving workspace root: {e}"))?;
    let mut cur = canon_root.clone();
    for comp in rel.components() {
        if let Component::Normal(seg) = comp {
            cur.push(seg);
            if let Ok(meta) = fs::symlink_metadata(&cur) {
                if meta.file_type().is_symlink() {
                    return Err(format!("Symlink component rejected: {trimmed}"));
                }
            }
        }
    }
    let joined = canon_root.join(rel);
    if joined.exists() {
        let canon_target = fs::canonicalize(&joined)
            .map_err(|e| format!("Failed resolving path {trimmed}: {e}"))?;
        if !canon_target.starts_with(&canon_root) {
            return Err(format!("File escapes workspace root: {trimmed}"));
        }
    }
    Ok(trimmed.to_string())
}

pub async fn git_file_action(
    root: &Path,
    action: &str,
    rel_path: Option<&str>,
    commit_message: Option<&str>,
) -> Result<GitDiffSummary, String> {
    if !root.is_dir() {
        return Err(format!("Project directory does not exist: {}", root.display()));
    }
    let (has_head, _) = run_git(root, &["rev-parse", "--verify", "HEAD"]).await?;

    match action {
        "stage" => {
            let rp = validate_safe_repo_rel_path(root, rel_path.unwrap_or_default())?;
            let (ok, _) = run_git(root, &["add", "--", &rp]).await?;
            if !ok {
                return Err(format!("git add failed for {rp}"));
            }
        }
        "unstage" => {
            let rp = validate_safe_repo_rel_path(root, rel_path.unwrap_or_default())?;
            let (ok, _) = if has_head {
                run_git(root, &["reset", "HEAD", "--", &rp]).await?
            } else {
                run_git(root, &["rm", "--cached", "-f", "--", &rp]).await?
            };
            if !ok {
                return Err(format!("git unstage failed for {rp}"));
            }
        }
        "discard" => {
            let rp = validate_safe_repo_rel_path(root, rel_path.unwrap_or_default())?;
            let (tracked, _) = run_git(root, &["ls-files", "--error-unmatch", "--", &rp]).await?;
            if tracked {
                let (ok, _) = run_git(root, &["checkout", "--", &rp]).await?;
                if !ok {
                    return Err(format!("git checkout failed for {rp}"));
                }
            } else {
                let target = root.join(&rp);
                if target.is_file() {
                    fs::remove_file(&target)
                        .map_err(|e| format!("Failed removing untracked file {rp}: {e}"))?;
                }
            }
        }
        "stage-all" => {
            let (ok, _) = run_git(root, &["add", "-A"]).await?;
            if !ok {
                return Err("git add -A failed".to_string());
            }
        }
        "unstage-all" => {
            let (ok, _) = if has_head {
                run_git(root, &["reset", "HEAD"]).await?
            } else {
                run_git(root, &["rm", "--cached", "-r", "."]).await?
            };
            if !ok {
                return Err("git unstage all failed".to_string());
            }
        }
        "commit" => {
            let msg = commit_message.map(str::trim).unwrap_or("");
            if msg.is_empty() {
                return Err("Commit message cannot be empty".to_string());
            }
            let (ok, _) = run_git(root, &["commit", "-m", msg]).await?;
            if !ok {
                return Err("git commit failed (ensure staged changes exist and git user.name/email are set)".to_string());
            }
        }
        other => return Err(format!("Unsupported git action: {other}")),
    }

    if let Ok(mut map) = workspace_files_cache().lock() {
        map.remove(root);
    }
    inspect_git_changes(root, None).await
}

pub fn export_markdown_file(dest_path: &Path, content: &str) -> Result<String, String> {
    if dest_path.as_os_str().is_empty() {
        return Err("Export path cannot be empty".to_string());
    }
    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating export folder {}: {e}", parent.display()))?;
        }
    }
    fs::write(dest_path, content.as_bytes())
        .map_err(|e| format!("Failed writing exported file {}: {e}", dest_path.display()))?;
    Ok(dest_path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_list_workspace_files_respects_gitignore_and_limit() {
        let dir = tempdir().unwrap();
        std::process::Command::new("git")
            .arg("init")
            .current_dir(dir.path())
            .output()
            .unwrap();
        std::fs::write(dir.path().join(".gitignore"), "node_modules/\n").unwrap();
        std::fs::create_dir_all(dir.path().join("node_modules/pkg")).unwrap();
        std::fs::write(dir.path().join("node_modules/pkg/index.js"), "ignored").unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/main.rs"), "fn main() {}").unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "pub fn f() {}").unwrap();
        std::fs::write(dir.path().join("README.md"), "# Demo").unwrap();

        let all = list_workspace_files(dir.path(), None, 50).unwrap();
        assert!(all.contains(&"src/main.rs".to_string()));
        assert!(!all.iter().any(|p| p.contains("node_modules")));

        let filtered = list_workspace_files(dir.path(), Some("main"), 10).unwrap();
        assert_eq!(filtered, vec!["src/main.rs".to_string()]);

        let capped = list_workspace_files(dir.path(), None, 2).unwrap();
        assert_eq!(capped.len(), 2);
    }

    #[tokio::test]
    async fn test_inspect_git_changes_handles_non_git_and_modified_repo() {
        let non_git = tempdir().unwrap();
        let summary = inspect_git_changes(non_git.path(), None).await.unwrap();
        assert!(!summary.is_git_repo);

        let repo = tempdir().unwrap();
        std::process::Command::new("git")
            .args(["init"])
            .current_dir(repo.path())
            .output()
            .unwrap();
        std::fs::write(repo.path().join("hello.txt"), "v1\n").unwrap();
        let summary2 = inspect_git_changes(repo.path(), None).await.unwrap();
        assert!(summary2.is_git_repo);
        assert_eq!(summary2.files.len(), 1);
        assert_eq!(summary2.files[0].path, "hello.txt");
    }

    #[tokio::test]
    async fn test_inspect_git_changes_includes_staged_diff_and_renames() {
        let repo = tempdir().unwrap();
        let run = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(repo.path())
                .output()
                .unwrap();
        };
        run(&["init"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Tester"]);
        std::fs::write(repo.path().join("old.txt"), "line1\n").unwrap();
        run(&["add", "old.txt"]);
        run(&["commit", "-m", "init"]);

        run(&["mv", "old.txt", "new.txt"]);
        std::fs::write(repo.path().join("new.txt"), "line1\nstaged-line2\n").unwrap();
        run(&["add", "new.txt"]);

        let summary = inspect_git_changes(repo.path(), Some("new.txt")).await.unwrap();
        assert!(summary.files.iter().any(|f| f.path == "new.txt"));
        assert!(summary.diff_text.contains("+staged-line2"));
    }

    #[test]
    fn test_read_workspace_file_preview_reads_file_and_blocks_traversal() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/hello.txt"), "line1\nline2\n").unwrap();

        let ok = read_workspace_file_preview(dir.path(), "src/hello.txt").unwrap();
        assert_eq!(ok.path, "src/hello.txt");
        assert!(ok.content.contains("line2"));
        assert!(!ok.truncated);

        assert!(read_workspace_file_preview(dir.path(), "../etc/passwd").is_err());
        assert!(read_workspace_file_preview(dir.path(), "/etc/passwd").is_err());
    }

    #[tokio::test]
    async fn test_git_file_action_stages_unstages_discards_commits_and_rejects_traversal() {
        let repo = tempdir().unwrap();
        let run = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(repo.path())
                .output()
                .unwrap();
        };
        run(&["init"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Tester"]);
        std::fs::write(repo.path().join("a.txt"), "base\n").unwrap();
        run(&["add", "a.txt"]);
        run(&["commit", "-m", "initial"]);

        std::fs::write(repo.path().join("a.txt"), "base\nmodified\n").unwrap();
        let sum1 = git_file_action(repo.path(), "stage", Some("a.txt"), None).await.unwrap();
        assert!(sum1.files.iter().any(|f| f.path == "a.txt" && f.status.contains('M')));

        let sum2 = git_file_action(repo.path(), "unstage", Some("a.txt"), None).await.unwrap();
        assert!(sum2.diff_text.contains("+modified"));

        let sum3 = git_file_action(repo.path(), "discard", Some("a.txt"), None).await.unwrap();
        assert!(sum3.files.is_empty());
        // Normalize CRLF -> LF because Git for Windows defaults to core.autocrlf = true on checkout
        assert_eq!(
            std::fs::read_to_string(repo.path().join("a.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "base\n"
        );

        std::fs::write(repo.path().join("b.txt"), "hello\n").unwrap();
        git_file_action(repo.path(), "stage-all", None, None).await.unwrap();
        let sum4 = git_file_action(repo.path(), "commit", None, Some("add b")).await.unwrap();
        assert!(sum4.files.is_empty());

        assert!(git_file_action(repo.path(), "stage", Some("../secret"), None).await.is_err());
        assert!(git_file_action(repo.path(), "stage", Some("--all"), None).await.is_err());
    }

    #[tokio::test]
    async fn test_git_preserves_xy_porcelain_status_and_blocks_symlinks() {
        let repo = tempdir().unwrap();
        let run = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(repo.path())
                .output()
                .unwrap();
        };
        run(&["init"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Tester"]);
        std::fs::write(repo.path().join("staged.txt"), "v1\n").unwrap();
        std::fs::write(repo.path().join("unstaged.txt"), "v1\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-m", "init"]);

        std::fs::write(repo.path().join("staged.txt"), "v2\n").unwrap();
        run(&["add", "staged.txt"]);
        std::fs::write(repo.path().join("unstaged.txt"), "v2\n").unwrap();

        let summary = inspect_git_changes(repo.path(), None).await.unwrap();
        let staged = summary.files.iter().find(|f| f.path == "staged.txt").unwrap();
        let unstaged = summary.files.iter().find(|f| f.path == "unstaged.txt").unwrap();
        assert_eq!(staged.status, "M ");
        assert_eq!(unstaged.status, " M");

        #[cfg(unix)]
        {
            let outside = tempdir().unwrap();
            let target_file = outside.path().join("leak.txt");
            std::fs::write(&target_file, "secret").unwrap();
            std::os::unix::fs::symlink(&target_file, repo.path().join("sym.txt")).unwrap();
            assert!(validate_safe_repo_rel_path(repo.path(), "sym.txt").is_err());
        }
    }
}
