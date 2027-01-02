import { escapeHtml, renderSafeMarkdown } from "../markdown";
import { renderUserPromptWithPillsHtml } from "../slash_tokens";
import {
  type AppState,
  DEFAULT_CHAT_PAGE_SIZE,
  type PendingUndoConfirm,
  formatRelativeAge,
} from "../state";
import type { StepRecord, Transcript, TurnRecord } from "../types";
import { renderFileTypeIconHtml } from "./file_icons";
import { ICONS } from "./icons";
import {
  extractConversationTasks,
  renderConvMoreMenuHtml,
  renderFloatingOverviewHtml,
} from "./overview_panel";
import { renderChatSearchBarHtml } from "./quick_open";

export function stepDomKey(
  turnId: string,
  stepIndex: number,
  kind: string,
): string {
  return `${turnId}:${stepIndex}:${kind}`;
}

export interface ToolStepParts {
  commandLabel: string;
  commandText: string;
  isShellCommand: boolean;
  outputText: string;
  errorText: string;
  isRunning: boolean;
  hasCommand: boolean;
  hasOutput: boolean;
}

export function extractToolStepParts(step: StepRecord): ToolStepParts {
  const parsed = parseParamsRecord(step.tool_params_json);
  const toolRaw = step.tool_name || "tool";
  const toolLower = toolRaw.toLowerCase();
  const isShellCommand =
    toolLower === "run_command" ||
    toolLower === "execute_command" ||
    toolLower === "bash" ||
    toolLower === "command_status";

  let commandLabel = isShellCommand ? "Command" : "Parameters";
  let commandText = "";

  if (isShellCommand) {
    const cmd = pickStr(parsed, ["CommandLine", "command", "cmd"]);
    if (cmd) {
      commandText = `$ ${cmd}`;
    } else if (step.tool_params_json && step.tool_params_json.trim() !== "{}") {
      commandText = step.tool_params_json.trim();
    }
  } else if (toolLower === "schedule") {
    commandLabel = "Schedule";
    const schedParts: string[] = [];
    const dur = pickNum(parsed, ["DurationSeconds", "duration_seconds"]);
    const cron = pickStr(parsed, ["CronExpression", "cron_expression"]);
    const prompt = pickStr(parsed, ["Prompt", "prompt"]);
    const cond = pickStr(parsed, ["TimerCondition", "timer_condition"]);
    if (dur !== null) {
      schedParts.push(`Timer: ${formatElapsedDuration(dur * 1000)} (${dur}s)`);
    }
    if (cron) {
      schedParts.push(`Cron: ${cron}`);
    }
    if (cond && cond !== "never") {
      schedParts.push(`Cancel on: ${cond}`);
    }
    if (prompt) {
      schedParts.push(`Prompt: ${prompt}`);
    }
    commandText =
      schedParts.join("\n") ||
      (step.tool_params_json && step.tool_params_json.trim() !== "{}"
        ? step.tool_params_json.trim()
        : "");
  } else if (parsed && Object.keys(parsed).length > 0) {
    commandText = JSON.stringify(parsed, null, 2);
  } else if (step.tool_params_json && step.tool_params_json.trim() !== "{}") {
    commandText = step.tool_params_json.trim();
  }

  const outputText = step.tool_output || "";
  const errorText = step.error_message ? `Error: ${step.error_message}` : "";
  const hasOutput = outputText.trim().length > 0;

  return {
    commandLabel,
    commandText,
    isShellCommand,
    outputText,
    errorText,
    isRunning: step.status === "active",
    hasCommand: commandText.trim().length > 0,
    hasOutput,
  };
}

export function formatToolStepBody(step: StepRecord): string {
  const parts = extractToolStepParts(step);
  const outBlock = parts.hasOutput
    ? `Output:\n${parts.outputText}`
    : parts.errorText
      ? ""
      : parts.isRunning
        ? "Output:\nRunning — waiting for output..."
        : "Output:\nEmpty log";
  return [parts.commandText, outBlock, parts.errorText]
    .filter((p) => p.length > 0)
    .join("\n\n")
    .trim();
}

export function renderToolStepBodyHtml(step: StepRecord): string {
  const parts = extractToolStepParts(step);
  const cmdHtml = parts.hasCommand
    ? `
      <div class="rg-step-section is-command">
        <div class="rg-step-section-head">${escapeHtml(parts.commandLabel)}</div>
        <pre class="rg-step-section-code">${escapeHtml(parts.commandText)}</pre>
      </div>
    `
    : "";

  const outContentHtml = parts.hasOutput
    ? `<pre class="rg-step-section-code">${escapeHtml(parts.outputText)}</pre>`
    : parts.errorText
      ? ""
      : parts.isRunning
        ? `<div class="rg-step-empty-log is-running">Running — waiting for output...</div>`
        : `<div class="rg-step-empty-log">Empty log</div>`;

  const errHtml = parts.errorText
    ? `<pre class="rg-step-section-code is-error">${escapeHtml(parts.errorText)}</pre>`
    : "";

  return `
    ${cmdHtml}
    <div class="rg-step-section is-output">
      <div class="rg-step-section-head">Output</div>
      ${outContentHtml}
      ${errHtml}
    </div>
  `;
}

export function formatBgTimerCountdown(
  fireAtMs: number | null | undefined,
  nowMs = Date.now(),
): string {
  if (fireAtMs == null) {
    return "waiting";
  }
  const remMs = fireAtMs - nowMs;
  if (remMs <= 1000) {
    return "Firing now...";
  }
  return `${formatElapsedDuration(remMs)} left`;
}

export function formatElapsedDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  if (totalSec < 60) {
    return `${totalSec}s`;
  }
  const mins = Math.floor(totalSec / 60);
  const remSec = totalSec % 60;
  if (mins >= 60) {
    const hours = Math.floor(mins / 60);
    const remMins = mins % 60;
    return remMins > 0 ? `${hours}h ${remMins}m` : `${hours}h`;
  }
  return remSec > 0 ? `${mins}m ${remSec}s` : `${mins}m`;
}

export interface FormattedToolActivity {
  verb: string;
  target: string;
  extBadge: string | null;
  fullTitle: string;
  lineRange: string | null;
  openPath: string | null;
}

