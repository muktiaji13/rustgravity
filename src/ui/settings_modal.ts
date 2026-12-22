import { escapeHtml } from "../markdown";
import type { AppState, SettingsTab } from "../state";
import type { AuthBannerUiState } from "./chat";
import {
  MODE_OPTIONS,
  formatEffortLabel,
  formatResetCountdown,
  groupModelsByFamily,
  renderQuotaRingSvg,
} from "./composer";
import { ICONS } from "./icons";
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
}

interface ShortcutDef {
  category: "Navigation" | "Conversation" | "Layout Controls";
  label: string;
  keys: string[];
}

const SHORTCUT_DEFS: ShortcutDef[] = [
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
  const deviceName =
    state.remoteStatus?.instance_name ||
    state.agyHealth.detected_name ||
    "local-device";
  const remoteUrl = "https://antigravity.google.com";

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
          <div style="font-size:11.5px;color:var(--text-muted)">Prepare persistent <code>agy</code> stream processes in advance when opening or switching conversations.</div>
        </div>
        ${renderSwitch(s.auto_prewarm !== false, "toggle-auto-prewarm", "", "Auto-prewarm")}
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
          <div class="rg-input-field" style="width:100%;max-width:420px;font-family:var(--font-mono);font-size:12px">${escapeHtml(deviceName)}</div>
          <div style="font-size:11.5px;color:var(--text-muted);margin-top:6px">
            Open <a href="${remoteUrl}">${escapeHtml(remoteUrl)}</a> on another device, or
            <button type="button" class="rg-link-btn" data-action="copy-remote-url">copy link</button>.
          </div>
        </div>
        <div class="rg-qr-badge" title="${remoteUrl}" aria-hidden="true">
          <svg width="58" height="58" viewBox="0 0 29 29" shape-rendering="crispEdges"><rect width="29" height="29" rx="2" fill="#fff"/><path fill="#0b0c0f" d="M2 2h7v7H2zm1 1v5h5V3zm1 1h3v3H4zm16-2h7v7h-7zm1 1v5h5V3zm1 1h3v3h-3zM2 20h7v7H2zm1 1v5h5v-5zm1 1h3v3H4zm7-18h2v2h-2zm3 0h2v2h-2zm-3 3h2v2h-2zm3 2h2v3h-2zm-5 3h3v2h-3zm5 0h2v2h-2zm3 0h3v2h-3zm2 3h2v2h-2zm-5 2h2v3h-2zm3 1h3v2h-3zm-9 2h3v2H7zm4 2h3v3h-3zm5 1h2v3h-2zm3 2h4v2h-4zm-6 3h3v2h-3z"/></svg>
        </div>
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
          <span style="font-family:var(--font-mono);color:var(--text-secondary)">0.2.0</span>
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
  const modelOpts = groupModelsByFamily(state.models, s.default_model)
    .map((group) => {
      const options = group.entries
        .map((m) => {
          const label = formatEffortLabel(m.effort) || m.display_name;
          return `<option value="${escapeHtml(m.id)}"${s.default_model === m.id ? " selected" : ""}>${escapeHtml(group.entries.length > 1 ? `${group.familyLabel} (${label})` : m.display_name)}</option>`;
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
          <div style="font-size:11.5px;color:var(--text-muted)">Choose how external links in chat messages are opened.</div>
        </div>
        <div class="rg-segmented">
          <button type="button" class="rg-seg-btn${(s.link_open_mode || "external") === "external" ? " is-active" : ""}" data-action="set-link-open-mode" data-link-mode="external">External Browser</button>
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

function renderConversationsTab(state: AppState): string {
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
  const skillsAndMcp = c.skills_tokens + c.mcp_tokens;
  const otherPct = ((skillsAndMcp / budget) * 100).toFixed(1);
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
    </div>

    <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;margin:14px 0 8px">
      <div style="font-weight:600;font-size:12.5px">Plugins (${c.plugins.length})</div>
    </div>
    <div class="rg-settings-group">
      ${
        c.plugins.length > 0
          ? c.plugins
              .map(
                (p) => `
          <div class="rg-settings-row">
            <div>
              <div style="display:flex;align-items:center;gap:6px;font-weight:500">
                <span>${escapeHtml(p.name)}</span>
                <span class="rg-status-pill">${escapeHtml(p.source)}</span>
                ${p.version ? `<span style="font-size:11px;color:var(--text-muted)">v${escapeHtml(p.version)}</span>` : ""}
              </div>
              <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(p.description)}</div>
            </div>
            ${renderSwitch(
              p.enabled,
              "toggle-agy-plugin",
              `data-plugin-name="${escapeHtml(p.name)}" data-plugin-enabled="${p.enabled ? "true" : "false"}"`,
              `Toggle plugin ${p.name}`,
            )}
          </div>
        `,
              )
              .join("")
          : `<div class="rg-settings-row"><span style="color:var(--text-muted)">No Antigravity plugins installed in ~/.gemini/config/config.json.</span></div>`
      }
    </div>

    <div style="font-weight:600;font-size:12.5px;margin:14px 0 8px">Rules (${c.rules.length})</div>
    <div class="rg-settings-group">
      ${
        c.rules.length > 0
          ? c.rules
              .map(
                (r) => `
          <div class="rg-settings-row">
            <div>
              <div style="display:flex;align-items:center;gap:6px;font-weight:500">
                <span>${escapeHtml(r.name)}</span>
                <span class="rg-status-pill">${escapeHtml(r.scope)}</span>
              </div>
              <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(r.preview)}</div>
            </div>
            <span style="font-size:11px;color:var(--text-muted);flex-shrink:0">${escapeHtml(formatTokenCount(r.estimated_tokens))} tok</span>
          </div>
        `,
              )
              .join("")
          : `<div class="rg-settings-row"><span style="color:var(--text-muted)">No AGENTS.md rules found.</span></div>`
      }
    </div>

    <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;margin:14px 0 8px">
      <div style="font-weight:600;font-size:12.5px">Skills (${filteredSkills.length})</div>
      <input
        type="search"
        id="settings-skills-search"
        class="rg-search-input"
        style="width:220px"
        placeholder="Filter skills..."
        value="${escapeHtml(state.skillsQuery)}"
      />
    </div>
    <div class="rg-settings-group">
      ${
        filteredSkills.length > 0
          ? filteredSkills
              .slice(0, 60)
              .map(
                (sk) => `
          <div class="rg-settings-row">
            <div>
              <div style="display:flex;align-items:center;gap:6px;font-weight:500">
                <span>${escapeHtml(sk.name)}</span>
                <span class="rg-status-pill">${escapeHtml(sk.scope)}</span>
              </div>
              <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(sk.description)}</div>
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
    s.profile_display_name || state.agyHealth.detected_name || "RustGravity User";

  return `
    <h2 style="margin:0 0 4px;font-size:18px">Account</h2>
    <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
      Manage your local display profile, <code>agy</code> CLI authentication, and preferences.
    </p>

    <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">General</div>
    <div class="rg-settings-group">
      <div class="rg-settings-row">
        <div>
          <div style="font-weight:500">Profile display name</div>
          <div style="font-size:11.5px;color:var(--text-muted)">Shown in the bottom-left Settings profile card.</div>
        </div>
        <div style="display:flex;gap:6px">
          <input id="settings-profile-name" class="rg-input-field" style="min-width:180px" placeholder="Your display name" value="${escapeHtml(displayName)}" />
          <button type="button" class="rg-btn-primary" data-action="save-profile-name">Save</button>
        </div>
      </div>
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
        <div>
          <div style="font-weight:500">Email</div>
          <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(email || (isAuthed ? "Signed in (email not exposed by CLI)" : "Not signed in"))}</div>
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
        RustGravity v0.2.0 - Unofficial Desktop UI for Google Antigravity CLI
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

  const s = state.settings;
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
      contentHtml = renderConversationsTab(state);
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

  const profileName =
    s.profile_display_name || state.agyHealth.detected_name || "RustGravity User";
  const profileSub =
    state.agyHealth.account_email ||
    state.remoteStatus?.signed_in_email ||
    (state.agyHealth.authenticated === false ? "Not signed in" : `agy ${state.agyHealth.version || "CLI"}`);
  const avatarChar = (profileName.trim()[0] || "R").toUpperCase();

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
              <span class="rg-profile-avatar">${escapeHtml(avatarChar)}</span>
              <span class="rg-profile-text">
                <span class="rg-profile-name">${escapeHtml(profileName)}</span>
                <span class="rg-profile-sub">${escapeHtml(profileSub)}</span>
              </span>
            </button>
          </div>
        </nav>
        <div class="rg-modal-body">
          <button type="button" class="rg-icon-btn rg-modal-close" data-action="close-settings" title="Close (Esc)">${ICONS.close}</button>
          ${contentHtml}
        </div>
      </div>
    </div>
  `;
}
