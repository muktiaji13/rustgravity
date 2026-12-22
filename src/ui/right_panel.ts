import { escapeHtml, renderSafeMarkdown } from "../markdown";
import { type AppState, type RightPanelTab, formatRelativeAge } from "../state";
import { ICONS } from "./icons";
import { extractConversationTasks } from "./overview_panel";
import { formatTokenCount } from "./token_analytics";

function renderReviewTab(
  state: AppState,
  selectedFileFilter: string | null,
): string {
  const diff = state.gitDiff;
  if (!diff) {
    return `<div style="padding:14px;color:var(--text-muted)">Loading workspace changes...</div>`;
  }
  if (!diff.is_git_repo) {
    return `<div style="padding:14px;color:var(--text-muted)">Active workspace is not a Git repository.</div>`;
  }

  const fileItems =
    diff.files.length > 0
      ? diff.files
          .map((f) => {
            const selected =
              selectedFileFilter === f.path ? " is-selected" : "";
            return `
            <button
              type="button"
              class="rg-popover-item${selected}"
              data-action="filter-diff-file"
              data-file-path="${escapeHtml(f.path)}"
            >
              <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(f.path)}</span>
              <span class="rg-status-pill">${escapeHtml(f.status)}</span>
            </button>
          `;
          })
          .join("")
      : `<div style="padding:6px 8px;color:var(--text-muted);font-size:12px">Working tree clean</div>`;

  return `
    <div class="rg-drawer-files">
      ${
        selectedFileFilter
          ? `<button type="button" class="rg-mini-btn" data-action="filter-diff-file" data-file-path="">Show all files</button>`
          : ""
      }
      ${fileItems}
    </div>
    <div class="rg-drawer-diff">${escapeHtml(diff.diff_text || "(No unstaged diff output)")}</div>
  `;
}

function renderFilesTab(state: AppState): string {
  const q = state.filesFilterQuery.trim().toLowerCase();
  const filtered = q
    ? state.workspaceFiles.filter((f) => f.toLowerCase().includes(q))
    : state.workspaceFiles;

  const listHtml =
    filtered.length > 0
      ? filtered
          .slice(0, 60)
          .map((f) => {
            const active =
              state.selectedFilePreview?.path === f ? " is-selected" : "";
            return `
            <button
              type="button"
              class="rg-popover-item${active}"
              data-action="preview-workspace-file"
              data-file-path="${escapeHtml(f)}"
            >
              <span style="font-family:var(--font-mono);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(f)}</span>
            </button>
          `;
          })
          .join("")
      : `<div style="padding:6px 8px;color:var(--text-muted);font-size:12px">No matching project files</div>`;

  const preview = state.selectedFilePreview;
  const previewHtml = preview
    ? `
      <div class="rg-task-terminal-head">
        <span style="font-family:var(--font-mono);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(preview.path)} (${escapeHtml(formatTokenCount(preview.size_bytes))} B)</span>
        <div style="display:flex;gap:4px;flex-shrink:0">
          <button type="button" class="rg-mini-btn" data-action="mention-preview-file" data-file-path="${escapeHtml(preview.path)}">@Mention</button>
          <button type="button" class="rg-mini-btn" data-action="copy-right-preview">Copy</button>
        </div>
      </div>
      <pre class="rg-task-terminal" id="right-panel-file-preview">${escapeHtml(preview.content)}</pre>
    `
    : `<div style="padding:14px;color:var(--text-muted);font-size:12px">Select a workspace file above to inspect its contents.</div>`;

  return `
    <div style="padding:8px 10px;border-bottom:1px solid var(--border-subtle)">
      <input
        type="search"
        id="right-files-filter"
        class="rg-search-input"
        placeholder="Filter workspace files..."
        value="${escapeHtml(state.filesFilterQuery)}"
      />
    </div>
    <div class="rg-drawer-files">${listHtml}</div>
    <div class="rg-right-preview-wrap">${previewHtml}</div>
  `;
}

