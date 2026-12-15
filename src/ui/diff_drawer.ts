import { escapeHtml } from "../markdown";
import type { AppState } from "../state";
import { ICONS } from "./icons";

export function renderDiffDrawerHtml(
  state: AppState,
  selectedFileFilter: string | null,
): string {
  if (!state.diffDrawerOpen) {
    return "";
  }

  const diff = state.gitDiff;
  let bodyHtml = "";

  if (!diff) {
    bodyHtml = `<div style="padding:14px;color:var(--text-muted)">Loading workspace changes...</div>`;
  } else if (!diff.is_git_repo) {
    bodyHtml = `<div style="padding:14px;color:var(--text-muted)">Active workspace is not a Git repository.</div>`;
  } else {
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

    bodyHtml = `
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

  return `
    <aside class="rg-drawer">
      <div class="rg-drawer-header">
        <span>Files Changed</span>
        <div style="display:flex;gap:4px">
          <button type="button" class="rg-icon-btn" data-action="refresh-diff" title="Refresh Git Status">${ICONS.refresh}</button>
          <button type="button" class="rg-icon-btn" data-action="toggle-diff-drawer" title="Close panel">${ICONS.close}</button>
        </div>
      </div>
      ${bodyHtml}
    </aside>
  `;
}
