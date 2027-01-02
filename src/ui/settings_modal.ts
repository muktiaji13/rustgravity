import { escapeHtml } from "../markdown";
import type { AppState, SettingsTab } from "../state";
import type { AuthBannerUiState } from "./chat";
import {
  MODE_OPTIONS,
  formatEffortLabel,
  formatResetCountdown,
  groupModelsByFamily,
  renderQuotaRingSvg,
  resolveModelSelectionId,
} from "./composer";
import { ICONS } from "./icons";
import { renderQrCodeSvg } from "./qr";
import { THEME_PRESETS } from "./theme_audio";
import {
  formatTokenCount,
  renderTokenAnalyticsSectionHtml,
} from "./token_analytics";

export interface SettingsAuxOutput {
  usageText: string;
  usageLoading?: boolean;
  maintenanceText: string;
  accountStatusText?: string;
  remoteUrlCopied?: boolean;
  remoteError?: string;
  remoteStatusText?: string;
  pluginStatusText?: string;
  skillCreateOpen?: boolean;
  skillCreateError?: string;
  mcpError?: string;
  updateBusy?: boolean;
  updateError?: string;
}

export function resolveRemoteControlUrl(state: AppState): string {
  if (state.remoteStatus?.remote_url) {
    return state.remoteStatus.remote_url;
  }
  const target = state.remoteStatus?.remote_id
    ? `https://antigravity.google.com/r/${state.remoteStatus.remote_id}`
    : "https://antigravity.google.com";
  const email =
    state.remoteStatus?.signed_in_email || state.agyHealth.account_email;
  return email
    ? `https://accounts.google.com/AccountChooser?Email=${encodeURIComponent(email)}&continue=${encodeURIComponent(target)}`
    : target;
}

interface ShortcutDef {
  category: "Navigation" | "Conversation" | "Layout Controls";
  label: string;
  keys: string[];
}

const SHORTCUT_DEFS: ShortcutDef[] = [
  { category: "Navigation", label: "Quick Open File in Viewer", keys: ["Ctrl+P"] },
  { category: "Navigation", label: "Find in Conversation", keys: ["Ctrl+F"] },
  { category: "Navigation", label: "Open Conversation Search", keys: ["Ctrl+K"] },
  { category: "Navigation", label: "New Conversation", keys: ["Ctrl+N"] },
  { category: "Navigation", label: "Select Previous Conversation", keys: ["Alt+Up"] },
  { category: "Navigation", label: "Select Next Conversation", keys: ["Alt+Down"] },
  { category: "Navigation", label: "Open Keyboard Shortcuts", keys: ["Ctrl+?"] },
  { category: "Navigation", label: "Open Settings", keys: ["Ctrl+,"] },
  { category: "Conversation", label: "Focus Input", keys: ["Ctrl+L"] },
  { category: "Conversation", label: "Cancel Generation", keys: ["Ctrl+D"] },
  { category: "Conversation", label: "Toggle Model Selector", keys: ["Ctrl+/"] },
  { category: "Conversation", label: "Pin / Unpin Conversation", keys: ["Alt+Shift+P"] },
  { category: "Layout Controls", label: "Toggle Sidebar", keys: ["Ctrl+B"] },
  { category: "Layout Controls", label: "Toggle Side Panel", keys: ["Ctrl+Shift+B", "Ctrl+Alt+B"] },
  { category: "Layout Controls", label: "Toggle Overview Panel", keys: ["Ctrl+Alt+O"] },
];

function renderSwitch(
  checked: boolean,
  action: string,
  extraAttrs = "",
  label = "",
): string {
  return `
    <button
      type="button"
      role="switch"
      aria-checked="${checked ? "true" : "false"}"
      aria-label="${escapeHtml(label || action)}"
      class="rg-toggle-switch${checked ? " is-on" : ""}"
      data-action="${escapeHtml(action)}"
      ${extraAttrs}
    ><span class="rg-toggle-thumb"></span></button>
  `;
}

function renderGeneralTab(state: AppState): string {
  const s = state.settings;
  const modeOpts = (selected: string) =>
    MODE_OPTIONS.map(
      (m) =>
        `<option value="${m.value}"${selected === m.value ? " selected" : ""}>${escapeHtml(m.label)}</option>`,
    ).join("");

  return `
    <h2 style="margin:0 0 4px;font-size:18px">General</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Configure agent execution, queued message delivery, and permissions.
    </p>

    <div style="font-weight:600;font-size:12.5px">Interface Layout</div>
    <div class="rg-layout-cards">
      <button
        type="button"
        class="rg-layout-card${s.interface_layout === "knowledge-work" ? " is-selected" : ""}"
        data-action="set-layout"
        data-layout="knowledge-work"
      >
        <div class="rg-layout-card-title" style="display:flex;align-items:center;gap:7px">${ICONS.book}<span>Knowledge Work</span></div>
        <div class="rg-layout-card-desc">Simplified 2-panel interface for research, writing, and everyday tasks.</div>
      </button>
      <button
        type="button"
        class="rg-layout-card${s.interface_layout === "software-engineering" ? " is-selected" : ""}"
        data-action="set-layout"
        data-layout="software-engineering"
      >
        <div class="rg-layout-card-title" style="display:flex;align-items:center;gap:7px">${ICONS.code}<span>Software Engineering</span></div>
        <div class="rg-layout-card-desc">Full developer interface with Right Side Panel, Files, Tasks, and Artifacts.</div>
      </button>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Permissions</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">This computer</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Controls the actions the agent can take by default.</div>
        </div>
        <select id="settings-default-mode" class="rg-select-pill" style="background-color:var(--bg-pill)">
          ${modeOpts(s.default_mode)}
        </select>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Remote</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Controls permissions for remote conversations.</div>
        </div>
        <select id="settings-remote-mode" class="rg-select-pill" style="background-color:var(--bg-pill)">
          ${modeOpts(s.remote_mode || s.default_mode)}
        </select>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Terminal Sandbox (<code>--sandbox</code>)</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Restrict agent terminal commands when supported by host OS.</div>
        </div>
        ${renderSwitch(s.sandbox_enabled, "toggle-sandbox", "", "Terminal Sandbox")}
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Input Box</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Queued messages</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Configure when follow-up messages are sent during active turns.</div>
        </div>
        <div class="rg-segmented">
          <button type="button" class="rg-seg-btn${s.queue_mode === "queue" ? " is-active" : ""}" data-action="set-queue-mode" data-queue-mode="queue">Queue</button>
          <button type="button" class="rg-seg-btn${s.queue_mode === "immediate" ? " is-active" : ""}" data-action="set-queue-mode" data-queue-mode="immediate">Send Immediately</button>
        </div>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Send message</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Choose which key sends a message in the chat composer.</div>
        </div>
        <div class="rg-segmented">
          <button type="button" class="rg-seg-btn${s.send_key === "enter" ? " is-active" : ""}" data-action="set-send-key" data-send-key="enter">Enter</button>
          <button type="button" class="rg-seg-btn${s.send_key === "ctrl-enter" ? " is-active" : ""}" data-action="set-send-key" data-send-key="ctrl-enter">Ctrl+Enter</button>
        </div>
      </div>
    </div>
  `;
}

