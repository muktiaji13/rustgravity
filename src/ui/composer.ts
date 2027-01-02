import { escapeHtml } from "../markdown";
import { renderComposerHighlightHtml } from "../slash_tokens";
import type { AppState } from "../state";
import type {
  CustomizationsSnapshot,
  ExecutionMode,
  ModelEntry,
  QuotaSnapshot,
} from "../types";
import { ICONS } from "./icons";

export interface SlashCommandItem {
  cmd: string;
  desc: string;
}

export interface SlashMenuEntry {
  kind: "command" | "skill";
  cmd: string;
  name: string;
  desc: string;
  scope?: string;
  excluded?: boolean;
}

export interface ActiveComposerTrigger {
  kind: "slash" | "files";
  startIndex: number;
  endIndex: number;
  query: string;
}

export interface ModelMenuState {
  open: boolean;
  activeSubmenu: string | null;
}

export interface ModelGroup {
  familyLabel: string;
  entries: ModelEntry[];
}

export const USAGE_SUBMENU_KEY = "__usage__";
export const ORCHESTRATOR_SUBMENU_KEY = "__orchestrator__";

const EFFORT_ORDER = ["low", "medium", "high", "xhigh", "max"];
const EFFORT_LABELS: Record<string, string> = {
  low: "Low",
  medium: "Medium",
  high: "High",
  xhigh: "Extra High",
  max: "Max",
};

export const SLASH_POPOVER_PAGE_SIZE = 20;

export const SLASH_COMMANDS: SlashCommandItem[] = [
  { cmd: "/btw", desc: "Ask a quick question without interrupting the main conversation." },
  { cmd: "/goal", desc: "Run until the specified goal is completely finished." },
  { cmd: "/compact", desc: "Compact the conversation now (summarize history to free up the context window)." },
  { cmd: "/schedule", desc: "Run an instruction on a recurring schedule or as a one-time timer." },
  { cmd: "/browser", desc: "Invoke a browser agent for web tasks." },
  { cmd: "/plan", desc: "Plan carefully before executing a task." },
  { cmd: "/grill-me", desc: "Interview me to align on a plan." },
  { cmd: "/teamwork", desc: "Invoke a team of agents to autonomously tackle large projects." },
  { cmd: "/learn", desc: "Reflect on recent successes or corrections to capture reusable skills or rules." },
  { cmd: "/boost", desc: "Invoke the Boost multi-agent orchestrator for complex tasks." },
  { cmd: "/usage", desc: "Show server quota (%) and local token usage stats." },
  { cmd: "/clear", desc: "Start a fresh conversation in this project." },
];

/**
 * Finds an active `/` slash or `@` mention token around the composer caret.
 */
export function extractActiveTrigger(
  text: string,
  cursorPos: number,
): ActiveComposerTrigger | null {
  const safeCursor = Math.max(0, Math.min(cursorPos, text.length));
  let startIndex = safeCursor;
  while (startIndex > 0 && !/\s/.test(text[startIndex - 1])) {
    startIndex--;
  }
  const tokenBeforeCursor = text.slice(startIndex, safeCursor);
  if (tokenBeforeCursor.startsWith("/")) {
    const query = tokenBeforeCursor.slice(1);
    if (query.includes("/")) return null;
    let endIndex = safeCursor;
    while (
      endIndex < text.length &&
      !/\s/.test(text[endIndex]) &&
      text[endIndex] !== "/"
    ) {
      endIndex++;
    }
    return { kind: "slash", startIndex, endIndex, query };
  }
  if (tokenBeforeCursor.startsWith("@")) {
    let endIndex = safeCursor;
    while (endIndex < text.length && !/\s/.test(text[endIndex])) {
      endIndex++;
    }
    return {
      kind: "files",
      startIndex,
      endIndex,
      query: tokenBeforeCursor.slice(1),
    };
  }
  return null;
}

/**
 * Combines built-in Antigravity slash commands and installed skills, ranking
 * prefix matches ahead of substring and description matches.
 */
