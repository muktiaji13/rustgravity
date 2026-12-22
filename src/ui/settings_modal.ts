import { escapeHtml } from "../markdown";
import type { AppState, SettingsTab } from "../state";
import {
  MODE_OPTIONS,
  formatEffortLabel,
  formatResetCountdown,
  groupModelsByFamily,
  renderQuotaRingSvg,
} from "./composer";
import { ICONS } from "./icons";

export interface SettingsAuxOutput {
  usageText: string;
  maintenanceText: string;
}

export function renderSettingsModalHtml(
  state: AppState,
  aux: SettingsAuxOutput,
): string {
  if (!state.settingsOpen) {
    return "";
  }

  const s = state.settings;
  const tabBtn = (id: SettingsTab, label: string) =>
    `<button type="button" class="rg-modal-tab${state.settingsTab === id ? " is-active" : ""}" data-settings-tab="${id}">${escapeHtml(label)}</button>`;

  let contentHtml = "";

  if (state.settingsTab === "general") {
    const modeOpts = MODE_OPTIONS.map(
      (m) =>
        `<option value="${m.value}"${s.default_mode === m.value ? " selected" : ""}>${escapeHtml(m.label)}</option>`,
    ).join("");
    const remoteRunning = state.remoteStatus?.running ?? false;

    contentHtml = `
      <h2 style="margin:0 0 4px;font-size:18px">General</h2>
      <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
        Configure agent execution, Remote Control, queued message delivery, and permissions.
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
          <div class="rg-layout-card-desc">Full developer interface with Git Files Changed drawer and workspace tools.</div>
        </button>
      </div>

      <div style="font-weight:600;font-size:12.5px;margin-bottom:8px">Permissions &amp; Remote Control</div>
      <div class="rg-settings-group">
        <div class="rg-settings-row">
          <div>
            <div style="font-weight:500">This computer (Default Mode)</div>
            <div style="font-size:11.5px;color:var(--text-muted)">Controls default permission policy for new conversations.</div>
          </div>
          <select id="settings-default-mode" class="rg-select-pill" style="background-color:var(--bg-pill)">
            ${modeOpts}
          </select>
        </div>
        <div class="rg-settings-row">
          <div>
            <div style="font-weight:500">Terminal Sandbox (<code>--sandbox</code>)</div>
            <div style="font-size:11.5px;color:var(--text-muted)">Restrict agent terminal commands when supported by host OS.</div>
          </div>
          <button type="button" class="rg-btn-secondary" data-action="toggle-sandbox">
            ${s.sandbox_enabled ? "Enabled" : "Disabled"}
          </button>
        </div>
        <div class="rg-settings-row">
          <div>
            <div style="font-weight:500">Antigravity Remote Control Daemon</div>
            <div style="font-size:11.5px;color:var(--text-muted)">
              Connect local <code>agy</code> sessions to <code>antigravity.google</code> (${remoteRunning ? "Active" : "Inactive"}).
            </div>
          </div>
          <div style="display:flex;gap:6px">
            <button type="button" class="rg-btn-secondary" data-action="remote-daemon" data-remote-op="status">Check</button>
            <button type="button" class="rg-btn-primary" data-action="remote-daemon" data-remote-op="${remoteRunning ? "stop" : "start"}">
              ${remoteRunning ? "Stop Daemon" : "Start Daemon"}
            </button>
          </div>
        </div>
        <div class="rg-settings-row">
          <div>
            <div style="font-weight:500">Attach <code>--remote-control</code> on Chat Sessions</div>
            <div style="font-size:11.5px;color:var(--text-muted)">Automatically expose spawned chat sessions to Remote Control.</div>
          </div>
          <button type="button" class="rg-btn-secondary" data-action="toggle-session-remote">
            ${s.remote_control_on_session ? "On" : "Off"}
          </button>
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
  } else if (state.settingsTab === "models") {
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

    contentHtml = `
      <h2 style="margin:0 0 6px;font-size:18px">Models &amp; Quota</h2>
      <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
        Models discovered from your authenticated <code>agy</code> CLI plus cached quota &amp; local token analytics.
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
          <div>Quota &amp; Local Token Usage (<code>agy usage</code>)</div>
          <div style="display:flex;gap:6px">
            <button type="button" class="rg-btn-secondary" data-action="refresh-usage-now">Refresh Quota</button>
            <button type="button" class="rg-btn-primary" data-action="check-usage">Token Analytics</button>
          </div>
        </div>
      </div>
      ${quotaCardsHtml}
      ${
        aux.usageText
          ? `<div class="rg-code-block"><pre><code>${escapeHtml(aux.usageText)}</code></pre></div>`
          : ""
      }
    `;
  } else if (state.settingsTab === "storage") {
    contentHtml = `
      <h2 style="margin:0 0 6px;font-size:18px">Storage &amp; CLI Path</h2>
      <p style="margin:0 0 16px;color:var(--text-muted);font-size:12.5px">
        HDD-first local storage keeps transcripts and caches off your root SSD.
      </p>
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
          <div>CLI Saved Conversations Maintenance</div>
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
    `;
  } else if (state.settingsTab === "projects") {
    const rows = state.projects
      .map(
        (p) => `
        <div class="rg-settings-row">
          <div>
            <div style="font-weight:500">${escapeHtml(p.name)}</div>
            <div style="font-size:11.5px;color:var(--text-muted)">${escapeHtml(p.path)}</div>
          </div>
          <button type="button" class="rg-btn-secondary" data-action="remove-project" data-project-id="${escapeHtml(p.id)}">Remove</button>
        </div>
      `,
      )
      .join("");
    contentHtml = `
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
  } else {
    contentHtml = `
      <h2 style="margin:0 0 6px;font-size:18px">About RustGravity</h2>
      <div class="rg-settings-group" style="padding:14px 16px">
        <div style="font-weight:600;font-size:14px;margin-bottom:6px">
          RustGravity v0.1.5 - Unofficial Desktop UI for Google Antigravity CLI
        </div>
        <p style="margin:6px 0;color:var(--text-secondary)">
          Created by <strong>Mukti</strong> (<code>GPL-3.0-or-later</code>) as a lightweight Tauri v2 desktop frontend designed for Linux (MuktOS / Nyarch / Ubuntu / Debian) and Windows.
        </p>
        <p style="margin:6px 0;color:var(--text-muted);font-size:12px">
          <strong>Attribution &amp; Ownership Disclaimer:</strong> Only this graphical interface shell is authored by Mukti. The underlying AI agent harness, models, authentication, and Remote Control service belong entirely to <strong>Google Antigravity</strong> (<code>agy</code> CLI). RustGravity is an independent, unofficial client and is not affiliated with or endorsed by Google.
        </p>
      </div>
    `;
  }

  return `
    <div class="rg-modal-backdrop" data-action="backdrop-close">
      <div class="rg-modal" role="dialog" aria-modal="true" aria-label="Settings">
        <nav class="rg-modal-nav">
          <div class="rg-modal-nav-group">
            <div class="rg-modal-nav-title">Settings</div>
            ${tabBtn("general", "General")}
            ${tabBtn("models", "Models & Quota")}
            ${tabBtn("storage", "Storage & CLI")}
            ${tabBtn("projects", "Projects")}
            ${tabBtn("about", "About")}
          </div>
          <div class="rg-modal-account">
            <div style="color:var(--text-primary);font-weight:500">agy ${escapeHtml(state.agyHealth.version || "CLI")}</div>
            <div>Unofficial UI by Mukti</div>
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