function renderApplicationTab(state: AppState, aux: SettingsAuxOutput): string {
  const s = state.settings;
  const remoteRunning = state.remoteStatus?.running ?? false;
  const deviceName = state.remoteStatus?.instance_name || "local-device";
  const remoteUrl = resolveRemoteControlUrl(state);

  return `
    <h2 style="margin:0 0 4px;font-size:18px">Application</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Manage RustGravity runtime behavior, Remote Control daemon, CLI storage, and notifications shortcut.
    </p>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">General</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Prevent sleep</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Inhibit system idle sleep while RustGravity is running (via <code>systemd-inhibit</code> on Linux).</div>
        </div>
        ${renderSwitch(Boolean(s.prevent_sleep), "toggle-prevent-sleep", "", "Prevent sleep")}
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Auto-prewarm CLI session</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Keep a warm <code>agy</code> process in advance when opening conversations (uses ~450–600 MiB RAM while idle; OFF by default).</div>
        </div>
        ${renderSwitch(s.auto_prewarm === true, "toggle-auto-prewarm", "", "Auto-prewarm")}
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin:16px 0 8px">Antigravity (<code>agy</code>) &amp; App Updates</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div style="min-width:0;flex:1">
          <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;font-weight:500">
            <span>Antigravity CLI Status</span>
            <span class="rg-status-pill${state.antigravityUpdate?.agy_found ?? state.agyHealth.found ? " is-active" : " is-error"}">${state.antigravityUpdate?.agy_found ?? state.agyHealth.found ? "Installed" : "Not Found"}</span>
            ${(state.antigravityUpdate?.agy_version || state.agyHealth.version) ? `<span style="font-size:11.5px;font-family:var(--font-mono);color:var(--text-muted)">v${escapeHtml(state.antigravityUpdate?.agy_version || state.agyHealth.version || "")}</span>` : ""}
          </div>
          <div style="font-size:11.5px;color:var(--text-muted);margin-top:3px">
            ${escapeHtml(state.antigravityUpdate?.agy_update_message || (state.agyHealth.found ? "Click Check Updates to verify upstream Antigravity CLI and server daemon status." : state.agyHealth.install_hint))}
          </div>
          ${
            state.antigravityUpdate
              ? `<div style="font-size:11px;color:var(--text-secondary);margin-top:4px">
                   Daemon: ${state.antigravityUpdate.server_running ? "Running" : "Stopped"}${state.antigravityUpdate.server_version ? ` (v${escapeHtml(state.antigravityUpdate.server_version)})` : ""}${state.antigravityUpdate.server_needs_restart ? " — Restart recommended" : ""}
                   ${
                     state.antigravityUpdate.rustgravity_update_available && state.antigravityUpdate.rustgravity_latest
                       ? ` · New RustGravity v${escapeHtml(state.antigravityUpdate.rustgravity_latest)} available`
                       : state.antigravityUpdate.rustgravity_latest
                         ? ` · RustGravity v${escapeHtml(state.antigravityUpdate.rustgravity_current)} (up to date)`
                         : ""
                   }
                 </div>`
              : ""
          }
          ${aux.updateError ? `<div style="font-size:11.5px;color:var(--accent-red);margin-top:4px">${escapeHtml(aux.updateError)}</div>` : ""}
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;flex-shrink:0">
          <button type="button" class="rg-btn-secondary" data-action="check-agy-updates"${aux.updateBusy ? " disabled" : ""}>${aux.updateBusy ? "Checking..." : "Check Updates"}</button>
          ${
            (state.antigravityUpdate?.agy_found ?? state.agyHealth.found)
              ? `<button type="button" class="rg-btn-primary" data-action="run-agy-update" data-update-op="update-cli"${aux.updateBusy ? " disabled" : ""}>Update agy</button>
                 <button type="button" class="rg-btn-secondary" data-action="run-agy-update" data-update-op="restart-server"${aux.updateBusy ? " disabled" : ""}>Restart Server</button>`
              : `<button type="button" class="rg-btn-primary" data-action="run-agy-update" data-update-op="install-cli"${aux.updateBusy ? " disabled" : ""}>Install agy CLI</button>`
          }
          ${
            state.antigravityUpdate?.rustgravity_update_available && state.antigravityUpdate?.rustgravity_release_url
              ? `<a href="${escapeHtml(state.antigravityUpdate.rustgravity_release_url)}" data-close-settings="true" class="rg-btn-secondary" style="text-decoration:none">Get v${escapeHtml(state.antigravityUpdate.rustgravity_latest || "")}</a>`
              : ""
          }
        </div>
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Remote Control</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Enable Remote Control</div>
          <div style="font-size:11.5px;color:var(--text-muted)">
            Work with local agents from another device (${remoteRunning ? "Daemon Active" : "Daemon Inactive"}).
          </div>
        </div>
        <div style="display:flex;align-items:center;gap:8px">
          <button type="button" class="rg-btn-secondary" data-action="remote-daemon" data-remote-op="status">Check</button>
          ${renderSwitch(remoteRunning, "remote-daemon", `data-remote-op="${remoteRunning ? "stop" : "start"}"`, "Enable Remote Control")}
        </div>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Attach <code>--remote-control</code> on Chat Sessions</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Expose spawned chat sessions automatically to your Remote Control hub.</div>
        </div>
        ${renderSwitch(s.remote_control_on_session, "toggle-session-remote", "", "Session Remote Control")}
      </div>
      <div class="rg-settings-row">
        <div style="flex:1;min-width:0">
          <div style="font-weight:500;margin-bottom:6px">Device name</div>
          <div style="display:flex;align-items:center;gap:6px;max-width:440px">
            <input
              id="settings-remote-device-name"
              class="rg-input-field rg-remote-name-input"
              style="flex:1;min-width:0;font-family:var(--font-mono);font-size:12px"
              placeholder="Device hostname"
              value="${escapeHtml(deviceName)}"
            />
            <button type="button" class="rg-btn-secondary" data-action="save-remote-device-name">Save</button>
          </div>
          <div style="font-size:11.5px;color:var(--text-muted);margin-top:6px">
            Scan the code to open this device in Remote Control, or
            <button type="button" class="rg-link-btn" data-action="copy-remote-url">${aux.remoteUrlCopied ? "copied!" : "copy link"}</button>.
          </div>
          ${
            aux.remoteError
              ? `<div style="font-size:11.5px;color:var(--accent-red);margin-top:4px">${escapeHtml(aux.remoteError)}</div>`
              : aux.remoteStatusText
                ? `<div style="font-size:11.5px;color:var(--text-secondary);margin-top:4px">${escapeHtml(aux.remoteStatusText)}</div>`
                : ""
          }
        </div>
        <button
          type="button"
          class="rg-qr-badge"
          data-action="open-remote-qr-modal"
          title="Open Remote Control QR code"
          aria-label="Open Remote Control QR code"
        >${renderQrCodeSvg(remoteUrl, 74)}</button>
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Storage &amp; CLI Path</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">RustGravity Data Directory</div>
          <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(s.data_dir || "(default)")}</div>
        </div>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Custom <code>agy</code> Binary Path</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Detected: ${escapeHtml(state.agyHealth.binary_path || "Not found")} (${escapeHtml(state.agyHealth.version || "n/a")})</div>
        </div>
        <div style="display:flex;gap:6px">
          <input id="settings-agy-path" class="rg-input-field" placeholder="Auto-detect (PATH / ~/.gemini/bin/agy)" value="${escapeHtml(s.agy_path || "")}" />
          <button type="button" class="rg-btn-primary" data-action="save-agy-path">Save</button>
        </div>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">CLI Saved Conversations Maintenance</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Inspect or compact idle <code>agy</code> server conversations.</div>
        </div>
        <div style="display:flex;gap:6px">
          <button type="button" class="rg-btn-secondary" data-action="cli-maint" data-maint-op="list">List Usage</button>
          <button type="button" class="rg-btn-secondary" data-action="cli-maint" data-maint-op="compact">Compact Idle</button>
        </div>
      </div>
    </div>
    ${
      aux.maintenanceText
        ? `<div class="rg-code-block"><pre><code>${escapeHtml(aux.maintenanceText)}</code></pre></div>`
        : ""
    }

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Notifications &amp; Version</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Notification settings</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Configure desktop notifications and completion sound chimes.</div>
        </div>
        <button type="button" class="rg-btn-secondary" data-settings-tab="notifications">Configure</button>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">App version</div>
          <div style="font-size:11.5px;color:var(--text-muted)">RustGravity desktop shell + Google Antigravity CLI</div>
        </div>
        <div style="display:flex;align-items:center;gap:10px">
          <span style="font-family:var(--font-mono);color:var(--text-secondary)">0.3.3</span>
          <button type="button" class="rg-btn-secondary" data-settings-tab="about">About</button>
        </div>
      </div>
    </div>
  `;
}