function extractFileDisplay(rawPath: string): {
  label: string;
  extBadge: string | null;
} {
  const cleaned = rawPath.trim().replace(/[\\/]+$/, "");
  if (!cleaned) {
    return { label: "", extBadge: null };
  }
  const parts = cleaned.split(/[\\/]/).filter(Boolean);
  const base = parts[parts.length - 1] || cleaned;
  const genericNames = new Set(["skill.md", "index.ts", "index.js", "mod.rs", "readme.md"]);
  const label =
    genericNames.has(base.toLowerCase()) && parts.length >= 2
      ? `${parts[parts.length - 2]}/${base}`
      : base;
  const extMatch = base.match(/\.([a-zA-Z0-9]{1,5})$/);
  const extBadge = extMatch ? extMatch[1].toLowerCase() : null;
  return { label, extBadge };
}

function parseParamsRecord(raw: string | null): Record<string, unknown> | null {
  if (!raw) {
    return null;
  }
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object"
      ? (parsed as Record<string, unknown>)
      : null;
  } catch {
    return null;
  }
}

function pickStr(
  obj: Record<string, unknown> | null,
  keys: string[],
): string {
  if (!obj) {
    return "";
  }
  for (const k of keys) {
    const val = obj[k];
    if (typeof val === "string" && val.trim().length > 0) {
      return val.trim();
    }
  }
  return "";
}

function pickNum(
  obj: Record<string, unknown> | null,
  keys: string[],
): number | null {
  if (!obj) {
    return null;
  }
  for (const k of keys) {
    const val = obj[k];
    if (typeof val === "number" && Number.isFinite(val)) {
      return val;
    }
  }
  return null;
}

export function formatToolActivity(step: StepRecord): FormattedToolActivity {
  const parsed = parseParamsRecord(step.tool_params_json);
  const toolRaw = step.tool_name || "tool";
  const toolLower = toolRaw.toLowerCase();

  const rawPath = pickStr(parsed, [
    "Path",
    "path",
    "AbsolutePath",
    "TargetFile",
    "file_path",
    "FilePath",
    "filename",
    "DirectoryPath",
    "SearchPath",
  ]);
  const startLine = pickNum(parsed, ["StartLine", "start_line"]);
  const endLine = pickNum(parsed, ["EndLine", "end_line"]);
  const lineRange =
    startLine !== null && endLine !== null
      ? `#L${startLine}-${endLine}`
      : startLine !== null
        ? `#L${startLine}`
        : null;

  if (step.kind === "permission-denied") {
    return {
      verb: "Blocked",
      target: toolRaw,
      extBadge: null,
      fullTitle: step.error_message || toolRaw,
      lineRange: null,
      openPath: null,
    };
  }

  if (
    toolLower === "read_file" ||
    toolLower === "view_file" ||
    toolLower === "view_file_outline" ||
    toolLower === "view_code_item"
  ) {
    const { label, extBadge } = extractFileDisplay(rawPath);
    return {
      verb: "Analyzed",
      target: label || toolRaw,
      extBadge,
      fullTitle: rawPath || toolRaw,
      lineRange,
      openPath: rawPath ? `${rawPath}${lineRange || ""}` : null,
    };
  }

  if (
    toolLower === "edit_file" ||
    toolLower === "replace_file_content" ||
    toolLower === "multi_replace_file_content"
  ) {
    const { label, extBadge } = extractFileDisplay(rawPath);
    return {
      verb: "Edited",
      target: label || toolRaw,
      extBadge,
      fullTitle: rawPath || toolRaw,
      lineRange,
      openPath: rawPath ? `${rawPath}${lineRange || ""}` : null,
    };
  }

  if (toolLower === "write_file" || toolLower === "write_to_file") {
    const { label, extBadge } = extractFileDisplay(rawPath);
    return {
      verb: "Created",
      target: label || toolRaw,
      extBadge,
      fullTitle: rawPath || toolRaw,
      lineRange,
      openPath: rawPath ? `${rawPath}${lineRange || ""}` : null,
    };
  }

  if (toolLower === "list_dir") {
    const { label } = extractFileDisplay(rawPath);
    return {
      verb: "Listed",
      target: label || rawPath || ".",
      extBadge: null,
      fullTitle: rawPath || ".",
      lineRange: null,
      openPath: rawPath || null,
    };
  }

  if (toolLower === "grep_search" || toolLower === "find_by_name") {
    const query = pickStr(parsed, ["Query", "query", "Pattern", "pattern"]);
    const target = query || rawPath || toolRaw;
    return {
      verb: "Searched",
      target: target.length > 52 ? `${target.slice(0, 52)}...` : target,
      extBadge: null,
      fullTitle: rawPath ? `${target} (${rawPath})` : target,
      lineRange: null,
      openPath: null,
    };
  }

  if (
    toolLower === "run_command" ||
    toolLower === "execute_command" ||
    toolLower === "bash" ||
    toolLower === "command_status"
  ) {
    const summary = pickStr(parsed, ["toolSummary", "Description"]);
    const cmd = pickStr(parsed, ["CommandLine", "command", "cmd"]);
    const raw = (summary || cmd || step.tool_params_json || toolRaw)
      .replace(/\s+/g, " ")
      .trim();
    const target = raw.length > 60 ? `${raw.slice(0, 60)}...` : raw;
    return {
      verb: "Ran",
      target,
      extBadge: null,
      fullTitle: cmd || raw,
      lineRange: null,
      openPath: null,
    };
  }

  if (toolLower === "search_web") {
    const q = pickStr(parsed, ["query", "Query"]) || toolRaw;
    return {
      verb: "Searched web",
      target: q.length > 52 ? `${q.slice(0, 52)}...` : q,
      extBadge: null,
      fullTitle: q,
      lineRange: null,
      openPath: null,
    };
  }

  if (toolLower === "read_url_content") {
    const u = pickStr(parsed, ["Url", "url"]) || toolRaw;
    return {
      verb: "Read",
      target: u.length > 56 ? `${u.slice(0, 56)}...` : u,
      extBadge: null,
      fullTitle: u,
      lineRange: null,
      openPath: null,
    };
  }

  if (toolLower === "schedule") {
    const dur = pickNum(parsed, ["DurationSeconds", "duration_seconds"]);
    const cron = pickStr(parsed, ["CronExpression", "cron_expression"]);
    const promptRaw = pickStr(parsed, ["Prompt", "prompt"]);
    const prompt = promptRaw.replace(/\s+/g, " ").trim();
    const promptClip =
      prompt.length > 44 ? `${prompt.slice(0, 44)}...` : prompt;
    const timingLabel =
      dur !== null
        ? `${formatElapsedDuration(dur * 1000)} timer`
        : cron
          ? `cron ${cron}`
          : "timer";
    const target = promptClip ? `${timingLabel} · ${promptClip}` : timingLabel;
    return {
      verb: "Scheduled",
      target,
      extBadge: null,
      fullTitle: prompt || step.tool_params_json || toolRaw,
      lineRange: null,
      openPath: null,
    };
  }

  if (toolLower === "manage_task") {
    const action = pickStr(parsed, ["Action", "action"]);
    const taskId = pickStr(parsed, ["TaskId", "task_id"]);
    return {
      verb: action ? `Task ${action}` : "Task",
      target: taskId || toolRaw,
      extBadge: null,
      fullTitle: step.tool_params_json || toolRaw,
      lineRange: null,
      openPath: null,
    };
  }

  if (toolLower === "invoke_subagent" || toolLower === "manage_subagents") {
    const role = pickStr(parsed, ["Role", "role", "TypeName", "Action"]) || toolRaw;
    return {
      verb: "Subagent",
      target: role,
      extBadge: null,
      fullTitle: role,
      lineRange: null,
      openPath: null,
    };
  }

  return {
    verb: "Used",
    target: toolRaw,
    extBadge: null,
    fullTitle: step.tool_params_json || toolRaw,
    lineRange: null,
    openPath: null,
  };
}

