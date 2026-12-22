import "./styles/app.css";
import { type ApiClient, createTauriApiClient } from "./ipc";
import { escapeHtml, renderSafeMarkdown } from "./markdown";
import {
  type AppState,
  type SettingsTab,
  applyStreamEventToTranscript,
  createInitialState,
  onTurnFinishedDequeue,
  removeQueuedPrompt,
  submitComposerPrompt,
} from "./state";
import { StreamBatcher } from "./stream_batcher";
import type {
  ExecutionMode,
  FrontendStreamEvent,
  InterfaceLayout,
  QueueMode,
  SendKey,
} from "./types";
import {
  type AuthBannerUiState,
  formatToolStepBody,
  renderChatAreaHtml,
  stepDomKey,
} from "./ui/chat";
import {
  type ModelMenuState,
  SLASH_COMMANDS,
  USAGE_SUBMENU_KEY,
  renderComposerHtml,
  renderModelPickerHtml,
  resolveInitialModelSubmenu,
} from "./ui/composer";
import { renderDiffDrawerHtml } from "./ui/diff_drawer";
import { ICONS } from "./ui/icons";
import {
  type SettingsAuxOutput,
  renderSettingsModalHtml,
} from "./ui/settings_modal";
import { renderSidebarHtml } from "./ui/sidebar";

type PopoverState =
  | { kind: "none" }
  | { kind: "slash"; items: Array<{ cmd: string; desc: string }> }
  | { kind: "files"; atIndex: number; files: string[] };