function renderAppearanceTab(state: AppState): string {
  const s = state.settings;
  const presetOpts = THEME_PRESETS.map(
    (p) =>
      `<option value="${escapeHtml(p.id)}"${(s.theme_preset || "default-dark") === p.id ? " selected" : ""}>${escapeHtml(p.label)}</option>`,
  ).join("");
  const fontOpts = [
    { id: "inter", label: "Inter" },
    { id: "google-sans", label: "Google Sans" },
    { id: "jetbrains-mono", label: "JetBrains Mono" },
  ]
    .map(
      (f) =>
        `<option value="${f.id}"${(s.font_family || "inter") === f.id ? " selected" : ""}>${escapeHtml(f.label)}</option>`,
    )
    .join("");
  const fontSizeOpts = [12, 13, 14, 15, 16]
    .map(
      (sz) =>
        `<option value="${sz}"${(s.font_size || 14) === sz ? " selected" : ""}>${sz}px</option>`,
    )
    .join("");

  return `
    <h2 style="margin:0 0 4px;font-size:18px">Appearance</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Configure the agent's visual theme, typography, contrast, and conversation step visibility.
    </p>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Chat</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Conversation steps</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Choose how much detail is expanded by default during a conversation.</div>
        </div>
        <div class="rg-segmented">
          <button type="button" class="rg-seg-btn${(s.conversation_steps || "default") === "default" ? " is-active" : ""}" data-action="set-conv-steps" data-conv-steps="default">Default</button>
          <button type="button" class="rg-seg-btn${s.conversation_steps === "verbose" ? " is-active" : ""}" data-action="set-conv-steps" data-conv-steps="verbose">Verbose</button>
        </div>
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Appearance</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>Theme</div>
        <div class="rg-segmented">
          <button type="button" class="rg-seg-btn${s.theme_mode === "system" ? " is-active" : ""}" data-action="set-theme-mode" data-theme-mode="system" title="System">${ICONS.monitor}</button>
          <button type="button" class="rg-seg-btn${s.theme_mode === "light" ? " is-active" : ""}" data-action="set-theme-mode" data-theme-mode="light" title="Light">${ICONS.sun}</button>
          <button type="button" class="rg-seg-btn${(s.theme_mode || "dark") === "dark" ? " is-active" : ""}" data-action="set-theme-mode" data-theme-mode="dark" title="Dark">${ICONS.moon}</button>
        </div>
      </div>
      <div class="rg-settings-row">
        <div>Contrast</div>
        <div class="rg-segmented">
          <button type="button" class="rg-seg-btn${(s.contrast || "default") === "default" ? " is-active" : ""}" data-action="set-contrast" data-contrast="default">Default</button>
          <button type="button" class="rg-seg-btn${s.contrast === "strong" ? " is-active" : ""}" data-action="set-contrast" data-contrast="strong">Strong</button>
        </div>
      </div>
      <div class="rg-settings-row">
        <div>Font</div>
        <select id="settings-font-family" class="rg-select-pill" style="background-color:var(--bg-pill)">${fontOpts}</select>
      </div>
      <div class="rg-settings-row">
        <div>Font size</div>
        <select id="settings-font-size" class="rg-select-pill" style="background-color:var(--bg-pill)">${fontSizeOpts}</select>
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Theme Colors</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>Preset</div>
        <select id="settings-theme-preset" class="rg-select-pill" style="background-color:var(--bg-pill)">${presetOpts}</select>
      </div>
      <div class="rg-settings-row">
        <div>Background</div>
        <label class="rg-color-pill">
          <input type="color" id="settings-color-bg" value="${escapeHtml(s.custom_bg || "#050608")}" />
          <span style="font-family:var(--font-mono)">${escapeHtml((s.custom_bg || "#050608").toUpperCase())}</span>
        </label>
      </div>
      <div class="rg-settings-row">
        <div>Foreground</div>
        <label class="rg-color-pill">
          <input type="color" id="settings-color-fg" value="${escapeHtml(s.custom_fg || "#e8eaed")}" />
          <span style="font-family:var(--font-mono)">${escapeHtml((s.custom_fg || "#e8eaed").toUpperCase())}</span>
        </label>
      </div>
      <div class="rg-settings-row">
        <div>Accent</div>
        <label class="rg-color-pill">
          <input type="color" id="settings-color-accent" value="${escapeHtml(s.custom_accent || "#3b82f6")}" />
          <span style="font-family:var(--font-mono)">${escapeHtml((s.custom_accent || "#3b82f6").toUpperCase())}</span>
        </label>
      </div>
    </div>
  `;
}

function renderShortcutsTab(state: AppState): string {
  const q = state.shortcutsQuery.trim().toLowerCase();
  const filtered = q
    ? SHORTCUT_DEFS.filter(
        (item) =>
          item.label.toLowerCase().includes(q) ||
          item.category.toLowerCase().includes(q) ||
          item.keys.some((k) => k.toLowerCase().includes(q)),
      )
    : SHORTCUT_DEFS;

  const categories: Array<ShortcutDef["category"]> = [
    "Navigation",
    "Conversation",
    "Layout Controls",
  ];
  const sectionsHtml = categories
    .map((cat) => {
      const items = filtered.filter((i) => i.category === cat);
      if (items.length === 0) return "";
      return `
        <div style="font-weight:600;font-size:12.5px;margin:14px 0 8px">${escapeHtml(cat)}</div>
        <div class="rg-settings-group">
          ${items
            .map(
              (item) => `
            <div class="rg-settings-row">
              <div>${escapeHtml(item.label)}</div>
              <div style="display:flex;gap:6px;flex-wrap:wrap">
                ${item.keys.map((k) => `<kbd class="rg-kbd">${escapeHtml(k)}</kbd>`).join("")}
              </div>
            </div>
          `,
            )
            .join("")}
        </div>
      `;
    })
    .join("");

  return `
    <h2 style="margin:0 0 4px;font-size:18px">Shortcuts</h2>
    <p style="margin:0 0 14px;color:var(--text-muted);font-size:12.5px">
      Keyboard shortcuts for quick navigation and control.
    </p>
    <div style="margin-bottom:10px">
      <input
        type="search"
        id="settings-shortcuts-search"
        class="rg-search-input"
        style="padding:8px 11px;font-size:13px"
        placeholder="Search shortcuts..."
        value="${escapeHtml(state.shortcutsQuery)}"
      />
    </div>
    ${sectionsHtml || `<div style="padding:18px;color:var(--text-muted)">No matching shortcuts found.</div>`}
  `;
}

