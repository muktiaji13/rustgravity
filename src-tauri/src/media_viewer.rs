use crate::antigravity_sync::percent_decode_file_uri;
use crate::models::{ComposerImageAttachment, ViewerPayload};
use crate::storage::normalize_canonical_path;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::RwLock;
use uuid::Uuid;

const MAX_REGISTERED_MEDIA_TOKENS: usize = 128;
const MAX_TEXT_VIEW_BYTES: usize = 512 * 1024;
const MAX_SVG_RAW_BYTES: usize = 256 * 1024;
const MAX_MEDIA_RANGE_CHUNK: u64 = 1024 * 1024;
const MAX_MEDIA_UNRANGED_BYTES: u64 = 24 * 1024 * 1024;
const MAX_COMPOSER_IMAGE_BYTES: usize = 20 * 1024 * 1024;

#[derive(Default)]
pub struct MediaRegistry {
    inner: RwLock<MediaRegistryInner>,
}

#[derive(Default)]
struct MediaRegistryInner {
    tokens: HashMap<String, PathBuf>,
    reverse: HashMap<PathBuf, String>,
    order: VecDeque<String>,
}

impl MediaRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, path: &Path) -> Result<String, String> {
        let canon = fs::canonicalize(path)
            .map_err(|e| format!("Failed resolving media file {}: {e}", path.display()))?;
        if !canon.is_file() {
            return Err(format!("Media path is not a regular file: {}", path.display()));
        }

        let mut guard = self
            .inner
            .write()
            .map_err(|_| "Media registry lock poisoned".to_string())?;
        if let Some(existing) = guard.reverse.get(&canon).cloned() {
            guard.order.retain(|t| t != &existing);
            guard.order.push_back(existing.clone());
            return Ok(existing);
        }

        while guard.order.len() >= MAX_REGISTERED_MEDIA_TOKENS {
            if let Some(evicted_tok) = guard.order.pop_front() {
                if let Some(evicted_path) = guard.tokens.remove(&evicted_tok) {
                    guard.reverse.remove(&evicted_path);
                }
            }
        }

        let token = Uuid::new_v4().to_string();
        guard.tokens.insert(token.clone(), canon.clone());
        guard.reverse.insert(canon, token.clone());
        guard.order.push_back(token.clone());
        Ok(token)
    }

    pub fn resolve(&self, token: &str) -> Option<PathBuf> {
        let clean = token.trim();
        if clean.is_empty()
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return None;
        }
        let guard = self.inner.read().ok()?;
        guard.tokens.get(clean).cloned()
    }
}

pub fn build_media_url(token: &str) -> String {
    if cfg!(windows) {
        format!("http://rgmedia.localhost/asset/{token}")
    } else {
        format!("rgmedia://localhost/asset/{token}")
    }
}

fn extension_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn mime_type_for_path(path: &Path) -> &'static str {
    match extension_lower(path).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        "md" | "markdown" | "mdx" => "text/markdown; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn classify_extension(ext: &str) -> &'static str {
    match ext {
        "md" | "markdown" | "mdx" => "markdown",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" | "avif" => "image",
        "mp4" | "webm" | "mov" | "mkv" | "m4v" | "ogv" => "video",
        "mp3" | "wav" | "ogg" | "flac" | "aac" | "m4a" => "audio",
        "pdf" => "pdf",
        _ => "code",
    }
}

pub fn parse_byte_range(header: Option<&str>, total_len: u64) -> Option<(u64, u64)> {
    let raw = header?.trim();
    let spec = raw.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (left, right) = spec.split_once('-')?;
    if total_len == 0 {
        return None;
    }
    if left.is_empty() {
        let suffix: u64 = right.trim().parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total_len.saturating_sub(suffix);
        return Some((start, total_len - 1));
    }
    let start: u64 = left.trim().parse().ok()?;
    if start >= total_len {
        return None;
    }
    let mut end = if right.trim().is_empty() {
        start
            .saturating_add(MAX_MEDIA_RANGE_CHUNK - 1)
            .min(total_len - 1)
    } else {
        right.trim().parse::<u64>().ok()?.min(total_len - 1)
    };
    if end < start {
        return None;
    }
    if end - start + 1 > MAX_MEDIA_RANGE_CHUNK {
        end = start + MAX_MEDIA_RANGE_CHUNK - 1;
    }
    Some((start, end))
}