export function buildSlashAutocompleteItems(
  rawQuery: string,
  customizations: CustomizationsSnapshot | null,
): SlashMenuEntry[] {
  const q = rawQuery.replace(/^\/+/, "").trim().toLowerCase();
  const cmdNames = new Set<string>();
  const commands: SlashMenuEntry[] = SLASH_COMMANDS.map((c) => {
    const name = c.cmd.replace(/^\/+/, "");
    cmdNames.add(name.toLowerCase());
    return { kind: "command", cmd: c.cmd, name, desc: c.desc };
  });

  const skills: SlashMenuEntry[] = [...(customizations?.skills ?? [])]
    .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()))
    .filter((s) => !cmdNames.has(s.name.toLowerCase()))
    .map((s) => ({
      kind: "skill",
      cmd: `/${s.name}`,
      name: s.name,
      desc: s.description || "Installed Antigravity skill",
      scope: s.scope,
      excluded: s.excluded,
    }));

  const allEntries = [...commands, ...skills];
  if (!q) {
    return allEntries;
  }

  return allEntries
    .map((entry, idx) => {
      const nameLower = entry.name.toLowerCase();
      const descLower = entry.desc.toLowerCase();
      const tier = nameLower.startsWith(q)
        ? 0
        : nameLower.includes(q)
          ? 1
          : descLower.includes(q)
            ? 2
            : -1;
      return { entry, tier, idx };
    })
    .filter((row) => row.tier >= 0)
    .sort((a, b) => a.tier - b.tier || a.idx - b.idx)
    .map((row) => row.entry);
}

export const MODE_OPTIONS: Array<{
  value: ExecutionMode;
  label: string;
  desc: string;
  icon: keyof typeof ICONS;
}> = [
  {
    value: "request-review",
    label: "Request Review",
    desc: "Every command requires approval.",
    icon: "eye",
  },
  {
    value: "accept-edits",
    label: "Accept Edits",
    desc: "Ask before sensitive operations.",
    icon: "lock",
  },
  {
    value: "plan",
    label: "Plan",
    desc: "Write an implementation plan before editing.",
    icon: "layers",
  },
  {
    value: "turbo",
    label: "Turbo",
    desc: "Run all commands without restrictions.",
    icon: "zap",
  },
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

function formatOrchestratorVariant(entry: ModelEntry): string {
  const m = entry.display_name.match(/^Orchestrator\s*\(([^)]+)\)$/i);
  if (!m) {
    return entry.display_name;
  }
  const inner = m[1].trim();
  return /^(Neon|Carbon|Helium|Hydrogen)$/i.test(inner)
    ? `Gemini ${inner}`
    : inner;
}

function isOrchestratorGroup(group: ModelGroup): boolean {
  return (
    group.entries.length === 1 &&
    /^Orchestrator\s*\([^)]+\)$/i.test(group.familyLabel)
  );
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

export function renderQuotaRingSvg(
  remainingFraction: number,
  disabled = false,
  size = 14,
): string {
  const clamped = disabled
    ? 0
    : Math.max(0, Math.min(1, Number.isFinite(remainingFraction) ? remainingFraction : 0));
  const strokeWidth = size >= 20 ? 2.4 : 2;
  const cx = size / 2;
  const radius = (size - strokeWidth) / 2;
  const circ = 2 * Math.PI * radius;
  const dash = (clamped * circ).toFixed(2);
  const color =
    clamped <= 0
      ? "var(--text-muted)"
      : clamped <= 0.25
        ? "var(--accent-amber)"
        : "var(--accent-green)";

  return `<svg class="rg-quota-ring" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}" aria-hidden="true"><circle cx="${cx}" cy="${cx}" r="${radius.toFixed(2)}" fill="none" stroke="rgba(255,255,255,0.12)" stroke-width="${strokeWidth}"/><circle cx="${cx}" cy="${cx}" r="${radius.toFixed(2)}" fill="none" stroke="${color}" stroke-width="${strokeWidth}" stroke-linecap="round" stroke-dasharray="${dash} ${circ.toFixed(2)}" transform="rotate(-90 ${cx} ${cx})"/></svg>`;
}