function renderNotificationsTab(state: AppState): string {
  const s = state.settings;
  const vol = s.sound_volume ?? 80;

  return `
    <h2 style="margin:0 0 4px;font-size:18px">Notifications</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Manage your notification preferences.
    </p>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">General</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Enable notifications for agent</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Show system notifications when your action is needed or the agent finishes.</div>
        </div>
        ${renderSwitch(s.notifications_enabled !== false, "toggle-notifications", "", "Enable notifications")}
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Sound</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Enable sounds for agent</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Play a chime when your action is needed or the agent finishes.</div>
        </div>
        ${renderSwitch(Boolean(s.sound_enabled), "toggle-sounds", "", "Enable sounds")}
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Volume</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Set the volume of agent sounds.</div>
        </div>
        <div style="display:flex;align-items:center;gap:10px">
          <input type="range" id="settings-sound-volume" min="0" max="100" value="${vol}" style="accent-color:var(--accent-blue)" />
          <span style="min-width:36px;text-align:right;font-variant-numeric:tabular-nums">${vol}%</span>
          <button type="button" class="rg-btn-secondary" data-action="test-sound">Test</button>
        </div>
      </div>
    </div>
  `;
}

function renderModelsTab(state: AppState, aux: SettingsAuxOutput): string {
  const s = state.settings;
  const resolvedDefaultModel = resolveModelSelectionId(
    state.models,
    s.default_model,
    s.default_effort,
  );
  const modelOpts = groupModelsByFamily(state.models, resolvedDefaultModel)
    .map((group) => {
      const options = group.entries
        .map((m) => {
          const label = formatEffortLabel(m.effort) || m.display_name;
          return `<option value="${escapeHtml(m.id)}"${resolvedDefaultModel === m.id ? " selected" : ""}>${escapeHtml(group.entries.length > 1 ? `${group.familyLabel} (${label})` : m.display_name)}</option>`;
        })
        .join("");
      return group.entries.length > 1
        ? `<optgroup label="${escapeHtml(group.familyLabel)}">${options}</optgroup>`
        : options;
    })
    .join("");

  const quotaCardsHtml =
    state.usageSnapshot && state.usageSnapshot.groups.length > 0
      ? state.usageSnapshot.groups
          .map(
            (g) => `
          <div class="rg-settings-group" style="padding:10px 14px">
            <div style="font-weight:600;font-size:13px;margin-bottom:4px">${escapeHtml(g.name)}</div>
            ${
              g.description
                ? `<div style="font-size:11.5px;color:var(--text-muted);margin-bottom:8px">${escapeHtml(g.description)}</div>`
                : ""
            }
            ${g.buckets
              .map((b) => {
                const pctText = b.disabled
                  ? "disabled"
                  : `${Math.round(Math.max(0, Math.min(1, b.remaining_fraction)) * 100)}%`;
                const desc =
                  b.description ||
                  formatResetCountdown(b.reset_time, b.disabled, "");
                return `
                  <div class="rg-settings-row">
                    <div>
                      <div style="font-weight:500">${escapeHtml(b.name)}</div>
                      ${desc ? `<div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(desc)}</div>` : ""}
                    </div>
                    <div style="display:flex;align-items:center;gap:10px;flex-shrink:0">
                      <span style="font-weight:600;font-size:13px;color:${b.disabled || b.remaining_fraction <= 0 ? "var(--text-muted)" : "var(--text-primary)"}">${escapeHtml(pctText)}</span>
                      ${renderQuotaRingSvg(b.remaining_fraction, b.disabled, 24)}
                    </div>
                  </div>
                `;
              })
              .join("")}
          </div>
        `,
          )
          .join("")
      : "";

  const analyticsHtml = renderTokenAnalyticsSectionHtml(
    state.tokenAnalytics,
    Boolean(aux.usageLoading),
  );
  const rawFallbackHtml =
    !analyticsHtml && aux.usageText
      ? `<div class="rg-code-block"><pre><code>${escapeHtml(aux.usageText)}</code></pre></div>`
      : "";

  return `
    <h2 style="margin:0 0 6px;font-size:18px">Models &amp; Quota</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Models discovered from your authenticated <code>agy</code> CLI plus server quota and local token analytics.
    </p>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>Default Model</div>
        <select id="settings-default-model" class="rg-select-pill" style="background-color:var(--bg-pill)">${modelOpts}</select>
      </div>
      <div class="rg-settings-row">
        <div>Refresh Catalog from <code>agy models</code></div>
        <button type="button" class="rg-btn-secondary" data-action="refresh-models">Refresh Models</button>
      </div>
      <div class="rg-settings-row">
        <div>Quota &amp; Local Token Analytics (<code>agy usage</code>)</div>
        <div style="display:flex;gap:6px">
          <button type="button" class="rg-btn-secondary" data-action="refresh-usage-now">Refresh Quota</button>
          <button type="button" class="rg-btn-primary" data-action="check-usage">Token Analytics</button>
        </div>
      </div>
    </div>
    ${quotaCardsHtml}
    ${analyticsHtml}
    ${rawFallbackHtml}
  `;
}

function renderBrowserTab(state: AppState): string {
  const s = state.settings;
  return `
    <h2 style="margin:0 0 4px;font-size:18px">Browser</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Configure link opening, download folder, and browser subagent preferences.
    </p>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Link Handling</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Open links in</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Choose how web URLs and links in chat messages are opened.</div>
        </div>
        <div class="rg-segmented">
          <button type="button" class="rg-seg-btn${(s.link_open_mode || "side-panel") === "side-panel" ? " is-active" : ""}" data-action="set-link-open-mode" data-link-mode="side-panel">Side Panel</button>
          <button type="button" class="rg-seg-btn${s.link_open_mode === "external" ? " is-active" : ""}" data-action="set-link-open-mode" data-link-mode="external">External Browser</button>
          <button type="button" class="rg-seg-btn${s.link_open_mode === "copy-only" ? " is-active" : ""}" data-action="set-link-open-mode" data-link-mode="copy-only">Copy URL Only</button>
        </div>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Download location</div>
          <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(s.download_dir || "~/Downloads")}</div>
        </div>
        <button type="button" class="rg-btn-secondary" data-action="pick-download-dir">Change...</button>
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Browser Subagent</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div style="flex:1">
          <div style="font-weight:500;margin-bottom:4px">Allowed domains / notes</div>
          <div style="font-size:11.5px;color:var(--text-muted);margin-bottom:8px">Optional domain allowlist passed as guidance for browser automation.</div>
          <div style="display:flex;gap:8px">
            <input id="settings-browser-domains" class="rg-input-field" style="flex:1" placeholder="e.g. github.com, docs.rs" value="${escapeHtml(s.browser_allowed_domains || "")}" />
            <button type="button" class="rg-btn-primary" data-action="save-browser-domains">Save</button>
          </div>
        </div>
      </div>
    </div>
  `;
}

