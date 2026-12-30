import { escapeHtml } from "../markdown";
import { type AppState, formatRelativeAge } from "../state";
import type { ConversationOverview, StepRecord, Transcript } from "../types";
import { stepDomKey } from "./chat";
import { ICONS } from "./icons";

export interface LiveCommandTask {
  id: string;
  source: "live" | "brain";
  title: string;
  command: string;
  toolName: string;
  status: "active" | "done" | "error";
  durationSeconds: number | null;
  output: string;
  filename?: string;
  stepDomKey?: string;
}

function summarizeToolStep(step: StepRecord): {
  title: string;
  command: string;
} {
  const tool = step.tool_name || "tool";
  let parsed: Record<string, unknown> | null = null;
  if (step.tool_params_json) {
    try {
      const candidate = JSON.parse(step.tool_params_json);
      if (candidate && typeof candidate === "object") {
        parsed = candidate as Record<string, unknown>;
      }
    } catch {
      // raw string params kept as command preview
    }
  }

  const rawCmd =
    (typeof parsed?.CommandLine === "string" && parsed.CommandLine) ||
    (typeof parsed?.cmd === "string" && parsed.cmd) ||
    (typeof parsed?.command === "string" && parsed.command) ||
    (typeof parsed?.Path === "string" && parsed.Path) ||
    (typeof parsed?.path === "string" && parsed.path) ||
    (typeof parsed?.query === "string" && parsed.query) ||
    step.tool_params_json ||
    "";
  const summary =
    (typeof parsed?.toolSummary === "string" && parsed.toolSummary) ||
    (typeof parsed?.Description === "string" && parsed.Description) ||
    "";

  const commandLine = rawCmd.replace(/\s+/g, " ").trim();
  const title = summary
    ? summary
    : commandLine
      ? `${tool}: ${commandLine.slice(0, 44)}${commandLine.length > 44 ? "..." : ""}`
      : tool;
  return { title, command: rawCmd.trim() || tool };
}

export function extractConversationTasks(
  transcript: Transcript | undefined,
  overview: ConversationOverview | undefined,
): LiveCommandTask[] {
  const liveTasks: LiveCommandTask[] = [];
  if (transcript) {
    for (let ti = transcript.turns.length - 1; ti >= 0; ti--) {
      const turn = transcript.turns[ti];
      for (let si = turn.steps.length - 1; si >= 0; si--) {
        const s = turn.steps[si];
        if (s.kind !== "tool" && s.kind !== "permission-denied") {
          continue;
        }
        const domKey = stepDomKey(turn.turn_id, s.step_index, s.kind);
        const { title, command } = summarizeToolStep(s);
        const combinedOutput = [
          s.tool_output || "",
          s.error_message ? `Error: ${s.error_message}` : "",
        ]
          .filter(Boolean)
          .join("\n\n");
        liveTasks.push({
          id: `live:${domKey}`,
          source: "live",
          title,
          command,
          toolName: s.tool_name || "tool",
          status: s.status,
          durationSeconds: s.duration_seconds,
          output: combinedOutput,
          stepDomKey: domKey,
        });
      }
    }
  }

  const brainTasks: LiveCommandTask[] = (overview?.brain_tasks || []).map(
    (bt) => ({
      id: `brain:${bt.filename}`,
      source: "brain",
      title: bt.id,
      command: bt.preview_line || bt.filename,
      toolName: "background_task",
      status: "done",
      durationSeconds: null,
      output: bt.preview_line,
      filename: bt.filename,
    }),
  );

  return [...liveTasks, ...brainTasks];
}

