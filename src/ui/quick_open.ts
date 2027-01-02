import { escapeHtml } from "../markdown";
import type { Transcript } from "../types";
import { renderFileTypeIconHtml } from "./file_icons";
import { ICONS } from "./icons";

export interface QuickOpenModalState {
  open: boolean;
  query: string;
  selectedIndex: number;
  files: string[];
}

export interface ChatSearchState {
  open: boolean;
  query: string;
  matchIndices: number[];
  activeMatch: number;
}

export function findTranscriptMatches(
  transcript: Transcript | undefined,
  query: string,
): number[] {
  const q = query.trim().toLowerCase();
  if (!q || !transcript) {
    return [];
  }
  const matchedTurns: number[] = [];
  transcript.turns.forEach((turn, idx) => {
    if (turn.user_text.toLowerCase().includes(q)) {
      matchedTurns.push(idx);
      return;
    }
    const inSteps = turn.steps.some(
      (s) =>
        s.text.toLowerCase().includes(q) ||
        (s.tool_name || "").toLowerCase().includes(q) ||
        (s.tool_params_json || "").toLowerCase().includes(q),
    );
    if (inSteps) {
      matchedTurns.push(idx);
    }
  });
  return matchedTurns;
}

export function renderQuickOpenModalHtml(qo: QuickOpenModalState): string {
  if (!qo.open) {
    return "";
  }
  const q = qo.query.trim().toLowerCase();
  const filtered = (q
    ? qo.files.filter((f) => f.toLowerCase().includes(q))
    : qo.files
  ).slice(0, 40);
  const selIdx = Math.max(0, Math.min(qo.selectedIndex, Math.max(0, filtered.length - 1)));

  const rowsHtml =
    filtered.length > 0
      ? filtered
          .map((fp, idx) => {
            const iconHtml = renderFileTypeIconHtml(fp, "rg-file-icon-inline", true);
            return `
          <button
            type="button"
            class="rg-popover-item${idx === selIdx ? " is-selected" : ""}"
            data-action="quick-open-pick"
            data-file-path="${escapeHtml(fp)}"
          >
            <span style="display:flex;align-items:center;gap:7px;min-width:0;overflow:hidden">
              ${iconHtml || ICONS.fileText}
              <span style="font-family:var(--font-mono);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(fp)}</span>
            </span>
          </button>
        `;
          })
          .join("")
      : `<div style="padding:14px;color:var(--text-muted);font-size:12px">No matching files in active project.</div>`;

  return `
    <div class="rg-modal-backdrop" data-action="close-quick-open">
      <div class="rg-quick-open-card" role="dialog" aria-modal="true" aria-label="Quick Open Workspace File">
        <div class="rg-quick-open-head">
          ${ICONS.search}
          <input
            type="search"
            id="quick-open-input"
            class="rg-quick-open-input"
            placeholder="Open file in Right Side Panel (Ctrl+P)..."
            value="${escapeHtml(qo.query)}"
          />
          <button type="button" class="rg-mini-btn" data-action="close-quick-open" title="Close (Esc)">${ICONS.close}</button>
        </div>
        <div class="rg-quick-open-list">${rowsHtml}</div>
      </div>
    </div>
  `;
}

export function renderChatSearchBarHtml(
  cs: ChatSearchState,
  hasMoreOlder = false,
): string {
  if (!cs.open) {
    return "";
  }
  const total = cs.matchIndices.length;
  const counterText =
    cs.query.trim().length === 0
      ? ""
      : total > 0
        ? `${cs.activeMatch + 1} / ${total}`
        : "0 matches";

  return `
    <div class="rg-chat-search-bar" role="search" aria-label="Find in conversation">
      ${ICONS.search}
      <input
        type="search"
        id="chat-find-input"
        class="rg-chat-search-input"
        placeholder="Find in conversation (Ctrl+F)..."
        value="${escapeHtml(cs.query)}"
      />
      ${hasMoreOlder ? `<span class="rg-chat-search-count" title="Scroll up to load older history before searching">Loaded turns only</span>` : ""}
      ${counterText ? `<span class="rg-chat-search-count">${escapeHtml(counterText)}</span>` : ""}
      <button type="button" class="rg-mini-btn" data-action="chat-find-prev"${total === 0 ? " disabled" : ""} title="Previous match">&lt;</button>
      <button type="button" class="rg-mini-btn" data-action="chat-find-next"${total === 0 ? " disabled" : ""} title="Next match">&gt;</button>
      <button type="button" class="rg-mini-btn" data-action="close-chat-find" title="Close (Esc)">${ICONS.close}</button>
    </div>
  `;
}