function renderConversationsTab(state: AppState, aux: SettingsAuxOutput): string {
  const c = state.customizations;
  if (!c) {
    return `
      <h2 style="margin:0 0 4px;font-size:18px">Conversations</h2>
      <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
        Scanning global skills, rules, and plugins from <code>~/.gemini</code>...
      </p>
      <button type="button" class="rg-btn-secondary" data-action="refresh-customizations">Scan Customizations</button>
    `;
  }

  const budget = Math.max(1, c.token_budget);
  const rulesPct = ((c.rules_tokens / budget) * 100).toFixed(1);
  const skillsPct = ((c.skills_tokens / budget) * 100).toFixed(1);
  const mcpPct = ((c.mcp_tokens / budget) * 100).toFixed(1);
  const skillsAndMcp = c.skills_tokens + c.mcp_tokens;
  const otherPct = ((skillsAndMcp / budget) * 100).toFixed(1);
  const activeSkillCount = c.skills.filter((sk) => !sk.excluded).length;
  const excludedSkillCount = c.skills.length - activeSkillCount;
  const q = state.skillsQuery.trim().toLowerCase();
  const filteredSkills = q
    ? c.skills.filter(
        (sk) =>
          sk.name.toLowerCase().includes(q) ||
          sk.description.toLowerCase().includes(q),
      )
    : c.skills;

  return `
    <div style="display:flex;align-items:flex-start;justify-content:space-between;gap:12px">
      <div>
        <h2 style="margin:0 0 4px;font-size:18px">Conversations</h2>
        <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
          Active rules, skills, and plugins discovered in <code>~/.gemini</code>.
        </p>
      </div>
      <button type="button" class="rg-btn-secondary" data-action="refresh-customizations">${ICONS.refresh} <span>Refresh</span></button>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Customizations</div>
    <div class="rg-settings-group" style="padding:12px 14px">
      <div style="font-size:11.5px;color:var(--text-muted);margin-bottom:10px">
        Estimated token usage across rules, skill manifests, and lazy MCP indexes. Skills that exceed the 20,000-token context budget are marked Excluded.
      </div>
      <div class="rg-budget-block">
        <div class="rg-budget-row">
          <span>Rules</span>
          <span>${escapeHtml(formatTokenCount(c.rules_tokens))} / ${escapeHtml(formatTokenCount(budget))} tokens (${rulesPct}%)</span>
        </div>
        <div class="rg-budget-track"><div class="rg-budget-fill is-blue" style="width:${Math.min(100, Number(rulesPct))}%"></div></div>
      </div>
      <div class="rg-budget-block" style="margin-top:10px">
        <div class="rg-budget-row">
          <span>Other Customizations (Skills + MCP)</span>
          <span>${escapeHtml(formatTokenCount(skillsAndMcp))} / ${escapeHtml(formatTokenCount(budget))} tokens (${otherPct}%)</span>
        </div>
        <div class="rg-budget-track"><div class="rg-budget-fill is-green" style="width:${Math.min(100, Number(otherPct))}%"></div></div>
      </div>
      <div class="rg-budget-legend">
        <div class="rg-budget-legend-row">
          <span class="rg-legend-label"><span class="rg-legend-dot is-blue"></span><span>Rules (${escapeHtml(formatTokenCount(c.rules_tokens))} tokens)</span></span>
          <span class="rg-legend-meta">${rulesPct}%</span>
        </div>
        <div class="rg-budget-legend-row">
          <span class="rg-legend-label"><span class="rg-legend-dot is-green"></span><span>Skills (${escapeHtml(formatTokenCount(c.skills_tokens))} tokens)</span></span>
          <span class="rg-legend-meta">${skillsPct}% (${activeSkillCount} active${excludedSkillCount > 0 ? `, ${excludedSkillCount} excluded` : ""})</span>
        </div>
        <div class="rg-budget-legend-row">
          <span class="rg-legend-label"><span class="rg-legend-dot is-purple"></span><span>Mcp Tools (${escapeHtml(formatTokenCount(c.mcp_tokens))} tokens)</span></span>
          <span class="rg-legend-meta">${mcpPct}%</span>
        </div>
      </div>
    </div>

    <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;margin:14px 0 8px;flex-wrap:wrap">
      <div style="font-weight:600;font-size:12.5px">Plugins (${c.plugins.length})</div>
      <div style="display:flex;gap:6px;align-items:center">
        <input id="settings-plugin-install-input" class="rg-input-field" style="width:200px;font-size:12px" placeholder="plugin name or git URL..." />
        <button type="button" class="rg-btn-secondary" data-action="manage-plugin" data-plugin-op="install">Install</button>
      </div>
    </div>
    ${aux.pluginStatusText ? `<div style="font-size:11.5px;color:var(--text-secondary);margin:0 0 8px;white-space:pre-wrap">${escapeHtml(aux.pluginStatusText)}</div>` : ""}
    <div class="rg-settings-group">
      ${
        c.plugins.length > 0
          ? c.plugins
              .map(
                (p) => `
          <div class="rg-settings-row">
            <div style="min-width:0;flex:1">
              <div style="display:flex;align-items:center;gap:6px;font-weight:500">
                <span>${escapeHtml(p.name)}</span>
                <span class="rg-status-pill">${escapeHtml(p.source)}</span>
                ${p.version ? `<span style="font-size:11px;color:var(--text-muted)">v${escapeHtml(p.version)}</span>` : ""}
              </div>
              <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(p.description)}</div>
            </div>
            <div style="display:flex;align-items:center;gap:6px;flex-shrink:0">
              <button type="button" class="rg-mini-btn" data-action="manage-plugin" data-plugin-op="validate" data-plugin-name="${escapeHtml(p.name)}">Validate</button>
              <button type="button" class="rg-mini-btn" data-action="manage-plugin" data-plugin-op="uninstall" data-plugin-name="${escapeHtml(p.name)}">Remove</button>
              ${renderSwitch(
                p.enabled,
                "toggle-agy-plugin",
                `data-plugin-name="${escapeHtml(p.name)}" data-plugin-enabled="${p.enabled ? "true" : "false"}"`,
                `Toggle plugin ${p.name}`,
              )}
            </div>
          </div>
        `,
              )
              .join("")
          : `<div class="rg-settings-row"><span style="color:var(--text-muted)">No Antigravity plugins installed in ~/.gemini/config/config.json.</span></div>`
      }
    </div>

    <div style="font-weight:600;font-size:12.5px;margin:14px 0 8px">MCP Servers (${c.mcp_servers?.length ?? 0})</div>
    <div class="rg-settings-group">
      ${
        (c.mcp_servers?.length ?? 0) > 0
          ? c.mcp_servers!
              .map(
                (m) => `
          <div class="rg-settings-row">
            <div style="min-width:0;flex:1">
              <div style="display:flex;align-items:center;gap:6px;font-weight:500">
                <span>${escapeHtml(m.name)}</span>
                <span class="rg-status-pill">${escapeHtml(m.transport)}</span>
                <span class="rg-status-pill">${escapeHtml(m.source)}</span>
              </div>
              <div style="font-size:11.5px;color:var(--text-muted);font-family:var(--font-mono);overflow:hidden;text-overflow:ellipsis">${escapeHtml(`${m.target} ${m.args.join(" ")}`.trim())}</div>
            </div>
            <div style="display:flex;align-items:center;gap:6px;flex-shrink:0">
              <button type="button" class="rg-mini-btn" data-action="mcp-manage" data-mcp-op="${m.enabled ? "disable" : "enable"}" data-mcp-name="${escapeHtml(m.name)}">${m.enabled ? "Disable" : "Enable"}</button>
              <button type="button" class="rg-mini-btn" data-action="mcp-manage" data-mcp-op="remove" data-mcp-name="${escapeHtml(m.name)}">Remove</button>
            </div>
          </div>
        `,
              )
              .join("")
          : `<div class="rg-settings-row"><span style="color:var(--text-muted)">No MCP servers configured.</span></div>`
      }
      <div class="rg-settings-row" style="flex-direction:column;align-items:stretch;gap:8px">
        <div style="font-weight:500;font-size:12px">Add MCP Server</div>
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <input id="mcp-add-name" class="rg-input-field" style="width:140px;font-size:12px" placeholder="Server name" />
          <select id="mcp-add-transport" class="rg-select" style="font-size:12px">
            <option value="stdio">stdio</option>
            <option value="http">http</option>
          </select>
          <input id="mcp-add-target" class="rg-input-field" style="flex:1;min-width:180px;font-size:12px" placeholder="Command + args or https:// URL" />
          <button type="button" class="rg-btn-secondary" data-action="mcp-manage" data-mcp-op="add">Add Server</button>
        </div>
        ${aux.mcpError ? `<div style="font-size:11.5px;color:var(--accent-red)">${escapeHtml(aux.mcpError)}</div>` : ""}
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin:14px 0 8px">Rules &amp; Workflows (${c.rules.length + (c.workflows?.length ?? 0)})</div>
    <div class="rg-settings-group">
      ${
        c.rules.length > 0
          ? c.rules
              .map(
                (r) => `
          <div class="rg-settings-row">
            <div style="min-width:0;flex:1">
              <div style="display:flex;align-items:center;gap:6px;font-weight:500">
                ${
                  r.path
                    ? `<button type="button" class="rg-link-btn" data-action="open-local-file" data-file-path="${escapeHtml(r.path)}" data-close-settings="true">${escapeHtml(r.name)}</button>`
                    : `<span>${escapeHtml(r.name)}</span>`
                }
                <span class="rg-status-pill">${escapeHtml(r.scope)} Rule</span>
              </div>
              <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(r.preview)}</div>
            </div>
            <span style="font-size:11px;color:var(--text-muted);flex-shrink:0">${escapeHtml(formatTokenCount(r.estimated_tokens))} tok</span>
          </div>
        `,
              )
              .join("")
          : `<div class="rg-settings-row"><span style="color:var(--text-muted)">No AGENTS.md or workspace rules found.</span></div>`
      }
      ${(c.workflows ?? [])
        .map(
          (w) => `
          <div class="rg-settings-row">
            <div style="min-width:0;flex:1">
              <div style="display:flex;align-items:center;gap:6px;font-weight:500">
                <button type="button" class="rg-link-btn" data-action="open-local-file" data-file-path="${escapeHtml(w.path)}" data-close-settings="true">/${escapeHtml(w.name)}</button>
                <span class="rg-status-pill">${escapeHtml(w.scope)} Workflow</span>
              </div>
              <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(w.description)}</div>
            </div>
          </div>
        `,
        )
        .join("")}
    </div>

    <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;margin:14px 0 8px;flex-wrap:wrap">
      <div style="font-weight:600;font-size:12.5px">Skills (${filteredSkills.length})</div>
      <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
        <button type="button" class="rg-btn-secondary" data-action="import-skill-folder">+ Folder</button>
        <button type="button" class="rg-btn-secondary" data-action="import-skill-file">+ .zip / SKILL.md</button>
        <button type="button" class="rg-btn-secondary" data-action="toggle-skill-create">+ Create</button>
        <input
          type="search"
          id="settings-skills-search"
          class="rg-search-input"
          style="width:180px"
          placeholder="Filter skills..."
          value="${escapeHtml(state.skillsQuery)}"
        />
      </div>
    </div>
    ${
      aux.skillCreateOpen
        ? `
      <div class="rg-settings-group" style="padding:12px 14px;margin-bottom:10px">
        <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Create New User Skill</div>
        <div style="display:flex;flex-direction:column;gap:8px">
          <input id="skill-create-name" class="rg-input-field" placeholder="Skill slug (e.g. rust-reviewer)" />
          <input id="skill-create-desc" class="rg-input-field" placeholder="Short description (when agent should use it)" />
          <textarea id="skill-create-body" class="rg-input-field" rows="4" placeholder="# Instructions&#10;Write SKILL.md markdown instructions..."></textarea>
          ${aux.skillCreateError ? `<div style="font-size:11.5px;color:var(--accent-red)">${escapeHtml(aux.skillCreateError)}</div>` : ""}
          <div style="display:flex;gap:8px">
            <button type="button" class="rg-btn-primary" data-action="submit-create-skill">Save Skill</button>
            <button type="button" class="rg-btn-secondary" data-action="toggle-skill-create">Cancel</button>
          </div>
        </div>
      </div>
    `
        : aux.skillCreateError
          ? `<div style="font-size:11.5px;color:var(--accent-red);margin-bottom:8px">${escapeHtml(aux.skillCreateError)}</div>`
          : ""
    }
    <div class="rg-settings-group">
      ${
        filteredSkills.length > 0
          ? filteredSkills
              .map(
                (sk) => `
          <div class="rg-settings-row">
            <div style="min-width:0;flex:1">
              <div style="display:flex;align-items:center;gap:6px;font-weight:500;flex-wrap:wrap">
                <button type="button" class="rg-link-btn" data-action="open-skill-doc" data-skill-name="${escapeHtml(sk.name)}" data-close-settings="true">${escapeHtml(sk.name)}</button>
                <span class="rg-status-pill">${escapeHtml(sk.scope)}</span>
                ${sk.excluded ? `<span class="rg-status-pill is-warn">Excluded</span>` : ""}
              </div>
              <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(sk.description)}</div>
            </div>
            <div style="display:flex;align-items:center;gap:6px;flex-shrink:0">
              ${
                sk.scope === "User" ||
                (sk.scope === "Global" &&
                  !sk.path?.includes("/builtin/") &&
                  !sk.path?.includes("\\builtin\\") &&
                  !sk.path?.includes("plugins"))
                  ? `<button type="button" class="rg-mini-btn" data-action="remove-user-skill" data-skill-name="${escapeHtml(sk.name)}">Remove</button>`
                  : ""
              }
              <span style="font-size:11px;color:var(--text-muted)">${escapeHtml(formatTokenCount(sk.estimated_tokens))} tok</span>
            </div>
          </div>
        `,
              )
              .join("")
          : `<div class="rg-settings-row"><span style="color:var(--text-muted)">No matching skills found.</span></div>`
      }
    </div>
  `;
}