export function summarizeActivityGroup(steps: StepRecord[]): string {
  let hasThink = false;
  let hasExplore = false;
  let hasCmd = false;
  let hasEdit = false;
  let hasSubagent = false;
  let hasTimer = false;
  let hasActive = false;

  for (const s of steps) {
    if (s.status === "active") {
      hasActive = true;
    }
    if (s.kind === "thinking") {
      hasThink = true;
      continue;
    }
    const name = (s.tool_name || "").toLowerCase();
    if (
      name === "read_file" ||
      name === "view_file" ||
      name === "view_file_outline" ||
      name === "view_code_item" ||
      name === "list_dir" ||
      name === "grep_search" ||
      name === "find_by_name" ||
      name === "search_web" ||
      name === "read_url_content"
    ) {
      hasExplore = true;
    } else if (
      name === "run_command" ||
      name === "execute_command" ||
      name === "bash" ||
      name === "command_status"
    ) {
      hasCmd = true;
    } else if (
      name === "edit_file" ||
      name === "replace_file_content" ||
      name === "multi_replace_file_content" ||
      name === "write_file" ||
      name === "write_to_file"
    ) {
      hasEdit = true;
    } else if (name === "invoke_subagent" || name === "manage_subagents") {
      hasSubagent = true;
    } else if (name === "schedule" || name === "manage_task") {
      hasTimer = true;
    } else {
      hasExplore = true;
    }
  }

  const parts: string[] = [];
  if (hasExplore && hasEdit) {
    parts.push("Explored and edited files");
  } else {
    if (hasExplore) parts.push("Explored files");
    if (hasEdit) parts.push("Edited files");
  }
  if (hasCmd) parts.push(parts.length > 0 ? "ran commands" : "Ran commands");
  if (hasSubagent) parts.push(parts.length > 0 ? "ran subagents" : "Ran subagents");
  if (hasTimer) parts.push(parts.length > 0 ? "scheduled timers" : "Scheduled timers");

  if (parts.length > 0) {
    return parts.join(", ");
  }
  if (hasThink) {
    return hasActive ? "Thinking" : "Thought process";
  }
  return "Worked on steps";
}

export function formatToolRowLabelHtml(step: StepRecord): string {
  const info = formatToolActivity(step);
  const badgeHtml = info.extBadge
    ? renderFileTypeIconHtml(info.fullTitle || info.target)
    : "";
  const rangeHtml = info.lineRange
    ? `<span class="rg-step-range">${escapeHtml(info.lineRange)}</span>`
    : "";
  const targetInner = `${badgeHtml}<span class="rg-step-target">${escapeHtml(info.target)}</span>${rangeHtml}`;
  const targetHtml = info.openPath
    ? `<button type="button" class="rg-step-file-btn" data-action="open-local-file" data-file-path="${escapeHtml(info.openPath)}" title="Open in Right Side Panel">${targetInner}</button>`
    : targetInner;
  return `<span class="rg-step-verb">${escapeHtml(info.verb)}</span>${targetHtml}`;
}

export function formatThinkingRowLabel(step: StepRecord): string {
  const dur =
    step.duration_seconds != null
      ? ` for ${formatElapsedDuration(Math.max(1000, Math.round(step.duration_seconds * 1000)))}`
      : "";
  return step.status === "active" ? "Thinking..." : `Thought${dur}`;
}

export function formatStepElapsedText(
  step: StepRecord,
  startedAtMs?: number | null,
  nowMs = Date.now(),
): string {
  if (step.status === "active") {
    if (startedAtMs != null && startedAtMs > 0) {
      return formatElapsedDuration(Math.max(0, nowMs - startedAtMs));
    }
    if (step.duration_seconds != null) {
      return formatElapsedDuration(
        Math.max(0, Math.round(step.duration_seconds * 1000)),
      );
    }
    return "0s";
  }
  if (step.duration_seconds != null) {
    return step.duration_seconds >= 1
      ? formatElapsedDuration(Math.round(step.duration_seconds * 1000))
      : `${step.duration_seconds.toFixed(1)}s`;
  }
  return "";
}

