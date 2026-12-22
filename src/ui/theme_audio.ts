import type { AppSettings } from "../types";

export interface ThemePreset {
  id: string;
  label: string;
  mode: "dark" | "light";
  bg: string;
  fg: string;
  accent: string;
}

export const THEME_PRESETS: ThemePreset[] = [
  {
    id: "default-dark",
    label: "Default Dark",
    mode: "dark",
    bg: "#050608",
    fg: "#e8eaed",
    accent: "#3b82f6",
  },
  {
    id: "midnight",
    label: "Midnight Indigo",
    mode: "dark",
    bg: "#060913",
    fg: "#eef2ff",
    accent: "#6366f1",
  },
  {
    id: "oled",
    label: "OLED Pure Black",
    mode: "dark",
    bg: "#000000",
    fg: "#f5f5f7",
    accent: "#3b82f6",
  },
  {
    id: "slate",
    label: "Nordic Slate",
    mode: "dark",
    bg: "#0f1218",
    fg: "#e2e8f0",
    accent: "#38bdf8",
  },
  {
    id: "light",
    label: "Soft Daylight",
    mode: "light",
    bg: "#f7f8fa",
    fg: "#111827",
    accent: "#2563eb",
  },
];

function sanitizeHexColor(raw: string | undefined, fallback: string): string {
  const s = (raw || "").trim();
  return /^#[0-9a-fA-F]{6}$/.test(s) ? s : fallback;
}

function resolveEffectiveMode(mode: AppSettings["theme_mode"]): "dark" | "light" {
  if (mode === "light" || mode === "dark") {
    return mode;
  }
  if (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: light)").matches
  ) {
    return "light";
  }
  return "dark";
}

export function applyAppearanceToDom(settings: AppSettings): void {
  if (typeof document === "undefined") {
    return;
  }
  const rootEl = document.documentElement;
  const effectiveMode = resolveEffectiveMode(settings.theme_mode);
  const strongContrast = settings.contrast === "strong";

  const preset =
    THEME_PRESETS.find((p) => p.id === settings.theme_preset) ||
    THEME_PRESETS[0];
  const bg = sanitizeHexColor(settings.custom_bg, preset.bg);
  const fg = sanitizeHexColor(settings.custom_fg, preset.fg);
  const accent = sanitizeHexColor(settings.custom_accent, preset.accent);

  if (effectiveMode === "light") {
    const lightBg = bg === "#050608" || bg === "#000000" ? "#f7f8fa" : bg;
    const lightFg = fg === "#e8eaed" ? "#111827" : fg;
    rootEl.style.colorScheme = "light";
    rootEl.style.setProperty("--bg-canvas", lightBg);
    rootEl.style.setProperty("--bg-topbar", "#ffffff");
    rootEl.style.setProperty("--bg-sidebar", "#eff1f5");
    rootEl.style.setProperty("--bg-elevated", "#ffffff");
    rootEl.style.setProperty("--bg-pill", "#e5e8ef");
    rootEl.style.setProperty("--bg-pill-hover", "#d7dce6");
    rootEl.style.setProperty("--bg-code", "#f1f3f8");
    rootEl.style.setProperty("--bg-code-header", "#e6e9f0");
    rootEl.style.setProperty("--bg-inline-code", "#e8ecf4");
    rootEl.style.setProperty("--bg-modal-nav", "#f0f2f6");
    rootEl.style.setProperty("--bg-modal-body", "#ffffff");
    rootEl.style.setProperty("--text-primary", lightFg);
    rootEl.style.setProperty("--text-secondary", strongContrast ? "#1f2937" : "#374151");
    rootEl.style.setProperty("--text-muted", strongContrast ? "#4b5563" : "#6b7280");
    rootEl.style.setProperty("--border-subtle", strongContrast ? "#cbd5e1" : "#e2e8f0");
    rootEl.style.setProperty("--border-card", strongContrast ? "#94a3b8" : "#cbd5e1");
    rootEl.style.setProperty("--border-composer", strongContrast ? "#64748b" : "#cbd5e1");
  } else {
    rootEl.style.colorScheme = "dark";
    rootEl.style.setProperty("--bg-canvas", bg);
    rootEl.style.setProperty("--bg-topbar", "#0b0c0f");
    rootEl.style.setProperty("--bg-sidebar", "#0d0e12");
    rootEl.style.setProperty("--bg-elevated", "#111318");
    rootEl.style.setProperty("--bg-pill", "#1a1d24");
    rootEl.style.setProperty("--bg-pill-hover", "#222630");
    rootEl.style.setProperty("--bg-code", "#0f1116");
    rootEl.style.setProperty("--bg-code-header", "#14171e");
    rootEl.style.setProperty("--bg-inline-code", "#161922");
    rootEl.style.setProperty("--bg-modal-nav", "#17181d");
    rootEl.style.setProperty("--bg-modal-body", "#111216");
    rootEl.style.setProperty("--text-primary", fg);
    rootEl.style.setProperty("--text-secondary", strongContrast ? "#e2e4e9" : "#c4c7cc");
    rootEl.style.setProperty("--text-muted", strongContrast ? "#9ba1ad" : "#7c828d");
    rootEl.style.setProperty("--border-subtle", strongContrast ? "#2d323e" : "#1a1c23");
    rootEl.style.setProperty("--border-card", strongContrast ? "#343b4a" : "#1e222a");
    rootEl.style.setProperty("--border-composer", strongContrast ? "#444c5e" : "#262932");
  }

  rootEl.style.setProperty("--accent-blue", accent);
  rootEl.style.setProperty("--border-focus", accent);

  const fontStack =
    settings.font_family === "jetbrains-mono"
      ? '"JetBrains Mono", "Fira Code", ui-monospace, monospace'
      : settings.font_family === "google-sans"
        ? '"Google Sans", "Inter", -apple-system, BlinkMacSystemFont, sans-serif'
        : '"Inter", -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif';
  rootEl.style.setProperty("--font-sans", fontStack);

  const px = Math.min(18, Math.max(11, Number(settings.font_size || 14)));
  if (document.body) {
    document.body.style.fontSize = `${px}px`;
  }
}