function renderProjectsTab(state: AppState): string {
  const rows = state.projects
    .map(
      (p) => `
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">${escapeHtml(p.name)}</div>
          <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(p.path)}</div>
        </div>
        <div style="display:flex;gap:6px">
          <button type="button" class="rg-btn-secondary" data-action="open-project-settings" data-project-id="${escapeHtml(p.id)}">Manage</button>
          <button type="button" class="rg-btn-secondary" data-action="remove-project" data-project-id="${escapeHtml(p.id)}">Remove</button>
        </div>
      </div>
    `,
    )
    .join("");
  return `
    <h2 style="margin:0 0 6px;font-size:18px">Projects</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Manage registered workspace directories. Removing a project preserves its chat transcripts.
    </p>
    <div style="margin-bottom:12px">
      <button type="button" class="rg-btn-primary" data-action="add-project">${ICONS.plus} <span>Add Project Folder</span></button>
    </div>
    <div class="rg-settings-group">
      ${rows || `<div class="rg-settings-row"><span style="color:var(--text-muted)">No projects registered yet.</span></div>`}
    </div>
  `;
}

function renderProjectDetailTab(state: AppState): string {
  const proj = state.projects.find(
    (p) => p.id === state.selectedSettingsProjectId,
  );
  if (!proj) {
    return renderProjectsTab(state);
  }
  const convCount = state.conversations.filter(
    (c) => c.project_id === proj.id,
  ).length;

  return `
    <h2 style="margin:0 0 4px;font-size:18px">${escapeHtml(proj.name)}</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px;font-family:var(--font-mono)">
      ${escapeHtml(proj.path)}
    </p>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Conversations in workspace</div>
          <div style="font-size:11.5px;color:var(--text-muted)">${convCount} conversation(s) linked to this project.</div>
        </div>
        <button type="button" class="rg-btn-primary" data-action="settings-project-new-conv" data-project-id="${escapeHtml(proj.id)}">New Conversation</button>
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Remove project from RustGravity</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Removes the folder entry while keeping your transcripts on disk.</div>
        </div>
        <button type="button" class="rg-btn-danger" data-action="remove-project" data-project-id="${escapeHtml(proj.id)}">Remove Project</button>
      </div>
    </div>
  `;
}