function renderActivityStepRow(
  turnId: string,
  step: StepRecord,
  verboseSteps = false,
  stepStartedAtMap: Record<string, number> = {},
): string {
  const domKey = escapeHtml(stepDomKey(turnId, step.step_index, step.kind));
  const rawDomKey = stepDomKey(turnId, step.step_index, step.kind);
  const isActive = step.status === "active";
  const isErr = step.status === "error" || step.kind === "permission-denied";
  const stateIcon = isActive
    ? `<span class="rg-step-state is-active" data-step-status-key="${domKey}"><span class="rg-spinner" aria-hidden="true"></span></span>`
    : isErr
      ? `<span class="rg-step-state is-error" data-step-status-key="${domKey}">${ICONS.shield}</span>`
      : `<span class="rg-step-state" data-step-status-key="${domKey}"></span>`;

  if (step.kind === "thinking") {
    const label = formatThinkingRowLabel(step);
    return `
      <details class="rg-step-row"${isActive || verboseSteps ? " open" : ""}>
        <summary class="rg-step-row-summary">
          <span class="rg-step-row-main">
            ${stateIcon}
            <span class="rg-step-verb" data-step-label-key="${domKey}">${escapeHtml(label)}</span>
          </span>
          <span class="rg-step-row-chevron">${ICONS.chevronRight}</span>
        </summary>
        <div class="rg-step-body" data-step-key="${domKey}">${escapeHtml(step.text)}</div>
      </details>
    `;
  }

  const info = formatToolActivity(step);
  const startedAt = stepStartedAtMap[rawDomKey] ?? null;
  const elapsedText = formatStepElapsedText(step, startedAt);
  const elapsedBadgeHtml =
    elapsedText || isActive
      ? `<span class="rg-step-elapsed${isActive ? " is-live" : ""}" data-step-elapsed-key="${domKey}"${startedAt ? ` data-step-started-at="${startedAt}"` : ""}>${escapeHtml(elapsedText || "0s")}</span>`
      : "";

  return `
    <details class="rg-step-row${isErr ? " is-error" : ""}"${step.kind === "permission-denied" || verboseSteps ? " open" : ""}>
      <summary class="rg-step-row-summary" title="${escapeHtml(info.fullTitle)}">
        <span class="rg-step-row-main">
          ${stateIcon}
          <span class="rg-step-label-text" data-step-label-key="${domKey}">${formatToolRowLabelHtml(step)}</span>
        </span>
        <span class="rg-step-row-right">
          ${elapsedBadgeHtml}
          <button type="button" class="rg-mini-btn rg-step-inspect-btn" data-action="inspect-step-task" data-task-id="live:${domKey}" title="Inspect output in Right Side Panel">Output</button>
          <span class="rg-step-row-chevron">${ICONS.chevronRight}</span>
        </span>
      </summary>
      <div class="rg-step-body is-structured" data-step-key="${domKey}">${renderToolStepBodyHtml(step)}</div>
    </details>
  `;
}

type TurnBlock =
  | { kind: "activity"; steps: StepRecord[] }
  | { kind: "response"; step: StepRecord };

export interface ChecklistStepItem {
  status: string;
  title: string;
}

export interface TurnProgressOverlay {
  checklist: ChecklistStepItem[];
  focus: string | null;
}

function isProgressMetaTool(step: StepRecord): boolean {
  return (
    step.tool_name === "update_steps" || step.tool_name === "update_focus"
  );
}

/**
 * Extracts the latest Antigravity `update_steps` checklist and `update_focus`
 * status text embedded inside a turn's step stream.
 */
export function extractTurnProgressOverlay(
  steps: StepRecord[],
): TurnProgressOverlay {
  let checklist: ChecklistStepItem[] = [];
  let focus: string | null = null;
  for (const s of steps) {
    if (s.tool_name === "update_steps") {
      const params = parseParamsRecord(s.tool_params_json);
      let rawSteps: unknown = params?.steps;
      if (typeof rawSteps === "string") {
        try {
          rawSteps = JSON.parse(rawSteps);
        } catch {
          rawSteps = null;
        }
      }
      if (Array.isArray(rawSteps)) {
        const parsed = rawSteps
          .filter(
            (item): item is Record<string, unknown> =>
              Boolean(item) && typeof item === "object",
          )
          .map((item) => ({
            status:
              typeof item.status === "string"
                ? item.status.toLowerCase()
                : "pending",
            title: typeof item.title === "string" ? item.title.trim() : "",
          }))
          .filter((item) => item.title.length > 0);
        if (parsed.length > 0) {
          checklist = parsed;
        }
      }
    } else if (s.tool_name === "update_focus") {
      const params = parseParamsRecord(s.tool_params_json);
      const rawFocus = params?.focus;
      if (typeof rawFocus === "string") {
        const cleaned = rawFocus.trim().replace(/^"+|"+$/g, "").trim();
        if (cleaned) {
          focus = cleaned;
        }
      }
    }
  }
  return { checklist, focus };
}

function renderChecklistCardHtml(
  checklist: ChecklistStepItem[],
  isTurnRunning: boolean,
): string {
  if (checklist.length === 0) {
    return "";
  }
  const rows = checklist
    .map((item) => {
      let cls = "is-pending";
      let icon = `<span class="rg-check-dot" aria-hidden="true"></span>`;
      if (item.status === "done") {
        cls = "is-done";
        icon = ICONS.check;
      } else if (item.status === "failed" || item.status === "error") {
        cls = "is-error";
        icon = ICONS.close;
      } else if (item.status === "in_progress") {
        if (isTurnRunning) {
          cls = "is-active";
          icon = ICONS.convRunning;
        } else {
          cls = "is-pending";
        }
      } else if (item.status === "skipped") {
        cls = "is-skipped";
      }
      return `
        <div class="rg-check-step ${cls}">
          <span class="rg-check-icon">${icon}</span>
          <span class="rg-check-title">${escapeHtml(item.title)}</span>
        </div>
      `;
    })
    .join("");
  return `<div class="rg-checklist-card">${rows}</div>`;
}

function groupTurnSteps(steps: StepRecord[]): TurnBlock[] {
  const blocks: TurnBlock[] = [];
  let pending: StepRecord[] = [];
  for (const s of steps) {
    if (isProgressMetaTool(s)) {
      continue;
    }
    if (s.kind === "agent-response") {
      if (!s.text || !s.text.trim()) {
        continue;
      }
      if (pending.length > 0) {
        blocks.push({ kind: "activity", steps: pending });
        pending = [];
      }
      blocks.push({ kind: "response", step: s });
    } else {
      pending.push(s);
    }
  }
  if (pending.length > 0) {
    blocks.push({ kind: "activity", steps: pending });
  }
  return blocks;
}

function sumStepsDurationMs(steps: StepRecord[]): number | null {
  let secSum = 0;
  let hasAny = false;
  for (const s of steps) {
    if (s.duration_seconds != null) {
      secSum += s.duration_seconds;
      hasAny = true;
    }
  }
  return hasAny ? Math.max(0, Math.round(secSum * 1000)) : null;
}

function resolveTurnElapsedMs(
  turn: TurnRecord,
  startedAtMs: number | undefined,
  isTurnRunning: boolean,
  recordedDurationMs: number | undefined,
): number | null {
  if (isTurnRunning && startedAtMs) {
    return Math.max(0, Date.now() - startedAtMs);
  }
  if (recordedDurationMs != null) {
    return Math.max(0, recordedDurationMs);
  }
  let secSum = 0;
  let hasAny = false;
  for (const s of turn.steps) {
    if (s.duration_seconds != null) {
      secSum += s.duration_seconds;
      hasAny = true;
    }
  }
  return hasAny ? Math.round(secSum * 1000) : null;
}

