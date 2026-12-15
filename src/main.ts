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
import { renderChatAreaHtml, stepDomKey } from "./ui/chat";
import { SLASH_COMMANDS, renderComposerHtml } from "./ui/composer";
import { renderDiffDrawerHtml } from "./ui/diff_drawer";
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
  let diffFileFilter: string | null = null;
  const settingsAux: SettingsAuxOutput = {
    usageText: "",
    maintenanceText: "",
  };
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

  function renderFullShell(preserveComposerFocus = false): void {
    const prevScroll =
      root.querySelector<HTMLElement>("#chat-scroll-container")?.scrollTop ??
      null;
    const activeEl = document.activeElement;
    const wasSearchFocused = activeEl?.id === "sidebar-search";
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
        ${renderSidebarHtml(state)}
        <main class="rg-center">
          ${renderChatAreaHtml(state)}
          ${renderComposerHtml(state, draftText, renderPopoverHtml())}
        </main>
        ${renderDiffDrawerHtml(state, diffFileFilter)}
      </div>

      ${renderSettingsModalHtml(state, settingsAux)}
    `;

    const scroller = root.querySelector<HTMLElement>("#chat-scroll-container");
    if (scroller) {
      scroller.scrollTop =
        prevScroll !== null ? prevScroll : scroller.scrollHeight;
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
    } else if (preserveComposerFocus) {
      const input = root.querySelector<HTMLTextAreaElement>("#composer-input");
      if (input) {
        input.focus();
        input.setSelectionRange(input.value.length, input.value.length);
      }
    }
  }

  function refreshPopoverSlot(): void {
    const slot = root.querySelector<HTMLElement>("#composer-popover-slot");
    if (slot) {
      slot.innerHTML = renderPopoverHtml();
    }
  }

  async function ensureTranscriptLoaded(convId: string): Promise<void> {
    if (!state.transcripts[convId]) {
      const transcript = await client.getConversationTranscript(convId);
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
    const conv = state.conversations.find((c) => c.local_id === convId);
    state = {
      ...state,
      activeConversationId: convId,
      activeProjectId: conv?.project_id ?? state.activeProjectId,
    };
    await ensureTranscriptLoaded(convId);
    if (state.diffDrawerOpen) {
      await loadGitDiff();
    }
    renderFullShell(true);
  }

  async function loadGitDiff(): Promise<void> {
    const activeConv = state.conversations.find(
      (c) => c.local_id === state.activeConversationId,
    );
    const projId = activeConv?.project_id ?? state.activeProjectId;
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
    // Optimistically append user turn so UI feels instantaneous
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
      state = {
        ...state,
        inFlightByConv: { ...state.inFlightByConv, [convId]: false },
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
      await client.stopChatGeneration(convId);
      state = {
        ...state,
        inFlightByConv: { ...state.inFlightByConv, [convId]: false },
      };
      renderFullShell(true);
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

  function handleStreamEvent(ev: FrontendStreamEvent): void {
    const convId = ev.local_id;
    const current = state.transcripts[convId] || {
      local_id: convId,
      turns: [],
    };

    if (ev.type === "turn_started") {
      // Reconcile pending turn_id if turn_started arrives before invoke resolves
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
        });
      } else if (existingNode && ev.step.kind === "thinking") {
        const targetText = ev.step.text;
        batcher.enqueue(domKey, targetText, (latestText) => {
          const liveNode = root.querySelector<HTMLElement>(
            `[data-step-key="${domKey}"]`,
          );
          if (liveNode) {
            liveNode.textContent = latestText;
          }
        });
      } else {
        renderFullShell();
      }
      return;
    }

    if (ev.type === "turn_finished") {
      batcher.flushNow();
      const updatedTranscript = applyStreamEventToTranscript(current, ev);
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

      const dq = onTurnFinishedDequeue(state, convId);
      state = dq.nextState;
      renderFullShell();

      if (state.diffDrawerOpen && convId === state.activeConversationId) {
        void loadGitDiff().then(() => renderFullShell());
      }

      if (dq.dispatchNext) {
        void dispatchPromptToBackend(convId, dq.dispatchNext);
      }
    }
  }

  // Bootstrap initial data
  const boot = await client.getBootstrapState();
  const firstConv = boot.conversations[0] || null;
  state = {
    ...state,
    settings: boot.settings,
    projects: boot.projects,
    conversations: boot.conversations,
    models: boot.models,
    agyHealth: boot.agy_health,
    activeConversationId: firstConv ? firstConv.local_id : null,
    activeProjectId:
      firstConv?.project_id ?? (boot.projects[0]?.id || null),
  };
  if (firstConv) {
    await ensureTranscriptLoaded(firstConv.local_id);
  }

  const unlisten = await client.onStreamEvent(handleStreamEvent);
  renderFullShell();

  // Delegated Event Listeners
  const onClick = async (e: MouseEvent) => {
    const target = (e.target as HTMLElement | null)?.closest<HTMLElement>(
      "[data-action],[data-settings-tab]",
    );
    if (!target) {
      return;
    }

    const tabAttr = target.getAttribute("data-settings-tab") as SettingsTab | null;
    if (tabAttr) {
      state = { ...state, settingsTab: tabAttr };
      renderFullShell();
      return;
    }

    const action = target.getAttribute("data-action");
    if (!action) return;

    if (action === "backdrop-close" && e.target !== target) {
      return;
    }

    switch (action) {
      case "toggle-sidebar": {
        state = { ...state, sidebarCollapsed: !state.sidebarCollapsed };
        renderFullShell();
        break;
      }
      case "open-settings": {
        state = { ...state, settingsOpen: true };
        renderFullShell();
        break;
      }
      case "close-settings":
      case "backdrop-close": {
        state = { ...state, settingsOpen: false };
        renderFullShell();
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
          const nextTitle = window.prompt("Rename conversation:", current.title);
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
          const nextActive =
            state.activeConversationId === cid
              ? remaining[0]?.local_id || null
              : state.activeConversationId;
          state = {
            ...state,
            conversations: remaining,
            activeConversationId: nextActive,
          };
          if (nextActive) {
            await ensureTranscriptLoaded(nextActive);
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
      case "remove-queued": {
        const idx = Number(target.getAttribute("data-queue-idx") || "-1");
        if (idx >= 0 && state.activeConversationId) {
          state = removeQueuedPrompt(state, state.activeConversationId, idx);
          renderFullShell(true);
        }
        break;
      }
      case "attach-file": {
        const activeProj = state.projects.find(
          (p) => p.id === state.activeProjectId,
        );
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
      case "copy-code": {
        const block = target.closest(".rg-code-block");
        const code = block?.querySelector("pre code")?.textContent || "";
        if (code && navigator.clipboard) {
          await navigator.clipboard.writeText(code);
        }
        break;
      }
      case "quote-code": {
        const block = target.closest(".rg-code-block");
        const code = block?.querySelector("pre code")?.textContent || "";
        if (code) {
          draftText = `${draftText ? `${draftText}\n` : ""}\`\`\`\n${code}\n\`\`\`\n`;
          renderFullShell(true);
        }
        break;
      }
      case "copy-turn": {
        const txt = target.getAttribute("data-turn-text") || "";
        if (txt && navigator.clipboard) {
          await navigator.clipboard.writeText(txt);
        }
        break;
      }
      case "external-link": {
        e.preventDefault();
        const href = target.getAttribute("href");
        if (href && /^https?:\/\//i.test(href)) {
          await client.openExternalUrl(href);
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
          };
          renderFullShell();
          await client.retryTurnWithMode(cid, mode);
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
      case "check-usage": {
        settingsAux.usageText = "Fetching quota from agy usage...";
        renderFullShell();
        try {
          settingsAux.usageText = await client.getUsage();
        } catch (err) {
          settingsAux.usageText =
            err instanceof Error ? err.message : String(err);
        }
        renderFullShell();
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
        const op = target.getAttribute("data-maint-op") as "list" | "compact";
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
  };

  const onInput = async (e: Event) => {
    const el = e.target as HTMLElement | null;
    if (!el) return;

    if (el.id === "sidebar-search") {
      state = {
        ...state,
        searchQuery: (el as HTMLInputElement).value,
      };
      renderFullShell();
      return;
    }

    if (el.id === "composer-input") {
      const ta = el as HTMLTextAreaElement;
      draftText = ta.value;
      ta.style.height = "auto";
      ta.style.height = `${Math.min(170, ta.scrollHeight)}px`;

      // Update Send vs Stop button appearance cleanly without clobbering textarea focus
      const sendBtn = root.querySelector<HTMLButtonElement>(
        "[data-action='send-or-stop']",
      );
      const isBusy = state.activeConversationId
        ? Boolean(state.inFlightByConv[state.activeConversationId])
        : false;
      if (sendBtn) {
        const showStop = isBusy && draftText.trim().length === 0;
        sendBtn.classList.toggle("is-stop", showStop);
        sendBtn.textContent = showStop ? "■" : "→";
      }

      // Check `/` slash command or `@` file mention trigger
      if (draftText.startsWith("/") && !draftText.includes(" ")) {
        const q = draftText.toLowerCase();
        popover = {
          kind: "slash",
          items: SLASH_COMMANDS.filter((s) => s.cmd.startsWith(q)),
        };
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
        const projId = activeConv?.project_id ?? state.activeProjectId;
        try {
          const files = await client.listProjectFiles(projId, query, 15);
          popover = { kind: "files", atIndex: lastAt, files };
        } catch {
          popover = { kind: "none" };
        }
        refreshPopoverSlot();
        return;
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

    if (
      el.id === "composer-model-select" ||
      el.id === "composer-mode-select"
    ) {
      const modelSel = root.querySelector<HTMLSelectElement>(
        "#composer-model-select",
      );
      const modeSel = root.querySelector<HTMLSelectElement>(
        "#composer-mode-select",
      );
      if (!modelSel || !modeSel) return;
      const chosenModel = modelSel.value;
      const chosenOpt = modelSel.selectedOptions[0];
      const chosenEffort =
        chosenOpt?.getAttribute("data-effort") ||
        state.settings.default_effort;
      const chosenMode = modeSel.value as ExecutionMode;

      if (state.activeConversationId) {
        const updated = await client.updateConversationConfig(
          state.activeConversationId,
          chosenModel,
          chosenEffort,
          chosenMode,
        );
        state = {
          ...state,
          conversations: state.conversations.map((c) =>
            c.local_id === updated.local_id ? updated : c,
          ),
        };
      }
      const savedSettings = await client.saveAppSettings({
        ...state.settings,
        default_model: chosenModel,
        default_effort: chosenEffort,
        default_mode: chosenMode,
      });
      state = { ...state, settings: savedSettings };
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
  };

  const onKeyDown = async (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      if (popover.kind !== "none") {
        popover = { kind: "none" };
        refreshPopoverSlot();
        return;
      }
      if (state.settingsOpen) {
        state = { ...state, settingsOpen: false };
        renderFullShell();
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
      renderFullShell();
      return;
    }

    const active = document.activeElement;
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
  };

  root.addEventListener("click", onClick);
  root.addEventListener("input", onInput);
  root.addEventListener("change", onChange);
  window.addEventListener("keydown", onKeyDown);

  return () => {
    batcher.cancel();
    unlisten();
    root.removeEventListener("click", onClick);
    root.removeEventListener("input", onInput);
    root.removeEventListener("change", onChange);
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
