import { escapeHtml } from "../markdown";
import { type AppState, formatRelativeAge } from "../state";
import type { ConversationMeta, Project } from "../types";
import { ICONS } from "./icons";

function renderConversationRow(
  conv: ConversationMeta,
  activeId: string | null,
  projectBadge: string | null,
  isRunning: boolean,
  isUnread: boolean,
): string {
  const isActive = conv.local_id === activeId ? " is-active" : "";
  const age = formatRelativeAge(conv.updated_at_ms);
  const pinLabel = conv.pinned ? "Unpin" : "Pin";
  const sub = projectBadge
    ? `<div class="rg-conv-sub" style="display:flex;align-items:center;gap:4px">${ICONS.folder}<span>${escapeHtml(projectBadge)}</span></div>`
    : "";
  const statusSlot = isRunning
    ? `<span class="rg-conv-running" title="Conversation is running" aria-label="Running">${ICONS.convRunning}</span>`
    : isUnread
      ? `<span class="rg-conv-unread-dot" title="Completed (unread)" aria-label="Unread completion"></span>`
      : `<span class="rg-conv-age" data-age-ts="${conv.updated_at_ms}">${escapeHtml(age)}</span>`;

  return `
    <div class="rg-conv-item${isActive}${isRunning ? " is-running" : ""}${isUnread ? " is-unread" : ""}" data-action="select-conv" data-conv-id="${escapeHtml(conv.local_id)}">
      <div class="rg-conv-main">
        <div class="rg-conv-title">${escapeHtml(conv.title)}</div>
        ${sub}
      </div>
      <div class="rg-conv-meta">
        ${statusSlot}
        <span class="rg-conv-actions">
          <button type="button" class="rg-mini-btn" data-action="pin-conv" data-conv-id="${escapeHtml(conv.local_id)}" title="${pinLabel}">${conv.pinned ? ICONS.starFilled : ICONS.star}</button>
          <button type="button" class="rg-mini-btn" data-action="rename-conv" data-conv-id="${escapeHtml(conv.local_id)}" title="Rename">${ICONS.edit}</button>
          <button type="button" class="rg-mini-btn" data-action="delete-conv" data-conv-id="${escapeHtml(conv.local_id)}" title="Delete">${ICONS.close}</button>
        </span>
      </div>
    </div>
  `;
}

export function renderSidebarHtml(
  state: AppState,
  collapsedProjects: Record<string, boolean> = {},
): string {
  const query = state.searchQuery.trim().toLowerCase();
  const projectMap = new Map<string, Project>(
    state.projects.map((p) => [p.id, p]),
  );

  const filteredConvs = query
    ? state.conversations.filter((c) => {
        const projName = c.project_id
          ? projectMap.get(c.project_id)?.name || ""
          : "";
        return (
          c.title.toLowerCase().includes(query) ||
          projName.toLowerCase().includes(query)
        );
      })
    : state.conversations;

  const pinned = filteredConvs.filter((c) => c.pinned);
  const pinnedHtml =
    pinned.length > 0
      ? pinned
          .map((c) =>
            renderConversationRow(
              c,
              state.activeConversationId,
              c.project_id ? projectMap.get(c.project_id)?.name || null : null,
              Boolean(state.inFlightByConv[c.local_id]),
              Boolean(state.unreadByConv[c.local_id]),
            ),
          )
          .join("")
      : `<div style="padding:4px 10px;font-size:11.5px;color:var(--text-muted)">No pinned chats</div>`;

  const projectsHtml = state.projects
    .map((proj) => {
      const convs = filteredConvs.filter((c) => c.project_id === proj.id);
      const activeProj = state.activeProjectId === proj.id ? " is-active" : "";
      const isCollapsed = !query && Boolean(collapsedProjects[proj.id]);
      return `
        <div class="rg-project-group">
          <div class="rg-project-row${activeProj}">
            <button type="button" class="rg-mini-btn" data-action="toggle-project-collapse" data-project-id="${escapeHtml(proj.id)}" title="${isCollapsed ? "Expand" : "Collapse"}">
              ${isCollapsed ? ICONS.chevronRight : ICONS.chevronDown}
            </button>
            <button type="button" class="rg-project-label" data-action="select-project" data-project-id="${escapeHtml(proj.id)}" title="${escapeHtml(proj.path)}">
              ${ICONS.folder}
              <span>${escapeHtml(proj.name)}</span>
            </button>
            <button type="button" class="rg-mini-btn" data-action="new-project-conv" data-project-id="${escapeHtml(proj.id)}" title="New chat in ${escapeHtml(proj.name)}">${ICONS.plus}</button>
          </div>
          ${
            isCollapsed
              ? ""
              : convs
                  .map((c) =>
                    renderConversationRow(
                      c,
                      state.activeConversationId,
                      null,
                      Boolean(state.inFlightByConv[c.local_id]),
                      Boolean(state.unreadByConv[c.local_id]),
                    ),
                  )
                  .join("")
          }
        </div>
      `;
    })
    .join("");

  const ungrouped = filteredConvs.filter((c) => !c.project_id);
  const ungroupedHtml =
    ungrouped.length > 0
      ? `
      <div class="rg-section-header"><span>Not In Project</span></div>
      ${ungrouped
        .map((c) =>
          renderConversationRow(
            c,
            state.activeConversationId,
            null,
            Boolean(state.inFlightByConv[c.local_id]),
            Boolean(state.unreadByConv[c.local_id]),
          ),
        )
        .join("")}
    `
      : "";

  return `
    <aside class="rg-sidebar${state.sidebarCollapsed ? " is-collapsed" : ""}">
      <div class="rg-sidebar-top">
        <div class="rg-sidebar-toolbar">
          <span class="rg-logo-mark">
            <span class="rg-logo-glyph">${ICONS.logoMark}</span>
            <span>RustGravity</span>
          </span>
          <button type="button" class="rg-icon-btn" data-action="toggle-sidebar" title="Collapse sidebar (Ctrl+B)">${ICONS.panelLeft}</button>
        </div>
        <button type="button" class="rg-new-conv-btn" data-action="new-conversation">
          ${ICONS.plus}
          <span>New Conversation</span>
        </button>
        <input
          type="search"
          id="sidebar-search"
          class="rg-search-input"
          placeholder="Filter conversations..."
          value="${escapeHtml(state.searchQuery)}"
        />
      </div>

      <div class="rg-sidebar-scroll">
        <div class="rg-section-header">
          <span>Pinned Conversations</span>
        </div>
        ${pinnedHtml}

        <div class="rg-section-header">
          <span>Projects</span>
          <button type="button" class="rg-icon-btn" data-action="add-project" title="Add Project Folder">${ICONS.folderPlus}</button>
        </div>
        ${
          projectsHtml ||
          `<div style="padding:4px 10px;font-size:11.5px;color:var(--text-muted)">Click Add Project above to register a workspace folder</div>`
        }

        ${ungroupedHtml}
      </div>

      <div class="rg-sidebar-footer">
        <button type="button" class="rg-settings-trigger" data-action="open-settings">
          ${ICONS.settings}
          <span>Settings</span>
        </button>
      </div>
    </aside>
  `;
}