function renderTasksTab(state: AppState): string {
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
  const selected =
    (state.selectedTaskId &&
      tasks.find((t) => t.id === state.selectedTaskId)) ||
    tasks[0] ||
    null;

  const taskListHtml =
    tasks.length > 0
      ? tasks
          .map((t) => {
            const isSel = selected?.id === t.id ? " is-selected" : "";
            const dur =
              t.durationSeconds != null
                ? `${t.durationSeconds.toFixed(1)}s`
                : "";
            return `
            <button
              type="button"
              class="rg-popover-item${isSel}"
              data-action="select-task-item"
              data-task-id="${escapeHtml(t.id)}"
              title="${escapeHtml(t.command)}"
            >
              <span style="display:flex;align-items:center;gap:6px;min-width:0;overflow:hidden">
                ${t.status === "active" ? `<span class="rg-live-dot"></span>` : ICONS.terminal}
                <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(t.title)}</span>
              </span>
              <span style="display:inline-flex;align-items:center;gap:5px;flex-shrink:0">
                ${dur ? `<span style="font-size:10.5px;color:var(--text-muted)">${escapeHtml(dur)}</span>` : ""}
                <span class="rg-status-pill${t.status === "active" ? " is-active" : t.status === "error" ? " is-error" : ""}">
                  ${t.status === "active" ? "running" : escapeHtml(t.status)}
                </span>
              </span>
            </button>
          `;
          })
          .join("")
      : `<div style="padding:8px 10px;color:var(--text-muted);font-size:12px">No command executions or background tasks in this conversation yet.</div>`;

  const subagents = overview?.subagents || [];
  const subagentsHtml =
    subagents.length > 0
      ? `
      <div class="rg-right-subhead">Subagents (${subagents.length})</div>
      <div class="rg-drawer-files" style="max-height:110px">
        ${subagents
          .map(
            (sa) => `
          <div class="rg-right-subagent-row">
            <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(sa.title)}</span>
            <span class="rg-status-pill">${escapeHtml(sa.agent_name || sa.status || "subagent")}</span>
          </div>
        `,
          )
          .join("")}
      </div>
    `
      : "";

  let terminalHtml = "";
  if (selected) {
    const outText =
      selected.source === "brain"
        ? state.selectedTaskLogPreview?.path === selected.filename
          ? state.selectedTaskLogPreview!.content
          : selected.output || "Loading task log output..."
        : selected.output ||
          (selected.status === "active"
            ? "Command is running..."
            : "(No command stdout/stderr recorded)");
    const liveAttr = selected.stepDomKey
      ? ` data-active-task-step-key="${escapeHtml(selected.stepDomKey)}"`
      : "";
    terminalHtml = `
      <div class="rg-task-terminal-head">
        <span style="font-family:var(--font-mono);overflow:hidden;text-overflow:ellipsis;white-space:nowrap" title="${escapeHtml(selected.command)}">
          $ ${escapeHtml(selected.command)}
        </span>
        <span class="rg-status-pill${selected.status === "active" ? " is-active" : selected.status === "error" ? " is-error" : ""}"${selected.stepDomKey ? ` data-step-status-key="${escapeHtml(selected.stepDomKey)}"` : ""}>
          ${selected.status === "active" ? "running" : escapeHtml(selected.status)}
        </span>
      </div>
      <pre class="rg-task-terminal" id="right-panel-task-output"${liveAttr}>${escapeHtml(outText)}</pre>
    `;
  }

  return `
    ${subagentsHtml}
    <div class="rg-drawer-files" style="max-height:200px">${taskListHtml}</div>
    <div class="rg-right-preview-wrap">${terminalHtml}</div>
  `;
}

