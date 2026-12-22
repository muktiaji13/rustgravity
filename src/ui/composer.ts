import { escapeHtml } from "../markdown";
import type { AppState } from "../state";
import type { ExecutionMode, ModelEntry } from "../types";
import { ICONS } from "./icons";

export interface SlashCommandItem {
  cmd: string;
  desc: string;
}

export interface ModelMenuState {
  open: boolean;
  activeFamily: string | null;
}

export interface ModelGroup {
  familyLabel: string;
  entries: ModelEntry[];
}

const EFFORT_ORDER = ["low", "medium", "high", "xhigh", "max"];
const EFFORT_LABELS: Record<string, string> = {
  low: "Low",
  medium: "Medium",
  high: "High",
  xhigh: "Extra High",
  max: "Max",
};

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

export function formatEffortLabel(effort: string | null): string {
  if (!effort) {
    return "";
  }
  const key = effort.toLowerCase();
  return EFFORT_LABELS[key] ?? effort.charAt(0).toUpperCase() + effort.slice(1);
}

function effortRank(effort: string | null): number {
  if (!effort) {
    return EFFORT_ORDER.length;
  }
  const idx = EFFORT_ORDER.indexOf(effort.toLowerCase());
  return idx >= 0 ? idx : EFFORT_ORDER.length;
}

export function groupModelsByFamily(
  models: ModelEntry[],
  fallbackModelId?: string,
): ModelGroup[] {
  const source: ModelEntry[] =
    models.length > 0
      ? models
      : [
          {
            id: fallbackModelId || "gemini-4-carbon-high",
            display_name: "Gemini 4 Carbon (High)",
            family_label: "Gemini 4 Carbon",
            effort: "high",
          },
        ];

  const grouped = new Map<string, ModelEntry[]>();
  for (const entry of source) {
    const key = entry.family_label || entry.display_name;
    const list = grouped.get(key);
    if (list) {
      list.push(entry);
    } else {
      grouped.set(key, [entry]);
    }
  }

  return Array.from(grouped.entries()).map(([familyLabel, entries]) => ({
    familyLabel,
    entries: [...entries].sort(
      (a, b) => effortRank(a.effort) - effortRank(b.effort),
    ),
  }));
}

function pickGroupDisplayEntry(
  group: ModelGroup,
  currentModel: string,
): ModelEntry {
  const selected = group.entries.find((e) => e.id === currentModel);
  if (selected) {
    return selected;
  }
  const medium = group.entries.find((e) => e.effort?.toLowerCase() === "medium");
  if (medium) {
    return medium;
  }
  return group.entries[group.entries.length - 1];
}