function renderAccountTab(
  state: AppState,
  aux: SettingsAuxOutput,
  authUi?: AuthBannerUiState,
): string {
  const s = state.settings;
  const email =
    state.agyHealth.account_email || state.remoteStatus?.signed_in_email || null;
  const isAuthed = state.agyHealth.authenticated !== false;
  const planText =
    state.agyHealth.plan_label ||
    (isAuthed ? "Google Antigravity (Google OAuth)" : "Not signed in");
  const displayName =
    state.agyHealth.detected_name ||
    (email ? email.split("@")[0] : isAuthed ? "Google Account" : "Not signed in");
  const avatarUrl = state.agyHealth.avatar_url || null;
  const avatarChar = (displayName.trim()[0] || "G").toUpperCase();
  const accountAvatarHtml = avatarUrl
    ? `<img class="rg-profile-avatar-img" src="${escapeHtml(avatarUrl)}" alt="" />`
    : `<span class="rg-profile-avatar">${escapeHtml(avatarChar)}</span>`;

  return `
    <h2 style="margin:0 0 4px;font-size:18px">Account</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Manage your Google OAuth profile, <code>agy</code> CLI authentication, and preferences.
    </p>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">General</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Enable telemetry</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Allow local usage diagnostics preference flag in RustGravity.</div>
        </div>
        ${renderSwitch(Boolean(s.telemetry_enabled), "toggle-telemetry", "", "Enable telemetry")}
      </div>
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Marketing emails</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Preference state synced locally.</div>
        </div>
        ${renderSwitch(Boolean(s.marketing_emails), "toggle-marketing-emails", "", "Marketing emails")}
      </div>
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Account</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Your plan: ${escapeHtml(planText)}</div>
          <div style="font-size:11.5px;color:var(--text-muted)">${isAuthed ? "Authenticated via official agy CLI credentials." : "Sign in to access Antigravity models."}</div>
        </div>
        <button type="button" class="rg-btn-secondary" data-action="refresh-account-status">Refresh</button>
      </div>
      <div class="rg-settings-row">
        <div style="display:flex;align-items:center;gap:10px;min-width:0">
          ${accountAvatarHtml}
          <div style="min-width:0">
            <div style="font-weight:500">${escapeHtml(displayName)}</div>
            <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(email || (isAuthed ? "Signed in (email not exposed by CLI)" : "Not signed in"))}</div>
          </div>
        </div>
        ${
          isAuthed
            ? `<button type="button" class="rg-btn-secondary" data-action="logout-agy">Sign Out</button>`
            : `<button type="button" class="rg-btn-primary" data-action="start-agy-login">${authUi?.busy ? "Starting..." : "Sign In"}</button>`
        }
      </div>
      ${
        !isAuthed && authUi?.loginUrl
          ? `
        <div class="rg-settings-row" style="flex-direction:column;align-items:stretch;gap:8px">
          <div class="rg-code-block" style="margin:0"><pre style="white-space:pre-wrap;word-break:break-all;font-size:11px"><code>${escapeHtml(authUi.loginUrl)}</code></pre></div>
          <div style="display:flex;gap:6px;flex-wrap:wrap">
            <button type="button" class="rg-btn-primary" data-action="copy-login-url">Copy Login Link</button>
            <button type="button" class="rg-btn-secondary" data-action="open-login-url">Open in Browser</button>
          </div>
          <div style="display:flex;gap:6px">
            <input type="text" id="agy-login-code-input" class="rg-input-field" style="flex:1" placeholder="Paste authorization code or callback URL..." value="${escapeHtml(authUi.codeDraft)}" />
            <button type="button" class="rg-btn-primary" data-action="submit-agy-login">Verify</button>
          </div>
        </div>
      `
          : ""
      }
    </div>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Local Cache &amp; Session Data</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Clear UI &amp; Quota Caches</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Clears local <code>models_cache.json</code> and <code>usage_cache.json</code> without deleting transcripts or Google account state.</div>
        </div>
        <button type="button" class="rg-btn-danger" data-action="clear-local-caches">Clear Local Caches</button>
      </div>
    </div>
    ${
      aux.accountStatusText
        ? `<div style="font-size:12px;color:var(--text-secondary);margin-top:8px">${escapeHtml(aux.accountStatusText)}</div>`
        : ""
    }
  `;
}