export async function mountApp(
  root: HTMLElement,
  client: ApiClient = createTauriApiClient(),
): Promise<() => void> {
  let state: AppState = createInitialState();
  let draftText = "";
  let popover: PopoverState = { kind: "none" };
  const modelMenu: ModelMenuState = { open: false, activeSubmenu: null };
  let diffFileFilter: string | null = null;
  let disposed = false;
  let selectSeq = 0;
  let fileLookupSeq = 0;
  let fileLookupTimer: ReturnType<typeof setTimeout> | null = null;
  let usageRefreshPromise: Promise<void> | null = null;
  let usageRefreshBusy = false;
  const prefetchedConvs = new Set<string>();
  const stoppedByUser: Record<string, boolean> = {};
  const settingsAux: SettingsAuxOutput = {
    usageText: "",
    maintenanceText: "",
  };
  const authUi: AuthBannerUiState = {
    loginUrl: null,
    codeDraft: "",
    busy: false,
    error: null,
    copied: false,
    hasQueuedSend: false,
  };
  let pendingPromptAfterLogin: string | null = null;
  const collapsedProjects: Record<string, boolean> = {};
  const batcher = new StreamBatcher();

  function renderPopoverHtml(): string {
    if (popover.kind === "none") {
      return "";
    }
    if (popover.kind === "slash") {
      if (popover.items.length === 0) return "";
      return `
        <div class="rg-popover">
          ${popover.items
            .map(
              (item) => `
            <button type="button" class="rg-popover-item" data-action="pick-slash" data-slash-cmd="${escapeHtml(item.cmd)}">
              <span style="font-family:var(--font-mono);color:var(--text-code)">${escapeHtml(item.cmd)}</span>
              <span style="color:var(--text-muted);font-size:11.5px">${escapeHtml(item.desc)}</span>
            </button>
          `,
            )
            .join("")}
        </div>
      `;
    }
    if (popover.files.length === 0) return "";
    return `
      <div class="rg-popover">
        ${popover.files
          .map(
            (f) => `
          <button type="button" class="rg-popover-item" data-action="pick-file-mention" data-file-mention="${escapeHtml(f)}">
            <span style="font-family:var(--font-mono)">@${escapeHtml(f)}</span>
          </button>
        `,
          )
          .join("")}
      </div>
    `;
  }

  function renderFullShell(forceComposerFocus = false): void {
    const oldScroller = root.querySelector<HTMLElement>(
      "#chat-scroll-container",
    );
    const wasNearBottom =
      !oldScroller ||
      oldScroller.scrollHeight -
        oldScroller.scrollTop -
        oldScroller.clientHeight <=
        48;
    const prevScroll = oldScroller?.scrollTop ?? 0;

    const liveCodeInput = root.querySelector<HTMLInputElement>(
      "#agy-login-code-input",
    );
    if (liveCodeInput) {
      authUi.codeDraft = liveCodeInput.value;
    }

    const activeEl = document.activeElement;
    const wasSearchFocused = activeEl?.id === "sidebar-search";
    const wasLoginCodeFocused = activeEl?.id === "agy-login-code-input";
    const wasComposerFocused = activeEl?.id === "composer-input";
    const oldComposer = wasComposerFocused
      ? (activeEl as HTMLTextAreaElement)
      : null;
    const selStart = oldComposer?.selectionStart ?? null;
    const selEnd = oldComposer?.selectionEnd ?? null;

    const remoteOn =
      (state.remoteStatus?.running ?? false) ||
      state.settings.remote_control_on_session;

    root.innerHTML = `
      <header class="rg-menubar">
        <div class="rg-menubar-left">
          <span class="rg-menubar-brand">RustGravity</span>
          <button type="button" class="rg-menubar-btn" data-action="add-project">Workspace</button>
          <button type="button" class="rg-menubar-btn" data-action="toggle-sidebar">View</button>
          <button type="button" class="rg-menubar-btn" data-action="open-settings">Settings</button>
        </div>
        <div class="rg-menubar-right">
          <button type="button" class="rg-remote-badge" data-action="open-settings" title="Configure Antigravity Remote Control">
            <span class="rg-remote-dot${remoteOn ? " is-on" : ""}"></span>
            <span>Remote ${remoteOn ? "ON" : "OFF"}</span>
          </button>
        </div>
      </header>

      <div class="rg-shell">
        <div id="sidebar-slot" class="rg-sidebar-slot">${renderSidebarHtml(state, collapsedProjects)}</div>
        <main class="rg-center">
          <div id="chat-area-slot" class="rg-chat-area-slot">${renderChatAreaHtml(state, authUi)}</div>
          <div id="composer-slot">${renderComposerHtml(state, draftText, renderPopoverHtml(), modelMenu, usageRefreshBusy)}</div>
        </main>
        <div id="diff-drawer-slot">${renderDiffDrawerHtml(state, diffFileFilter)}</div>
      </div>

      <div id="settings-modal-slot">${renderSettingsModalHtml(state, settingsAux)}</div>
    `;

    const scroller = root.querySelector<HTMLElement>("#chat-scroll-container");
    if (scroller) {
      scroller.scrollTop = wasNearBottom ? scroller.scrollHeight : prevScroll;
    }

    if (wasSearchFocused) {
      const searchEl = root.querySelector<HTMLInputElement>("#sidebar-search");
      if (searchEl) {
        searchEl.focus();
        searchEl.setSelectionRange(
          searchEl.value.length,
          searchEl.value.length,
        );
      }
    } else if (wasLoginCodeFocused) {
      const codeEl = root.querySelector<HTMLInputElement>(
        "#agy-login-code-input",
      );
      if (codeEl) {
        codeEl.focus();
      }
    } else if (wasComposerFocused || forceComposerFocus) {
      const input = root.querySelector<HTMLTextAreaElement>("#composer-input");
      if (input) {
        input.focus();
        const start =
          selStart !== null && !forceComposerFocus
            ? Math.min(selStart, input.value.length)
            : input.value.length;
        const end =
          selEnd !== null && !forceComposerFocus
            ? Math.min(selEnd, input.value.length)
            : input.value.length;
        input.setSelectionRange(start, end);
      }
    }
  }

  function refreshPopoverSlot(): void {
    const slot = root.querySelector<HTMLElement>("#composer-popover-slot");
    if (slot) {
      slot.innerHTML = renderPopoverHtml();
    }
  }

  function refreshModelMenuSlot(): void {
    const slot = root.querySelector<HTMLElement>("#composer-model-slot");
    if (!slot) return;
    const activeConv = state.conversations.find(
      (c) => c.local_id === state.activeConversationId,
    );
    const currentModel = activeConv?.model || state.settings.default_model;
    slot.innerHTML = renderModelPickerHtml(
      state,
      currentModel,
      modelMenu,
      usageRefreshBusy,
    );
  }

  function refreshSidebarOnly(): void {
    const slot = root.querySelector<HTMLElement>("#sidebar-slot");
    if (!slot) {
      renderFullShell();
      return;
    }
    const activeEl = document.activeElement;
    const wasSearchFocused = activeEl?.id === "sidebar-search";
    const selStart = wasSearchFocused
      ? (activeEl as HTMLInputElement).selectionStart
      : null;
    const selEnd = wasSearchFocused
      ? (activeEl as HTMLInputElement).selectionEnd
      : null;
    slot.innerHTML = renderSidebarHtml(state, collapsedProjects);
    if (wasSearchFocused) {
      const searchEl = root.querySelector<HTMLInputElement>("#sidebar-search");
      if (searchEl) {
        searchEl.focus();
        if (selStart !== null && selEnd !== null) {
          searchEl.setSelectionRange(selStart, selEnd);
        }
      }
    }
  }

  function refreshChatAreaOnly(): void {
    const slot = root.querySelector<HTMLElement>("#chat-area-slot");
    if (!slot) {
      renderFullShell();
      return;
    }
    const oldScroller = root.querySelector<HTMLElement>(
      "#chat-scroll-container",
    );
    const wasNearBottom =
      !oldScroller ||
      oldScroller.scrollHeight -
        oldScroller.scrollTop -
        oldScroller.clientHeight <=
        48;
    const prevScroll = oldScroller?.scrollTop ?? 0;
    slot.innerHTML = renderChatAreaHtml(state, authUi);
    const scroller = root.querySelector<HTMLElement>("#chat-scroll-container");
    if (scroller) {
      scroller.scrollTop = wasNearBottom ? scroller.scrollHeight : prevScroll;
    }
  }

  function refreshSettingsOnly(): void {
    const slot = root.querySelector<HTMLElement>("#settings-modal-slot");
    if (!slot) {
      renderFullShell();
      return;
    }
    slot.innerHTML = renderSettingsModalHtml(state, settingsAux);
  }

  function refreshUsageInBackground(): Promise<void> {
    if (!client.refreshUsageSnapshot) {
      return Promise.resolve();
    }
    if (usageRefreshPromise) {
      return usageRefreshPromise;
    }
    usageRefreshBusy = true;
    if (modelMenu.open && modelMenu.activeSubmenu === USAGE_SUBMENU_KEY) {
      refreshModelMenuSlot();
    }
    const run = (async () => {
      try {
        const snap = await client.refreshUsageSnapshot!();
        if (!disposed) {
          state = { ...state, usageSnapshot: snap };
        }
      } catch {
        // Keep previously cached snapshot visible if offline/unauthenticated
      } finally {
        usageRefreshBusy = false;
        usageRefreshPromise = null;
        if (!disposed) {
          if (modelMenu.open && modelMenu.activeSubmenu === USAGE_SUBMENU_KEY) {
            refreshModelMenuSlot();
          }
          if (state.settingsOpen && state.settingsTab === "models") {
            refreshSettingsOnly();
          }
        }
      }
    })();
    usageRefreshPromise = run;
    return run;
  }

  async function applyComposerConfig(
    chosenModel: string,
    chosenEffort: string,
    chosenMode: ExecutionMode,
  ): Promise<void> {
    // Apply optimistically in UI immediately so model switches feel instantaneous
    const convId = state.activeConversationId;
    if (convId) {
      state = {
        ...state,
        conversations: state.conversations.map((c) =>
          c.local_id === convId
            ? { ...c, model: chosenModel, effort: chosenEffort, mode: chosenMode }
            : c,
        ),
      };
      refreshModelMenuSlot();
      const updated = await client.updateConversationConfig(
        convId,
        chosenModel,
        chosenEffort,
        chosenMode,
      );
      if (!disposed) {
        state = {
          ...state,
          conversations: state.conversations.map((c) =>
            c.local_id === updated.local_id ? updated : c,
          ),
        };
        void client.prewarmSession?.(convId);
      }
    } else {
      state = {
        ...state,
        settings: {
          ...state.settings,
          default_model: chosenModel,
          default_effort: chosenEffort,
          default_mode: chosenMode,
        },
      };
      refreshModelMenuSlot();
      const savedSettings = await client.saveAppSettings(state.settings);
      if (!disposed) {
        state = { ...state, settings: savedSettings };
      }
    }
  }

  async function openUsageView(): Promise<void> {
    modelMenu.open = false;
    modelMenu.activeSubmenu = null;
    popover = { kind: "none" };
    state = { ...state, settingsOpen: true, settingsTab: "models" };
    settingsAux.usageText = "Refreshing server quota and local token usage...";
    refreshModelMenuSlot();
    refreshPopoverSlot();
    refreshSettingsOnly();
    void refreshUsageInBackground();
    try {
      settingsAux.usageText = await client.getUsage();
    } catch (err) {
      settingsAux.usageText =
        err instanceof Error ? err.message : String(err);
    }
    if (state.settingsOpen && state.settingsTab === "models") {
      refreshSettingsOnly();
    }
  }

  async function ensureTranscriptLoaded(convId: string): Promise<void> {
    if (!state.transcripts[convId]) {
      const transcript = await client.getConversationTranscript(convId);
      if (disposed || state.transcripts[convId]) {
        return;
      }
      state = {
        ...state,
        transcripts: {
          ...state.transcripts,
          [convId]: transcript,
        },
      };
    }
  }

  async function selectConversation(convId: string): Promise<void> {
    const seq = ++selectSeq;
    const conv = state.conversations.find((c) => c.local_id === convId);
    const alreadyCached = Boolean(state.transcripts[convId]);
    state = {
      ...state,
      activeConversationId: convId,
      activeProjectId: conv ? conv.project_id : state.activeProjectId,
      loadingTranscriptId: alreadyCached ? null : convId,
    };
    renderFullShell(true);
    void client.prewarmSession?.(convId);
    if (!alreadyCached) {
      await ensureTranscriptLoaded(convId);
      if (disposed || seq !== selectSeq || state.activeConversationId !== convId) {
        return;
      }
      state = { ...state, loadingTranscriptId: null };
      refreshChatAreaOnly();
    }
    if (state.diffDrawerOpen) {
      await loadGitDiff();
      if (!disposed && seq === selectSeq) {
        renderFullShell();
      }
    }
  }

  async function loadGitDiff(): Promise<void> {
    const activeConv = state.conversations.find(
      (c) => c.local_id === state.activeConversationId,
    );
    const projId = activeConv ? activeConv.project_id : state.activeProjectId;
    try {
      const diff = await client.getProjectGitDiff(projId, diffFileFilter);
      state = { ...state, gitDiff: diff };
    } catch {
      state = {
        ...state,
        gitDiff: { files: [], diff_text: "", is_git_repo: false },
      };
    }
  }

  async function createConversationForProject(
    projectId: string | null,
  ): Promise<string> {
    const created = await client.createNewConversation({
      projectId,
      model: state.settings.default_model,
      effort: state.settings.default_effort,
      mode: state.settings.default_mode,
    });
    state = {
      ...state,
      conversations: [created, ...state.conversations],
      activeConversationId: created.local_id,
      activeProjectId: projectId,
      transcripts: {
        ...state.transcripts,
        [created.local_id]: { local_id: created.local_id, turns: [] },
      },
    };
    return created.local_id;
  }

  async function dispatchPromptToBackend(
    convId: string,
    promptText: string,
  ): Promise<void> {
    stoppedByUser[convId] = false;
    const existingTranscript = state.transcripts[convId] || {
      local_id: convId,
      turns: [],
    };
    const tempTurnId = `pending-${Date.now()}`;
    state = {
      ...state,
      transcripts: {
        ...state.transcripts,
        [convId]: {
          local_id: convId,
          turns: [
            ...existingTranscript.turns,
            {
              turn_id: tempTurnId,
              user_text: promptText,
              created_at_ms: Date.now(),
              steps: [],
              usage: null,
              denied_actions: [],
            },
          ],
        },
      },
    };
    renderFullShell(true);

    try {
      const realTurnId = await client.sendChatMessage(convId, promptText);
      const currentTranscript = state.transcripts[convId];
      if (currentTranscript) {
        state = {
          ...state,
          transcripts: {
            ...state.transcripts,
            [convId]: {
              ...currentTranscript,
              turns: currentTranscript.turns.map((t) =>
                t.turn_id === tempTurnId ? { ...t, turn_id: realTurnId } : t,
              ),
            },
          },
        };
      }
    } catch (err) {
      // Roll back unsent optimistic turn on failure
      const currentTranscript = state.transcripts[convId];
      state = {
        ...state,
        inFlightByConv: { ...state.inFlightByConv, [convId]: false },
        transcripts: currentTranscript
          ? {
              ...state.transcripts,
              [convId]: {
                ...currentTranscript,
                turns: currentTranscript.turns.filter(
                  (t) => t.turn_id !== tempTurnId,
                ),
              },
            }
          : state.transcripts,
        lastErrorByConv: {
          ...state.lastErrorByConv,
          [convId]: err instanceof Error ? err.message : String(err),
        },
      };
      renderFullShell(true);
    }
  }

  async function handleSendOrStop(): Promise<void> {
    const liveInput = root.querySelector<HTMLTextAreaElement>("#composer-input");
    if (liveInput) {
      draftText = liveInput.value;
    }
    let convId = state.activeConversationId;
    const isBusy = convId ? Boolean(state.inFlightByConv[convId]) : false;

    if (isBusy && draftText.trim().length === 0 && convId) {
      stoppedByUser[convId] = true;
      try {
        await client.stopChatGeneration(convId);
      } catch {
        state = {
          ...state,
          inFlightByConv: { ...state.inFlightByConv, [convId]: false },
        };
        renderFullShell(true);
      }
      return;
    }

    const trimmed = draftText.trim();
    if (!trimmed) {
      return;
    }

    if (trimmed === "/clear") {
      draftText = "";
      popover = { kind: "none" };
      await createConversationForProject(state.activeProjectId);
      renderFullShell(true);
      return;
    }

    if (trimmed === "/usage" || trimmed === "/quota") {
      draftText = "";
      await openUsageView();
      return;
    }

    if (state.agyHealth.found && state.agyHealth.authenticated === false) {
      pendingPromptAfterLogin = trimmed;
      authUi.hasQueuedSend = true;
      draftText = "";
      popover = { kind: "none" };
      if (!authUi.loginUrl && !authUi.busy && client.startAgyLogin) {
        authUi.busy = true;
        authUi.error = null;
        renderFullShell();
        try {
          authUi.loginUrl = await client.startAgyLogin();
        } catch (err) {
          authUi.error = err instanceof Error ? err.message : String(err);
        } finally {
          authUi.busy = false;
          renderFullShell();
          root.querySelector<HTMLInputElement>("#agy-login-code-input")?.focus();
        }
      } else {
        renderFullShell();
        root.querySelector<HTMLInputElement>("#agy-login-code-input")?.focus();
      }
      return;
    }

    if (!convId) {
      convId = await createConversationForProject(state.activeProjectId);
    }

    const result = submitComposerPrompt(state, convId, trimmed);
    state = result.nextState;
    draftText = "";
    popover = { kind: "none" };

    if (result.dispatchNow) {
      await dispatchPromptToBackend(convId, result.dispatchNow);
    } else {
      renderFullShell(true);
    }
  }

  function updateStepStatusBadgeDom(domKey: string, status: string): void {
    const badge = root.querySelector<HTMLElement>(
      `[data-step-status-key="${domKey}"]`,
    );
    if (badge) {
      badge.textContent = status;
      badge.classList.toggle("is-active", status === "active");
      badge.classList.toggle("is-error", status === "error");
    }
  }

  function handleStreamEvent(ev: FrontendStreamEvent): void {
    if (ev.type === "conversation_updated") {
      state = {
        ...state,
        conversations: state.conversations.map((c) =>
          c.local_id === ev.conversation.local_id ? ev.conversation : c,
        ),
      };
      renderFullShell();
      return;
    }

    const convId = ev.local_id;
    const current = state.transcripts[convId] || {
      local_id: convId,
      turns: [],
    };

    if (ev.type === "turn_started") {
      const turns = [...current.turns];
      const hasTurn = turns.some((t) => t.turn_id === ev.turn_id);
      if (!hasTurn) {
        const pendingIdx = turns.findIndex((t) =>
          t.turn_id.startsWith("pending-"),
        );
        if (pendingIdx >= 0) {
          turns[pendingIdx] = { ...turns[pendingIdx], turn_id: ev.turn_id };
        } else {
          turns.push({
            turn_id: ev.turn_id,
            user_text: "(Continued turn)",
            created_at_ms: Date.now(),
            steps: [],
            usage: null,
            denied_actions: [],
          });
        }
      }
      state = {
        ...state,
        inFlightByConv: { ...state.inFlightByConv, [convId]: true },
        transcripts: {
          ...state.transcripts,
          [convId]: { local_id: convId, turns },
        },
      };
      if (convId === state.activeConversationId) {
        renderFullShell();
      }
      return;
    }

    if (ev.type === "session_bound") {
      state = {
        ...state,
        conversations: state.conversations.map((c) =>
          c.local_id === convId
            ? { ...c, agy_conversation_id: ev.agy_conversation_id }
            : c,
        ),
      };
      return;
    }

    if (ev.type === "step_delta") {
      const domKey = stepDomKey(ev.turn_id, ev.step.step_index, ev.step.kind);
      const existingNode =
        convId === state.activeConversationId
          ? root.querySelector<HTMLElement>(`[data-step-key="${domKey}"]`)
          : null;

      state = {
        ...state,
        transcripts: {
          ...state.transcripts,
          [convId]: applyStreamEventToTranscript(current, ev),
        },
      };

      if (convId !== state.activeConversationId) {
        return;
      }

      if (existingNode && ev.step.kind === "agent-response") {
        const targetText = ev.step.text;
        batcher.enqueue(domKey, targetText, (latestText) => {
          const liveNode = root.querySelector<HTMLElement>(
            `[data-step-key="${domKey}"]`,
          );
          if (liveNode) {
            liveNode.innerHTML = renderSafeMarkdown(latestText);
          }
          const scroller = root.querySelector<HTMLElement>(
            "#chat-scroll-container",
          );
          if (
            scroller &&
            scroller.scrollHeight -
              scroller.scrollTop -
              scroller.clientHeight <=
              64
          ) {
            scroller.scrollTop = scroller.scrollHeight;
          }
        });
      } else if (existingNode && ev.step.kind === "thinking") {
        updateStepStatusBadgeDom(domKey, ev.step.status);
        const targetText = ev.step.text;
        batcher.enqueue(domKey, targetText, (latestText) => {
          const liveNode = root.querySelector<HTMLElement>(
            `[data-step-key="${domKey}"]`,
          );
          if (liveNode) {
            liveNode.textContent = latestText;
          }
        });
      } else if (
        existingNode &&
        (ev.step.kind === "tool" || ev.step.kind === "permission-denied")
      ) {
        updateStepStatusBadgeDom(domKey, ev.step.status);
        const targetText = formatToolStepBody(ev.step);
        batcher.enqueue(domKey, targetText, (latestText) => {
          const liveNode = root.querySelector<HTMLElement>(
            `[data-step-key="${domKey}"]`,
          );
          if (liveNode) {
            liveNode.textContent = latestText;
          }
        });
      } else {
        refreshChatAreaOnly();
      }
      return;
    }

    if (ev.type === "turn_finished") {
      batcher.flushNow();
      const updatedTranscript = applyStreamEventToTranscript(current, ev);
      const latestTurnId =
        updatedTranscript.turns[updatedTranscript.turns.length - 1]?.turn_id;

      state = {
        ...state,
        transcripts: {
          ...state.transcripts,
          [convId]: updatedTranscript,
        },
        lastErrorByConv: {
          ...state.lastErrorByConv,
          [convId]: ev.status === "ERROR" ? ev.error || "Turn failed" : null,
        },
      };

      // If a newer turn already replaced this one (e.g. Immediate mode), do not clear inFlight
      if (latestTurnId && latestTurnId !== ev.turn_id) {
        renderFullShell();
        return;
      }

      const wasUserStopped = Boolean(stoppedByUser[convId]);
      stoppedByUser[convId] = false;

      if (ev.status === "SUCCESS" && !wasUserStopped) {
        const dq = onTurnFinishedDequeue(state, convId);
        state = dq.nextState;
        refreshChatAreaOnly();
        void refreshUsageInBackground();
        if (state.diffDrawerOpen && convId === state.activeConversationId) {
          void loadGitDiff().then(() => renderFullShell());
        }
        if (dq.dispatchNext) {
          void dispatchPromptToBackend(convId, dq.dispatchNext);
        }
      } else {
        state = {
          ...state,
          inFlightByConv: { ...state.inFlightByConv, [convId]: false },
        };
        refreshChatAreaOnly();
      }
    }
  }

  // Fast non-blocking bootstrap: render shell immediately, then load transcript & warm agy in background
  const boot = await client.getBootstrapState();
  const firstConv = boot.conversations[0] || null;
  state = {
    ...state,
    settings: boot.settings,
    projects: boot.projects,
    conversations: boot.conversations,
    models: boot.models,
    agyHealth: boot.agy_health,
    usageSnapshot: boot.cached_usage ?? null,
    activeConversationId: firstConv ? firstConv.local_id : null,
    activeProjectId: firstConv
      ? firstConv.project_id
      : boot.projects[0]?.id || null,
    loadingTranscriptId: firstConv ? firstConv.local_id : null,
  };

  const unlisten = await client.onStreamEvent(handleStreamEvent);
  renderFullShell();

  if (firstConv) {
    const seqAtBoot = selectSeq;
    void (async () => {
      await ensureTranscriptLoaded(firstConv.local_id);
      if (
        !disposed &&
        seqAtBoot === selectSeq &&
        state.activeConversationId === firstConv.local_id
      ) {
        state = { ...state, loadingTranscriptId: null };
        refreshChatAreaOnly();
      }
      void client.prewarmSession?.(firstConv.local_id);
    })();
  }

  // Asynchronous post-render local Antigravity sync, CLI health, models, & quota snapshot refresh
  void (async () => {
    try {
      if (client.syncAntigravityState) {
        const synced = await client.syncAntigravityState();
        if (!disposed) {
          state = {
            ...state,
            projects: synced.projects,
            conversations: synced.conversations,
          };
          refreshSidebarOnly();
        }
      }
      if (client.probeAgyHealth) {
        const health = await client.probeAgyHealth();
        if (!disposed) {
          state = { ...state, agyHealth: health };
          refreshChatAreaOnly();
        }
      }
      const liveModels = await client.refreshModels();
      if (!disposed && liveModels.length > 0) {
        state = { ...state, models: liveModels };
        refreshModelMenuSlot();
        if (state.settingsOpen && state.settingsTab === "models") {
          refreshSettingsOnly();
        }
      }
      void refreshUsageInBackground();
    } catch {
      // Offline / missing CLI already handled by bootstrap health card
    }
  })();

  // Delegated Event Listeners
  const onClick = async (e: MouseEvent) => {
    const rawTarget = e.target as HTMLElement | null;
    if (!rawTarget) return;

    // 1. Intercept ALL anchor clicks anywhere in the WebView so untrusted links never navigate the window
    const anchor = rawTarget.closest<HTMLAnchorElement>("a[href]");
    if (anchor) {
      e.preventDefault();
      const href = anchor.getAttribute("href") || "";
      if (/^https?:\/\//i.test(href)) {
        try {
          await client.openExternalUrl(href);
        } catch {
          // ignore
        }
      }
      return;
    }

    // 2. Trusted code-block actions (copy-code / quote-code)
    const codeBtn = rawTarget.closest<HTMLElement>("[data-code-action]");
    if (codeBtn) {
      const codeAction = codeBtn.getAttribute("data-code-action");
      const block = codeBtn.closest(".rg-code-block");
      const code = block?.querySelector("pre code")?.textContent || "";
      if (codeAction === "copy-code" && code && navigator.clipboard) {
        try {
          await navigator.clipboard.writeText(code);
        } catch {
          // ignore
        }
      } else if (codeAction === "quote-code" && code) {
        draftText = `${draftText ? `${draftText}\n` : ""}\`\`\`\n${code}\n\`\`\`\n`;
        renderFullShell(true);
      }
      return;
    }

    // 3. Never execute privileged data-action from inside rendered Markdown
    if (rawTarget.closest(".rg-markdown")) {
      return;
    }

    const target = rawTarget.closest<HTMLElement>(
      "[data-action],[data-settings-tab]",
    );
    if (!target || target.closest(".rg-markdown")) {
      return;
    }

    const tabAttr = target.getAttribute(
      "data-settings-tab",
    ) as SettingsTab | null;
    if (tabAttr) {
      state = { ...state, settingsTab: tabAttr };
      refreshSettingsOnly();
      if (tabAttr === "models" && !state.usageSnapshot) {
        void refreshUsageInBackground();
      }
      return;
    }

    const action = target.getAttribute("data-action");
    if (!action) return;

    if (action === "backdrop-close" && e.target !== target) {
      return;
    }

    try {
      switch (action) {
        case "toggle-sidebar": {
          state = { ...state, sidebarCollapsed: !state.sidebarCollapsed };
          renderFullShell();
          break;
        }
        case "open-settings": {
          state = { ...state, settingsOpen: true };
          refreshSettingsOnly();
          break;
        }
        case "close-settings":
        case "backdrop-close": {
          state = { ...state, settingsOpen: false };
          refreshSettingsOnly();
          break;
        }
        case "new-conversation": {
          await createConversationForProject(state.activeProjectId);
          renderFullShell(true);
          break;
        }
        case "new-project-conv": {
          const pid = target.getAttribute("data-project-id");
          await createConversationForProject(pid);
          renderFullShell(true);
          break;
        }
        case "toggle-project-collapse": {
          e.stopPropagation();
          const pid = target.getAttribute("data-project-id");
          if (pid) {
            collapsedProjects[pid] = !collapsedProjects[pid];
            renderFullShell();
          }
          break;
        }
        case "select-project": {
          const pid = target.getAttribute("data-project-id");
          const firstProjConv = state.conversations.find(
            (c) => c.project_id === pid,
          );
          state = { ...state, activeProjectId: pid };
          if (firstProjConv) {
            await selectConversation(firstProjConv.local_id);
          } else {
            await createConversationForProject(pid);
            renderFullShell(true);
          }
          break;
        }
        case "select-conv": {
          const cid = target.getAttribute("data-conv-id");
          if (cid) await selectConversation(cid);
          break;
        }
        case "pin-conv": {
          e.stopPropagation();
          const cid = target.getAttribute("data-conv-id");
          if (cid) {
            const updated = await client.togglePinConversation(cid);
            state = {
              ...state,
              conversations: state.conversations.map((c) =>
                c.local_id === cid ? updated : c,
              ),
            };
            renderFullShell();
          }
          break;
        }
        case "rename-conv": {
          e.stopPropagation();
          const cid = target.getAttribute("data-conv-id");
          const current = state.conversations.find((c) => c.local_id === cid);
          if (cid && current) {
            const nextTitle = window.prompt(
              "Rename conversation:",
              current.title,
            );
            if (nextTitle && nextTitle.trim()) {
              const updated = await client.renameConversation(cid, nextTitle);
              state = {
                ...state,
                conversations: state.conversations.map((c) =>
                  c.local_id === cid ? updated : c,
                ),
              };
              renderFullShell();
            }
          }
          break;
        }
        case "delete-conv": {
          e.stopPropagation();
          const cid = target.getAttribute("data-conv-id");
          if (cid) {
            await client.deleteConversation(cid);
            const remaining = state.conversations.filter(
              (c) => c.local_id !== cid,
            );
            const nextActiveConv =
              state.activeConversationId === cid
                ? remaining[0] || null
                : remaining.find(
                    (c) => c.local_id === state.activeConversationId,
                  ) || null;
            state = {
              ...state,
              conversations: remaining,
              activeConversationId: nextActiveConv?.local_id || null,
              activeProjectId: nextActiveConv
                ? nextActiveConv.project_id
                : state.activeProjectId,
            };
            if (nextActiveConv) {
              await ensureTranscriptLoaded(nextActiveConv.local_id);
            }
            renderFullShell();
          }
          break;
        }
        case "add-project": {
          const picked = await client.pickProjectFolderDialog();
          if (picked && picked.trim()) {
            const proj = await client.addProjectFolder(picked.trim());
            const exists = state.projects.some((p) => p.id === proj.id);
            state = {
              ...state,
              projects: exists ? state.projects : [...state.projects, proj],
              activeProjectId: proj.id,
            };
            await createConversationForProject(proj.id);
            renderFullShell(true);
          }
          break;
        }
        case "remove-project": {
          const pid = target.getAttribute("data-project-id");
          if (pid) {
            await client.removeProjectFolder(pid);
            state = {
              ...state,
              projects: state.projects.filter((p) => p.id !== pid),
              conversations: state.conversations.map((c) =>
                c.project_id === pid ? { ...c, project_id: null } : c,
              ),
              activeProjectId:
                state.activeProjectId === pid ? null : state.activeProjectId,
            };
            renderFullShell();
          }
          break;
        }
        case "send-or-stop": {
          await handleSendOrStop();
          break;
        }
        case "start-agy-login": {
          if (client.startAgyLogin && !authUi.busy) {
            authUi.busy = true;
            authUi.error = null;
            authUi.copied = false;
            renderFullShell();
            try {
              authUi.loginUrl = await client.startAgyLogin();
            } catch (err) {
              authUi.error = err instanceof Error ? err.message : String(err);
            } finally {
              authUi.busy = false;
              renderFullShell();
            }
          }
          break;
        }
        case "copy-login-url": {
          if (authUi.loginUrl && navigator.clipboard) {
            await navigator.clipboard.writeText(authUi.loginUrl);
            authUi.copied = true;
            renderFullShell();
          }
          break;
        }
        case "open-login-url": {
          if (authUi.loginUrl) {
            await client.openExternalUrl(authUi.loginUrl);
          }
          break;
        }
        case "cancel-agy-login": {
          if (client.cancelAgyLogin) {
            await client.cancelAgyLogin();
          }
          authUi.loginUrl = null;
          authUi.codeDraft = "";
          authUi.error = null;
          authUi.busy = false;
          authUi.hasQueuedSend = false;
          pendingPromptAfterLogin = null;
          renderFullShell();
          break;
        }
        case "submit-agy-login": {
          const codeEl = root.querySelector<HTMLInputElement>(
            "#agy-login-code-input",
          );
          if (codeEl) {
            authUi.codeDraft = codeEl.value;
          }
          if (client.completeAgyLogin && !authUi.busy) {
            authUi.busy = true;
            authUi.error = null;
            renderFullShell();
            try {
              const health = await client.completeAgyLogin(authUi.codeDraft);
              state = { ...state, agyHealth: health };
              authUi.loginUrl = null;
              authUi.codeDraft = "";
              authUi.hasQueuedSend = false;
              const liveModels = await client.refreshModels();
              if (liveModels.length > 0) {
                state = { ...state, models: liveModels };
              }
              const toDispatch = pendingPromptAfterLogin;
              pendingPromptAfterLogin = null;
              authUi.busy = false;
              if (toDispatch && health.authenticated !== false) {
                let convId = state.activeConversationId;
                if (!convId) {
                  convId = await createConversationForProject(
                    state.activeProjectId,
                  );
                }
                const result = submitComposerPrompt(state, convId, toDispatch);
                state = result.nextState;
                if (result.dispatchNow) {
                  await dispatchPromptToBackend(convId, result.dispatchNow);
                } else {
                  renderFullShell(true);
                }
                break;
              }
            } catch (err) {
              authUi.error = err instanceof Error ? err.message : String(err);
            } finally {
              authUi.busy = false;
              renderFullShell(true);
            }
          }
          break;
        }
        case "remove-queued": {
          const idx = Number(target.getAttribute("data-queue-idx") || "-1");
          if (idx >= 0 && state.activeConversationId) {
            state = removeQueuedPrompt(state, state.activeConversationId, idx);
            renderFullShell(true);
          }
          break;
        }
        case "attach-file": {
          const activeConv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          const effProjId = activeConv
            ? activeConv.project_id
            : state.activeProjectId;
          const activeProj = effProjId
            ? state.projects.find((p) => p.id === effProjId)
            : undefined;
          const filePath = await client.pickContextFileDialog(
            activeProj?.path || null,
          );
          if (filePath) {
            draftText = `${draftText}${draftText.endsWith(" ") || !draftText ? "" : " "}@${filePath} `;
            renderFullShell(true);
          }
          break;
        }
        case "pick-slash": {
          const cmd = target.getAttribute("data-slash-cmd") || "";
          draftText = `${cmd} `;
          popover = { kind: "none" };
          renderFullShell(true);
          break;
        }
        case "pick-file-mention": {
          const rel = target.getAttribute("data-file-mention") || "";
          if (popover.kind === "files") {
            draftText = `${draftText.slice(0, popover.atIndex)}@${rel} `;
          }
          popover = { kind: "none" };
          renderFullShell(true);
          break;
        }
        case "toggle-model-menu": {
          e.stopPropagation();
          const opening = !modelMenu.open;
          modelMenu.open = opening;
          if (opening) {
            popover = { kind: "none" };
            const activeConv = state.conversations.find(
              (c) => c.local_id === state.activeConversationId,
            );
            const currentModel = activeConv?.model || state.settings.default_model;
            modelMenu.activeSubmenu = resolveInitialModelSubmenu(
              state.models,
              currentModel,
            );
            refreshPopoverSlot();
          } else {
            modelMenu.activeSubmenu = null;
          }
          refreshModelMenuSlot();
          break;
        }
        case "pick-model-family": {
          e.stopPropagation();
          const family = target.getAttribute("data-model-family");
          if (family && modelMenu.activeSubmenu !== family) {
            modelMenu.activeSubmenu = family;
            refreshModelMenuSlot();
          }
          break;
        }
        case "pick-model-submenu": {
          e.stopPropagation();
          const sub = target.getAttribute("data-model-submenu");
          if (sub && modelMenu.activeSubmenu !== sub) {
            modelMenu.activeSubmenu = sub;
            refreshModelMenuSlot();
          }
          break;
        }
        case "pick-model-entry": {
          e.stopPropagation();
          const chosenModel = target.getAttribute("data-model-id");
          if (!chosenModel) break;
          const chosenEffort =
            target.getAttribute("data-model-effort") ||
            state.settings.default_effort;
          const activeConv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          const currentMode = activeConv?.mode || state.settings.default_mode;
          modelMenu.open = false;
          modelMenu.activeSubmenu = null;
          await applyComposerConfig(chosenModel, chosenEffort, currentMode);
          renderFullShell(true);
          break;
        }
        case "open-usage": {
          e.stopPropagation();
          await openUsageView();
          break;
        }
        case "copy-turn": {
          const txt = target.getAttribute("data-turn-text") || "";
          if (txt && navigator.clipboard) {
            await navigator.clipboard.writeText(txt);
          }
          break;
        }
        case "keep-denied": {
          const tid = target.getAttribute("data-turn-id");
          if (tid) {
            state = {
              ...state,
              dismissedDenialTurns: {
                ...state.dismissedDenialTurns,
                [tid]: true,
              },
            };
            renderFullShell();
          }
          break;
        }
        case "approve-retry-edits":
        case "approve-retry-turbo": {
          const cid =
            target.getAttribute("data-conv-id") || state.activeConversationId;
          const mode: ExecutionMode =
            action === "approve-retry-turbo" ? "turbo" : "accept-edits";
          if (cid) {
            state = {
              ...state,
              inFlightByConv: { ...state.inFlightByConv, [cid]: true },
              lastErrorByConv: { ...state.lastErrorByConv, [cid]: null },
            };
            renderFullShell();
            try {
              await client.retryTurnWithMode(cid, mode);
            } catch (err) {
              state = {
                ...state,
                inFlightByConv: { ...state.inFlightByConv, [cid]: false },
                lastErrorByConv: {
                  ...state.lastErrorByConv,
                  [cid]: err instanceof Error ? err.message : String(err),
                },
              };
              renderFullShell();
            }
          }
          break;
        }
        case "toggle-diff-drawer": {
          const nextOpen = !state.diffDrawerOpen;
          state = { ...state, diffDrawerOpen: nextOpen };
          if (nextOpen) {
            await loadGitDiff();
          }
          renderFullShell();
          break;
        }
        case "refresh-diff": {
          await loadGitDiff();
          renderFullShell();
          break;
        }
        case "filter-diff-file": {
          const fp = target.getAttribute("data-file-path") || "";
          diffFileFilter = fp ? fp : null;
          await loadGitDiff();
          renderFullShell();
          break;
        }
        case "set-layout": {
          const layout = target.getAttribute("data-layout") as InterfaceLayout;
          const saved = await client.saveAppSettings({
            ...state.settings,
            interface_layout: layout,
          });
          state = {
            ...state,
            settings: saved,
            diffDrawerOpen:
              layout === "knowledge-work" ? false : state.diffDrawerOpen,
          };
          renderFullShell();
          break;
        }
        case "set-queue-mode": {
          const qm = target.getAttribute("data-queue-mode") as QueueMode;
          const saved = await client.saveAppSettings({
            ...state.settings,
            queue_mode: qm,
          });
          state = { ...state, settings: saved };
          renderFullShell();
          break;
        }
        case "set-send-key": {
          const sk = target.getAttribute("data-send-key") as SendKey;
          const saved = await client.saveAppSettings({
            ...state.settings,
            send_key: sk,
          });
          state = { ...state, settings: saved };
          renderFullShell();
          break;
        }
        case "toggle-sandbox": {
          const saved = await client.saveAppSettings({
            ...state.settings,
            sandbox_enabled: !state.settings.sandbox_enabled,
          });
          state = { ...state, settings: saved };
          renderFullShell();
          break;
        }
        case "toggle-session-remote": {
          const saved = await client.saveAppSettings({
            ...state.settings,
            remote_control_on_session: !state.settings.remote_control_on_session,
          });
          state = { ...state, settings: saved };
          renderFullShell();
          break;
        }
        case "remote-daemon": {
          const op = target.getAttribute("data-remote-op") as
            | "status"
            | "start"
            | "stop";
          try {
            const res = await client.remoteControl(op);
            state = { ...state, remoteStatus: res };
          } catch (err) {
            state = {
              ...state,
              remoteStatus: {
                running: false,
                raw_output: err instanceof Error ? err.message : String(err),
              },
            };
          }
          renderFullShell();
          break;
        }
        case "refresh-models": {
          const models = await client.refreshModels();
          state = { ...state, models };
          renderFullShell();
          break;
        }
        case "refresh-usage-now": {
          await refreshUsageInBackground();
          refreshSettingsOnly();
          break;
        }
        case "check-usage": {
          settingsAux.usageText = "Fetching quota and token analytics...";
          refreshSettingsOnly();
          try {
            settingsAux.usageText = await client.getUsage();
          } catch (err) {
            settingsAux.usageText =
              err instanceof Error ? err.message : String(err);
          }
          refreshSettingsOnly();
          break;
        }
        case "save-agy-path": {
          const inp = root.querySelector<HTMLInputElement>("#settings-agy-path");
          const val = inp?.value.trim() || null;
          const saved = await client.saveAppSettings({
            ...state.settings,
            agy_path: val,
          });
          const refreshed = await client.getBootstrapState();
          state = {
            ...state,
            settings: saved,
            agyHealth: refreshed.agy_health,
            models: refreshed.models,
          };
          renderFullShell();
          break;
        }
        case "cli-maint": {
          const op = target.getAttribute("data-maint-op") as
            | "list"
            | "compact";
          settingsAux.maintenanceText = `Running agy conversations ${op}...`;
          renderFullShell();
          try {
            settingsAux.maintenanceText =
              await client.conversationsMaintenance(op);
          } catch (err) {
            settingsAux.maintenanceText =
              err instanceof Error ? err.message : String(err);
          }
          renderFullShell();
          break;
        }
      }
    } catch (err) {
      if (state.activeConversationId) {
        state = {
          ...state,
          lastErrorByConv: {
            ...state.lastErrorByConv,
            [state.activeConversationId]:
              err instanceof Error ? err.message : String(err),
          },
        };
        renderFullShell();
      }
    }
  };

  const onInput = async (e: Event) => {
    const el = e.target as HTMLElement | null;
    if (!el) return;

    if (el.id === "sidebar-search") {
      state = {
        ...state,
        searchQuery: (el as HTMLInputElement).value,
      };
      refreshSidebarOnly();
      return;
    }

    if (el.id === "composer-input") {
      const ta = el as HTMLTextAreaElement;
      draftText = ta.value;
      ta.style.height = "auto";
      ta.style.height = `${Math.min(170, ta.scrollHeight)}px`;

      const sendBtn = root.querySelector<HTMLButtonElement>(
        "[data-action='send-or-stop']",
      );
      const isBusy = state.activeConversationId
        ? Boolean(state.inFlightByConv[state.activeConversationId])
        : false;
      if (sendBtn) {
        const showStop = isBusy && draftText.trim().length === 0;
        sendBtn.classList.toggle("is-stop", showStop);
        sendBtn.innerHTML = showStop ? ICONS.stop : ICONS.send;
      }

      if (draftText.startsWith("/") && !draftText.includes(" ")) {
        if (fileLookupTimer) {
          clearTimeout(fileLookupTimer);
          fileLookupTimer = null;
        }
        const q = draftText.toLowerCase();
        popover = {
          kind: "slash",
          items: SLASH_COMMANDS.filter((s) => s.cmd.startsWith(q)),
        };
        if (modelMenu.open) {
          modelMenu.open = false;
          modelMenu.activeSubmenu = null;
          refreshModelMenuSlot();
        }
        refreshPopoverSlot();
        return;
      }

      const lastAt = draftText.lastIndexOf("@");
      if (
        lastAt >= 0 &&
        (lastAt === 0 || /\s/.test(draftText[lastAt - 1])) &&
        !draftText.slice(lastAt + 1).includes(" ")
      ) {
        const query = draftText.slice(lastAt + 1);
        const activeConv = state.conversations.find(
          (c) => c.local_id === state.activeConversationId,
        );
        const projId = activeConv ? activeConv.project_id : state.activeProjectId;
        if (!projId) {
          popover = { kind: "none" };
          refreshPopoverSlot();
          return;
        }
        if (modelMenu.open) {
          modelMenu.open = false;
          modelMenu.activeSubmenu = null;
          refreshModelMenuSlot();
        }
        const seq = ++fileLookupSeq;
        if (fileLookupTimer) {
          clearTimeout(fileLookupTimer);
        }
        fileLookupTimer = setTimeout(async () => {
          fileLookupTimer = null;
          if (disposed || seq !== fileLookupSeq) return;
          try {
            const files = await client.listProjectFiles(projId, query, 15);
            if (!disposed && seq === fileLookupSeq) {
              popover = { kind: "files", atIndex: lastAt, files };
              refreshPopoverSlot();
            }
          } catch {
            if (!disposed && seq === fileLookupSeq) {
              popover = { kind: "none" };
              refreshPopoverSlot();
            }
          }
        }, 60);
        return;
      }

      if (fileLookupTimer) {
        clearTimeout(fileLookupTimer);
        fileLookupTimer = null;
      }
      if (popover.kind !== "none") {
        popover = { kind: "none" };
        refreshPopoverSlot();
      }
    }
  };

  const onChange = async (e: Event) => {
    const el = e.target as HTMLElement | null;
    if (!el) return;

    try {
      if (el.id === "composer-mode-select") {
        const chosenMode = (el as HTMLSelectElement).value as ExecutionMode;
        const activeConv = state.conversations.find(
          (c) => c.local_id === state.activeConversationId,
        );
        const chosenModel = activeConv?.model || state.settings.default_model;
        const chosenEffort = activeConv?.effort || state.settings.default_effort;
        await applyComposerConfig(chosenModel, chosenEffort, chosenMode);
        return;
      }

      if (el.id === "settings-default-mode") {
        const val = (el as HTMLSelectElement).value as ExecutionMode;
        const saved = await client.saveAppSettings({
          ...state.settings,
          default_mode: val,
        });
        state = { ...state, settings: saved };
        renderFullShell();
        return;
      }

      if (el.id === "settings-default-model") {
        const val = (el as HTMLSelectElement).value;
        const entry = state.models.find((m) => m.id === val);
        const saved = await client.saveAppSettings({
          ...state.settings,
          default_model: val,
          default_effort: entry?.effort || state.settings.default_effort,
        });
        state = { ...state, settings: saved };
        renderFullShell();
      }
    } catch {
      // handled safely
    }
  };

  const onKeyDown = async (e: KeyboardEvent) => {
    try {
      if (e.key === "Escape") {
        if (modelMenu.open) {
          modelMenu.open = false;
          modelMenu.activeSubmenu = null;
          refreshModelMenuSlot();
          return;
        }
        if (popover.kind !== "none") {
          popover = { kind: "none" };
          refreshPopoverSlot();
          return;
        }
        if (state.settingsOpen) {
          state = { ...state, settingsOpen: false };
          refreshSettingsOnly();
          return;
        }
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        state = { ...state, sidebarCollapsed: !state.sidebarCollapsed };
        renderFullShell();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n") {
        e.preventDefault();
        await createConversationForProject(state.activeProjectId);
        renderFullShell(true);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        state = { ...state, settingsOpen: !state.settingsOpen };
        refreshSettingsOnly();
        return;
      }

      const active = document.activeElement;
      if (active && active.id === "agy-login-code-input" && e.key === "Enter") {
        e.preventDefault();
        root
          .querySelector<HTMLButtonElement>("[data-action='submit-agy-login']")
          ?.click();
        return;
      }
      if (active && active.id === "composer-input" && e.key === "Enter") {
        const wantsCtrl = state.settings.send_key === "ctrl-enter";
        if (wantsCtrl && (e.ctrlKey || e.metaKey)) {
          e.preventDefault();
          await handleSendOrStop();
        } else if (!wantsCtrl && !e.shiftKey) {
          e.preventDefault();
          await handleSendOrStop();
        }
      }
    } catch {
      // handled safely
    }
  };

  const onMouseOver = (e: MouseEvent) => {
    const rawTarget = e.target as HTMLElement | null;
    if (!rawTarget) return;

    // Hover prefetch transcript so clicking a sidebar conversation renders immediately
    const convBtn = rawTarget.closest<HTMLElement>("[data-action='select-conv']");
    if (convBtn) {
      const cid = convBtn.getAttribute("data-conv-id");
      if (cid && !state.transcripts[cid] && !prefetchedConvs.has(cid)) {
        prefetchedConvs.add(cid);
        void ensureTranscriptLoaded(cid).finally(() =>
          prefetchedConvs.delete(cid),
        );
      }
      return;
    }

    if (!modelMenu.open) return;
    if (!rawTarget.closest(".rg-model-menu")) return;
    if (rawTarget.closest(".rg-effort-submenu")) return;

    const submenuBtn = rawTarget.closest<HTMLElement>("[data-model-submenu]");
    if (submenuBtn) {
      const sub = submenuBtn.getAttribute("data-model-submenu");
      if (sub) {
        if (
          sub === USAGE_SUBMENU_KEY &&
          (!state.usageSnapshot ||
            Date.now() - state.usageSnapshot.fetched_at_ms > 60_000)
        ) {
          void refreshUsageInBackground();
        }
        if (modelMenu.activeSubmenu !== sub) {
          modelMenu.activeSubmenu = sub;
          refreshModelMenuSlot();
        }
      }
      return;
    }

    const familyBtn = rawTarget.closest<HTMLElement>("[data-model-family]");
    if (familyBtn) {
      const family = familyBtn.getAttribute("data-model-family");
      if (family && modelMenu.activeSubmenu !== family) {
        modelMenu.activeSubmenu = family;
        refreshModelMenuSlot();
      }
      return;
    }

    if (rawTarget.closest("[data-action='pick-model-entry']")) {
      if (modelMenu.activeSubmenu !== null) {
        modelMenu.activeSubmenu = null;
        refreshModelMenuSlot();
      }
    }
  };

  const onDocClick = (e: MouseEvent) => {
    if (!modelMenu.open) return;
    const rawTarget = e.target as HTMLElement | null;
    if (rawTarget?.closest(".rg-model-picker")) return;
    modelMenu.open = false;
    modelMenu.activeSubmenu = null;
    refreshModelMenuSlot();
  };

  root.addEventListener("click", onClick);
  root.addEventListener("input", onInput);
  root.addEventListener("change", onChange);
  root.addEventListener("mouseover", onMouseOver);
  document.addEventListener("click", onDocClick);
  window.addEventListener("keydown", onKeyDown);

  return () => {
    disposed = true;
    if (fileLookupTimer) {
      clearTimeout(fileLookupTimer);
      fileLookupTimer = null;
    }
    batcher.cancel();
    unlisten();
    root.removeEventListener("click", onClick);
    root.removeEventListener("input", onInput);
    root.removeEventListener("change", onChange);
    root.removeEventListener("mouseover", onMouseOver);
    document.removeEventListener("click", onDocClick);
    window.removeEventListener("keydown", onKeyDown);
  };
}

const isVitest = Boolean(
  (import.meta as unknown as { env?: { VITEST?: unknown } }).env?.VITEST,
);
if (!isVitest && typeof document !== "undefined") {
  const rootEl = document.getElementById("app");
  if (rootEl) {
    void mountApp(rootEl);
  }
}
