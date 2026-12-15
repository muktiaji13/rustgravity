import { escapeHtml, renderSafeMarkdown } from "../markdown";
import { type AppState, formatRelativeAge } from "../state";
import type { StepRecord, TurnRecord } from "../types";

export function stepDomKey(
  turnId: string,
  stepIndex: number,
  kind: string,
): string {
  return `${turnId}:${stepIndex}:${kind}`;
}

function renderStep(turnId: string, step: StepRecord): string {
  const domKey = escapeHtml(stepDomKey(turnId, step.step_index, step.kind));
  const statusClass =
    step.status === "active"
      ? " is-active"
      : step.status === "error"
        ? " is-error"
        : "";
  const dur =
    step.duration_seconds != null
      ? ` · ${step.duration_seconds.toFixed(1)}s`
      : "";

  if (step.kind === "thinking") {
    return `
      <details class="rg-step-card"${step.status === "active" ? " open" : ""}>
        <summary>
          <span>💭 Thinking${escapeHtml(dur)}</span>
          <span class="rg-status-pill${statusClass}" data-step-status-key="${domKey}">${escapeHtml(step.status)}</span>
        </summary>
        <div class="rg-step-body" data-step-key="${domKey}">${escapeHtml(step.text)}</div>
      </details>
    `;
  }

  if (step.kind === "tool" || step.kind === "permission-denied") {
    const label = step.tool_name || "tool";
    const bodyParts = [
      step.tool_params_json || "",
      step.tool_output ? `Output:\n${step.tool_output}` : "",
      step.error_message ? `Error: ${step.error_message}` : "",
    ]
      .filter((part) => part.length > 0)
      .join("\n\n")
      .trim();
    return `
      <details class="rg-step-card"${step.kind === "permission-denied" ? " open" : ""}>
        <summary>
          <span>🔧 Tool: ${escapeHtml(label)}${escapeHtml(dur)}</span>
          <span class="rg-status-pill${statusClass}" data-step-status-key="${domKey}">${escapeHtml(step.status)}</span>
        </summary>
        <div class="rg-step-body" data-step-key="${domKey}">${escapeHtml(bodyParts || "Running...")}</div>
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
        <div class="rg-permission-title">
          🛡 Permission required (${escapeHtml(
            turn.denied_actions.join(", ") || "Tool execution blocked in Request Review",
          )})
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
    ? ` · ${turn.usage.total_tokens.toLocaleString()} tokens`
    : "";

  return `
    <article class="rg-turn" data-turn-id="${escapeHtml(turn.turn_id)}">
      <div class="rg-user-msg">${escapeHtml(turn.user_text)}</div>
      <div class="rg-assistant-block">
        ${turn.steps.map((s) => renderStep(turn.turn_id, s)).join("")}
        ${permissionCardHtml}
        <div class="rg-turn-footer">
          <button
            type="button"
            class="rg-mini-btn"
            data-action="copy-turn"
            data-turn-text="${escapeHtml(assistantText)}"
            title="Copy response"
          >❐ Copy</button>
          <span>${escapeHtml(formatRelativeAge(turn.created_at_ms))}${escapeHtml(tokensInfo)}</span>
        </div>
      </div>
    </article>
  `;
}

export interface AuthBannerUiState {
  loginUrl: string | null;
  codeDraft: string;
  busy: boolean;
  error: string | null;
  copied: boolean;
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

  const missingCliCard = !state.agyHealth.found
    ? `
      <div class="rg-banner-card">
        <h3>Antigravity CLI (<code>agy</code>) Not Found</h3>
        <p style="margin:0 0 8px;color:var(--text-secondary)">
          RustGravity requires Google's official <code>agy</code> CLI binary. Install it or set a custom path in Settings → Storage:
        </p>
        <div class="rg-code-block">
          <pre><code>${escapeHtml(state.agyHealth.install_hint)}</code></pre>
        </div>
      </div>
    `
    : state.agyHealth.authenticated === false
      ? `
      <div class="rg-banner-card" style="border-color:rgba(59,130,246,0.45)">
        <h3 style="margin:0 0 6px;font-size:14px">One-Time Google Sign-In for <code>agy</code> CLI</h3>
        <p style="margin:0 0 10px;font-size:12.5px;color:var(--text-secondary);line-height:1.45">
          Your local Antigravity projects and conversations are loaded! To send new prompts, sign into <code>agy</code> once below (saved permanently to local disk—no chroot Firefox popup required):
        </p>
        ${
          authUi?.loginUrl
            ? `
          <div class="rg-code-block" style="margin-bottom:10px">
            <pre style="white-space:pre-wrap;word-break:break-all;font-size:11.5px"><code>${escapeHtml(authUi.loginUrl)}</code></pre>
          </div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;margin-bottom:10px">
            <button type="button" class="rg-btn-primary" data-action="copy-login-url">${authUi.copied ? "✓ Link Copied!" : "Copy Login Link"}</button>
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
            : `
          <button type="button" class="rg-btn-primary" data-action="start-agy-login"${authUi?.busy ? " disabled" : ""}>
            ${authUi?.busy ? "Generating Login Link..." : "Generate Login Link (No Auto-Firefox)"}
          </button>
        `
        }
        ${
          authUi?.error
            ? `<div style="margin-top:8px;font-size:12px;color:var(--accent-red)">${escapeHtml(authUi.error)}</div>`
            : ""
        }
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

  const bodyHtml =
    turns.length > 0
      ? turns
          .map((t, idx) =>
            renderTurn(state, activeConv!.local_id, t, idx === turns.length - 1),
          )
          .join("")
      : `
      <div class="rg-empty-hero">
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
    state.diffDrawerOpen;

  return `
    <div class="rg-canvas-header">
      <div class="rg-breadcrumb">
        ${
          state.sidebarCollapsed
            ? `<button type="button" class="rg-icon-btn" data-action="toggle-sidebar" title="Expand sidebar (Ctrl+B)">◧</button>`
            : ""
        }
        <span class="rg-breadcrumb-proj">${escapeHtml(breadcrumbProj)}</span>
        <span class="rg-breadcrumb-sep">/</span>
        <span class="rg-breadcrumb-conv">${escapeHtml(breadcrumbConv)}</span>
      </div>
      <div class="rg-header-actions">
        ${
          showDiffButton
            ? `<button type="button" class="rg-icon-btn${state.diffDrawerOpen ? " is-active" : ""}" data-action="toggle-diff-drawer" title="Toggle Files Changed (Git Diff)">◨</button>`
            : ""
        }
      </div>
    </div>

    <div class="rg-chat-scroll" id="chat-scroll-container">
      <div class="rg-chat-column">
        ${missingCliCard}
        ${bodyHtml}
        ${errorBanner}
      </div>
    </div>
  `;
}