function renderArtifactsTab(state: AppState): string {
  const activeConv = state.conversations.find(
    (c) => c.local_id === state.activeConversationId,
  );
  const overview = activeConv
    ? state.overviewByConv[activeConv.local_id]
    : undefined;
  const artifacts = overview?.artifacts || [];

  const listHtml =
    artifacts.length > 0
      ? artifacts
          .map((a) => {
            const isSel =
              state.selectedArtifactPreview?.path === a.filename
                ? " is-selected"
                : "";
            return `
            <button
              type="button"
              class="rg-popover-item${isSel}"
              data-action="inspect-artifact"
              data-artifact-file="${escapeHtml(a.filename)}"
              title="${escapeHtml(a.summary || a.filename)}"
            >
              <span style="display:flex;align-items:center;gap:6px;min-width:0;overflow:hidden">
                ${ICONS.fileText}
                <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(a.title)}</span>
              </span>
              <span style="font-size:10.5px;color:var(--text-muted)">${escapeHtml(formatRelativeAge(a.updated_at_ms))}</span>
            </button>
          `;
          })
          .join("")
      : `<div style="padding:8px 10px;color:var(--text-muted);font-size:12px">No artifacts generated for this conversation.</div>`;

  const preview = state.selectedArtifactPreview;
  const isMd = Boolean(
    preview?.path.endsWith(".md") || preview?.path.endsWith(".markdown"),
  );
  const previewHtml = preview
    ? `
      <div class="rg-task-terminal-head">
        <span style="font-family:var(--font-mono);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(preview.path)}</span>
        <button type="button" class="rg-mini-btn" data-action="copy-right-preview">Copy</button>
      </div>
      ${
        isMd
          ? `<div class="rg-markdown rg-artifact-preview" id="right-panel-artifact-preview">${renderSafeMarkdown(preview.content)}</div>`
          : `<pre class="rg-task-terminal" id="right-panel-artifact-preview">${escapeHtml(preview.content)}</pre>`
      }
    `
    : artifacts.length > 0
      ? `<div style="padding:14px;color:var(--text-muted);font-size:12px">Select an artifact above to read its contents.</div>`
      : "";

  return `
    <div class="rg-drawer-files" style="max-height:175px">${listHtml}</div>
    <div class="rg-right-preview-wrap">${previewHtml}</div>
  `;
}

export function renderRightPanelHtml(
  state: AppState,
  selectedFileFilter: string | null,
): string {
  if (!state.diffDrawerOpen) {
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
  const hasRunningTask = extractConversationTasks(transcript, overview).some(
    (t) => t.status === "active",
  );

  const tabBtn = (tab: RightPanelTab, label: string, dot = false) =>
    `<button type="button" class="rg-right-tab${state.rightPanelTab === tab ? " is-active" : ""}" data-action="switch-right-tab" data-right-tab="${tab}"><span>${escapeHtml(label)}</span>${dot ? `<span class="rg-live-dot"></span>` : ""}</button>`;

  let bodyHtml = "";
  if (state.rightPanelTab === "review") {
    bodyHtml = renderReviewTab(state, selectedFileFilter);
  } else if (state.rightPanelTab === "files") {
    bodyHtml = renderFilesTab(state);
  } else if (state.rightPanelTab === "tasks") {
    bodyHtml = renderTasksTab(state);
  } else {
    bodyHtml = renderArtifactsTab(state);
  }

  return `
    <aside class="rg-drawer" aria-label="Workspace Side Panel">
      <div class="rg-drawer-header">
        <div class="rg-right-tabs" role="tablist">
          ${tabBtn("review", "Review")}
          ${tabBtn("files", "Files")}
          ${tabBtn("tasks", "Tasks", hasRunningTask)}
          ${tabBtn("artifacts", "Artifacts")}
        </div>
        <div style="display:flex;gap:4px;flex-shrink:0">
          <button type="button" class="rg-icon-btn" data-action="refresh-diff" title="Refresh panel">${ICONS.refresh}</button>
          <button type="button" class="rg-icon-btn" data-action="toggle-diff-drawer" title="Close panel">${ICONS.close}</button>
        </div>
      </div>
      ${bodyHtml}
    </aside>
  `;
}