export function renderTurn(
  state: AppState,
  convId: string,
  turn: TurnRecord,
  isLatest: boolean,
  turnDurations: Record<string, number> = {},
): string {
  const hasPermissionBlock =
    !state.dismissedDenialTurns[turn.turn_id] &&
    (turn.denied_actions.length > 0 ||
      turn.steps.some((s) => s.kind === "permission-denied"));

  const permissionCardHtml =
    isLatest && hasPermissionBlock
      ? `
      <div class="rg-permission-card">
        <div class="rg-permission-title" style="display:flex;align-items:center;gap:6px">
          ${ICONS.shield}
          <span>Permission required (${escapeHtml(
            turn.denied_actions.join(", ") || "Tool execution blocked in Request Review",
          )})</span>
        </div>
        <div style="font-size:12px;color:var(--text-secondary)">
          Approve this turn to continue on the same Antigravity session:
        </div>
        <div class="rg-permission-actions">
          <button type="button" class="rg-btn-secondary" data-action="approve-retry-edits" data-conv-id="${escapeHtml(convId)}">
            Approve (Accept Edits)
          </button>
          <button type="button" class="rg-btn-primary" data-action="approve-retry-turbo" data-conv-id="${escapeHtml(convId)}">
            Approve Turn (Turbo)
          </button>
          <button type="button" class="rg-btn-secondary" data-action="keep-denied" data-turn-id="${escapeHtml(turn.turn_id)}">
            Keep Denied
          </button>
        </div>
      </div>
    `
      : "";

  const assistantText = turn.steps
    .filter((s) => s.kind === "agent-response")
    .map((s) => s.text)
    .join("\n");

  const tokensInfo = turn.usage
    ? ` | ${turn.usage.total_tokens.toLocaleString()} tokens`
    : "";

  const convMeta = state.conversations.find((c) => c.local_id === convId);
  const isTurnRunning =
    isLatest && Boolean(state.inFlightByConv[convId] || convMeta?.is_running);
  const verbose = state.settings.conversation_steps === "verbose";
  const elapsedMs = resolveTurnElapsedMs(
    turn,
    state.turnStartedAtByConv[convId],
    isTurnRunning,
    turnDurations[turn.turn_id],
  );
  const elapsedText = elapsedMs != null ? formatElapsedDuration(elapsedMs) : "0s";

  const overlay = extractTurnProgressOverlay(turn.steps);
  const checklistHtml = renderChecklistCardHtml(
    overlay.checklist,
    isTurnRunning,
  );
  const blocks = groupTurnSteps(turn.steps);
  let activityCount = 0;
  let lastActivityIdx = -1;
  blocks.forEach((b, i) => {
    if (b.kind === "activity") {
      activityCount += 1;
      lastActivityIdx = i;
    }
  });
  let activityRendered = false;
  const blocksHtml = blocks
    .map((block, blockIdx) => {
      if (block.kind === "response") {
        const domKey = escapeHtml(
          stepDomKey(turn.turn_id, block.step.step_index, block.step.kind),
        );
        return `<div class="rg-markdown" data-step-key="${domKey}">${renderSafeMarkdown(block.step.text)}</div>`;
      }
      const isFirstActivity = !activityRendered;
      activityRendered = true;
      const groupHasActive = block.steps.some((s) => s.status === "active");
      const groupRunning =
        isTurnRunning && (groupHasActive || blockIdx === lastActivityIdx);
      const blockDurMs = sumStepsDurationMs(block.steps);
      const effectiveDurMs =
        activityCount === 1 ? (elapsedMs ?? blockDurMs) : blockDurMs;
      const blockElapsedText =
        effectiveDurMs != null ? formatElapsedDuration(effectiveDurMs) : elapsedText;
      const headerLabel = groupRunning
        ? `Working for <span id="live-turn-group-elapsed">${escapeHtml(elapsedText)}</span>`
        : effectiveDurMs != null
          ? `Worked for ${escapeHtml(blockElapsedText)}`
          : `Worked (${block.steps.length} ${block.steps.length === 1 ? "step" : "steps"})`;
      const openAttr =
        (isTurnRunning && (isFirstActivity || groupHasActive || blockIdx === lastActivityIdx)) ||
        verbose
          ? " open"
          : "";
      return `
        <details class="rg-activity-group${groupRunning ? " is-running" : ""}"${openAttr}>
          <summary class="rg-activity-summary">
            <span class="rg-activity-summary-left">
              ${groupRunning ? `<span class="rg-spinner" aria-hidden="true"></span>` : ""}
              <span>${headerLabel}</span>
            </span>
            <span class="rg-step-row-chevron">${ICONS.chevronDown}</span>
          </summary>
          <div class="rg-activity-body">
            <div class="rg-activity-rows">
              ${block.steps.map((s) => renderActivityStepRow(turn.turn_id, s, verbose, state.stepStartedAtByKey)).join("")}
            </div>
          </div>
        </details>
      `;
    })
    .join("");

  const stallInfo = state.stalledByConv[convId];
  const isStalled = Boolean(isTurnRunning && stallInfo?.isStalled);
  const quietSuffix =
    !isStalled && stallInfo && stallInfo.idleSeconds >= 45
      ? ` (quiet ${stallInfo.idleSeconds}s)`
      : "";
  const liveProgressHtml = isTurnRunning
    ? isStalled
      ? `
      <div class="rg-live-turn-bar is-stalled" id="live-turn-progress-bar" data-turn-id="${escapeHtml(turn.turn_id)}">
        <span class="rg-stall-icon" aria-hidden="true">${ICONS.alertCircle}</span>
        <span class="rg-live-turn-label" id="live-turn-progress-label">No updates for ${escapeHtml(formatElapsedDuration((stallInfo?.idleSeconds || 60) * 1000))} — may be stalled</span>
        <span class="rg-live-turn-elapsed" id="live-turn-elapsed">${escapeHtml(elapsedText)}</span>
        <button type="button" class="rg-mini-btn rg-stall-stop-btn" data-action="stop-stalled-conv" data-conv-id="${escapeHtml(convId)}" title="Force stop stalled session">Stop</button>
      </div>
    `
      : `
      <div class="rg-live-turn-bar" id="live-turn-progress-bar" data-turn-id="${escapeHtml(turn.turn_id)}">
        <span class="rg-spinner" aria-hidden="true"></span>
        <span class="rg-live-turn-label" id="live-turn-progress-label">${escapeHtml(describeLiveTurnProgress(turn) + quietSuffix)}</span>
        <span class="rg-live-turn-elapsed" id="live-turn-elapsed">${escapeHtml(elapsedText)}</span>
      </div>
    `
    : "";

  const copyBtnHtml = isTurnRunning
    ? ""
    : `
          <button
            type="button"
            class="rg-mini-btn"
            style="display:inline-flex;align-items:center;gap:4px"
            data-action="copy-turn"
            data-turn-text="${escapeHtml(assistantText)}"
            title="Copy response"
          >${ICONS.copy}<span>Copy</span></button>
    `;

  const metaSpanHtml = isTurnRunning
    ? ""
    : `<span>${escapeHtml(formatRelativeAge(turn.created_at_ms))}${escapeHtml(tokensInfo)}</span>`;

  const isWakeupTurn = turn.user_text.startsWith("⏱ ");
  const headerHtml = isWakeupTurn
    ? `
      <div class="rg-wakeup-row">
        <span class="rg-wakeup-pill">${escapeHtml(turn.user_text)}</span>
      </div>
    `
    : `
      <div class="rg-user-msg-row">
        <div class="rg-user-msg-actions">
          <button
            type="button"
            class="rg-mini-btn rg-user-copy-btn"
            data-action="copy-turn"
            data-turn-text="${escapeHtml(turn.user_text)}"
            title="Copy message"
          >${ICONS.copy}<span>Copy</span></button>
          <button
            type="button"
            class="rg-mini-btn rg-user-undo-btn"
            data-action="undo-turn"
            data-conv-id="${escapeHtml(convId)}"
            data-turn-id="${escapeHtml(turn.turn_id)}"
            data-user-text="${escapeHtml(turn.user_text)}"
            title="Undo sent message and edit in composer"
          >${ICONS.undo}<span>Undo</span></button>
        </div>
        <div class="rg-user-msg">${renderUserPromptWithPillsHtml(turn.user_text, state.customizations, ICONS.skillBadge)}</div>
      </div>
    `;

  const undoFooterBtnHtml = isWakeupTurn
    ? ""
    : `
          <button
            type="button"
            class="rg-mini-btn rg-undo-turn-btn"
            style="display:inline-flex;align-items:center;gap:4px"
            data-action="undo-turn"
            data-conv-id="${escapeHtml(convId)}"
            data-turn-id="${escapeHtml(turn.turn_id)}"
            data-user-text="${escapeHtml(turn.user_text)}"
            title="Undo sent prompt and edit in composer"
          >${ICONS.undo}<span>Undo</span></button>
    `;

  return `
    <article class="rg-turn" data-turn-id="${escapeHtml(turn.turn_id)}">
      ${headerHtml}
      <div class="rg-assistant-block">
        ${checklistHtml}
        ${blocksHtml}
        ${liveProgressHtml}
        ${permissionCardHtml}
        <div class="rg-turn-footer">
          ${copyBtnHtml}
          ${undoFooterBtnHtml}
          ${metaSpanHtml}
        </div>
      </div>
    </article>
  `;
}

