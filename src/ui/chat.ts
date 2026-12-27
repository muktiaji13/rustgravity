import { escapeHtml, renderSafeMarkdown } from "../markdown";
import { type AppState, formatRelativeAge } from "../state";
import type { StepRecord, TurnRecord } from "../types";
import { ICONS } from "./icons";
import {
  extractConversationTasks,
  renderConvMoreMenuHtml,
  renderFloatingOverviewHtml,
} from "./overview_panel";

export function stepDomKey(
  turnId: string,
  stepIndex: number,
  kind: string,
): string {
  return `${turnId}:${stepIndex}:${kind}`;
}

export function formatToolStepBody(step: StepRecord): string {
  const bodyParts = [
    step.tool_params_json || "",
    step.tool_output ? `Output:\n${step.tool_output}` : "",
    step.error_message ? `Error: ${step.error_message}` : "",
  ]
    .filter((part) => part.length > 0)
    .join("\n\n")
    .trim();
  return bodyParts || "Running...";
}

function renderStep(
  turnId: string,
  step: StepRecord,
  verboseSteps = false,
): string {
  const domKey = escapeHtml(stepDomKey(turnId, step.step_index, step.kind));
  const statusClass =
    step.status === "active"
      ? " is-active"
      : step.status === "error"
        ? " is-error"
        : "";
  const dur =
    step.duration_seconds != null
      ? ` - ${step.duration_seconds.toFixed(1)}s`
      : "";

  if (step.kind === "thinking") {
    return `
      <details class="rg-step-card"${step.status === "active" || verboseSteps ? " open" : ""}>
        <summary>
          <span style="display:inline-flex;align-items:center;gap:6px">${ICONS.thinking}<span>Thinking${escapeHtml(dur)}</span></span>
          <span class="rg-status-pill${statusClass}" data-step-status-key="${domKey}">${escapeHtml(step.status)}</span>
        </summary>
        <div class="rg-step-body" data-step-key="${domKey}">${escapeHtml(step.text)}</div>
      </details>
    `;
  }

  if (step.kind === "tool" || step.kind === "permission-denied") {
    const label = step.tool_name || "tool";
    return `
      <details class="rg-step-card"${step.kind === "permission-denied" || verboseSteps ? " open" : ""}>
        <summary>
          <span style="display:inline-flex;align-items:center;gap:6px">${ICONS.tool}<span>Tool: ${escapeHtml(label)}${escapeHtml(dur)}</span></span>
          <span style="display:inline-flex;align-items:center;gap:6px">
            <button type="button" class="rg-mini-btn" data-action="inspect-step-task" data-task-id="live:${domKey}" title="Inspect output in Right Side Panel">Output</button>
            <span class="rg-status-pill${statusClass}" data-step-status-key="${domKey}">${escapeHtml(step.status)}</span>
          </span>
        </summary>
        <div class="rg-step-body" data-step-key="${domKey}">${escapeHtml(formatToolStepBody(step))}</div>
      </details>
    `;
  }

  return `
    <div class="rg-markdown" data-step-key="${domKey}">${renderSafeMarkdown(step.text)}</div>
  `;
}

function renderTurn(
  state: AppState,
  convId: string,
  turn: TurnRecord,
  isLatest: boolean,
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

  const isTurnRunning = isLatest && Boolean(state.inFlightByConv[convId]);
  const liveProgressHtml = isTurnRunning
    ? `
      <div class="rg-live-turn-bar" id="live-turn-progress-bar" data-turn-id="${escapeHtml(turn.turn_id)}">
        <span class="rg-spinner" aria-hidden="true"></span>
        <span class="rg-live-turn-label" id="live-turn-progress-label">${escapeHtml(describeLiveTurnProgress(turn))}</span>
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

  return `
    <article class="rg-turn" data-turn-id="${escapeHtml(turn.turn_id)}">
      <div class="rg-user-msg">${escapeHtml(turn.user_text)}</div>
      <div class="rg-assistant-block">
        ${turn.steps.map((s) => renderStep(turn.turn_id, s, state.settings.conversation_steps === "verbose")).join("")}
        ${liveProgressHtml}
        ${permissionCardHtml}
        <div class="rg-turn-footer">
          ${copyBtnHtml}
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
          ${metaSpanHtml}
        </div>
      </div>
    </article>
  `;
}

export function describeLiveTurnProgress(turn: TurnRecord): string {
  for (let i = turn.steps.length - 1; i >= 0; i -= 1) {
    const s = turn.steps[i];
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

export function renderChatAreaHtml(
  state: AppState,
  authUi?: AuthBannerUiState,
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
  const turns = transcript?.turns || [];
  const lastErr = activeConv
    ? state.lastErrorByConv[activeConv.local_id]
    : null;

  const isLoadingTranscript =
    Boolean(activeConv) && state.loadingTranscriptId === activeConv?.local_id;

  const bodyHtml =
    turns.length > 0
      ? turns
          .map((t, idx) =>
            renderTurn(state, activeConv!.local_id, t, idx === turns.length - 1),
          )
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

  const errorBanner = lastErr
    ? `<div class="rg-permission-card" style="border-color:rgba(239,68,68,0.5)"><div class="rg-permission-title" style="color:var(--accent-red)">Session Error</div><div style="font-size:12px">${escapeHtml(lastErr)}</div></div>`
    : "";

  const showDiffButton =
    state.settings.interface_layout === "software-engineering" ||
    state.diffDrawerOpen ||
    true;
  const overview = activeConv
    ? state.overviewByConv[activeConv.local_id]
    : undefined;
  const hasRunningTask = extractConversationTasks(transcript, overview).some(
    (t) => t.status === "active",
  );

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
        ${
          showDiffButton
            ? `<button type="button" class="rg-icon-btn${state.diffDrawerOpen ? " is-active" : ""}" data-action="toggle-diff-drawer" title="Toggle Right Side Panel (Ctrl+Shift+B)">${ICONS.panelRight}</button>`
            : ""
        }
      </div>
    </div>

    ${stickyTopCard}

    <div class="rg-chat-body-wrap">
      <div class="rg-chat-scroll" id="chat-scroll-container">
        <div class="rg-chat-column">
          ${bodyHtml}
          ${errorBanner}
        </div>
      </div>
      <div id="overview-panel-slot">${renderFloatingOverviewHtml(state)}</div>
    </div>
  `;
}
