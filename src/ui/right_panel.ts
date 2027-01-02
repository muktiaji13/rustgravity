import { escapeHtml, renderSafeMarkdown } from "../markdown";
import { type AppState, type RightPanelTab, formatRelativeAge } from "../state";
import { renderFileTypeIconHtml } from "./file_icons";
import { ICONS } from "./icons";
import { extractConversationTasks } from "./overview_panel";
import {
  parseMarkdownFrontmatter,
  renderUniversalViewerHtml,
  renderWebPreviewTabHtml,
} from "./right_viewer";
import { formatTokenCount } from "./token_analytics";

function renderColoredDiffHtml(rawDiff: string): string {
  if (!rawDiff.trim()) {
    return `<div style="padding:10px;color:var(--text-muted)">(No diff hunks to display)</div>`;
  }
  return rawDiff
    .replace(/\r\n/g, "\n")
    .split("\n")
    .map((line) => {
      let cls = "rg-diff-line";
      if (
        line.startsWith("diff --git") ||
        line.startsWith("index ") ||
        line.startsWith("--- ") ||
        line.startsWith("+++ ") ||
        line.startsWith("===")
      ) {
        cls += " is-meta";
      } else if (line.startsWith("@@")) {
        cls += " is-hunk";
      } else if (line.startsWith("+")) {
        cls += " is-add";
      } else if (line.startsWith("-")) {
        cls += " is-del";
      }
      return `<div class="${cls}">${escapeHtml(line) || " "}</div>`;
    })
    .join("");
}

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

  const actionsHeaderHtml =
    diff.files.length > 0
      ? `
      <div class="rg-review-actions-bar">
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <button type="button" class="rg-mini-btn" data-action="git-stage-all" title="Stage all changes">Stage All</button>
          <button type="button" class="rg-mini-btn" data-action="git-unstage-all" title="Unstage all changes">Unstage All</button>
        </div>
        <div class="rg-review-commit-row">
          <input
            type="text"
            id="git-commit-message-input"
            class="rg-input-field"
            style="flex:1;min-width:0;font-size:11.5px;padding:4px 8px"
            placeholder="Commit staged changes..."
          />
          <button type="button" class="rg-btn-primary" style="padding:4px 10px;font-size:11.5px" data-action="git-commit">Commit</button>
        </div>
      </div>
    `
      : "";

  const fileItems =
    diff.files.length > 0
      ? diff.files
          .map((f) => {
            const selected =
              selectedFileFilter === f.path ? " is-selected" : "";
            const firstCh = f.status[0] ?? " ";
            const isStaged = f.status.length >= 2 && firstCh !== " " && firstCh !== "?";
            const badgeText = f.status.trim() || "M";
            const iconHtml = renderFileTypeIconHtml(f.path, "rg-file-icon-inline", true);
            return `
            <div class="rg-review-file-row${selected}">
              <button
                type="button"
                class="rg-review-file-pick"
                data-action="filter-diff-file"
                data-file-path="${escapeHtml(f.path)}"
                title="Filter diff to ${escapeHtml(f.path)}"
              >
                ${iconHtml}
                <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(f.path)}</span>
              </button>
              <div class="rg-review-file-controls">
                <span class="rg-status-pill">${escapeHtml(badgeText)}</span>
                <button type="button" class="rg-mini-btn" data-action="${isStaged ? "git-unstage-file" : "git-stage-file"}" data-file-path="${escapeHtml(f.path)}" title="${isStaged ? "Unstage file" : "Stage file"}">${isStaged ? "Unstage" : "Stage"}</button>
                <button type="button" class="rg-mini-btn" data-action="git-discard-file" data-file-path="${escapeHtml(f.path)}" title="Discard changes in ${escapeHtml(f.path)}">Discard</button>
                <button type="button" class="rg-mini-btn" data-action="open-local-file" data-file-path="${escapeHtml(f.path)}" title="Open file in Viewer">View</button>
              </div>
            </div>
          `;
          })
          .join("")
      : `<div style="padding:6px 8px;color:var(--text-muted);font-size:12px">Working tree clean</div>`;

  return `
    ${actionsHeaderHtml}
    <div class="rg-drawer-files">
      ${
        selectedFileFilter
          ? `<button type="button" class="rg-mini-btn" data-action="filter-diff-file" data-file-path="">Show all files</button>`
          : ""
      }
      ${fileItems}
    </div>
    <div class="rg-drawer-diff">${renderColoredDiffHtml(diff.diff_text)}</div>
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
          <button type="button" class="rg-mini-btn" data-action="open-local-file" data-file-path="${escapeHtml(preview.path)}" title="Open in Universal Viewer">Viewer</button>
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
    const hasOut = Boolean(selected.output && selected.output.trim().length > 0);
    const outText =
      selected.source === "brain"
        ? state.selectedTaskLogPreview?.path === selected.filename
          ? state.selectedTaskLogPreview!.content
          : selected.output || "Loading task log output..."
        : hasOut
          ? selected.output
          : selected.status === "active"
            ? "Running — waiting for output..."
            : "Empty log (no output)";
    const isEmptyTerminal = selected.source === "live" && !hasOut;
    const liveAttr = selected.stepDomKey
      ? ` data-active-task-step-key="${escapeHtml(selected.stepDomKey)}"`
      : "";
    terminalHtml = `
      <div class="rg-task-terminal-head">
        <span class="rg-task-cmd-wrap" title="${escapeHtml(selected.command)}">
          <span class="rg-step-section-badge">CMD</span>
          <span class="rg-task-cmd-text">$ ${escapeHtml(selected.command)}</span>
        </span>
        <span class="rg-status-pill${selected.status === "active" ? " is-active" : selected.status === "error" ? " is-error" : ""}"${selected.stepDomKey ? ` data-step-status-key="${escapeHtml(selected.stepDomKey)}"` : ""}>
          ${selected.status === "active" ? "running" : escapeHtml(selected.status)}
        </span>
      </div>
      <div class="rg-task-output-subhead">Output</div>
      <pre class="rg-task-terminal${isEmptyTerminal ? " is-empty" : ""}" id="right-panel-task-output"${liveAttr}>${escapeHtml(outText)}</pre>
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
        <div style="display:flex;gap:4px;flex-shrink:0">
          ${(() => {
            const artItem = artifacts.find((a) => a.filename === preview.path);
            return artItem?.full_path
              ? `<button type="button" class="rg-mini-btn" data-action="open-local-file" data-file-path="${escapeHtml(artItem.full_path)}">Viewer</button>`
              : "";
          })()}
          <button type="button" class="rg-mini-btn" data-action="copy-right-preview">Copy</button>
        </div>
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

