import { escapeHtml } from "../markdown";
import { type AppState, formatRelativeAge } from "../state";
import type { ConversationMeta, Project } from "../types";
import { ICONS } from "./icons";

function effectiveConvActivityMs(conv: ConversationMeta, state: AppState): number {
  if (
    state.inFlightByConv[conv.local_id] ||
    conv.is_running ||
    state.bgActivityByConv[conv.local_id]?.holding
  ) {
    return Math.max(
      conv.updated_at_ms,
      state.turnStartedAtByConv[conv.local_id] ?? conv.updated_at_ms,
    );
  }
  return conv.updated_at_ms;
}

function isSidebarConvRunning(conv: ConversationMeta, state: AppState): boolean {
  return Boolean(
    state.inFlightByConv[conv.local_id] ||
      conv.is_running ||
      state.bgActivityByConv[conv.local_id]?.holding,
  );
}

function formatSidebarRunningTitle(conv: ConversationMeta, state: AppState): string {
  const bg = state.bgActivityByConv[conv.local_id];
  if (bg?.holding) {
    const parts: string[] = [];
    if (bg.timers.length > 0) parts.push(`${bg.timers.length} timer`);
    if (bg.tasks.length > 0) parts.push(`${bg.tasks.length} background task`);
    if (parts.length > 0) {
      return `Active (${parts.join(", ")})`;
    }
    return "Waiting on background timer/task";
  }
  return "Conversation is running";
}

function renderConversationRow(
  conv: ConversationMeta,
  activeId: string | null,
  projectBadge: string | null,
  isRunning: boolean,
  isUnread: boolean,
  stallInfo?: { idleSeconds: number; isStalled: boolean },
  runningTitle = "Conversation is running",
): string {
  const isActive = conv.local_id === activeId ? " is-active" : "";
  const isStalled = Boolean(isRunning && stallInfo?.isStalled);
  const age = formatRelativeAge(conv.updated_at_ms);
  const pinLabel = conv.pinned ? "Unpin" : "Pin";
  const sub = projectBadge
    ? `<div class="rg-conv-sub" style="display:flex;align-items:center;gap:4px">${ICONS.folder}<span>${escapeHtml(projectBadge)}</span></div>`
    : "";
  const statusSlot = isStalled
    ? `<span class="rg-conv-stalled" title="No updates for ${stallInfo!.idleSeconds}s — may be stalled" aria-label="Stalled">${ICONS.alertCircle}</span>`
    : isRunning
      ? `<span class="rg-conv-running" title="${escapeHtml(runningTitle)}" aria-label="Running">${ICONS.convRunning}</span>`
      : isUnread
        ? `<span class="rg-conv-unread-dot" title="Completed (unread)" aria-label="Unread completion"></span>`
        : `<span class="rg-conv-age" data-age-ts="${conv.updated_at_ms}">${escapeHtml(age)}</span>`;

  return `
    <div class="rg-conv-item${isActive}${isRunning ? " is-running" : ""}${isStalled ? " is-stalled" : ""}${isUnread ? " is-unread" : ""}" data-action="select-conv" data-conv-id="${escapeHtml(conv.local_id)}">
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

  const baseConvs = query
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

  const filteredConvs = [...baseConvs].sort(
    (a, b) => effectiveConvActivityMs(b, state) - effectiveConvActivityMs(a, state),
  );

  const projectActivityMs = new Map<string, number>();
  for (const proj of state.projects) {
    projectActivityMs.set(proj.id, proj.created_at_ms);
  }
  for (const c of state.conversations) {
    if (!c.project_id) continue;
    const prev = projectActivityMs.get(c.project_id) ?? 0;
    const ts = effectiveConvActivityMs(c, state);
    if (ts > prev) {
      projectActivityMs.set(c.project_id, ts);
    }
  }

  const orderedProjects = [...state.projects]
    .filter((proj) => {
      if (!query) return true;
      return (
        proj.name.toLowerCase().includes(query) ||
        filteredConvs.some((c) => c.project_id === proj.id)
      );
    })
    .sort(
      (a, b) =>
        (projectActivityMs.get(b.id) ?? b.created_at_ms) -
          (projectActivityMs.get(a.id) ?? a.created_at_ms) ||
        b.created_at_ms - a.created_at_ms,
    );

  const pinned = filteredConvs.filter((c) => c.pinned);
  const pinnedHtml =
    pinned.length > 0
      ? pinned
          .map((c) =>
            renderConversationRow(
              c,
              state.activeConversationId,
              c.project_id ? projectMap.get(c.project_id)?.name || null : null,
              isSidebarConvRunning(c, state),
              Boolean(state.unreadByConv[c.local_id]),
              state.stalledByConv[c.local_id],
              formatSidebarRunningTitle(c, state),
            ),
          )
          .join("")
      : `<div style="padding:4px 10px;font-size:11.5px;color:var(--text-muted)">No pinned chats</div>`;

  const projectsHtml = orderedProjects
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
              : `<div class="rg-project-convs">${convs
                  .map((c) =>
                    renderConversationRow(
                      c,
                      state.activeConversationId,
                      null,
                      isSidebarConvRunning(c, state),
                      Boolean(state.unreadByConv[c.local_id]),
                      state.stalledByConv[c.local_id],
                      formatSidebarRunningTitle(c, state),
                    ),
                  )
                  .join("")}</div>`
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
            isSidebarConvRunning(c, state),
            Boolean(state.unreadByConv[c.local_id]),
            state.stalledByConv[c.local_id],
            formatSidebarRunningTitle(c, state),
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
