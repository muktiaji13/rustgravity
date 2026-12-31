use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeHttpError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsListResponse {
    pub current_path: String,
    pub parent_path: Option<String>,
    pub entries: Vec<FsEntry>,
}

/// Collect canonical root directories accessible inside Termux (`$HOME` and shared `/sdcard`).
pub fn default_allowed_roots() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }
    candidates.push(PathBuf::from("/sdcard"));
    candidates.push(PathBuf::from("/storage/emulated/0"));

    let mut roots = Vec::new();
    for path in candidates {
        if let Ok(canon) = fs::canonicalize(&path) {
            if canon.is_dir() && !roots.contains(&canon) {
                roots.push(canon);
            }
        }
    }
    roots
}

pub fn is_within_roots(path: &Path, canon_roots: &[PathBuf]) -> bool {
    canon_roots.iter().any(|root| path.starts_with(root))
}

/// Canonicalize an existing file or directory path and verify it stays strictly within `allowed_roots`.
pub fn canonicalize_scoped_existing_path(
    raw_path: &str,
    allowed_roots: &[PathBuf],
) -> Result<PathBuf, BridgeHttpError> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(BridgeHttpError {
            status: 400,
            code: "empty_path".to_string(),
            message: "Path cannot be empty".to_string(),
        });
    }
    let canon_roots: Vec<PathBuf> = allowed_roots
        .iter()
        .filter_map(|p| fs::canonicalize(p).ok())
        .filter(|p| p.is_dir())
        .collect();
    if canon_roots.is_empty() {
        return Err(BridgeHttpError {
            status: 500,
            code: "no_allowed_roots".to_string(),
            message: "No accessible workspace roots exist on host".to_string(),
        });
    }
    let canon_target = fs::canonicalize(Path::new(trimmed)).map_err(|e| BridgeHttpError {
        status: if e.kind() == std::io::ErrorKind::NotFound {
            404
        } else {
            403
        },
        code: "path_unavailable".to_string(),
        message: format!("Cannot resolve path `{trimmed}`: {e}"),
    })?;
    if !is_within_roots(&canon_target, &canon_roots) {
        return Err(BridgeHttpError {
            status: 403,
            code: "forbidden".to_string(),
            message: format!("Path `{trimmed}` is outside permitted Termux/sdcard roots"),
        });
    }
    Ok(canon_target)
}

/// Canonicalize a directory path and ensure it is inside `allowed_roots`.
pub fn canonicalize_scoped_dir(
    raw_path: &str,
    allowed_roots: &[PathBuf],
) -> Result<PathBuf, BridgeHttpError> {
    let canon = canonicalize_scoped_existing_path(raw_path, allowed_roots)?;
    if !canon.is_dir() {
        return Err(BridgeHttpError {
            status: 400,
            code: "not_a_directory".to_string(),
            message: format!("Path `{}` is not a directory", canon.display()),
        });
    }
    Ok(canon)
}

/// List a directory strictly contained within `allowed_roots` (resolving symlinks and `..`).
pub fn list_directory(
    requested: Option<&str>,
    allowed_roots: &[PathBuf],
) -> Result<FsListResponse, BridgeHttpError> {
    let canon_roots: Vec<PathBuf> = allowed_roots
        .iter()
        .filter_map(|p| fs::canonicalize(p).ok())
        .filter(|p| p.is_dir())
        .collect();
    if canon_roots.is_empty() {
        return Err(BridgeHttpError {
            status: 500,
            code: "no_allowed_roots".to_string(),
            message: "No accessible workspace roots exist on host".to_string(),
        });
    }

    let raw_target = requested
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| canon_roots[0].clone());

    let canon_target = fs::canonicalize(&raw_target).map_err(|e| BridgeHttpError {
        status: if e.kind() == std::io::ErrorKind::NotFound {
            404
        } else {
            403
        },
        code: "path_unavailable".to_string(),
        message: format!("Cannot resolve path: {e}"),
    })?;

    if !is_within_roots(&canon_target, &canon_roots) {
        return Err(BridgeHttpError {
            status: 403,
            code: "forbidden".to_string(),
            message: "Requested path is outside permitted Termux/sdcard roots".to_string(),
        });
    }

    if !canon_target.is_dir() {
        return Err(BridgeHttpError {
            status: 400,
            code: "not_a_directory".to_string(),
            message: "Requested path is not a directory".to_string(),
        });
    }

    let read_dir = fs::read_dir(&canon_target).map_err(|e| BridgeHttpError {
        status: 403,
        code: "read_denied".to_string(),
        message: format!("Cannot read directory: {e}"),
    })?;

    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let entry_path = item.path();
        let Ok(canon_entry) = fs::canonicalize(&entry_path) else {
            continue;
        };
        if !is_within_roots(&canon_entry, &canon_roots) {
            continue;
        }
        let Ok(meta) = fs::metadata(&canon_entry) else {
            continue;
        };
        let name = item.file_name().to_string_lossy().to_string();
        if name.is_empty() {
            continue;
        }
        entries.push(FsEntry {
            name,
            path: canon_entry.to_string_lossy().to_string(),
            is_dir: meta.is_dir(),
            size_bytes: if meta.is_dir() { 0 } else { meta.len() },
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    let parent_path = canon_target
        .parent()
        .filter(|p| is_within_roots(p, &canon_roots))
        .map(|p| p.to_string_lossy().to_string());

    Ok(FsListResponse {
        current_path: canon_target.to_string_lossy().to_string(),
        parent_path,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    #[test]
    fn test_fs_list_rejects_path_traversal_and_disallowed_roots() {
        let base = TempDir::new().unwrap();
        let home = base.path().join("home");
        let work = home.join("Projects");
        let outside = base.path().join("outside");
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(work.join("notes.txt"), "hi").unwrap();
        fs::write(outside.join("secret.txt"), "nope").unwrap();

        #[cfg(unix)]
        {
            symlink(&outside, home.join("escape_link")).unwrap();
        }

        let roots = vec![home.clone()];

        let ok_res = list_directory(Some(home.to_str().unwrap()), &roots).unwrap();
        assert_eq!(
            ok_res.current_path,
            fs::canonicalize(&home).unwrap().to_string_lossy()
        );
        assert!(ok_res.entries.iter().any(|e| e.name == "Projects" && e.is_dir));
        assert!(!ok_res.entries.iter().any(|e| e.name == "escape_link"));

        let trav_req = format!("{}/../outside", home.to_str().unwrap());
        let err_trav = list_directory(Some(&trav_req), &roots).unwrap_err();
        assert_eq!(err_trav.status, 403);

        #[cfg(unix)]
        {
            let sym_req = home.join("escape_link");
            let err_sym = list_directory(Some(sym_req.to_str().unwrap()), &roots).unwrap_err();
            assert_eq!(err_sym.status, 403);
        }

        let err_out = list_directory(Some(outside.to_str().unwrap()), &roots).unwrap_err();
        assert_eq!(err_out.status, 403);

        let scoped_ok = canonicalize_scoped_dir(work.to_str().unwrap(), &roots).unwrap();
        assert_eq!(scoped_ok, fs::canonicalize(&work).unwrap());
        assert_eq!(
            canonicalize_scoped_dir(outside.to_str().unwrap(), &roots)
                .unwrap_err()
                .status,
            403
        );
        assert_eq!(
            canonicalize_scoped_dir(work.join("notes.txt").to_str().unwrap(), &roots)
                .unwrap_err()
                .status,
            400
        );
    }
}