function renderAboutTab(): string {
  return `
    <h2 style="margin:0 0 6px;font-size:18px">About RustGravity</h2>
    <div class="rg-settings-group" style="padding:14px 16px">
      <div style="font-weight:600;font-size:14px;margin-bottom:6px">
        RustGravity v0.3.3 - Unofficial Desktop UI for Google Antigravity CLI
      </div>
      <p style="margin:6px 0;color:var(--text-secondary)">
        Created by <strong>Mukti</strong> (<code>GPL-3.0-or-later</code>) as a lightweight Tauri v2 desktop frontend designed for Linux (Ubuntu / Debian) and Windows.
      </p>
      <p style="margin:6px 0;color:var(--text-muted);font-size:12px">
        <strong>Attribution &amp; Ownership Disclaimer:</strong> Only this graphical interface shell is authored by Mukti. The underlying AI agent harness, models, authentication, and Remote Control service belong entirely to <strong>Google Antigravity</strong> (<code>agy</code> CLI). RustGravity is an independent, unofficial client and is not affiliated with or endorsed by Google.
      </p>
    </div>
  `;
}

export function renderSettingsModalHtml(
  state: AppState,
  aux: SettingsAuxOutput,
  authUi?: AuthBannerUiState,
): string {
  if (!state.settingsOpen) {
    return "";
  }

  const tabBtn = (id: SettingsTab, label: string) =>
    `<button type="button" class="rg-modal-tab${state.settingsTab === id ? " is-active" : ""}" data-settings-tab="${id}">${escapeHtml(label)}</button>`;

  let contentHtml = "";
  switch (state.settingsTab) {
    case "general":
      contentHtml = renderGeneralTab(state);
      break;
    case "application":
    case "storage":
      contentHtml = renderApplicationTab(state, aux);
      break;
    case "appearance":
      contentHtml = renderAppearanceTab(state);
      break;
    case "shortcuts":
      contentHtml = renderShortcutsTab(state);
      break;
    case "notifications":
      contentHtml = renderNotificationsTab(state);
      break;
    case "models":
      contentHtml = renderModelsTab(state, aux);
      break;
    case "browser":
      contentHtml = renderBrowserTab(state);
      break;
    case "conversations":
      contentHtml = renderConversationsTab(state, aux);
      break;
    case "projects":
      contentHtml = renderProjectsTab(state);
      break;
    case "project-detail":
      contentHtml = renderProjectDetailTab(state);
      break;
    case "account":
      contentHtml = renderAccountTab(state, aux, authUi);
      break;
    default:
      contentHtml = renderAboutTab();
      break;
  }

  const projectNavHtml = state.projects
    .slice(0, 3)
    .map((p) => {
      const active =
        state.settingsTab === "project-detail" &&
        state.selectedSettingsProjectId === p.id;
      return `<button type="button" class="rg-modal-tab${active ? " is-active" : ""}" data-action="open-project-settings" data-project-id="${escapeHtml(p.id)}" title="${escapeHtml(p.path)}">${escapeHtml(p.name)}</button>`;
    })
    .join("");

  const email =
    state.agyHealth.account_email || state.remoteStatus?.signed_in_email || null;
  const profileName =
    state.agyHealth.detected_name ||
    (email ? email.split("@")[0] : state.agyHealth.authenticated === false ? "Not signed in" : "Google Account");
  const profileSub =
    email ||
    (state.agyHealth.authenticated === false
      ? "Not signed in"
      : `agy ${state.agyHealth.version || "CLI"}`);
  const avatarUrl = state.agyHealth.avatar_url || null;
  const avatarChar = (profileName.trim()[0] || "R").toUpperCase();
  const avatarHtml = avatarUrl
    ? `<img class="rg-profile-avatar-img" src="${escapeHtml(avatarUrl)}" alt="" />`
    : `<span class="rg-profile-avatar">${escapeHtml(avatarChar)}</span>`;
  const remoteUrl = resolveRemoteControlUrl(state);
  const qrOverlayHtml = state.remoteQrModalOpen
    ? `
      <div class="rg-qr-modal-backdrop" data-action="close-remote-qr-modal">
        <div class="rg-qr-modal-card" role="dialog" aria-modal="true" aria-label="Open in Remote Control">
          <button type="button" class="rg-icon-btn rg-qr-modal-close" data-action="close-remote-qr-modal" title="Close">${ICONS.close}</button>
          <div class="rg-qr-modal-frame">
            ${renderQrCodeSvg(remoteUrl, 204, "rg-qr-svg-large")}
          </div>
          <div class="rg-qr-modal-title">Open in Remote Control</div>
          <p class="rg-qr-modal-desc">
            Continue your work from another device with Remote Control. Scan the QR code or open the link below.
          </p>
          <div class="rg-qr-url-box">
            <span class="rg-qr-url-text" title="${escapeHtml(remoteUrl)}">${escapeHtml(remoteUrl)}</span>
            <button type="button" class="rg-icon-btn rg-qr-copy-btn" data-action="copy-remote-url" title="${aux.remoteUrlCopied ? "Copied" : "Copy link"}">${aux.remoteUrlCopied ? ICONS.check : ICONS.copy}</button>
          </div>
        </div>
      </div>
    `
    : "";

  return `
    <div class="rg-modal-backdrop" data-action="backdrop-close">
      <div class="rg-modal" role="dialog" aria-modal="true" aria-label="Settings">
        <nav class="rg-modal-nav">
          <div class="rg-modal-nav-scroll">
            <div class="rg-modal-nav-group">
              <div class="rg-modal-nav-title">Settings</div>
              ${tabBtn("general", "General")}
              ${tabBtn("application", "Application")}
              ${tabBtn("appearance", "Appearance")}
              ${tabBtn("shortcuts", "Shortcuts")}
              ${tabBtn("notifications", "Notifications")}
              ${tabBtn("models", "Models & Quota")}
              ${tabBtn("browser", "Browser")}
              ${tabBtn("about", "About")}
            </div>

            <div class="rg-modal-nav-group" style="margin-top:10px">
              <div class="rg-modal-nav-title">Projects</div>
              ${projectNavHtml}
              <button type="button" class="rg-modal-tab${state.settingsTab === "projects" ? " is-active" : ""}" data-settings-tab="projects" style="color:var(--text-muted)">Show All</button>
            </div>

            <div class="rg-modal-nav-group" style="margin-top:10px">
              <div class="rg-modal-nav-title">Not In Project</div>
              ${tabBtn("conversations", "Conversations")}
            </div>
          </div>

          <div class="rg-modal-nav-footer">
            <button type="button" class="rg-modal-tab" data-action="give-feedback">Give Feedback</button>
            <button type="button" class="rg-modal-account-btn${state.settingsTab === "account" ? " is-active" : ""}" data-settings-tab="account" title="Open Account settings">
              ${avatarHtml}
              <span class="rg-profile-text">
                <span class="rg-profile-name">${escapeHtml(profileName)}</span>
                <span class="rg-profile-sub">${escapeHtml(profileSub)}</span>
              </span>
            </button>
          </div>
        </nav>
        <div class="rg-modal-main">
          <button type="button" class="rg-icon-btn rg-modal-close" data-action="close-settings" title="Close (Esc)">${ICONS.close}</button>
          <div class="rg-modal-body" id="settings-modal-body">
            ${contentHtml}
          </div>
        </div>
        ${qrOverlayHtml}
      </div>
    </div>
  `;
}