export function renderConvMoreMenuHtml(state: AppState): string {
  if (!state.convMenuOpen) {
    return "";
  }
  const activeConv = state.conversations.find(
    (c) => c.local_id === state.activeConversationId,
  );
  const pinnedLabel = activeConv?.pinned ? "Unpin" : "Pin";
  const remoteActive = state.remoteStatus?.running ?? false;

  return `
    <div class="rg-conv-more-menu" role="menu" aria-label="Conversation actions">
      <button type="button" class="rg-model-menu-item" role="menuitem" data-action="conv-menu-rename"${activeConv ? "" : " disabled"}>
        <span class="rg-model-item-main">${ICONS.edit}<span>Rename</span></span>
      </button>
      <button type="button" class="rg-model-menu-item" role="menuitem" data-action="conv-menu-pin"${activeConv ? "" : " disabled"}>
        <span class="rg-model-item-main">${activeConv?.pinned ? ICONS.starFilled : ICONS.star}<span>${pinnedLabel}</span></span>
      </button>
      <button type="button" class="rg-model-menu-item" role="menuitem" data-action="conv-menu-remote">
        <span class="rg-model-item-main">${ICONS.activity}<span>Remote Control</span></span>
        <span class="rg-status-pill${remoteActive ? " is-active" : ""}">${remoteActive ? "ON" : "OFF"}</span>
      </button>
      <button type="button" class="rg-model-menu-item" role="menuitem" data-action="open-plugins-settings">
        <span class="rg-model-item-main">${ICONS.puzzle}<span>Plugins &amp; Skills</span></span>
        <span class="rg-model-item-meta">${ICONS.chevronRight}</span>
      </button>
      <div class="rg-model-menu-divider"></div>
      <button type="button" class="rg-model-menu-item" role="menuitem" data-action="conv-menu-copy-markdown"${activeConv ? "" : " disabled"}>
        <span class="rg-model-item-main">${ICONS.copy}<span>Copy Transcript</span></span>
      </button>
      <button type="button" class="rg-model-menu-item" role="menuitem" data-action="conv-menu-export-markdown"${activeConv ? "" : " disabled"}>
        <span class="rg-model-item-main">${ICONS.fileText}<span>Export Markdown...</span></span>
      </button>
      <button type="button" class="rg-model-menu-item" role="menuitem" data-action="conv-menu-fork"${activeConv ? "" : " disabled"}>
        <span class="rg-model-item-main">${ICONS.layers}<span>Fork Conversation</span></span>
      </button>
      <button type="button" class="rg-model-menu-item" role="menuitem" data-action="conv-menu-copy-id"${activeConv ? "" : " disabled"}>
        <span class="rg-model-item-main">${ICONS.code}<span>Copy Conversation ID</span></span>
      </button>
      ${
        activeConv?.agy_conversation_id
          ? `<button type="button" class="rg-model-menu-item" role="menuitem" data-action="conv-menu-sync-ide">
               <span class="rg-model-item-main">${ICONS.refresh}<span>Sync Snapshot from IDE</span></span>
             </button>`
          : ""
      }
      ${
        activeConv
          ? `<div class="rg-model-menu-divider"></div>
             <button type="button" class="rg-model-menu-item is-danger" role="menuitem" data-action="conv-menu-delete">
               <span class="rg-model-item-main">${ICONS.trash}<span>Delete Conversation</span></span>
             </button>`
          : ""
      }
    </div>
  `;
}