pub fn serve_media_head(path: &Path) -> Result<(String, u64), String> {
    let file = File::open(path).map_err(|e| format!("Failed opening {}: {e}", path.display()))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Failed inspecting {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err("Not a regular file".to_string());
    }
    Ok((mime_type_for_path(path).to_string(), meta.len()))
}

pub fn serve_media_slice(
    path: &Path,
    range_header: Option<&str>,
) -> Result<(u16, String, Vec<u8>, Option<(u64, u64, u64)>), String> {
    let mut file =
        File::open(path).map_err(|e| format!("Failed opening {}: {e}", path.display()))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Failed inspecting {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err("Not a regular file".to_string());
    }
    let total_len = meta.len();
    let mime = mime_type_for_path(path).to_string();

    if let Some(raw_range) = range_header {
        if let Some((start, end)) = parse_byte_range(Some(raw_range), total_len) {
            let len = (end - start + 1) as usize;
            file.seek(SeekFrom::Start(start))
                .map_err(|e| format!("Failed seeking {}: {e}", path.display()))?;
            let mut buf = vec![0u8; len];
            file.read_exact(&mut buf)
                .map_err(|e| format!("Failed reading media slice: {e}"))?;
            return Ok((206, mime, buf, Some((start, end, total_len))));
        }
        return Ok((416, mime, Vec::new(), Some((0, 0, total_len))));
    }

    if total_len > MAX_MEDIA_UNRANGED_BYTES {
        let chunk_end = (MAX_MEDIA_RANGE_CHUNK - 1).min(total_len - 1);
        let len = (chunk_end + 1) as usize;
        let mut buf = vec![0u8; len];
        file.read_exact(&mut buf)
            .map_err(|e| format!("Failed reading initial media slice: {e}"))?;
        return Ok((206, mime, buf, Some((0, chunk_end, total_len))));
    }

    let mut buf = Vec::with_capacity(total_len as usize);
    file.take(MAX_MEDIA_UNRANGED_BYTES)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    Ok((200, mime, buf, None))
}

fn split_path_and_lines(raw: &str) -> (&str, Option<u32>, Option<u32>) {
    let trimmed = raw.trim();
    if let Some((base, frag)) = trimmed.split_once('#') {
        let lines = parse_line_fragment(frag);
        return (base, lines.0, lines.1);
    }
    if !trimmed.starts_with("file://") {
        if let Some(colon_idx) = trimmed.rfind(':') {
            let suffix = &trimmed[colon_idx + 1..];
            if !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) && colon_idx > 2 {
                let line = suffix.parse::<u32>().ok();
                return (&trimmed[..colon_idx], line, line);
            }
        }
    }
    (trimmed, None, None)
}

fn parse_line_fragment(frag: &str) -> (Option<u32>, Option<u32>) {
    let f = frag.trim().trim_start_matches(['L', 'l']);
    if let Some((a, b)) = f.split_once('-') {
        let s = a.trim().trim_start_matches(['L', 'l']).parse::<u32>().ok();
        let e = b.trim().trim_start_matches(['L', 'l']).parse::<u32>().ok();
        return (s, e.or(s));
    }
    let s = f.parse::<u32>().ok();
    (s, s)
}

fn is_disallowed_special_path(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        let s = path.to_string_lossy();
        if s.starts_with("/proc/") || s.starts_with("/sys/") || s.starts_with("/dev/") {
            return true;
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
    }
    false
}