export function renderModelPickerHtml(
  state: AppState,
  currentModel: string,
  menu: ModelMenuState,
): string {
  const groups = groupModelsByFamily(state.models, currentModel);
  const selectedGroup =
    groups.find((g) => g.entries.some((e) => e.id === currentModel)) ?? groups[0];
  const selectedEntry = pickGroupDisplayEntry(selectedGroup, currentModel);
  const triggerEffort = formatEffortLabel(selectedEntry.effort);

  const menuHtml = menu.open
    ? `
      <div class="rg-model-menu" role="menu" aria-label="Select model">
        <div class="rg-model-menu-header">Model</div>
        <div class="rg-model-menu-list">
          ${groups
            .map((group) => {
              const isSelectedGroup = group.entries.some(
                (e) => e.id === currentModel,
              );
              const hasSubmenu = group.entries.length > 1;
              const isExpanded =
                hasSubmenu && menu.activeFamily === group.familyLabel;
              const previewEntry = pickGroupDisplayEntry(group, currentModel);
              const effortText = formatEffortLabel(previewEntry.effort);

              if (hasSubmenu) {
                const submenuHtml = isExpanded
                  ? `
                    <div class="rg-effort-submenu" role="menu" aria-label="Thinking effort">
                      <div class="rg-model-menu-header">Thinking effort</div>
                      ${group.entries
                        .map((entry) => {
                          const isExact = entry.id === currentModel;
                          const label =
                            formatEffortLabel(entry.effort) || entry.display_name;
                          return `
                            <button
                              type="button"
                              role="menuitemradio"
                              aria-checked="${isExact}"
                              class="rg-model-menu-item${isExact ? " is-selected" : ""}"
                              data-action="pick-model-entry"
                              data-model-id="${escapeHtml(entry.id)}"
                              data-model-effort="${escapeHtml(entry.effort || state.settings.default_effort)}"
                            >
                              <span>${escapeHtml(label)}</span>
                              <span class="rg-model-check">${isExact ? ICONS.check : ""}</span>
                            </button>
                          `;
                        })
                        .join("")}
                    </div>
                  `
                  : "";

                return `
                  <div class="rg-model-row-wrap">
                    <button
                      type="button"
                      role="menuitem"
                      aria-haspopup="menu"
                      aria-expanded="${isExpanded}"
                      class="rg-model-menu-item${isSelectedGroup ? " is-selected" : ""}${isExpanded ? " is-expanded" : ""}"
                      data-action="pick-model-family"
                      data-model-family="${escapeHtml(group.familyLabel)}"
                    >
                      <span class="rg-model-item-main">
                        <span class="rg-model-item-name">${escapeHtml(group.familyLabel)}</span>
                        ${effortText ? `<span class="rg-model-item-effort">${escapeHtml(effortText)}</span>` : ""}
                      </span>
                      <span class="rg-model-item-meta">
                        <span class="rg-model-check">${isSelectedGroup ? ICONS.check : ""}</span>
                        ${ICONS.chevronRight}
                      </span>
                    </button>
                    ${submenuHtml}
                  </div>
                `;
              }

              const single = group.entries[0];
              const isExact = single.id === currentModel;
              return `
                <button
                  type="button"
                  role="menuitemradio"
                  aria-checked="${isExact}"
                  class="rg-model-menu-item${isExact ? " is-selected" : ""}"
                  data-action="pick-model-entry"
                  data-model-id="${escapeHtml(single.id)}"
                  data-model-effort="${escapeHtml(single.effort || state.settings.default_effort)}"
                >
                  <span class="rg-model-item-main">
                    <span class="rg-model-item-name">${escapeHtml(group.familyLabel)}</span>
                  </span>
                  <span class="rg-model-item-meta">
                    <span class="rg-model-check">${isExact ? ICONS.check : ""}</span>
                  </span>
                </button>
              `;
            })
            .join("")}
        </div>
        <div class="rg-model-menu-divider"></div>
        <button
          type="button"
          role="menuitem"
          class="rg-model-menu-item rg-model-menu-usage"
          data-action="open-usage"
        >
          <span class="rg-model-item-main">${ICONS.chart}<span>View Usage</span></span>
          ${ICONS.chevronRight}
        </button>
      </div>
    `
    : "";

  return `
    <div class="rg-model-picker">
      <button
        type="button"
        id="composer-model-trigger"
        class="rg-model-pill${menu.open ? " is-open" : ""}"
        data-action="toggle-model-menu"
        aria-haspopup="menu"
        aria-expanded="${menu.open}"
        title="Select model and thinking effort"
      >
        <span class="rg-model-pill-name">${escapeHtml(selectedGroup.familyLabel)}</span>
        ${triggerEffort ? `<span class="rg-model-pill-effort">${escapeHtml(triggerEffort)}</span>` : ""}
        ${ICONS.chevronDown}
      </button>
      ${menuHtml}
    </div>
  `;
}

export function renderComposerHtml(
  state: AppState,
  draftText: string,
  popoverHtml: string,
  modelMenu: ModelMenuState = { open: false, activeFamily: null },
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
            <div id="composer-model-slot">${renderModelPickerHtml(state, currentModel, modelMenu)}</div>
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
