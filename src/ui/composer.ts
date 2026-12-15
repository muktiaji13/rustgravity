import { escapeHtml } from "../markdown";
import type { AppState } from "../state";
import type { ExecutionMode } from "../types";
import { ICONS } from "./icons";

export interface SlashCommandItem {
  cmd: string;
  desc: string;
}

export const SLASH_COMMANDS: SlashCommandItem[] = [
  { cmd: "/usage", desc: "Show server quota (%) and local token usage stats" },
  { cmd: "/compact", desc: "Summarize conversation context to save memory" },
  { cmd: "/plan", desc: "Build a step-by-step plan before executing" },
  { cmd: "/boost", desc: "Run deep multi-perspective reasoning on a task" },
  { cmd: "/browser", desc: "Delegate web browsing & UI testing" },
  { cmd: "/schedule", desc: "Schedule a timer or recurring task" },
  { cmd: "/clear", desc: "Start a fresh conversation in this project" },
];

export const MODE_OPTIONS: Array<{ value: ExecutionMode; label: string }> = [
  { value: "request-review", label: "Request Review" },
  { value: "accept-edits", label: "Accept Edits" },
  { value: "plan", label: "Plan" },
  { value: "turbo", label: "Turbo" },
];

export function renderComposerHtml(
  state: AppState,
  draftText: string,
  popoverHtml: string,
): string {
  const activeConv = state.conversations.find(
    (c) => c.local_id === state.activeConversationId,
  );
  const currentModel = activeConv?.model || state.settings.default_model;
  const currentMode = activeConv?.mode || state.settings.default_mode;
  const isBusy = activeConv
    ? Boolean(state.inFlightByConv[activeConv.local_id])
    : false;
  const queued = activeConv
    ? state.queuedPromptsByConv[activeConv.local_id] || []
    : [];

  const queueHtml =
    queued.length > 0
      ? `
      <div class="rg-queue-bar">
        ${queued
          .map(
            (q, idx) => `
          <span class="rg-queue-chip">
            <span>Queued #${idx + 1}: ${escapeHtml(q.slice(0, 42))}${q.length > 42 ? "..." : ""}</span>
            <button type="button" class="rg-mini-btn" data-action="remove-queued" data-queue-idx="${idx}" title="Remove">${ICONS.close}</button>
          </span>
        `,
          )
          .join("")}
      </div>
    `
      : "";

  const modelOptions =
    state.models.length > 0
      ? state.models
      : [
          {
            id: currentModel,
            display_name: "Gemini 4 Carbon (High)",
            family_label: "Gemini 4 Carbon",
            effort: "high",
          },
        ];

  const modelSelectHtml = modelOptions
    .map((m) => {
      const selected = m.id === currentModel ? " selected" : "";
      const label = m.effort
        ? `${m.family_label} ${m.effort.charAt(0).toUpperCase() + m.effort.slice(1)}`
        : m.display_name;
      return `<option value="${escapeHtml(m.id)}" data-effort="${escapeHtml(m.effort || "high")}"${selected}>${escapeHtml(label)}</option>`;
    })
    .join("");

  const modeSelectHtml = MODE_OPTIONS.map((opt) => {
    const selected = opt.value === currentMode ? " selected" : "";
    return `<option value="${opt.value}"${selected}>${escapeHtml(opt.label)}</option>`;
  }).join("");

  const placeholder =
    state.settings.send_key === "ctrl-enter"
      ? "Ask Antigravity anything... (@ file, / command, Ctrl+Enter to send)"
      : "Ask Antigravity anything... (@ file, / command)";

  const showStop = isBusy && draftText.trim().length === 0;

  return `
    <div class="rg-composer-wrap">
      <div class="rg-composer-box">
        <div id="composer-popover-slot">${popoverHtml}</div>
        ${queueHtml}
        <textarea
          id="composer-input"
          class="rg-composer-textarea"
          rows="1"
          placeholder="${escapeHtml(placeholder)}"
        >${escapeHtml(draftText)}</textarea>
        <div class="rg-composer-controls">
          <div class="rg-composer-left">
            <button type="button" class="rg-icon-btn" data-action="attach-file" title="Attach file reference">${ICONS.plus}</button>
            <select id="composer-model-select" class="rg-select-pill" title="Select Model & Effort">
              ${modelSelectHtml}
            </select>
          </div>
          <div class="rg-composer-right">
            <span style="color:var(--text-muted);display:inline-flex;align-items:center" title="Permission Policy">${ICONS.shield}</span>
            <select id="composer-mode-select" class="rg-select-pill" title="Execution & Permission Mode">
              ${modeSelectHtml}
            </select>
            <button
              type="button"
              class="rg-send-circle${showStop ? " is-stop" : ""}"
              data-action="send-or-stop"
              title="${showStop ? "Stop generation" : isBusy && state.settings.queue_mode === "queue" ? "Queue follow-up message" : "Send message"}"
            >${showStop ? ICONS.stop : ICONS.send}</button>
          </div>
        </div>
      </div>
    </div>
  `;
}