function renderSkillDocTab(state: AppState): string {
  const skill = state.selectedSkillPreview;
  if (!skill) {
    return `<div style="padding:14px;color:var(--text-muted);font-size:12px">Click any blue skill pill in chat to inspect its SKILL.md instructions.</div>`;
  }
  const breadcrumb = skill.path
    ? skill.path
        .replace(/^[\\/]+/, "")
        .split(/[\\/]/)
        .filter(Boolean)
        .join(" › ")
    : `${skill.name} › SKILL.md`;
  const parsed = parseMarkdownFrontmatter(skill.content);
  const displayName = parsed.name || skill.name;
  const displayDesc = parsed.description || skill.description;

  const metaTableHtml =
    displayName || displayDesc
      ? `
      <div class="rg-skill-frontmatter-card">
        ${
          displayName
            ? `<div class="rg-skill-fm-row"><span class="rg-skill-fm-key">name</span><span class="rg-skill-fm-val">${escapeHtml(displayName)}</span></div>`
            : ""
        }
        ${
          displayDesc
            ? `<div class="rg-skill-fm-row"><span class="rg-skill-fm-key">description</span><span class="rg-skill-fm-val">${escapeHtml(displayDesc)}</span></div>`
            : ""
        }
      </div>
    `
      : "";

  return `
    <div class="rg-skill-doc-toolbar">
      <span class="rg-skill-breadcrumb" title="${escapeHtml(skill.path || skill.name)}">${escapeHtml(breadcrumb)}</span>
      <div class="rg-skill-toolbar-actions">
        <div class="rg-skill-mode-switch" role="group" aria-label="SKILL.md view mode">
          <button type="button" class="rg-skill-mode-btn${!skill.rawMode ? " is-active" : ""}" data-action="set-skill-preview-mode" data-skill-raw="false">Preview</button>
          <button type="button" class="rg-skill-mode-btn${skill.rawMode ? " is-active" : ""}" data-action="set-skill-preview-mode" data-skill-raw="true">Raw</button>
        </div>
        <button type="button" class="rg-mini-btn" data-action="copy-right-preview">Copy</button>
      </div>
    </div>
    <div class="rg-right-preview-wrap">
      ${
        skill.rawMode
          ? `<pre class="rg-task-terminal" id="right-panel-skill-preview">${escapeHtml(skill.content)}</pre>`
          : `<div class="rg-skill-preview-scroll" id="right-panel-skill-preview">
              ${metaTableHtml}
              <div class="rg-markdown rg-artifact-preview">${renderSafeMarkdown(parsed.body)}</div>
            </div>`
      }
    </div>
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
  } else if (state.rightPanelTab === "skill") {
    bodyHtml = renderSkillDocTab(state);
  } else if (state.rightPanelTab === "viewer") {
    const canBack = state.viewerHistoryIdx > 0;
    const canForward =
      state.viewerHistoryIdx >= 0 &&
      state.viewerHistoryIdx < state.viewerHistory.length - 1;
    const rel = state.viewer?.payload.project_rel_path;
    const isInDiff = Boolean(
      rel && state.gitDiff?.files.some((f) => f.path === rel),
    );
    bodyHtml = renderUniversalViewerHtml(
      state.viewer,
      canBack,
      canForward,
      isInDiff,
    );
  } else if (state.rightPanelTab === "web") {
    bodyHtml = renderWebPreviewTabHtml(state.webPreview);
  } else {
    bodyHtml = renderArtifactsTab(state);
  }

  return `
    <aside class="rg-drawer" aria-label="Workspace Side Panel" style="width:${Math.max(300, Math.min(820, state.rightDrawerWidth || 420))}px">
      <div class="rg-drawer-resizer" data-action="resize-right-drawer" title="Drag to resize side panel"></div>
      <div class="rg-drawer-header">
        <div class="rg-right-tabs" role="tablist">
          ${tabBtn("review", "Review")}
          ${tabBtn("files", "Files")}
          ${tabBtn("tasks", "Tasks", hasRunningTask)}
          ${tabBtn("artifacts", "Artifacts")}
          ${state.viewer || state.rightPanelTab === "viewer" ? tabBtn("viewer", "Preview") : ""}
          ${state.webPreview || state.rightPanelTab === "web" ? tabBtn("web", "Web") : ""}
          ${state.selectedSkillPreview || state.rightPanelTab === "skill" ? tabBtn("skill", "SKILL.md") : ""}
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