fn read_text_preview_capped(path: &Path, cap_bytes: usize) -> Result<(String, bool, bool), String> {
    let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let file =
        File::open(path).map_err(|e| format!("Failed opening {}: {e}", path.display()))?;
    let mut buf = Vec::with_capacity(cap_bytes.min(size_bytes as usize + 1));
    file.take((cap_bytes + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    let truncated = buf.len() > cap_bytes;
    if truncated {
        buf.truncate(cap_bytes);
    }
    if buf.iter().take(4096).any(|&b| b == 0) {
        return Ok((String::new(), false, true));
    }
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    if truncated {
        text.push_str("\n\n... [Preview truncated at 512 KiB] ...");
    }
    Ok((text, truncated, false))
}

fn resolve_target_path(
    project_root: Option<&Path>,
    extra_allowed_roots: &[PathBuf],
    path_part: &str,
) -> Result<PathBuf, String> {
    let decoded = if path_part.starts_with("file://") {
        percent_decode_file_uri(path_part)
            .ok_or_else(|| format!("Invalid file URI: {path_part}"))?
    } else if let Some(rest) = path_part.strip_prefix("~/") {
        for comp in Path::new(rest).components() {
            match comp {
                Component::Normal(_) | Component::CurDir => {}
                _ => return Err(format!("Unsafe home-relative path rejected: {path_part}")),
            }
        }
        let home = dirs::home_dir().ok_or_else(|| "Home directory unavailable".to_string())?;
        home.join(rest).to_string_lossy().to_string()
    } else {
        path_part.to_string()
    };

    if decoded.starts_with("\\\\") || decoded.starts_with("//") {
        return Err(format!("UNC network paths are rejected: {decoded}"));
    }

    let mut allowed_canon_roots = Vec::new();
    if let Some(root) = project_root {
        if let Ok(cr) = fs::canonicalize(root) {
            allowed_canon_roots.push(cr);
        }
    }
    for r in extra_allowed_roots {
        if let Ok(cr) = fs::canonicalize(r) {
            if !allowed_canon_roots.contains(&cr) {
                allowed_canon_roots.push(cr);
            }
        }
    }

    let candidate = Path::new(&decoded);
    if candidate.is_absolute() {
        let canon_target = fs::canonicalize(candidate)
            .map_err(|e| format!("File not found ({decoded}): {e}"))?;
        if is_disallowed_special_path(&canon_target) {
            return Err("Refusing to read system special device path".to_string());
        }
        if !allowed_canon_roots
            .iter()
            .any(|root| canon_target.starts_with(root))
        {
            return Err(format!(
                "Path outside allowed workspace, attachment, or ~/.gemini directories rejected: {decoded}"
            ));
        }
        return Ok(canon_target);
    }

    let Some(root) = project_root else {
        return Err(format!("Cannot resolve relative path without workspace: {decoded}"));
    };
    for comp in candidate.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Unsafe relative path rejected: {decoded}"));
            }
        }
    }
    let canon_root = fs::canonicalize(root)
        .map_err(|e| format!("Failed resolving workspace root: {e}"))?;
    let canon_target = fs::canonicalize(canon_root.join(candidate))
        .map_err(|e| format!("File not found ({decoded}): {e}"))?;
    if !canon_target.starts_with(&canon_root) {
        return Err(format!("Path escapes workspace boundary: {decoded}"));
    }
    Ok(canon_target)
}

pub fn open_local_path_viewer(
    registry: &MediaRegistry,
    project_root: Option<&Path>,
    raw_target: &str,
) -> Result<ViewerPayload, String> {
    let default_roots = crate::antigravity_sync::discover_gemini_dirs();
    open_local_path_viewer_scoped(registry, project_root, &default_roots, raw_target)
}

pub fn open_local_path_viewer_scoped(
    registry: &MediaRegistry,
    project_root: Option<&Path>,
    allowed_roots: &[PathBuf],
    raw_target: &str,
) -> Result<ViewerPayload, String> {
    let (path_part, start_line, end_line) = split_path_and_lines(raw_target);
    if path_part.is_empty() {
        return Err("File path cannot be empty".to_string());
    }

    let canon = resolve_target_path(project_root, allowed_roots, path_part)?;
    if is_disallowed_special_path(&canon) {
        return Err("Refusing to read system special device path".to_string());
    }
    let meta = fs::metadata(&canon)
        .map_err(|e| format!("Failed reading metadata for {}: {e}", canon.display()))?;
    if !meta.is_file() {
        return Err(format!("Path is not a file: {}", canon.display()));
    }

    let size_bytes = meta.len();
    let display_name = canon
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();
    let normalized_path = normalize_canonical_path(&canon.to_string_lossy());
    let project_rel_path = project_root
        .and_then(|r| fs::canonicalize(r).ok())
        .and_then(|cr| canon.strip_prefix(&cr).ok().map(|rel| rel.to_string_lossy().replace('\\', "/")));

    let ext = extension_lower(&canon);
    let kind = classify_extension(&ext);
    let mime_type = mime_type_for_path(&canon).to_string();

    if matches!(kind, "image" | "video" | "audio" | "pdf") {
        let token = registry.register(&canon)?;
        let media_url = Some(build_media_url(&token));
        let raw_svg = if ext == "svg" {
            read_text_preview_capped(&canon, MAX_SVG_RAW_BYTES)
                .map(|(text, _, _)| text)
                .unwrap_or_default()
        } else {
            String::new()
        };
        return Ok(ViewerPayload {
            path: normalized_path,
            display_name,
            kind: kind.to_string(),
            content: raw_svg,
            media_url,
            mime_type,
            size_bytes,
            truncated: false,
            start_line,
            end_line,
            project_rel_path,
        });
    }

    let (content, truncated, is_binary) = read_text_preview_capped(&canon, MAX_TEXT_VIEW_BYTES)?;
    if is_binary {
        return Ok(ViewerPayload {
            path: normalized_path,
            display_name,
            kind: "binary".to_string(),
            content: "[Binary file preview not supported in text viewer]".to_string(),
            media_url: None,
            mime_type,
            size_bytes,
            truncated: false,
            start_line: None,
            end_line: None,
            project_rel_path,
        });
    }

    Ok(ViewerPayload {
        path: normalized_path,
        display_name,
        kind: kind.to_string(),
        content,
        media_url: None,
        mime_type,
        size_bytes,
        truncated,
        start_line,
        end_line,
        project_rel_path,
    })
}