export function renderFloatingOverviewHtml(state: AppState): string {
  if (!state.overviewOpen || state.diffDrawerOpen) {
    return "";
  }
  const activeConv = state.conversations.find(
    (c) => c.local_id === state.activeConversationId,
  );
  const transcript = activeConv
    ? state.transcripts[activeConv.local_id]
    : undefined;
  const overview = activeConv
    ? state.overviewByConv[activeConv.local_id]
    : undefined;
  const tasks = extractConversationTasks(transcript, overview);
  const activeTasks = tasks.filter((t) => t.status === "active");
  const subagents = overview?.subagents || [];
  const artifacts = overview?.artifacts || [];
  const diffCount = state.gitDiff?.files.length || 0;
  const pluginsCount = state.customizations?.plugins.length || 0;

  const taskRowsHtml =
    tasks.length > 0
      ? tasks
          .slice(0, 4)
          .map(
            (t) => `
          <button
            type="button"
            class="rg-overview-subitem"
            data-action="inspect-task"
            data-task-id="${escapeHtml(t.id)}"
            title="${escapeHtml(t.command)}"
          >
            <span class="rg-overview-subitem-title">
              ${t.status === "active" ? `<span class="rg-live-dot"></span>` : ICONS.terminal}
              <span>${escapeHtml(t.title)}</span>
            </span>
            <span class="rg-status-pill${t.status === "active" ? " is-active" : t.status === "error" ? " is-error" : ""}">
              ${t.status === "active" ? "running" : escapeHtml(t.status)}
            </span>
          </button>
        `,
          )
          .join("")
      : `<div class="rg-overview-muted">No tasks recorded yet</div>`;

  const artifactRowsHtml =
    artifacts.length > 0
      ? artifacts
          .slice(0, 5)
          .map(
            (a) => `
          <button
            type="button"
            class="rg-overview-subitem"
            data-action="inspect-artifact"
            data-artifact-file="${escapeHtml(a.filename)}"
            title="${escapeHtml(a.summary || a.filename)}"
          >
            <span class="rg-overview-subitem-title">${ICONS.fileText}<span>${escapeHtml(a.title)}</span></span>
            <span style="font-size:10.5px;color:var(--text-muted)">${escapeHtml(formatRelativeAge(a.updated_at_ms))}</span>
          </button>
        `,
          )
          .join("")
      : "";

  return `
    <aside class="rg-overview-floating" role="region" aria-label="Conversation Overview">
      <div class="rg-overview-header">
        <span style="font-weight:600">Overview</span>
        <button type="button" class="rg-mini-btn" data-action="close-overview-panel" title="Close Overview">${ICONS.close}</button>
      </div>

      <div class="rg-overview-nav">
        <button type="button" class="rg-overview-row" data-action="open-right-tab" data-right-tab="review">
          <span class="rg-model-item-main">${ICONS.code}<span>Review</span></span>
          ${diffCount > 0 ? `<span class="rg-status-pill">${diffCount}</span>` : ""}
        </button>
        <button type="button" class="rg-overview-row" data-action="open-right-tab" data-right-tab="files">
          <span class="rg-model-item-main">${ICONS.folder}<span>Files</span></span>
        </button>
        <button type="button" class="rg-overview-row" data-action="open-right-tab" data-right-tab="tasks">
          <span class="rg-model-item-main">${ICONS.terminal}<span>Terminal</span></span>
          ${activeTasks.length > 0 ? `<span class="rg-live-dot" title="Command running"></span>` : ""}
        </button>
        <button type="button" class="rg-overview-row" data-action="open-plugins-settings">
          <span class="rg-model-item-main">${ICONS.puzzle}<span>Plugins</span></span>
          <span class="rg-model-item-meta">${pluginsCount > 0 ? `<span>${pluginsCount}</span>` : ""}${ICONS.chevronRight}</span>
        </button>
      </div>

      <div class="rg-overview-divider"></div>

      <button type="button" class="rg-overview-section-btn" data-action="open-right-tab" data-right-tab="tasks">
        <span>Subagents</span>
        <span class="rg-overview-count">${subagents.length}</span>
      </button>

      <div class="rg-overview-section-head">
        <button type="button" class="rg-overview-section-btn" data-action="open-right-tab" data-right-tab="tasks">
          <span>Background Tasks</span>
          <span class="rg-overview-count">${tasks.length}</span>
        </button>
        ${taskRowsHtml}
      </div>

      ${
        artifacts.length > 0
          ? `
        <div class="rg-overview-divider"></div>
        <div class="rg-overview-section-head">
          <button type="button" class="rg-overview-section-btn" data-action="open-right-tab" data-right-tab="artifacts">
            <span>Artifacts</span>
            <span class="rg-overview-count">${artifacts.length}</span>
          </button>
          ${artifactRowsHtml}
          ${
            artifacts.length > 5
              ? `<button type="button" class="rg-overview-see-all" data-action="open-right-tab" data-right-tab="artifacts">See all</button>`
              : ""
          }
        </div>
      `
          : ""
      }
    </aside>
  `;
}
