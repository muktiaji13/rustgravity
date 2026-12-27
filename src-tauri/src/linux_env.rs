/// Linux GTK3 / WebKitGTK startup environment safeguards.
///
/// Must run at the very top of `main()` BEFORE `tauri::Builder` / `gtk::init()` spawns threads
/// or initializes GTK3, AT-SPI2, and WebKitGTK.
pub fn compute_linux_gui_env_overrides<F>(
    has_var: F,
    sandbox_usable: bool,
    x0_socket_exists: bool,
) -> Vec<(&'static str, &'static str)>
where
    F: Fn(&str) -> bool,
{
    let mut overrides = Vec::with_capacity(5);
    // Inside a bind-mounted Linux chroot shell, DISPLAY is often stripped by sudo/su even when
    // /tmp/.X11-unix/X0 is available. Default to :0 when neither X11 nor Wayland display is set.
    if !has_var("DISPLAY") && !has_var("WAYLAND_DISPLAY") && x0_socket_exists {
        overrides.push(("DISPLAY", ":0"));
    }
    // Prevent libatk-bridge-2.0.so.0 null-pointer segfaults on lightweight desktops
    // (such as XFCE) when no AT-SPI accessibility bus is active.
    if !has_var("NO_AT_BRIDGE") {
        overrides.push(("NO_AT_BRIDGE", "1"));
    }
    if !has_var("GTK_A11Y") {
        overrides.push(("GTK_A11Y", "none"));
    }
    // Prevent blank/black WebKitGTK DMA-BUF EGL / compositing viewports on uncomposited
    // X11 desktops and Intel UHD integrated GPUs (e.g. Celeron N4020 UHD Graphics 600).
    if !has_var("WEBKIT_DISABLE_COMPOSITING_MODE") {
        overrides.push(("WEBKIT_DISABLE_COMPOSITING_MODE", "1"));
    }
    if !has_var("WEBKIT_DISABLE_DMABUF_RENDERER") {
        overrides.push(("WEBKIT_DISABLE_DMABUF_RENDERER", "1"));
    }
    // Inside a Linux chroot or restricted container, the kernel blocks unshare(CLONE_NEWUSER),
    // causing WebKitGTK's bwrap sandbox helper to abort unless disabled.
    if !sandbox_usable && !has_var("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS") {
        overrides.push(("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1"));
    }
    overrides
}

#[cfg(target_os = "linux")]
fn probe_bwrap_sandbox_usable() -> bool {
    use std::process::{Command, Stdio};

    match Command::new("bwrap")
        .args(["--ro-bind", "/", "/", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(status) => status.success(),
        Err(_) => true,
    }
}

#[cfg(target_os = "linux")]
fn detect_x11_display_zero() -> bool {
    if std::path::Path::new("/tmp/.X11-unix/X0").exists() {
        return true;
    }
    // Detect abstract @/tmp/.X11-unix/X0 socket when /tmp is not bind-mounted inside a chroot
    std::fs::read_to_string("/proc/net/unix")
        .map(|s| s.contains("/tmp/.X11-unix/X0"))
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
pub fn is_bwrap_sandbox_blocked() -> bool {
    use std::sync::OnceLock;
    static BLOCKED: OnceLock<bool> = OnceLock::new();
    *BLOCKED.get_or_init(|| !probe_bwrap_sandbox_usable())
}

#[cfg(not(target_os = "linux"))]
pub fn is_bwrap_sandbox_blocked() -> bool {
    false
}

pub fn configure_linux_gui_env() {
    #[cfg(target_os = "linux")]
    {
        let need_sandbox_probe =
            std::env::var_os("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS").is_none();
        let sandbox_usable = if need_sandbox_probe {
            !is_bwrap_sandbox_blocked()
        } else {
            true
        };
        let x0_socket_exists = detect_x11_display_zero();
        let overrides = compute_linux_gui_env_overrides(
            |k| std::env::var_os(k).is_some(),
            sandbox_usable,
            x0_socket_exists,
        );
        for (key, val) in overrides {
            std::env::set_var(key, val);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_linux_gui_env_sets_a11y_and_dmabuf_guards_when_sandbox_works() {
        let preset: HashSet<&str> = ["DISPLAY"].into_iter().collect();
        let overrides = compute_linux_gui_env_overrides(|k| preset.contains(k), true, true);
        assert_eq!(
            overrides,
            vec![
                ("NO_AT_BRIDGE", "1"),
                ("GTK_A11Y", "none"),
                ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
                ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
            ]
        );
    }

    #[test]
    fn test_linux_gui_env_disables_webkit_sandbox_and_auto_sets_display_in_chroot() {
        let overrides = compute_linux_gui_env_overrides(|_| false, false, true);
        assert_eq!(
            overrides,
            vec![
                ("DISPLAY", ":0"),
                ("NO_AT_BRIDGE", "1"),
                ("GTK_A11Y", "none"),
                ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
                ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
                ("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1"),
            ]
        );
    }

    #[test]
    fn test_linux_gui_env_respects_explicit_user_overrides() {
        let preset: HashSet<&str> = [
            "WAYLAND_DISPLAY",
            "NO_AT_BRIDGE",
            "WEBKIT_DISABLE_COMPOSITING_MODE",
            "WEBKIT_DISABLE_DMABUF_RENDERER",
        ]
            .into_iter()
            .collect();
        let overrides = compute_linux_gui_env_overrides(|k| preset.contains(k), false, true);
        assert_eq!(
            overrides,
            vec![
                ("GTK_A11Y", "none"),
                ("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1"),
            ]
        );
    }
}