export function describeLiveTurnProgress(turn: TurnRecord): string {
  const overlay = extractTurnProgressOverlay(turn.steps);
  if (overlay.focus) {
    return overlay.focus;
  }
  for (let i = turn.steps.length - 1; i >= 0; i -= 1) {
    const s = turn.steps[i];
    if (isProgressMetaTool(s)) {
      continue;
    }
    if (s.status !== "active") {
      continue;
    }
    if (s.kind === "tool") {
      return s.tool_name ? `Running ${s.tool_name}...` : "Running tool...";
    }
    if (s.kind === "thinking") {
      return "Thinking...";
    }
    if (s.kind === "agent-response") {
      return "Writing response...";
    }
    if (s.kind === "permission-denied") {
      return "Waiting for permission...";
    }
  }
  if (turn.steps.length === 0) {
    return "Starting turn...";
  }
  const last = turn.steps[turn.steps.length - 1];
  if (last.kind === "tool") {
    return last.tool_name
      ? `Processing ${last.tool_name} result...`
      : "Processing tool result...";
  }
  if (last.kind === "thinking") {
    return "Continuing next step...";
  }
  return "Agent is still working...";
}

export interface AuthBannerUiState {
  loginUrl: string | null;
  codeDraft: string;
  busy: boolean;
  error: string | null;
  copied: boolean;
  hasQueuedSend?: boolean;
}

export function renderBgActivityBarHtml(state: AppState, convId: string): string {
  const bg = state.bgActivityByConv[convId];
  if (!bg || !bg.holding) {
    return "";
  }
  const now = Date.now();
  const itemsHtml: string[] = [];
  for (const timer of bg.timers) {
    const countdown = timer.cron_expression
      ? `Cron: ${timer.cron_expression}`
      : formatBgTimerCountdown(timer.fire_at_ms, now);
    itemsHtml.push(`
      <div class="rg-bg-item" data-bg-timer-id="${escapeHtml(timer.id)}">
        <span class="rg-bg-badge">TIMER</span>
        <span class="rg-bg-item-label">${escapeHtml(timer.label)}</span>
        <span class="rg-bg-countdown" data-bg-fire-at="${timer.fire_at_ms != null ? timer.fire_at_ms : ""}">${escapeHtml(countdown)}</span>
      </div>
    `);
  }
  for (const task of bg.tasks) {
    const elapsed = formatElapsedDuration(Math.max(0, now - task.started_at_ms));
    itemsHtml.push(`
      <div class="rg-bg-item" data-bg-task-id="${escapeHtml(task.task_id)}">
        <span class="rg-bg-badge">TASK</span>
        <span class="rg-bg-item-label">${escapeHtml(task.label)}</span>
        <span class="rg-bg-task-elapsed" data-bg-started-at="${task.started_at_ms}">${escapeHtml(elapsed)} running</span>
      </div>
    `);
  }
  if (itemsHtml.length === 0) {
    itemsHtml.push(`
      <div class="rg-bg-item">
        <span class="rg-bg-badge">WAIT</span>
        <span class="rg-bg-item-label">Waiting for scheduled timer / background task...</span>
      </div>
    `);
  }
  return `
    <div class="rg-bg-activity-bar" id="live-bg-activity-bar" data-conv-id="${escapeHtml(convId)}">
      <div class="rg-bg-activity-head">
        <span class="rg-spinner" aria-hidden="true"></span>
        <span class="rg-bg-activity-title">Background timer / task active</span>
        <button type="button" class="rg-mini-btn rg-stall-stop-btn" data-action="stop-bg-conv" data-conv-id="${escapeHtml(convId)}" title="Stop background timers and tasks">Stop</button>
      </div>
      <div class="rg-bg-activity-list">${itemsHtml.join("")}</div>
    </div>
  `;
}