pub fn save_composer_image_attachment(
    registry: &MediaRegistry,
    storage_root: &Path,
    conv_id: &str,
    filename: &str,
    bytes: &[u8],
) -> Result<ComposerImageAttachment, String> {
    if bytes.is_empty() || bytes.len() > MAX_COMPOSER_IMAGE_BYTES {
        return Err("Image attachment must be between 1 byte and 20 MiB".to_string());
    }
    let clean_conv = conv_id.trim();
    if clean_conv.is_empty()
        || !clean_conv
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err("Invalid conversation identifier for attachment".to_string());
    }
    let base_name = Path::new(filename)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("pasted-image.png");
    let ext = Path::new(base_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "png".to_string());
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        return Err(format!("Unsupported image format for composer attachment: .{ext}"));
    }

    let attach_dir = storage_root.join("attachments").join(clean_conv);
    fs::create_dir_all(&attach_dir)
        .map_err(|e| format!("Failed creating attachment directory: {e}"))?;
    let file_id = Uuid::new_v4().to_string();
    let dest_name = format!("{file_id}.{ext}");
    let dest = attach_dir.join(&dest_name);
    fs::write(&dest, bytes)
        .map_err(|e| format!("Failed writing attachment {}: {e}", dest.display()))?;

    let token = registry.register(&dest)?;
    Ok(ComposerImageAttachment {
        path: normalize_canonical_path(&dest.to_string_lossy()),
        display_name: base_name.to_string(),
        media_url: build_media_url(&token),
        size_bytes: bytes.len() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_open_local_path_viewer_handles_markdown_code_line_range_and_blocks_special_paths() {
        let dir = tempdir().unwrap();
        let md_path = dir.path().join("guide.md");
        std::fs::write(&md_path, "# Hello\nLine 2\nLine 3\n").unwrap();
        let rs_path = dir.path().join("src").join("demo.rs");
        std::fs::create_dir_all(rs_path.parent().unwrap()).unwrap();
        std::fs::write(&rs_path, "fn a() {}\nfn b() {}\nfn c() {}\n").unwrap();

        let reg = MediaRegistry::new();
        let uri = format!("file://{}#L2-L3", rs_path.display());
        let code_res = open_local_path_viewer(&reg, Some(dir.path()), &uri).unwrap();
        assert_eq!(code_res.kind, "code");
        assert_eq!(code_res.start_line, Some(2));
        assert_eq!(code_res.end_line, Some(3));
        assert_eq!(code_res.project_rel_path.as_deref(), Some("src/demo.rs"));
        assert!(code_res.content.contains("fn b()"));

        let md_res = open_local_path_viewer(&reg, Some(dir.path()), "guide.md").unwrap();
        assert_eq!(md_res.kind, "markdown");
        assert!(md_res.content.contains("# Hello"));

        assert!(open_local_path_viewer(&reg, Some(dir.path()), "../outside.txt").is_err());
        assert!(open_local_path_viewer(&reg, Some(dir.path()), &dir.path().to_string_lossy()).is_err());
    }

    #[test]
    fn test_open_media_registers_token_and_serves_byte_ranges() {
        let dir = tempdir().unwrap();
        let png = dir.path().join("shot.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR").unwrap();
        let webm = dir.path().join("clip.webm");
        let video_bytes: Vec<u8> = (0..64u8).collect();
        std::fs::write(&webm, &video_bytes).unwrap();

        let reg = MediaRegistry::new();
        let img_res = open_local_path_viewer(&reg, Some(dir.path()), "shot.png").unwrap();
        assert_eq!(img_res.kind, "image");
        assert_eq!(img_res.mime_type, "image/png");
        let img_url = img_res.media_url.expect("media URL generated");
        let img_tok = img_url.rsplit('/').next().unwrap();
        // Compare canonical paths because Windows tempdir uses 8.3 short names while MediaRegistry canonicalizes (\\?\...)
        assert_eq!(reg.resolve(img_tok), std::fs::canonicalize(&png).ok());

        let vid_res = open_local_path_viewer(&reg, Some(dir.path()), "clip.webm").unwrap();
        assert_eq!(vid_res.kind, "video");
        assert_eq!(vid_res.mime_type, "video/webm");
        let vid_tok = vid_res
            .media_url
            .expect("video URL generated")
            .rsplit('/')
            .next()
            .unwrap()
            .to_string();
        assert_eq!(reg.resolve(&vid_tok), std::fs::canonicalize(&webm).ok());

        let (status, mime, chunk, range_meta) =
            serve_media_slice(&webm, Some("bytes=10-19")).unwrap();
        assert_eq!(status, 206);
        assert_eq!(mime, "video/webm");
        assert_eq!(chunk, (10..20u8).collect::<Vec<_>>());
        assert_eq!(range_meta, Some((10, 19, 64)));
    }

    #[test]
    fn test_save_composer_image_attachment_writes_safe_file_and_rejects_bad_ext() {
        let dir = tempdir().unwrap();
        let reg = MediaRegistry::new();
        let saved = save_composer_image_attachment(
            &reg,
            dir.path(),
            "conv-1",
            "../evil.png",
            b"\x89PNG\r\n\x1a\n1234",
        )
        .unwrap();
        assert!(saved.path.ends_with(".png"));
        assert!(std::fs::canonicalize(&saved.path)
            .unwrap()
            .starts_with(std::fs::canonicalize(dir.path()).unwrap()));
        assert!(saved.media_url.contains("/asset/"));

        assert!(save_composer_image_attachment(
            &reg,
            dir.path(),
            "conv-1",
            "script.sh",
            b"#!/bin/sh",
        )
        .is_err());
    }

    #[test]
    fn test_scoped_viewer_blocks_external_and_range_returns_416_on_oob() {
        let dir = tempdir().unwrap();
        let allowed = tempdir().unwrap();
        let in_allowed = allowed.path().join("ok.txt");
        std::fs::write(&in_allowed, "allowed-ok\n").unwrap();

        let reg = MediaRegistry::new();
        let ok = open_local_path_viewer_scoped(
            &reg,
            Some(dir.path()),
            std::slice::from_ref(&allowed.path().to_path_buf()),
            &in_allowed.to_string_lossy(),
        )
        .unwrap();
        assert_eq!(ok.content, "allowed-ok\n");

        // Rejects system path outside project & allowed roots, tilde traversal, and ../
        assert!(open_local_path_viewer_scoped(&reg, Some(dir.path()), &[], "/etc/passwd").is_err());
        assert!(open_local_path_viewer_scoped(&reg, Some(dir.path()), &[], "~/../../etc/passwd").is_err());
        assert!(open_local_path_viewer_scoped(&reg, Some(dir.path()), &[], "../escape.txt").is_err());

        // Out-of-bounds Byte Range returns 416 with total length metadata
        let clip = dir.path().join("clip.bin");
        std::fs::write(&clip, b"0123456789").unwrap();
        let (status, _mime, chunk, range_meta) =
            serve_media_slice(&clip, Some("bytes=999-1200")).unwrap();
        assert_eq!(status, 416);
        assert!(chunk.is_empty());
        assert_eq!(range_meta, Some((0, 0, 10)));
    }
}
