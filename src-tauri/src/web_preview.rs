use std::net::IpAddr;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, WebviewBuilder, WebviewUrl};

pub const WEB_PREVIEW_LABEL: &str = "rg-web-preview";

fn is_allowed_web_preview_target(parsed: &tauri::Url) -> bool {
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    if lower.is_empty()
        || lower == "localhost"
        || lower.ends_with(".localhost")
        || lower == "0.0.0.0"
        || lower == "::"
        || lower == "::1"
    {
        return false;
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        match ip {
            IpAddr::V4(v4) => {
                if v4.is_loopback()
                    || v4.is_unspecified()
                    || v4.is_link_local()
                    || v4.is_private()
                {
                    return false;
                }
            }
            IpAddr::V6(v6) => {
                if v6.is_loopback() || v6.is_unspecified() || v6.is_unique_local() {
                    return false;
                }
            }
        }
    }
    true
}

pub fn validate_web_preview_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL cannot be empty".to_string());
    }
    let normalized = if !trimmed.contains("://") && trimmed.contains('.') && !trimmed.contains(' ') {
        format!("https://{trimmed}")
    } else {
        trimmed.to_string()
    };
    let lower = normalized.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Err("Only http:// and https:// URLs are allowed in Side Panel Web Preview".to_string());
    }
    let parsed: tauri::Url = normalized
        .parse()
        .map_err(|e| format!("Invalid URL ({normalized}): {e}"))?;
    if !is_allowed_web_preview_target(&parsed) {
        return Err("Internal, local, or loopback addresses are blocked in embedded Web Preview".to_string());
    }
    Ok(normalized)
}

fn clamp_rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x.max(0.0), y.max(0.0)).into(),
        size: LogicalSize::new(width.max(120.0), height.max(120.0)).into(),
    }
}

pub async fn open_or_navigate_web_preview(
    app: AppHandle,
    raw_url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<String, String> {
    let clean_url = validate_web_preview_url(&raw_url)?;
    let parsed: tauri::Url = clean_url
        .parse()
        .map_err(|e| format!("Invalid web preview URL: {e}"))?;

    tokio::task::spawn_blocking(move || -> Result<String, String> {
        let bounds = clamp_rect(x, y, width, height);
        if let Some(existing) = app.get_webview(WEB_PREVIEW_LABEL) {
            existing
                .navigate(parsed.clone())
                .map_err(|e| format!("Failed navigating web preview: {e}"))?;
            let _ = existing.set_bounds(bounds);
            let _ = existing.show();
            return Ok(parsed.to_string());
        }

        let main_window = app
            .get_window("main")
            .ok_or_else(|| "Main window handle not found".to_string())?;
        let app_for_nav = app.clone();
        let builder = WebviewBuilder::new(WEB_PREVIEW_LABEL, WebviewUrl::External(parsed.clone()))
            .on_navigation(move |nav_url| {
                if is_allowed_web_preview_target(nav_url) {
                    let _ = app_for_nav.emit("rg://web-preview-nav", nav_url.as_str().to_string());
                    true
                } else {
                    false
                }
            });

        let created = main_window
            .add_child(
                builder,
                LogicalPosition::new(x.max(0.0), y.max(0.0)),
                LogicalSize::new(width.max(120.0), height.max(120.0)),
            )
            .map_err(|e| format!("Failed attaching side panel webview: {e}"))?;
        let _ = created.show();
        Ok(parsed.to_string())
    })
    .await
    .map_err(|e| format!("Web preview task failed: {e}"))?
}

pub async fn update_web_preview_bounds(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
) -> Result<(), String> {
    let Some(wv) = app.get_webview(WEB_PREVIEW_LABEL) else {
        return Ok(());
    };
    let bounds = clamp_rect(x, y, width, height);
    let _ = wv.set_bounds(bounds);
    if visible {
        let _ = wv.show();
    } else {
        let _ = wv.hide();
    }
    Ok(())
}

pub async fn set_web_preview_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    let Some(wv) = app.get_webview(WEB_PREVIEW_LABEL) else {
        return Ok(());
    };
    if visible {
        wv.show().map_err(|e| format!("Failed showing web preview: {e}"))?;
    } else {
        wv.hide().map_err(|e| format!("Failed hiding web preview: {e}"))?;
    }
    Ok(())
}

pub async fn web_preview_control(app: AppHandle, action: &str) -> Result<(), String> {
    let Some(wv) = app.get_webview(WEB_PREVIEW_LABEL) else {
        return Ok(());
    };
    match action {
        "close" => wv
            .close()
            .map_err(|e| format!("Failed closing web preview: {e}")),
        "reload" => wv
            .eval("window.location.reload()")
            .map_err(|e| format!("Failed reloading web preview: {e}")),
        "back" => wv
            .eval("window.history.back()")
            .map_err(|e| format!("Failed navigating back: {e}")),
        "forward" => wv
            .eval("window.history.forward()")
            .map_err(|e| format!("Failed navigating forward: {e}")),
        other => Err(format!("Unsupported web preview action: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_web_preview_url_accepts_http_https_and_rejects_unsafe_or_internal() {
        assert_eq!(
            validate_web_preview_url("https://github.com/muktiaji13/rustgravity").as_deref(),
            Ok("https://github.com/muktiaji13/rustgravity")
        );
        assert_eq!(
            validate_web_preview_url("docs.rs/tauri").as_deref(),
            Ok("https://docs.rs/tauri")
        );
        assert!(validate_web_preview_url("https://tauri.localhost/index.html").is_err());
        assert!(validate_web_preview_url("http://rgmedia.localhost/asset/tok").is_err());
        assert!(validate_web_preview_url("http://localhost:3000/docs").is_err());
        assert!(validate_web_preview_url("http://127.0.0.1:8080/health").is_err());
        assert!(validate_web_preview_url("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(validate_web_preview_url("javascript:alert(1)").is_err());
        assert!(validate_web_preview_url("file:///etc/passwd").is_err());
        assert!(validate_web_preview_url("data:text/html,hi").is_err());
        assert!(validate_web_preview_url("").is_err());
    }
}