export function renderChatAreaHtml(
  state: AppState,
  authUi?: AuthBannerUiState,
  turnDurations: Record<string, number> = {},
): string {
  const activeConv = state.conversations.find(
    (c) => c.local_id === state.activeConversationId,
  );
  const effectiveProjectId = activeConv
    ? activeConv.project_id
    : state.activeProjectId;
  const activeProj = effectiveProjectId
    ? state.projects.find((p) => p.id === effectiveProjectId)
    : undefined;

  const breadcrumbProj = activeProj ? activeProj.name : "Workspace";
  const breadcrumbConv = activeConv ? activeConv.title : "New Conversation";

  const stickyTopCard = !state.agyHealth.found
    ? `
      <div class="rg-sticky-top-slot">
        <div class="rg-sticky-top-inner">
          <div class="rg-banner-card" style="margin-bottom:10px">
            <h3 style="margin:0 0 6px;font-size:13.5px">Antigravity CLI (<code>agy</code>) Not Found</h3>
            <p style="margin:0 0 8px;color:var(--text-secondary);font-size:12px">
              RustGravity requires Google's official <code>agy</code> CLI binary. Install it or set a custom path in Settings &gt; Storage:
            </p>
            <div class="rg-code-block">
              <pre><code>${escapeHtml(state.agyHealth.install_hint)}</code></pre>
            </div>
          </div>
        </div>
      </div>
    `
    : state.agyHealth.authenticated === false
      ? `
      <div class="rg-sticky-top-slot">
        <div class="rg-sticky-top-inner">
          <div class="rg-banner-card" style="margin-bottom:10px;border-color:rgba(59,130,246,0.5)">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap">
              <div style="display:flex;align-items:center;gap:7px;font-weight:600;font-size:13px">
                ${ICONS.key}
                <span>One-Time Google Sign-In for <code>agy</code> CLI</span>
              </div>
              ${
                !authUi?.loginUrl
                  ? `<button type="button" class="rg-btn-primary" data-action="start-agy-login"${authUi?.busy ? " disabled" : ""}>
                      ${authUi?.busy ? "Generating Link..." : "Sign In (Copy Link / Paste Code)"}
                    </button>`
                  : ""
              }
            </div>
            <p style="margin:6px 0 8px;font-size:12px;color:var(--text-secondary);line-height:1.45">
              ${
                authUi?.hasQueuedSend
                  ? "Sign in once below and your message will be sent automatically (token is saved permanently to local disk):"
                  : "Projects and chat history are loaded. Sign in once to send new messages (saved permanently to local disk):"
              }
            </p>
            ${
              authUi?.loginUrl
                ? `
              <div class="rg-code-block" style="margin-bottom:8px">
                <pre style="white-space:pre-wrap;word-break:break-all;font-size:11px;max-height:68px;overflow-y:auto"><code>${escapeHtml(authUi.loginUrl)}</code></pre>
              </div>
              <div style="display:flex;gap:8px;flex-wrap:wrap;margin-bottom:8px">
                <button type="button" class="rg-btn-primary" data-action="copy-login-url">${authUi.copied ? `${ICONS.check} <span>Link Copied</span>` : `${ICONS.copy} <span>Copy Login Link</span>`}</button>
                <button type="button" class="rg-btn-secondary" data-action="open-login-url">Open in Browser</button>
                <button type="button" class="rg-btn-secondary" data-action="cancel-agy-login">Cancel</button>
              </div>
              <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">
                <input
                  type="text"
                  id="agy-login-code-input"
                  class="rg-input-field"
                  style="flex:1;min-width:220px"
                  placeholder="Paste authorization code or callback URL here..."
                  value="${escapeHtml(authUi.codeDraft)}"
                />
                <button type="button" class="rg-btn-primary" data-action="submit-agy-login"${authUi.busy ? " disabled" : ""}>
                  ${authUi.busy ? "Verifying..." : "Verify & Save"}
                </button>
              </div>
            `
                : ""
            }
            ${
              authUi?.error
                ? `<div style="margin-top:8px;font-size:12px;color:var(--accent-red)">${escapeHtml(authUi.error)}</div>`
                : ""
            }
          </div>
        </div>
      </div>
    `
      : "";

  const transcript = activeConv
    ? state.transcripts[activeConv.local_id]
    : undefined;
  const allTurns = transcript?.turns || [];
  const configuredWindow =
    (activeConv && state.visibleTurnWindowByConv[activeConv.local_id]) ||
    DEFAULT_CHAT_PAGE_SIZE;
  const startOffset =
    !transcript?.has_more_older && allTurns.length > configuredWindow
      ? Math.max(0, allTurns.length - configuredWindow)
      : 0;
  const turns = startOffset > 0 ? allTurns.slice(startOffset) : allTurns;
  const hasMoreOlder = Boolean(transcript?.has_more_older) || startOffset > 0;
  const isLoadingOlder = Boolean(
    activeConv && state.loadingOlderByConv[activeConv.local_id],
  );
  const olderLoaderHtml = renderOlderLoaderHtml(hasMoreOlder, isLoadingOlder);

  const isLoadingTranscript =
    Boolean(activeConv) && state.loadingTranscriptId === activeConv?.local_id;

  const matchSet = state.chatSearch.open
    ? new Set(state.chatSearch.matchIndices)
    : null;
  const activeMatchTurnIdx =
    state.chatSearch.open && state.chatSearch.matchIndices.length > 0
      ? state.chatSearch.matchIndices[
          Math.max(0, Math.min(state.chatSearch.activeMatch, state.chatSearch.matchIndices.length - 1))
        ]
      : -1;

  const bodyHtml =
    turns.length > 0
      ? turns
          .map((t, relIdx) => {
            const origIdx = startOffset + relIdx;
            const turnHtml = renderTurn(
              state,
              activeConv!.local_id,
              t,
              origIdx === allTurns.length - 1,
              turnDurations,
            );
            if (!matchSet?.has(origIdx)) {
              return turnHtml;
            }
            const cls = origIdx === activeMatchTurnIdx ? "is-search-active-match" : "is-search-match";
            return `<div class="${cls}" data-search-turn-idx="${origIdx}">${turnHtml}</div>`;
          })
          .join("")
      : isLoadingTranscript
        ? `
      <div class="rg-empty-hero">
        <div class="rg-empty-hero-logo">${ICONS.logoMark}</div>
        <div style="font-size:13px;color:var(--text-muted)">Loading conversation...</div>
      </div>
    `
        : `
      <div class="rg-empty-hero">
        <div class="rg-empty-hero-logo">${ICONS.logoMark}</div>
        <h2>RustGravity</h2>
        <div>Lightweight desktop workspace powered by Google Antigravity CLI (<code>agy</code>).</div>
        <div style="margin-top:6px;font-size:12px">Select a project folder on the left or send a prompt below to begin.</div>
      </div>
    `;

  const convMetaActive = activeConv;
  const isActiveTurnRunning = Boolean(
    activeConv && (state.inFlightByConv[activeConv.local_id] || convMetaActive?.is_running),
  );
  const bgActivityHtml =
    activeConv && !isActiveTurnRunning
      ? renderBgActivityBarHtml(state, activeConv.local_id)
      : "";

  const overview = activeConv
    ? state.overviewByConv[activeConv.local_id]
    : undefined;
  const hasRunningTask =
    extractConversationTasks(transcript, overview).some(
      (t) => t.status === "active",
    ) || Boolean(activeConv && state.bgActivityByConv[activeConv.local_id]?.holding);

  return `
    <div class="rg-canvas-header">
      <div class="rg-breadcrumb">
        ${
          state.sidebarCollapsed
            ? `<button type="button" class="rg-icon-btn" data-action="toggle-sidebar" title="Expand sidebar (Ctrl+B)">${ICONS.panelLeft}</button>`
            : ""
        }
        <span class="rg-breadcrumb-proj">${escapeHtml(breadcrumbProj)}</span>
        <span class="rg-breadcrumb-sep">/</span>
        <span class="rg-breadcrumb-conv">${escapeHtml(breadcrumbConv)}</span>
      </div>
      <div class="rg-header-actions">
        <div class="rg-more-menu-wrap" id="conv-more-menu-slot">
          <button type="button" class="rg-icon-btn${state.convMenuOpen ? " is-active" : ""}" data-action="toggle-conv-menu" title="Conversation menu">${ICONS.moreVertical}</button>
          ${renderConvMoreMenuHtml(state)}
        </div>
        <button type="button" class="rg-icon-btn rg-overview-trigger${state.overviewOpen && !state.diffDrawerOpen ? " is-active" : ""}" data-action="toggle-overview-panel" title="Toggle Overview panel (Ctrl+Alt+O)">
          ${ICONS.overviewList}
          ${hasRunningTask ? `<span class="rg-live-dot rg-dot-corner"></span>` : ""}
        </button>
        <button type="button" class="rg-icon-btn${state.diffDrawerOpen ? " is-active" : ""}" data-action="toggle-diff-drawer" title="Toggle Right Side Panel (Ctrl+Shift+B)">${ICONS.panelRight}</button>
      </div>
    </div>

    ${stickyTopCard}
    ${renderChatSearchBarHtml(state.chatSearch, Boolean(transcript?.has_more_older))}

    <div class="rg-chat-body-wrap">
      <div class="rg-chat-scroll" id="chat-scroll-container">
        <div class="rg-chat-column">
          ${olderLoaderHtml}
          ${bodyHtml}
          ${bgActivityHtml}
        </div>
      </div>
      <button
        type="button"
        id="chat-scroll-bottom-btn"
        class="rg-scroll-bottom-btn is-hidden"
        data-action="scroll-chat-bottom"
        title="Scroll to bottom"
        aria-label="Scroll to bottom"
      >${ICONS.arrowDown}</button>
      <div id="overview-panel-slot">${renderFloatingOverviewHtml(state)}</div>
    </div>
  `;
}