export function formatResetCountdown(
  resetTime: string | null,
  disabled: boolean,
  fallbackDesc = "",
): string {
  if (disabled) {
    return "Weekly limit reached";
  }
  if (resetTime) {
    const targetMs = Date.parse(resetTime);
    if (Number.isFinite(targetMs)) {
      const diffMs = targetMs - Date.now();
      if (diffMs <= 60_000) {
        return "Resets soon";
      }
      const totalMins = Math.floor(diffMs / 60_000);
      const totalHours = Math.floor(totalMins / 60);
      const days = Math.floor(totalHours / 24);
      const remHours = totalHours % 24;
      const remMins = totalMins % 60;
      if (days > 0) {
        return `Resets in ${days}d ${remHours}h`;
      }
      if (totalHours > 0) {
        return `Resets in ${totalHours}h ${remMins}m`;
      }
      return `Resets in ${totalMins}m`;
    }
  }
  return fallbackDesc;
}

function renderUsageHoverCardHtml(
  snapshot: QuotaSnapshot | null,
  busy: boolean,
): string {
  if (!snapshot) {
    return `
      <div class="rg-effort-submenu rg-usage-submenu" role="region" aria-label="Usage">
        <div class="rg-model-menu-header">Usage</div>
        <div class="rg-usage-empty">${busy ? "Loading quota..." : "Hover or click View Usage to check quota"}</div>
      </div>
    `;
  }

  if (snapshot.groups.length === 0) {
    return `
      <div class="rg-effort-submenu rg-usage-submenu" role="region" aria-label="Usage">
        <div class="rg-model-menu-header">Usage</div>
        <pre class="rg-usage-raw">${escapeHtml(snapshot.raw_text || "No quota data yet")}</pre>
      </div>
    `;
  }

  const groupsHtml = snapshot.groups
    .map(
      (g) => `
      <div class="rg-usage-group">
        <div class="rg-usage-group-title">${escapeHtml(g.name)}</div>
        ${g.buckets
          .map((b) => {
            const pct = b.disabled
              ? "disabled"
              : `${Math.round(Math.max(0, Math.min(1, b.remaining_fraction)) * 100)}% left`;
            const windowLabel =
              b.window === "weekly"
                ? "Weekly limit"
                : b.window === "5h"
                  ? "5h limit"
                  : b.name;
            const resetLabel = formatResetCountdown(
              b.reset_time,
              b.disabled,
              "",
            );
            return `
              <div class="rg-usage-row">
                <div class="rg-usage-row-left">
                  <div class="rg-usage-window">${escapeHtml(windowLabel)}</div>
                  ${resetLabel ? `<div class="rg-usage-reset">${escapeHtml(resetLabel)}</div>` : ""}
                </div>
                <div class="rg-usage-row-right">
                  <span class="rg-usage-pct${b.disabled || b.remaining_fraction <= 0 ? " is-empty" : ""}">${escapeHtml(pct)}</span>
                  ${renderQuotaRingSvg(b.remaining_fraction, b.disabled, 14)}
                </div>
              </div>
            `;
          })
          .join("")}
      </div>
    `,
    )
    .join("");

  return `
    <div class="rg-effort-submenu rg-usage-submenu" role="region" aria-label="Usage">
      <div class="rg-model-menu-header" style="display:flex;justify-content:space-between;align-items:center">
        <span>Usage</span>
        ${busy ? `<span style="font-weight:400;opacity:0.75">Refreshing...</span>` : ""}
      </div>
      ${groupsHtml}
    </div>
  `;
}

export function resolveModelSelectionId(
  models: ModelEntry[],
  modelId: string,
  effort?: string | null,
): string {
  if (models.some((m) => m.id === modelId)) {
    return modelId;
  }
  const eff = effort?.trim().toLowerCase();
  if (eff) {
    const withEffort = models.find((m) => m.id === `${modelId}-${eff}`);
    if (withEffort) {
      return withEffort.id;
    }
  }
  const byPrefix = models.find((m) => m.id.startsWith(`${modelId}-`));
  return byPrefix ? byPrefix.id : modelId;
}