export function playAgentChime(volumePercent = 80): void {
  if (typeof window === "undefined") {
    return;
  }
  const AudioCtx =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext })
      .webkitAudioContext;
  if (!AudioCtx) {
    return;
  }
  try {
    const ctx = new AudioCtx();
    const vol = Math.max(0.01, Math.min(1, volumePercent / 100)) * 0.14;
    const now = ctx.currentTime;
    const notes = [587.33, 880];
    notes.forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "triangle";
      osc.frequency.setValueAtTime(freq, now + idx * 0.09);
      gain.gain.setValueAtTime(0.001, now + idx * 0.09);
      gain.gain.exponentialRampToValueAtTime(vol, now + idx * 0.09 + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + idx * 0.09 + 0.24);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + idx * 0.09);
      osc.stop(now + idx * 0.09 + 0.26);
    });
    setTimeout(() => {
      void ctx.close().catch(() => {});
    }, 450);
  } catch {
    // WebAudio blocked or unsupported in headless test DOM
  }
}

export function triggerAgentNotification(
  settings: AppSettings,
  title: string,
  body: string,
): void {
  if (settings.sound_enabled) {
    playAgentChime(settings.sound_volume ?? 80);
  }
  if (settings.notifications_enabled === false) {
    return;
  }
  if (
    typeof document !== "undefined" &&
    typeof document.hasFocus === "function" &&
    document.hasFocus()
  ) {
    return;
  }
  if (typeof Notification === "undefined") {
    return;
  }
  try {
    if (Notification.permission === "granted") {
      new Notification(title, { body });
    } else if (Notification.permission === "default") {
      void Notification.requestPermission().then((perm) => {
        if (perm === "granted") {
          new Notification(title, { body });
        }
      });
    }
  } catch {
    // Notification API unavailable inside sandboxed WebView
  }
}