export function renderOlderLoaderHtml(
  hasMoreOlder: boolean,
  isLoadingOlder: boolean,
): string {
  if (isLoadingOlder) {
    return `<div class="rg-older-loader is-loading" id="chat-older-loader"><span class="rg-spinner" aria-hidden="true"></span><span>Loading older messages...</span></div>`;
  }
  if (!hasMoreOlder) {
    return "";
  }
  return `<div class="rg-older-loader" id="chat-older-loader"><button type="button" class="rg-mini-btn rg-load-older-btn" data-action="load-older-turns">Load older messages</button></div>`;
}

export function hasMoreOlderTurnsForConv(
  state: AppState,
  convId: string,
  transcript?: Transcript,
): boolean {
  const tr = transcript ?? state.transcripts[convId];
  if (!tr) return false;
  if (tr.has_more_older) return true;
  const win = state.visibleTurnWindowByConv[convId] || DEFAULT_CHAT_PAGE_SIZE;
  return tr.turns.length > win;
}

export function renderUndoConfirmModalHtml(
  pending: PendingUndoConfirm | null,
): string {
  if (!pending) {
    return "";
  }
  const compact = pending.userText.trim().replace(/\s+/g, " ");
  const preview =
    compact.length > 140 ? `${compact.slice(0, 140)}...` : compact;
  const impactText =
    pending.followingTurnsCount > 0
      ? `This will restore this prompt into the composer and permanently remove ${pending.followingTurnsCount} subsequent ${pending.followingTurnsCount === 1 ? "turn" : "turns"} after it.`
      : "This will undo this turn and restore your prompt into the composer for editing.";

  return `
    <div class="rg-modal-backdrop rg-confirm-backdrop" data-action="cancel-undo-turn">
      <div class="rg-confirm-modal" role="dialog" aria-modal="true" aria-label="Confirm Undo Turn">
        <div class="rg-confirm-head">
          <span class="rg-confirm-icon">${ICONS.undo}</span>
          <h3 class="rg-confirm-title">Undo sent turn?</h3>
        </div>
        <p class="rg-confirm-desc">${escapeHtml(impactText)}</p>
        ${preview ? `<div class="rg-confirm-preview">${escapeHtml(preview)}</div>` : ""}
        <div class="rg-confirm-actions">
          <button type="button" class="rg-btn-secondary" id="undo-confirm-cancel-btn" data-action="cancel-undo-turn">Cancel</button>
          <button type="button" class="rg-btn-danger" id="undo-confirm-submit-btn" data-action="confirm-undo-turn">Undo Turn</button>
        </div>
      </div>
    </div>
  `;
}