export function resolveInitialModelSubmenu(
  models: ModelEntry[],
  currentModel: string,
  currentEffort = "",
): string | null {
  const effectiveModel = resolveModelSelectionId(
    models,
    currentModel,
    currentEffort,
  );
  const groups = groupModelsByFamily(models, effectiveModel);
  const selectedGroup = groups.find((g) =>
    g.entries.some((e) => e.id === effectiveModel),
  );
  if (!selectedGroup) {
    return null;
  }
  if (isOrchestratorGroup(selectedGroup)) {
    return ORCHESTRATOR_SUBMENU_KEY;
  }
  return selectedGroup.entries.length > 1 ? selectedGroup.familyLabel : null;
}

export function renderModelPickerHtml(
  state: AppState,
  currentModel: string,
  menu: ModelMenuState,
  usageBusy = false,
  currentEffort = "",
): string {
  const effectiveModel = resolveModelSelectionId(
    state.models,
    currentModel,
    currentEffort,
  );
  const rawGroups = groupModelsByFamily(state.models, effectiveModel);
  const orchestratorEntries: ModelEntry[] = [];
  let orchestratorInsertAt = -1;
  const nonOrchGroups: ModelGroup[] = [];

  for (const g of rawGroups) {
    if (isOrchestratorGroup(g)) {
      if (orchestratorInsertAt < 0) {
        orchestratorInsertAt = nonOrchGroups.length;
      }
      orchestratorEntries.push(g.entries[0]);
    } else {
      nonOrchGroups.push(g);
    }
  }

  type MenuItem =
    | { kind: "family"; group: ModelGroup }
    | { kind: "orchestrator"; entries: ModelEntry[] };

  const items: MenuItem[] = nonOrchGroups.map((group) => ({
    kind: "family",
    group,
  }));
  if (orchestratorEntries.length > 0) {
    items.splice(
      orchestratorInsertAt >= 0 ? orchestratorInsertAt : items.length,
      0,
      { kind: "orchestrator", entries: orchestratorEntries },
    );
  }

  const selectedOrch = orchestratorEntries.find((e) => e.id === effectiveModel);
  const selectedGroup =
    rawGroups.find((g) => g.entries.some((e) => e.id === effectiveModel)) ??
    rawGroups[0];
  const selectedEntry = pickGroupDisplayEntry(selectedGroup, effectiveModel);
  const triggerPrimary = selectedOrch
    ? "Orchestrator"
    : selectedGroup.familyLabel;
  const triggerSecondary = selectedOrch
    ? formatOrchestratorVariant(selectedOrch)
    : formatEffortLabel(selectedEntry.effort);

  const menuHtml = menu.open
    ? `
      <div class="rg-model-menu" role="menu" aria-label="Select model">
        <div class="rg-model-menu-header">Model</div>
        <div class="rg-model-menu-list">
          ${items
            .map((item) => {
              if (item.kind === "orchestrator") {
                const isSelectedGroup = item.entries.some(
                  (e) => e.id === effectiveModel,
                );
                const isExpanded =
                  menu.activeSubmenu === ORCHESTRATOR_SUBMENU_KEY;
                const displayEntry =
                  selectedOrch ??
                  item.entries.find((e) => e.id === "gemini-pro-orchestrator") ??
                  item.entries[0];
                const variantLabel = formatOrchestratorVariant(displayEntry);
                const submenuHtml = isExpanded
                  ? `
                    <div class="rg-effort-submenu" role="menu" aria-label="Orchestrator model">
                      <div class="rg-model-menu-header">Orchestrator</div>
                      ${item.entries
                        .map((entry) => {
                          const isExact = entry.id === effectiveModel;
                          const label = formatOrchestratorVariant(entry);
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
                      data-action="pick-model-submenu"
                      data-model-submenu="${ORCHESTRATOR_SUBMENU_KEY}"
                    >
                      <span class="rg-model-item-main">
                        <span class="rg-model-item-name">Orchestrator</span>
                        <span class="rg-model-item-effort">${escapeHtml(variantLabel)}</span>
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

              const { group } = item;
              const isSelectedGroup = group.entries.some(
                (e) => e.id === effectiveModel,
              );
              const hasSubmenu = group.entries.length > 1;
              const isExpanded =
                hasSubmenu && menu.activeSubmenu === group.familyLabel;
              const previewEntry = pickGroupDisplayEntry(group, effectiveModel);
              const effortText = formatEffortLabel(previewEntry.effort);

              if (hasSubmenu) {
                const submenuHtml = isExpanded
                  ? `
                    <div class="rg-effort-submenu" role="menu" aria-label="Thinking effort">
                      <div class="rg-model-menu-header">Thinking effort</div>
                      ${group.entries
                        .map((entry) => {
                          const isExact = entry.id === effectiveModel;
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
              const isExact = single.id === effectiveModel;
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
        <div class="rg-model-row-wrap">
          <button
            type="button"
            role="menuitem"
            aria-haspopup="region"
            aria-expanded="${menu.activeSubmenu === USAGE_SUBMENU_KEY}"
            class="rg-model-menu-item rg-model-menu-usage${menu.activeSubmenu === USAGE_SUBMENU_KEY ? " is-expanded" : ""}"
            data-action="open-usage"
            data-model-submenu="${USAGE_SUBMENU_KEY}"
          >
            <span class="rg-model-item-main">${ICONS.chart}<span>View Usage</span></span>
            ${ICONS.chevronRight}
          </button>
          ${menu.activeSubmenu === USAGE_SUBMENU_KEY ? renderUsageHoverCardHtml(state.usageSnapshot, usageBusy) : ""}
        </div>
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
        <span class="rg-model-pill-name">${escapeHtml(triggerPrimary)}</span>
        ${triggerSecondary ? `<span class="rg-model-pill-effort">${escapeHtml(triggerSecondary)}</span>` : ""}
        ${ICONS.chevronDown}
      </button>
      ${menuHtml}
    </div>
  `;
}

function resolveComposerErrorLog(state: AppState): string | null {
  const activeConv = state.conversations.find(
    (c) => c.local_id === state.activeConversationId,
  );
  if (!activeConv) {
    return null;
  }
  const rawErr = state.lastErrorByConv[activeConv.local_id];
  if (!rawErr || !rawErr.trim()) {
    return null;
  }
  const parts: string[] = [rawErr.trim()];
  const tr = state.transcripts[activeConv.local_id];
  const lastTurn = tr?.turns[tr.turns.length - 1];
  if (lastTurn) {
    for (const s of lastTurn.steps) {
      if (s.status === "error" && s.kind !== "permission-denied") {
        if (s.error_message && !rawErr.includes(s.error_message)) {
          parts.push(
            `${s.tool_name ? `[${s.tool_name}] ` : ""}${s.error_message.trim()}`,
          );
        }
        if (s.tool_output && s.tool_output.trim() && !rawErr.includes(s.tool_output.trim())) {
          parts.push(s.tool_output.trim());
        }
      }
    }
  }
  return parts.join("\n\n");
}

export function renderComposerHtml(
  state: AppState,
  draftText: string,
  popoverHtml: string,
  modelMenu: ModelMenuState = { open: false, activeSubmenu: null },
  usageBusy = false,
  modeMenuOpen = false,
  contextMenuOpen = false,
): string {
  const activeConv = state.conversations.find(
    (c) => c.local_id === state.activeConversationId,
  );
  const currentModel = activeConv?.model || state.settings.default_model;
  const currentEffort = activeConv?.effort || state.settings.default_effort;
  const currentMode = activeConv?.mode || state.settings.default_mode;
  const activeModeOpt =
    MODE_OPTIONS.find((opt) => opt.value === currentMode) ?? MODE_OPTIONS[0];
  const isBusy = activeConv
    ? Boolean(
        state.inFlightByConv[activeConv.local_id] ||
          state.bgActivityByConv[activeConv.local_id]?.holding,
      )
    : false;
  const queued = activeConv
    ? state.queuedPromptsByConv[activeConv.local_id] || []
    : [];
  const stashedDrafts = activeConv
    ? state.stashedDraftsByConv[activeConv.local_id] || []
    : [];
  const latestStashed =
    stashedDrafts.length > 0 ? stashedDrafts[stashedDrafts.length - 1] : null;
  const errorLogText = resolveComposerErrorLog(state);

  const errorCardHtml = errorLogText
    ? `
      <div class="rg-composer-error-card" role="alert">
        <div class="rg-composer-error-top">
          <span class="rg-composer-error-icon" aria-hidden="true">${ICONS.alertCircle}</span>
          <div class="rg-composer-error-content">
            <div class="rg-composer-error-title">Agent stopped due to an error</div>
            <pre class="rg-composer-error-log" id="composer-error-log-text">${escapeHtml(errorLogText)}</pre>
          </div>
          <button
            type="button"
            class="rg-mini-btn rg-composer-error-dismiss"
            data-action="dismiss-conv-error"
            title="Dismiss error"
            aria-label="Dismiss error"
          >${ICONS.close}</button>
        </div>
        <div class="rg-composer-error-actions">
          <button
            type="button"
            class="rg-btn-secondary rg-error-copy-btn"
            data-action="copy-error-log"
            title="Copy error log"
          >${ICONS.copy}<span>Copy log</span></button>
          <button
            type="button"
            class="rg-btn-primary rg-error-retry-btn"
            data-action="retry-failed-turn"
            title="Retry failed message"
          >${ICONS.refresh}<span>Retry</span></button>
        </div>
      </div>
    `
    : "";

  const queueHtml =
    queued.length > 0
      ? `
      <div class="rg-queue-panel">
        <div class="rg-queue-header">
          <span>Queued (${queued.length})</span>
        </div>
        <div class="rg-queue-list">
          ${queued
            .map(
              (q, idx) => `
            <div class="rg-queue-item" data-queue-idx="${idx}">
              <span class="rg-queue-badge">Queued #${idx + 1}</span>
              <span class="rg-queue-item-text" title="${escapeHtml(q)}">${escapeHtml(q)}</span>
              <div class="rg-queue-item-actions">
                <button type="button" class="rg-mini-btn" data-action="edit-queued" data-queue-idx="${idx}" title="Edit queued message" aria-label="Edit queued message">${ICONS.edit}</button>
                <button type="button" class="rg-mini-btn rg-mini-btn-danger" data-action="remove-queued" data-queue-idx="${idx}" title="Delete queued message" aria-label="Delete queued message">${ICONS.trash}</button>
              </div>
            </div>
          `,
            )
            .join("")}
        </div>
      </div>
    `
      : "";

  const draftStashHtml =
    latestStashed !== null
      ? `
      <div class="rg-draft-stash-bar">
        <span class="rg-draft-stash-label">${stashedDrafts.length > 1 ? `Stashed drafts (${stashedDrafts.length}):` : "Stashed draft:"}</span>
        <span class="rg-draft-stash-preview">${escapeHtml(latestStashed)}</span>
        <div class="rg-draft-stash-actions">
          <button type="button" class="rg-link-btn" data-action="restore-stashed-draft">Restore</button>
          <button type="button" class="rg-mini-btn" data-action="dismiss-stashed-draft" title="Discard stashed draft" aria-label="Discard stashed draft">${ICONS.close}</button>
        </div>
      </div>
    `
      : "";

  const modeSelectHtml = MODE_OPTIONS.map((opt) => {
    const selected = opt.value === currentMode ? " selected" : "";
    return `<option value="${opt.value}"${selected}>${escapeHtml(opt.label)}</option>`;
  }).join("");

  const modeMenuHtml = modeMenuOpen
    ? `
      <div class="rg-mode-menu" role="menu" aria-label="Execution Mode">
        <div class="rg-model-menu-header">This Conversation</div>
        ${MODE_OPTIONS.map((opt) => {
          const isExact = opt.value === currentMode;
          const isGlobalDefault = opt.value === state.settings.default_mode;
          return `
            <button
              type="button"
              role="menuitemradio"
              aria-checked="${isExact}"
              class="rg-mode-menu-item${isExact ? " is-selected" : ""}"
              data-action="pick-composer-mode"
              data-mode-value="${opt.value}"
            >
              <span class="rg-mode-item-icon">${ICONS[opt.icon]}</span>
              <span class="rg-mode-item-body">
                <span class="rg-mode-item-title-row">
                  <span class="rg-mode-item-title">${escapeHtml(opt.label)}</span>
                  ${isGlobalDefault ? `<span class="rg-mode-default-pill">Default</span>` : ""}
                </span>
                <span class="rg-mode-item-desc">${escapeHtml(opt.desc)}</span>
              </span>
              <span class="rg-model-check">${isExact ? ICONS.check : ""}</span>
            </button>
          `;
        }).join("")}
      </div>
    `
    : "";

  const contextMenuHtml = contextMenuOpen
    ? `
      <div class="rg-context-menu" role="menu" aria-label="Add Context">
        <div class="rg-model-menu-header">Add Context</div>
        <button type="button" role="menuitem" class="rg-model-menu-item" data-action="context-add-files">
          <span class="rg-model-item-main">${ICONS.fileText}<span>Files</span></span>
        </button>
        <button type="button" role="menuitem" class="rg-model-menu-item" data-action="context-add-image">
          <span class="rg-model-item-main">${ICONS.layers}<span>Attach Image</span></span>
        </button>
        <button type="button" role="menuitem" class="rg-model-menu-item" data-action="context-add-folder">
          <span class="rg-model-item-main">${ICONS.folder}<span>Add Context Folder (--add-dir)</span></span>
        </button>
        <button type="button" role="menuitem" class="rg-model-menu-item" data-action="context-add-mentions">
          <span class="rg-model-item-main">${ICONS.atSign}<span>Mentions</span></span>
        </button>
        <button type="button" role="menuitem" class="rg-model-menu-item" data-action="context-add-actions">
          <span class="rg-model-item-main">${ICONS.zap}<span>Actions</span></span>
        </button>
        ${
          (state.customizations?.agents?.length ?? 0) > 0
            ? `<div class="rg-model-menu-divider"></div>
               <div class="rg-model-menu-header">Agent Profile (--agent)</div>
               <button type="button" role="menuitem" class="rg-model-menu-item${!activeConv?.agent ? " is-selected" : ""}" data-action="pick-conv-agent" data-agent-name="">
                 <span class="rg-model-item-main">${ICONS.user}<span>Default Agent</span></span>
               </button>
               ${state.customizations!.agents!.slice(0, 8).map((ag) => `
                 <button type="button" role="menuitem" class="rg-model-menu-item${activeConv?.agent === ag.name ? " is-selected" : ""}" data-action="pick-conv-agent" data-agent-name="${escapeHtml(ag.name)}" title="${escapeHtml(ag.description || ag.name)}">
                   <span class="rg-model-item-main">${ICONS.user}<span>${escapeHtml(ag.name)}</span></span>
                 </button>
               `).join("")}`
            : ""
        }
      </div>
    `
    : "";

  const pendingImgs = activeConv
    ? state.pendingAttachmentsByConv[activeConv.local_id] || []
    : [];
  const attachmentsHtml =
    pendingImgs.length > 0
      ? `
      <div class="rg-composer-attachments">
        ${pendingImgs
          .map(
            (att, idx) => `
          <div class="rg-composer-att-chip">
            <img src="${escapeHtml(att.media_url)}" alt="${escapeHtml(att.display_name)}" class="rg-composer-att-thumb" />
            <span class="rg-composer-att-name">${escapeHtml(att.display_name)}</span>
            <button type="button" class="rg-mini-btn" data-action="remove-composer-attachment" data-att-idx="${idx}" title="Remove attachment">${ICONS.close}</button>
          </div>
        `,
          )
          .join("")}
      </div>
    `
      : "";

  const extraContextBadges =
    (activeConv?.additional_dirs?.length ?? 0) > 0 || activeConv?.agent
      ? `
      <div class="rg-composer-context-chips">
        ${
          activeConv?.agent
            ? `<span class="rg-context-chip">Agent: ${escapeHtml(activeConv.agent)} <button type="button" class="rg-mini-btn" data-action="pick-conv-agent" data-agent-name="" title="Clear agent">${ICONS.close}</button></span>`
            : ""
        }
        ${(activeConv?.additional_dirs || []).map(
          (dir) => `
          <span class="rg-context-chip" title="${escapeHtml(dir)}">${ICONS.folder}<span>${escapeHtml(dir.split(/[\\/]/).filter(Boolean).pop() || dir)}</span> <button type="button" class="rg-mini-btn" data-action="remove-conv-extra-dir" data-dir-path="${escapeHtml(dir)}" title="Remove folder">${ICONS.close}</button></span>
        `,
        ).join("")}
      </div>
    `
      : "";

  const placeholder =
    state.settings.send_key === "ctrl-enter"
      ? "Ask Antigravity anything... (@ file, / command, Ctrl+Enter to send)"
      : "Ask Antigravity anything... (@ file, / command)";

  const showStop = isBusy && draftText.trim().length === 0;

  return `
    <div class="rg-composer-wrap">
      ${errorCardHtml}
      ${queueHtml}
      <div class="rg-composer-box">
        <div id="composer-popover-slot">${popoverHtml}</div>
        ${draftStashHtml}
        ${extraContextBadges}
        ${attachmentsHtml}
        <input type="file" id="composer-image-file-input" accept="image/*" multiple style="display:none" aria-hidden="true" tabindex="-1" />
        <div class="rg-composer-editor-stack${draftText.length > 0 ? " has-text" : ""}" id="composer-editor-stack">
          <div class="rg-composer-highlight" id="composer-highlight-backdrop" aria-hidden="true">${renderComposerHighlightHtml(draftText, state.customizations)}</div>
          <textarea
            id="composer-input"
            class="rg-composer-textarea"
            rows="1"
            placeholder="${escapeHtml(placeholder)}"
          >${escapeHtml(draftText)}</textarea>
        </div>
        <div class="rg-composer-controls">
          <div class="rg-composer-left">
            <div class="rg-context-picker" id="composer-context-slot">
              <button
                type="button"
                class="rg-icon-btn${contextMenuOpen ? " is-open" : ""}"
                data-action="toggle-context-menu"
                aria-haspopup="menu"
                aria-expanded="${contextMenuOpen}"
                title="Add Context"
              >${ICONS.plus}</button>
              ${contextMenuHtml}
            </div>
            <div id="composer-model-slot">${renderModelPickerHtml(state, currentModel, modelMenu, usageBusy, currentEffort)}</div>
          </div>
          <div class="rg-composer-right">
            <div class="rg-mode-picker" id="composer-mode-slot">
              <button
                type="button"
                id="composer-mode-trigger"
                class="rg-mode-pill${modeMenuOpen ? " is-open" : ""}"
                data-action="toggle-mode-menu"
                aria-haspopup="menu"
                aria-expanded="${modeMenuOpen}"
                title="Execution & Permission Mode"
              >
                <span class="rg-mode-pill-icon">${ICONS.shield}</span>
                <span>${escapeHtml(activeModeOpt.label)}</span>
                ${ICONS.chevronDown}
              </button>
              ${modeMenuHtml}
            </div>
            <select id="composer-mode-select" style="display:none" aria-hidden="true" tabindex="-1">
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
