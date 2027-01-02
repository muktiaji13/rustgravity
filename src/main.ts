import "./styles/app.css";
import { type ApiClient, createTauriApiClient } from "./ipc";
import { escapeHtml, renderSafeMarkdown } from "./markdown";
import {
  normalizeSlashLinksForCli,
  renderComposerHighlightHtml,
  serializeTextWithSlashLinks,
} from "./slash_tokens";
import {
  type AppState,
  DEFAULT_CHAT_PAGE_SIZE,
  type RightPanelTab,
  type SettingsTab,
  applyStreamEventToTranscript,
  cleanupConvUiState,
  clearConvUnread,
  createInitialState,
  discardStashedDraft,
  editQueuedPrompt,
  formatRelativeAge,
  getActiveDraft,
  markConvUnreadOnFinish,
  mergeLatestTranscriptTail,
  onTurnFinishedDequeue,
  prependOlderTranscriptPage,
  pushViewerHistoryState,
  removeQueuedPrompt,
  restorePromptOnUndo,
  restoreStashedDraft,
  setActiveDraft,
  submitComposerPrompt,
} from "./state";
import { StreamBatcher } from "./stream_batcher";
import type {
  ConversationMeta,
  ExecutionMode,
  FrontendStreamEvent,
  InterfaceLayout,
  QueueMode,
  SendKey,
} from "./types";
import {
  type AuthBannerUiState,
  describeLiveTurnProgress,
  formatBgTimerCountdown,
  formatElapsedDuration,
  formatThinkingRowLabel,
  formatToolActivity,
  formatToolRowLabelHtml,
  hasMoreOlderTurnsForConv,
  renderChatAreaHtml,
  renderOlderLoaderHtml,
  renderToolStepBodyHtml,
  renderTurn,
  renderUndoConfirmModalHtml,
  stepDomKey,
} from "./ui/chat";
import {
  type ModelMenuState,
  SLASH_POPOVER_PAGE_SIZE,
  type SlashMenuEntry,
  USAGE_SUBMENU_KEY,
  buildSlashAutocompleteItems,
  extractActiveTrigger,
  renderComposerHtml,
  renderModelPickerHtml,
  resolveInitialModelSubmenu,
} from "./ui/composer";
import { ICONS } from "./ui/icons";
import {
  extractConversationTasks,
  renderConvMoreMenuHtml,
  renderFloatingOverviewHtml,
} from "./ui/overview_panel";
import { renderRightPanelHtml } from "./ui/right_panel";
import {
  findTranscriptMatches,
  renderQuickOpenModalHtml,
} from "./ui/quick_open";
import type { ViewerUiState } from "./ui/right_viewer";
import {
  type SettingsAuxOutput,
  renderSettingsModalHtml,
  resolveRemoteControlUrl,
} from "./ui/settings_modal";
import { renderSidebarHtml } from "./ui/sidebar";
import {
  THEME_PRESETS,
  applyAppearanceToDom,
  playAgentChime,
  triggerAgentNotification,
} from "./ui/theme_audio";
import {
  formatTokenAnalyticsMarkdownTable,
  parseTokenAnalyticsFromRawText,
} from "./ui/token_analytics";

type PopoverState =
  | { kind: "none" }
  | {
      kind: "slash";
      slashIndex: number;
      queryEnd: number;
      query: string;
      selectedIndex: number;
      navigated: boolean;
      visibleCount: number;
      items: SlashMenuEntry[];
    }
  | {
      kind: "files";
      atIndex: number;
      queryEnd: number;
      selectedIndex: number;
      files: string[];
    };

export async function mountApp(
  root: HTMLElement,
  client: ApiClient = createTauriApiClient(),
): Promise<() => void> {
  let state: AppState = createInitialState();
  let popover: PopoverState = { kind: "none" };
  const modelMenu: ModelMenuState = { open: false, activeSubmenu: null };
  let modeMenuOpen = false;
  let contextMenuOpen = false;
  let diffFileFilter: string | null = null;
  let disposed = false;
  let selectSeq = 0;
  let fileLookupSeq = 0;
  let fileLookupTimer: ReturnType<typeof setTimeout> | null = null;
  let usageRefreshPromise: Promise<void> | null = null;
  let usageRefreshBusy = false;
  const prefetchedConvs = new Set<string>();
  const stoppedByUser: Record<string, boolean> = {};
  const turnDurationMsByTurn: Record<string, number> = {};
  const lastFailedTurnByConv: Record<
    string,
    { prompt: string; turnId: string | null }
  > = {};
  let liveElapsedTimerId: ReturnType<typeof setInterval> | null = null;
  const CHAT_AUTO_FOLLOW_THRESHOLD_PX = 120;
  let renderedChatConvId: string | null = null;
  let renderedWasLoading = true;
  let forceChatScrollBottom = true;
  let chatPinnedToBottom = true;
  let lastKnownChatScrollTop = 0;
  let webStageObserver: ResizeObserver | null = null;
  let unlistenWebNav: (() => void) | null = null;
  let draggingDrawer = false;
  let pendingDrawerWidth: number | null = null;
  let drawerResizeRaf: number | null = null;
  let winResizeTimer: ReturnType<typeof setTimeout> | null = null;

  function hasAnyFloatingOverlayOpen(): boolean {
    return Boolean(
      state.settingsOpen ||
        state.remoteQrModalOpen ||
        state.quickOpen.open ||
        state.pendingUndoConfirm ||
        state.overviewOpen ||
        state.convMenuOpen ||
        modelMenu.open ||
        modeMenuOpen ||
        contextMenuOpen ||
        popover.kind !== "none",
    );
  }

  function syncNativeWebPreviewVisibility(): void {
    if (!state.webPreview || typeof client.setWebPreviewVisible !== "function") {
      return;
    }
    const overlayOpen = hasAnyFloatingOverlayOpen();
    const shouldShow =
      state.diffDrawerOpen && state.rightPanelTab === "web" && !overlayOpen;
    if (!shouldShow) {
      if (state.diffDrawerOpen && state.rightPanelTab === "web" && overlayOpen && !state.webPreview.pausedForModal) {
        state = {
          ...state,
          webPreview: { ...state.webPreview, pausedForModal: true },
        };
      }
      void client.setWebPreviewVisible(false).catch(() => {});
      return;
    }
    if (state.webPreview.pausedForModal) {
      state = {
        ...state,
        webPreview: { ...state.webPreview, pausedForModal: false },
      };
    }
    const stage = root.querySelector<HTMLElement>("#right-web-stage");
    if (stage && typeof client.updateWebPreviewBounds === "function") {
      const rect = stage.getBoundingClientRect();
      if (rect.width > 40 && rect.height > 40) {
        void client
          .updateWebPreviewBounds(rect.left, rect.top, rect.width, rect.height, true)
          .catch(() => {});
        return;
      }
    }
    void client.setWebPreviewVisible(true).catch(() => {});
  }

  function attachRightPanelMediaHooks(): void {
    const vid = root.querySelector<HTMLVideoElement>("#right-viewer-video");
    const fallback = root.querySelector<HTMLElement>("#right-viewer-codec-fallback");
    if (vid && fallback) {
      vid.addEventListener("error", () => {
        fallback.hidden = false;
        vid.hidden = true;
      });
    }
    const hl = root.querySelector<HTMLElement>("#right-panel-viewer-body .rg-code-line.is-highlighted");
    hl?.scrollIntoView?.({ block: "center" });

    const stage = root.querySelector<HTMLElement>("#right-web-stage");
    if (webStageObserver) {
      webStageObserver.disconnect();
      webStageObserver = null;
    }
    if (stage && typeof ResizeObserver !== "undefined") {
      webStageObserver = new ResizeObserver(() => {
        if (!disposed) {
          syncNativeWebPreviewVisibility();
        }
      });
      webStageObserver.observe(stage);
    }
    syncNativeWebPreviewVisibility();
  }

  function refreshQuickOpenOnly(): void {
    const slot = root.querySelector<HTMLElement>("#quick-open-modal-slot");
    if (slot) {
      const activeInp = document.activeElement as HTMLInputElement | null;
      const keepFocus = activeInp?.id === "quick-open-input";
      const selStart = keepFocus ? activeInp.selectionStart : null;
      const selEnd = keepFocus ? activeInp.selectionEnd : null;
      slot.innerHTML = renderQuickOpenModalHtml(state.quickOpen);
      if (keepFocus || state.quickOpen.open) {
        const nextInp = root.querySelector<HTMLInputElement>("#quick-open-input");
        if (nextInp) {
          nextInp.focus();
          if (selStart !== null && selEnd !== null && keepFocus) {
            nextInp.setSelectionRange(selStart, selEnd);
          }
        }
      }
    }
    syncNativeWebPreviewVisibility();
  }

  function refreshUndoConfirmOnly(): void {
    const slot = root.querySelector<HTMLElement>("#undo-confirm-modal-slot");
    if (slot) {
      slot.innerHTML = renderUndoConfirmModalHtml(state.pendingUndoConfirm);
      if (state.pendingUndoConfirm) {
        root.querySelector<HTMLButtonElement>("#undo-confirm-cancel-btn")?.focus();
      }
    }
    syncNativeWebPreviewVisibility();
  }

  async function openLocalFileInViewer(
    rawTarget: string,
    closeSettings = false,
  ): Promise<void> {
    const trimmed = rawTarget.trim();
    if (!trimmed) return;
    if (closeSettings && state.settingsOpen) {
      state = { ...state, settingsOpen: false };
      refreshSettingsOnly();
    }
    const activeConv = state.conversations.find(
      (c) => c.local_id === state.activeConversationId,
    );
    const projId = activeConv ? activeConv.project_id : state.activeProjectId;

    if (client.openLocalPathViewer) {
      try {
        const payload = await client.openLocalPathViewer(projId, trimmed);
        if (disposed) return;
        const viewerState: ViewerUiState = { payload, rawMode: false, zoom: 0 };
        state = pushViewerHistoryState(state, viewerState);
        refreshRightPanelOnly();
        void loadGitDiff().then(() => {
          if (!disposed && state.diffDrawerOpen && state.rightPanelTab === "viewer") {
            refreshRightPanelOnly();
          }
        });
        return;
      } catch (err) {
        if (state.activeConversationId && !disposed) {
          state = {
            ...state,
            lastErrorByConv: {
              ...state.lastErrorByConv,
              [state.activeConversationId]:
                err instanceof Error ? err.message : String(err),
            },
          };
          refreshComposerMenusOnly();
        }
        return;
      }
    }

    if (client.readProjectFile) {
      try {
        const preview = await client.readProjectFile(projId, trimmed);
        if (disposed) return;
        const isMd = /\.(md|markdown)$/i.test(preview.path);
        const viewerState: ViewerUiState = {
          payload: {
            path: preview.path,
            display_name: preview.path.split(/[\\/]/).pop() || preview.path,
            kind: isMd ? "markdown" : "code",
            content: preview.content,
            media_url: null,
            mime_type: isMd ? "text/markdown" : "text/plain",
            size_bytes: preview.size_bytes,
            truncated: preview.truncated,
            start_line: null,
            end_line: null,
            project_rel_path: preview.path,
          },
          rawMode: false,
          zoom: 0,
        };
        state = pushViewerHistoryState(state, viewerState);
        refreshRightPanelOnly();
      } catch {
        // ignore fallback error
      }
    }
  }

  async function openUrlInWebTab(
    url: string,
    closeSettings = false,
  ): Promise<void> {
    const shouldCloseSettings = closeSettings && state.settingsOpen;
    state = {
      ...state,
      ...(shouldCloseSettings ? { settingsOpen: false } : {}),
      diffDrawerOpen: true,
      rightPanelTab: "web",
      overviewOpen: false,
      convMenuOpen: false,
      webPreview: {
        url,
        draftUrl: url,
        pausedForModal: false,
        error: null,
      },
    };
    if (shouldCloseSettings) {
      refreshSettingsOnly();
    }
    refreshConvMoreMenuOnly();
    refreshOverviewOnly();
    refreshRightPanelOnly();

    const stage = root.querySelector<HTMLElement>("#right-web-stage");
    const rect = stage?.getBoundingClientRect();
    const x = rect ? rect.left : 600;
    const y = rect ? rect.top : 80;
    const w = rect && rect.width > 40 ? rect.width : Math.max(360, state.rightDrawerWidth || 420);
    const h = rect && rect.height > 40 ? rect.height : 520;

    if (client.openWebPreview) {
      try {
        const navUrl = await client.openWebPreview(url, x, y, w, h);
        if (!disposed) {
          state = {
            ...state,
            webPreview: {
              url: navUrl,
              draftUrl: navUrl,
              pausedForModal: hasAnyFloatingOverlayOpen(),
              error: null,
            },
          };
          syncNativeWebPreviewVisibility();
        }
      } catch (err) {
        if (!disposed) {
          state = {
            ...state,
            webPreview: {
              url,
              draftUrl: url,
              pausedForModal: false,
              error: err instanceof Error ? err.message : String(err),
            },
          };
          refreshRightPanelOnly();
        }
      }
    }
  }

  function resolveRelativePath(
    baseFilePath: string,
    href: string,
    projectRoot?: string | null,
  ): string {
    const cleanHref = href.split("?")[0];
    if (cleanHref.startsWith("/") || /^[a-zA-Z]:[\\/]/.test(cleanHref) || cleanHref.startsWith("file://")) {
      return cleanHref;
    }
    const normBase = baseFilePath.replace(/\\/g, "/");
    const lastSlash = normBase.lastIndexOf("/");
    const parentParts = (lastSlash >= 0 ? normBase.slice(0, lastSlash) : "")
      .split("/")
      .filter(Boolean);
    const normProj = projectRoot
      ? projectRoot.replace(/\\/g, "/").replace(/\/+$/, "")
      : null;
    const minDepth =
      normProj &&
      (normBase === normProj || normBase.startsWith(`${normProj}/`))
        ? normProj.split("/").filter(Boolean).length
        : 0;
    const relParts = cleanHref.split("/");
    const out = [...parentParts];
    const hasLeadingSlash = normBase.startsWith("/");
    for (const part of relParts) {
      if (!part || part === ".") continue;
      if (part === "..") {
        if (out.length <= minDepth) {
          return "";
        }
        out.pop();
      } else {
        out.push(part);
      }
    }
    return (hasLeadingSlash ? "/" : "") + out.join("/");
  }

  function isScrollerNearBottom(scroller: HTMLElement | null): boolean {
    if (!scroller) return true;
    return (
      scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight <=
      CHAT_AUTO_FOLLOW_THRESHOLD_PX
    );
  }

  function syncScrollBottomBtn(scroller?: HTMLElement | null): void {
    const btn = root.querySelector<HTMLElement>("#chat-scroll-bottom-btn");
    if (!btn) return;
    const sc =
      scroller ?? root.querySelector<HTMLElement>("#chat-scroll-container");
    const hasTurns = Boolean(
      state.activeConversationId &&
        (state.transcripts[state.activeConversationId]?.turns.length ?? 0) > 0,
    );
    const hide = !hasTurns || isScrollerNearBottom(sc);
    btn.classList.toggle("is-hidden", hide);
  }

  function syncChatPinFromScroller(scroller: HTMLElement | null): boolean {
    if (!scroller) return chatPinnedToBottom;
    if (scroller.scrollTop !== lastKnownChatScrollTop) {
      chatPinnedToBottom = isScrollerNearBottom(scroller);
      lastKnownChatScrollTop = scroller.scrollTop;
    }
    syncScrollBottomBtn(scroller);
    return chatPinnedToBottom;
  }

  function pinScrollerToBottom(
    scroller: HTMLElement,
    scheduleFrameSettle = false,
  ): void {
    scroller.scrollTop = scroller.scrollHeight;
    lastKnownChatScrollTop = scroller.scrollTop;
    chatPinnedToBottom = true;
    syncScrollBottomBtn(scroller);
    if (scheduleFrameSettle && typeof requestAnimationFrame === "function") {
      const targetConv = state.activeConversationId;
      const expectedTop = lastKnownChatScrollTop;
      requestAnimationFrame(() => {
        if (disposed || state.activeConversationId !== targetConv) return;
        const live = root.querySelector<HTMLElement>("#chat-scroll-container");
        if (live && Math.abs(live.scrollTop - expectedTop) <= 4) {
          live.scrollTop = live.scrollHeight;
          lastKnownChatScrollTop = live.scrollTop;
          syncScrollBottomBtn(live);
        }
      });
    }
  }

  function applyChatScrollAfterRender(
    wasPinnedBefore: boolean,
    prevScroll: number,
  ): void {
    const scroller = root.querySelector<HTMLElement>("#chat-scroll-container");
    const isNowLoading =
      Boolean(state.activeConversationId) &&
      state.loadingTranscriptId === state.activeConversationId;
    const convSwitched = renderedChatConvId !== state.activeConversationId;
    const finishedLoading = renderedWasLoading && !isNowLoading;
    const mustForceBottom =
      forceChatScrollBottom || convSwitched || finishedLoading;
    const shouldBottom = mustForceBottom || wasPinnedBefore;

    renderedChatConvId = state.activeConversationId;
    renderedWasLoading = isNowLoading;

    if (!scroller) return;
    if (shouldBottom) {
      if (!isNowLoading) {
        forceChatScrollBottom = false;
      }
      pinScrollerToBottom(scroller, mustForceBottom && !isNowLoading);
    } else {
      scroller.scrollTop = prevScroll;
      lastKnownChatScrollTop = scroller.scrollTop;
      syncScrollBottomBtn(scroller);
    }
  }
  const settingsAux: SettingsAuxOutput = {
    usageText: "",
    usageLoading: false,
    maintenanceText: "",
    accountStatusText: "",
    remoteUrlCopied: false,
    remoteError: "",
    remoteStatusText: "",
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

  function getComposerCursorPos(ta: HTMLTextAreaElement, text: string): number {
    if (typeof ta.selectionStart === "number") {
      if (document.activeElement === ta || ta.selectionStart > 0) {
        return Math.min(ta.selectionStart, text.length);
      }
    }
    return text.length;
  }

  function applyPopoverSelection(
    replacement: string,
    startIndex: number,
    endIndex: number,
  ): void {
    const cur = syncLiveDraftFromDom();
    const safeStart = Math.max(0, Math.min(startIndex, cur.length));
    const safeEnd = Math.max(safeStart, Math.min(endIndex, cur.length));
    const before = cur.slice(0, safeStart);
    const after = cur.slice(safeEnd);
    const spacer = /^\s/.test(after) ? "" : " ";
    const nextDraft = `${before}${replacement}${spacer}${after}`;
    const nextCaret = before.length + replacement.length + 1;
    state = setActiveDraft(state, nextDraft);
    popover = { kind: "none" };
    renderFullShell(true);
    const input = root.querySelector<HTMLTextAreaElement>("#composer-input");
    if (input) {
      input.focus();
      input.setSelectionRange(nextCaret, nextCaret);
    }
  }

  function renderPopoverHtml(): string {
    if (popover.kind === "none") {
      return "";
    }
    if (popover.kind === "slash") {
      if (popover.items.length === 0) return "";
      const activeIdx = Math.max(
        0,
        Math.min(popover.selectedIndex, popover.items.length - 1),
      );
      const visibleCount = Math.max(
        1,
        Math.min(popover.visibleCount, popover.items.length),
      );
      const visibleItems = popover.items.slice(0, visibleCount);
      const remaining = popover.items.length - visibleItems.length;
      return `
        <div class="rg-popover" role="listbox">
          ${visibleItems
            .map((item, idx) => {
              const icon = item.kind === "skill" ? ICONS.book : ICONS.zap;
              const selClass = idx === activeIdx ? " is-selected" : "";
              const badge =
                item.kind === "skill" && item.excluded
                  ? `<span class="rg-popover-badge is-warn">Excluded</span>`
                  : "";
              return `
            <button type="button" class="rg-popover-item rg-popover-slash-row${selClass}" data-action="pick-slash" data-slash-cmd="${escapeHtml(item.cmd)}" title="${escapeHtml(`${item.cmd} - ${item.desc}`)}">
              <span class="rg-popover-leading">
                <span class="rg-popover-icon">${icon}</span>
                <span class="rg-popover-name">${escapeHtml(item.name)}</span>
              </span>
              <span class="rg-popover-desc">${escapeHtml(item.desc)}</span>
              ${badge}
            </button>
          `;
            })
            .join("")}
          ${
            remaining > 0
              ? `<button type="button" class="rg-popover-more" data-action="popover-load-more">Show more (${remaining} remaining)...</button>`
              : ""
          }
        </div>
      `;
    }
    if (popover.files.length === 0) return "";
    const activeFileIdx = Math.max(
      0,
      Math.min(popover.selectedIndex, popover.files.length - 1),
    );
    return `
      <div class="rg-popover" role="listbox">
        ${popover.files
          .map((f, idx) => {
            const selClass = idx === activeFileIdx ? " is-selected" : "";
            return `
          <button type="button" class="rg-popover-item${selClass}" data-action="pick-file-mention" data-file-mention="${escapeHtml(f)}">
            <span style="font-family:var(--font-mono)">@${escapeHtml(f)}</span>
          </button>
        `;
          })
          .join("")}
      </div>
    `;
  }

  function isConvRunning(cid: string): boolean {
    return Boolean(
      state.inFlightByConv[cid] ||
        state.conversations.some((c) => c.local_id === cid && c.is_running),
    );
  }

  function isConvBusy(cid: string): boolean {
    return Boolean(
      state.inFlightByConv[cid] || state.bgActivityByConv[cid]?.holding,
    );
  }

  function hasActiveToolOrBgWait(cid: string): boolean {
    if (state.bgActivityByConv[cid]?.holding) {
      return true;
    }
    const tr = state.transcripts[cid];
    const lastTurn = tr?.turns[tr.turns.length - 1];
    if (!lastTurn) {
      return false;
    }
    return lastTurn.steps.some(
      (s) =>
        s.status === "active" &&
        (s.kind === "tool" || s.kind === "permission-denied"),
    );
  }

  function reconcileExternalRunningState(
    prevConvs: ConversationMeta[],
    nextConvs: ConversationMeta[],
  ): void {
    const prevMap = new Map(prevConvs.map((c) => [c.local_id, c]));
    let nextStarted = state.turnStartedAtByConv;
    let startedMutated = false;
    let nextStalled = state.stalledByConv;
    let stalledMutated = false;
    let nextEventAt = state.lastEventAtByConv;
    let eventAtMutated = false;

    for (const c of nextConvs) {
      if (state.inFlightByConv[c.local_id]) {
        continue;
      }
      const wasRunning = Boolean(prevMap.get(c.local_id)?.is_running);
      const nowRunning = Boolean(c.is_running);
      const tr = state.transcripts[c.local_id];
      const lastTurn = tr?.turns[tr.turns.length - 1];

      if (nowRunning) {
        if (!nextStarted[c.local_id]) {
          if (!startedMutated) {
            nextStarted = { ...nextStarted };
            startedMutated = true;
          }
          nextStarted[c.local_id] = lastTurn?.created_at_ms || Date.now();
        }
      } else if (wasRunning) {
        const startedAt = nextStarted[c.local_id];
        if (startedAt && lastTurn && turnDurationMsByTurn[lastTurn.turn_id] == null) {
          turnDurationMsByTurn[lastTurn.turn_id] = Math.max(
            0,
            Date.now() - startedAt,
          );
        }
        if (startedAt) {
          if (!startedMutated) {
            nextStarted = { ...nextStarted };
            startedMutated = true;
          }
          delete nextStarted[c.local_id];
        }
        if (nextStalled[c.local_id]) {
          if (!stalledMutated) {
            nextStalled = { ...nextStalled };
            stalledMutated = true;
          }
          delete nextStalled[c.local_id];
        }
        if (nextEventAt[c.local_id] != null) {
          if (!eventAtMutated) {
            nextEventAt = { ...nextEventAt };
            eventAtMutated = true;
          }
          delete nextEventAt[c.local_id];
        }
        if (c.local_id !== state.activeConversationId) {
          state = markConvUnreadOnFinish(state, c.local_id, false);
          triggerAgentNotification(
            state.settings,
            "RustGravity",
            c.title ? `${c.title} completed` : "Agent turn completed",
          );
        }
      }
    }

    if (startedMutated || stalledMutated || eventAtMutated) {
      state = {
        ...state,
        ...(startedMutated ? { turnStartedAtByConv: nextStarted } : {}),
        ...(stalledMutated ? { stalledByConv: nextStalled } : {}),
        ...(eventAtMutated ? { lastEventAtByConv: nextEventAt } : {}),
      };
    }
  }

  function syncLiveElapsedTimer(): void {
    const anyInFlight =
      Object.values(state.inFlightByConv).some(Boolean) ||
      state.conversations.some((c) => Boolean(c.is_running)) ||
      Object.values(state.bgActivityByConv).some((bg) => Boolean(bg?.holding));
    if (!anyInFlight) {
      if (liveElapsedTimerId !== null) {
        clearInterval(liveElapsedTimerId);
        liveElapsedTimerId = null;
      }
      return;
    }
    if (liveElapsedTimerId !== null) {
      return;
    }
    liveElapsedTimerId = setInterval(() => {
      if (disposed) {
        return;
      }
      const now = Date.now();
      let stallChanged = false;
      for (const c of state.conversations) {
        if (!isConvRunning(c.local_id)) {
          continue;
        }
        if (hasActiveToolOrBgWait(c.local_id)) {
          if (state.stalledByConv[c.local_id]?.isStalled) {
            const { [c.local_id]: _cleared, ...restStalled } =
              state.stalledByConv;
            state = { ...state, stalledByConv: restStalled };
            stallChanged = true;
          }
          continue;
        }
        const lastEvAt =
          state.lastEventAtByConv[c.local_id] ??
          state.turnStartedAtByConv[c.local_id] ??
          now;
        const idleSec = Math.max(0, Math.floor((now - lastEvAt) / 1000));
        if (idleSec >= 60 && !state.stalledByConv[c.local_id]?.isStalled) {
          state = {
            ...state,
            stalledByConv: {
              ...state.stalledByConv,
              [c.local_id]: { idleSeconds: idleSec, isStalled: true },
            },
          };
          stallChanged = true;
        }
      }
      if (stallChanged) {
        refreshSidebarOnly();
        if (state.activeConversationId) {
          refreshChatAreaOnly();
        }
      }

      const cid = state.activeConversationId;
      if (!cid) {
        return;
      }
      if (isConvRunning(cid)) {
        const startedAt = state.turnStartedAtByConv[cid];
        if (startedAt) {
          const text = formatElapsedDuration(now - startedAt);
          const pillElapsed = root.querySelector<HTMLElement>("#live-turn-elapsed");
          if (pillElapsed && pillElapsed.textContent !== text) {
            pillElapsed.textContent = text;
          }
          const groupElapsed = root.querySelector<HTMLElement>(
            "#live-turn-group-elapsed",
          );
          if (groupElapsed && groupElapsed.textContent !== text) {
            groupElapsed.textContent = text;
          }
        }
        root
          .querySelectorAll<HTMLElement>(
            "[data-step-elapsed-key][data-step-started-at]",
          )
          .forEach((el) => {
            const stMs = Number(el.getAttribute("data-step-started-at"));
            if (Number.isFinite(stMs) && stMs > 0) {
              const stepText = formatElapsedDuration(Math.max(0, now - stMs));
              if (el.textContent !== stepText) {
                el.textContent = stepText;
              }
            }
          });
      }

      if (state.bgActivityByConv[cid]?.holding) {
        root
          .querySelectorAll<HTMLElement>("[data-bg-fire-at]")
          .forEach((el) => {
            const raw = el.getAttribute("data-bg-fire-at");
            if (!raw) return;
            const fireAt = Number(raw);
            if (!Number.isFinite(fireAt)) return;
            const label = formatBgTimerCountdown(fireAt, now);
            if (el.textContent !== label) {
              el.textContent = label;
            }
          });
        root
          .querySelectorAll<HTMLElement>("[data-bg-started-at]")
          .forEach((el) => {
            const st = Number(el.getAttribute("data-bg-started-at"));
            if (!Number.isFinite(st)) return;
            const label = `${formatElapsedDuration(Math.max(0, now - st))} running`;
            if (el.textContent !== label) {
              el.textContent = label;
            }
          });
      }
    }, 1000);
  }

  function syncComposerEditorHeight(): void {
    const ta = root.querySelector<HTMLTextAreaElement>("#composer-input");
    if (!ta) return;
    const backdrop = root.querySelector<HTMLElement>(
      "#composer-highlight-backdrop",
    );
    const stack = root.querySelector<HTMLElement>("#composer-editor-stack");
    const hasText = ta.value.length > 0;
    stack?.classList.toggle("has-text", hasText);
    if (!hasText) {
      ta.style.height = "26px";
      ta.scrollTop = 0;
      if (backdrop) {
        backdrop.style.height = "26px";
        backdrop.scrollTop = 0;
      }
      return;
    }
    const prevScrollTop = ta.scrollTop;
    ta.style.height = "auto";
    const fullH = ta.scrollHeight;
    const clampedH = Math.max(26, Math.min(170, fullH));
    ta.style.height = `${clampedH}px`;
    if (fullH <= 170) {
      ta.scrollTop = 0;
    } else {
      ta.scrollTop = prevScrollTop;
    }
    if (backdrop) {
      backdrop.style.height = `${clampedH}px`;
      backdrop.scrollTop = ta.scrollTop;
    }
  }

  function renderFullShell(forceComposerFocus = false): void {
    const oldScroller = root.querySelector<HTMLElement>(
      "#chat-scroll-container",
    );
    const wasNearBottom = syncChatPinFromScroller(oldScroller);
    const prevScroll = oldScroller?.scrollTop ?? 0;
    const prevSidebarScroll =
      root.querySelector<HTMLElement>(".rg-sidebar-scroll")?.scrollTop ?? 0;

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
          <div id="chat-area-slot" class="rg-chat-area-slot">${renderChatAreaHtml(state, authUi, turnDurationMsByTurn)}</div>
          <div id="composer-slot">${renderComposerHtml(state, getActiveDraft(state), renderPopoverHtml(), modelMenu, usageRefreshBusy, modeMenuOpen, contextMenuOpen)}</div>
        </main>
        <div id="diff-drawer-slot">${renderRightPanelHtml(state, diffFileFilter)}</div>
      </div>

      <div id="settings-modal-slot">${renderSettingsModalHtml(state, settingsAux, authUi)}</div>
      <div id="quick-open-modal-slot">${renderQuickOpenModalHtml(state.quickOpen)}</div>
      <div id="undo-confirm-modal-slot">${renderUndoConfirmModalHtml(state.pendingUndoConfirm)}</div>
    `;
    syncLiveElapsedTimer();
    applyChatScrollAfterRender(wasNearBottom, prevScroll);
    syncComposerEditorHeight();
    attachRightPanelMediaHooks();
    const nextSidebarScroller =
      root.querySelector<HTMLElement>(".rg-sidebar-scroll");
    if (nextSidebarScroller) {
      nextSidebarScroller.scrollTop = prevSidebarScroll;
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

  function refreshPopoverSlot(resetScroll = false): void {
    const slot = root.querySelector<HTMLElement>("#composer-popover-slot");
    if (slot) {
      const prevScroll = resetScroll
        ? 0
        : (slot.querySelector<HTMLElement>(".rg-popover")?.scrollTop ?? 0);
      slot.innerHTML = renderPopoverHtml();
      const nextPop = slot.querySelector<HTMLElement>(".rg-popover");
      if (nextPop && prevScroll > 0) {
        nextPop.scrollTop = prevScroll;
      }
    }
    syncNativeWebPreviewVisibility();
  }

  function refreshModelMenuSlot(): void {
    const slot = root.querySelector<HTMLElement>("#composer-model-slot");
    if (!slot) return;
    const activeConv = state.conversations.find(
      (c) => c.local_id === state.activeConversationId,
    );
    const currentModel = activeConv?.model || state.settings.default_model;
    const currentEffort = activeConv?.effort || state.settings.default_effort;
    slot.innerHTML = renderModelPickerHtml(
      state,
      currentModel,
      modelMenu,
      usageRefreshBusy,
      currentEffort,
    );
    syncNativeWebPreviewVisibility();
  }

  function refreshComposerMenusOnly(): void {
    const slot = root.querySelector<HTMLElement>("#composer-slot");
    if (!slot) {
      renderFullShell();
      return;
    }
    const activeEl = document.activeElement;
    const wasComposerFocused = activeEl?.id === "composer-input";
    const selStart = wasComposerFocused
      ? (activeEl as HTMLTextAreaElement).selectionStart
      : null;
    const selEnd = wasComposerFocused
      ? (activeEl as HTMLTextAreaElement).selectionEnd
      : null;
    slot.innerHTML = renderComposerHtml(
      state,
      getActiveDraft(state),
      renderPopoverHtml(),
      modelMenu,
      usageRefreshBusy,
      modeMenuOpen,
      contextMenuOpen,
    );
    syncComposerEditorHeight();
    if (wasComposerFocused) {
      const inp = root.querySelector<HTMLTextAreaElement>("#composer-input");
      if (inp) {
        inp.focus();
        if (selStart !== null && selEnd !== null) {
          inp.setSelectionRange(selStart, selEnd);
        }
      }
    }
    syncNativeWebPreviewVisibility();
  }

  function refreshSidebarOnly(resetScroll = false): void {
    const slot = root.querySelector<HTMLElement>("#sidebar-slot");
    if (!slot) {
      renderFullShell();
      return;
    }
    const prevSidebarScroll = resetScroll
      ? 0
      : (root.querySelector<HTMLElement>(".rg-sidebar-scroll")?.scrollTop ?? 0);
    const activeEl = document.activeElement;
    const wasSearchFocused = activeEl?.id === "sidebar-search";
    const selStart = wasSearchFocused
      ? (activeEl as HTMLInputElement).selectionStart
      : null;
    const selEnd = wasSearchFocused
      ? (activeEl as HTMLInputElement).selectionEnd
      : null;
    slot.innerHTML = renderSidebarHtml(state, collapsedProjects);
    const nextSidebarScroller =
      root.querySelector<HTMLElement>(".rg-sidebar-scroll");
    if (nextSidebarScroller) {
      nextSidebarScroller.scrollTop = prevSidebarScroll;
    }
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

  function refreshTurnInChatDom(convId: string, turnId: string): void {
    const transcript = state.transcripts[convId];
    const turns = transcript?.turns ?? [];
    const turnIdx = turns.findIndex((t) => t.turn_id === turnId);
    const scroller = root.querySelector<HTMLElement>("#chat-scroll-container");
    const chatColumn = scroller?.querySelector<HTMLElement>(".rg-chat-column");
    const existingTurnEl = chatColumn
      ? Array.from(chatColumn.children).find(
          (el): el is HTMLElement =>
            el.classList.contains("rg-turn") &&
            el.getAttribute("data-turn-id") === turnId,
        )
      : undefined;
    if (!scroller || !chatColumn || !existingTurnEl || turnIdx < 0) {
      refreshChatAreaOnly();
      return;
    }
    const wasNearBottom = syncChatPinFromScroller(scroller);
    const prevScroll = scroller.scrollTop;
    existingTurnEl.outerHTML = renderTurn(
      state,
      convId,
      turns[turnIdx],
      turnIdx === turns.length - 1,
      turnDurationMsByTurn,
    );
    if (forceChatScrollBottom || wasNearBottom) {
      forceChatScrollBottom = false;
      pinScrollerToBottom(scroller, false);
    } else {
      scroller.scrollTop = prevScroll;
      lastKnownChatScrollTop = scroller.scrollTop;
    }
    syncLiveElapsedTimer();
    if (state.overviewOpen && !state.diffDrawerOpen) {
      refreshOverviewOnly();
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
    const wasNearBottom = syncChatPinFromScroller(oldScroller);
    const prevScroll = oldScroller?.scrollTop ?? 0;
    slot.innerHTML = renderChatAreaHtml(state, authUi, turnDurationMsByTurn);
    applyChatScrollAfterRender(wasNearBottom, prevScroll);
    syncLiveElapsedTimer();
  }

  function refreshSettingsOnly(resetScroll = false): void {
    const slot = root.querySelector<HTMLElement>("#settings-modal-slot");
    if (!slot) {
      renderFullShell();
      return;
    }
    const prevBodyScroll = resetScroll
      ? 0
      : (root.querySelector<HTMLElement>("#settings-modal-body")?.scrollTop ?? 0);
    const prevNavScroll =
      root.querySelector<HTMLElement>(".rg-modal-nav-scroll")?.scrollTop ?? 0;

    const activeEl = document.activeElement as HTMLInputElement | null;
    const focusId = activeEl?.id || "";
    const keepFocus = [
      "settings-shortcuts-search",
      "settings-skills-search",
      "settings-remote-device-name",
      "settings-browser-domains",
      "settings-agy-path",
      "agy-login-code-input",
      "settings-sound-volume",
    ].includes(focusId);
    const selStart =
      keepFocus && typeof activeEl?.selectionStart === "number"
        ? activeEl.selectionStart
        : null;
    const selEnd =
      keepFocus && typeof activeEl?.selectionEnd === "number"
        ? activeEl.selectionEnd
        : null;

    slot.innerHTML = renderSettingsModalHtml(state, settingsAux, authUi);
    syncNativeWebPreviewVisibility();

    const nextBody = root.querySelector<HTMLElement>("#settings-modal-body");
    if (nextBody) {
      nextBody.scrollTop = prevBodyScroll;
    }
    const nextNav = root.querySelector<HTMLElement>(".rg-modal-nav-scroll");
    if (nextNav) {
      nextNav.scrollTop = prevNavScroll;
    }

    if (keepFocus) {
      const nextEl = root.querySelector<HTMLInputElement>(`#${focusId}`);
      if (nextEl) {
        nextEl.focus();
        if (
          selStart !== null &&
          selEnd !== null &&
          typeof nextEl.setSelectionRange === "function"
        ) {
          nextEl.setSelectionRange(selStart, selEnd);
        }
      }
    }
  }

  function refreshHeaderIndicators(): void {
    const ovBtn = root.querySelector<HTMLElement>(
      "[data-action='toggle-overview-panel']",
    );
    if (ovBtn) {
      ovBtn.classList.toggle(
        "is-active",
        state.overviewOpen && !state.diffDrawerOpen,
      );
      const activeConv = state.conversations.find(
        (c) => c.local_id === state.activeConversationId,
      );
      const transcript = activeConv
        ? state.transcripts[activeConv.local_id]
        : undefined;
      const overview = activeConv
        ? state.overviewByConv[activeConv.local_id]
        : undefined;
      const hasRunningTask = extractConversationTasks(
        transcript,
        overview,
      ).some((t) => t.status === "active");
      let dot = ovBtn.querySelector<HTMLElement>(".rg-dot-corner");
      if (hasRunningTask && !dot) {
        dot = document.createElement("span");
        dot.className = "rg-live-dot rg-dot-corner";
        ovBtn.appendChild(dot);
      } else if (!hasRunningTask && dot) {
        dot.remove();
      }
    }
    const rightBtn = root.querySelector<HTMLElement>(
      "[data-action='toggle-diff-drawer']",
    );
    if (rightBtn) {
      rightBtn.classList.toggle("is-active", state.diffDrawerOpen);
    }
    const moreBtn = root.querySelector<HTMLElement>(
      "[data-action='toggle-conv-menu']",
    );
    if (moreBtn) {
      moreBtn.classList.toggle("is-active", state.convMenuOpen);
    }
  }

  function refreshConvMoreMenuOnly(): void {
    const wrap = root.querySelector<HTMLElement>("#conv-more-menu-slot");
    if (!wrap) {
      refreshHeaderIndicators();
      return;
    }
    const existing = wrap.querySelector(".rg-conv-more-menu");
    if (existing) {
      existing.remove();
    }
    const menuHtml = renderConvMoreMenuHtml(state).trim();
    if (menuHtml) {
      wrap.insertAdjacentHTML("beforeend", menuHtml);
    }
    refreshHeaderIndicators();
    syncNativeWebPreviewVisibility();
  }

  function refreshOverviewOnly(): void {
    const slot = root.querySelector<HTMLElement>("#overview-panel-slot");
    if (slot) {
      slot.innerHTML = renderFloatingOverviewHtml(state);
    }
    refreshHeaderIndicators();
    syncNativeWebPreviewVisibility();
  }

  function refreshRightPanelOnly(): void {
    const slot = root.querySelector<HTMLElement>("#diff-drawer-slot");
    if (!slot) {
      renderFullShell();
      return;
    }
    const activeEl = document.activeElement as HTMLInputElement | null;
    const wasFilesFilter = activeEl?.id === "right-files-filter";
    const selStart = wasFilesFilter ? activeEl.selectionStart : null;
    const selEnd = wasFilesFilter ? activeEl.selectionEnd : null;

    slot.innerHTML = renderRightPanelHtml(state, diffFileFilter);
    refreshHeaderIndicators();
    attachRightPanelMediaHooks();

    if (wasFilesFilter) {
      const nextFilter = root.querySelector<HTMLInputElement>(
        "#right-files-filter",
      );
      if (nextFilter) {
        nextFilter.focus();
        if (selStart !== null && selEnd !== null) {
          nextFilter.setSelectionRange(selStart, selEnd);
        }
      }
    }
  }

  async function saveAndApplySettings(next: AppState["settings"]): Promise<void> {
    state = { ...state, settings: next };
    applyAppearanceToDom(state.settings);
    const saved = await client.saveAppSettings(next);
    if (!disposed) {
      state = { ...state, settings: saved };
      applyAppearanceToDom(state.settings);
    }
  }

  async function loadConversationOverview(convId: string | null): Promise<void> {
    if (!convId || !client.getConversationOverview) {
      return;
    }
    try {
      const ov = await client.getConversationOverview(convId);
      if (!disposed) {
        state = {
          ...state,
          overviewByConv: { ...state.overviewByConv, [convId]: ov },
        };
        if (state.overviewOpen && !state.diffDrawerOpen) {
          refreshOverviewOnly();
        }
        if (state.diffDrawerOpen && (state.rightPanelTab === "tasks" || state.rightPanelTab === "artifacts")) {
          refreshRightPanelOnly();
        }
      }
    } catch {
      // ignore offline/unbacked local chats
    }
  }

  async function loadWorkspaceFilesForPanel(): Promise<void> {
    const activeConv = state.conversations.find(
      (c) => c.local_id === state.activeConversationId,
    );
    const projId = activeConv ? activeConv.project_id : state.activeProjectId;
    if (!projId) {
      state = { ...state, workspaceFiles: [] };
      return;
    }
    try {
      const files = await client.listProjectFiles(projId, "", 200);
      if (!disposed) {
        state = { ...state, workspaceFiles: files };
      }
    } catch {
      if (!disposed) {
        state = { ...state, workspaceFiles: [] };
      }
    }
  }

  async function loadCustomizations(forceRefresh = false): Promise<void> {
    if (!client.getCustomizations) {
      return;
    }
    try {
      const activeConv = state.conversations.find(
        (c) => c.local_id === state.activeConversationId,
      );
      const projId = activeConv ? activeConv.project_id : state.activeProjectId;
      const snap = await client.getCustomizations(forceRefresh, projId);
      if (!disposed) {
        state = { ...state, customizations: snap };
        if (popover.kind === "slash") {
          const items = buildSlashAutocompleteItems(popover.query, snap);
          popover = {
            ...popover,
            items,
            visibleCount: Math.max(
              popover.visibleCount,
              Math.min(SLASH_POPOVER_PAGE_SIZE, items.length),
            ),
            selectedIndex: Math.min(
              popover.selectedIndex,
              Math.max(0, items.length - 1),
            ),
          };
          refreshPopoverSlot(false);
        }
        if (state.settingsOpen && state.settingsTab === "conversations") {
          refreshSettingsOnly();
        }
        if (state.overviewOpen && !state.diffDrawerOpen) {
          refreshOverviewOnly();
        }
        const curDraft = getActiveDraft(state);
        if (curDraft.includes("/") || curDraft.includes("slashCommand;")) {
          const backdrop = root.querySelector<HTMLElement>(
            "#composer-highlight-backdrop",
          );
          if (backdrop) {
            backdrop.innerHTML = renderComposerHighlightHtml(curDraft, snap);
          }
        }
        const activeTr = state.activeConversationId
          ? state.transcripts[state.activeConversationId]
          : undefined;
        if (
          activeTr?.turns.some(
            (t) =>
              t.user_text.includes("/") ||
              t.user_text.includes("slashCommand;"),
          )
        ) {
          refreshChatAreaOnly();
        }
      }
    } catch {
      // ignore if ~/.gemini absent
    }
  }

  async function loadTokenAnalyticsData(): Promise<void> {
    settingsAux.usageLoading = true;
    settingsAux.usageText = "Refreshing server quota and local token analytics...";
    if (state.settingsOpen && state.settingsTab === "models") {
      refreshSettingsOnly();
    }
    void refreshUsageInBackground();
    try {
      const [analyticsRes, rawRes] = await Promise.allSettled([
        client.getTokenAnalytics ? client.getTokenAnalytics() : Promise.resolve(null),
        client.getUsage(),
      ]);
      if (rawRes.status === "fulfilled") {
        settingsAux.usageText = rawRes.value;
      } else {
        settingsAux.usageText =
          rawRes.reason instanceof Error
            ? rawRes.reason.message
            : String(rawRes.reason);
      }
      if (analyticsRes.status === "fulfilled" && analyticsRes.value) {
        state = { ...state, tokenAnalytics: analyticsRes.value };
      } else if (rawRes.status === "fulfilled") {
        const parsed = parseTokenAnalyticsFromRawText(rawRes.value);
        if (parsed) {
          state = { ...state, tokenAnalytics: parsed };
        }
      }
    } finally {
      settingsAux.usageLoading = false;
      if (!disposed && state.settingsOpen && state.settingsTab === "models") {
        refreshSettingsOnly();
      }
    }
  }

  async function openRightPanel(tab: RightPanelTab): Promise<void> {
    state = {
      ...state,
      diffDrawerOpen: true,
      rightPanelTab: tab,
      overviewOpen: false,
      convMenuOpen: false,
    };
    refreshConvMoreMenuOnly();
    refreshOverviewOnly();
    refreshRightPanelOnly();

    const cid = state.activeConversationId;
    if (tab === "review") {
      await loadGitDiff();
      if (!disposed && state.diffDrawerOpen && state.rightPanelTab === "review") {
        refreshRightPanelOnly();
      }
    } else if (tab === "files") {
      await loadWorkspaceFilesForPanel();
      if (!disposed && state.diffDrawerOpen && state.rightPanelTab === "files") {
        refreshRightPanelOnly();
      }
    } else if (tab === "tasks") {
      if (cid && !state.overviewByConv[cid]) {
        await loadConversationOverview(cid);
        if (!disposed && state.diffDrawerOpen && state.rightPanelTab === "tasks") {
          refreshRightPanelOnly();
        }
      }
    } else if (tab === "artifacts") {
      if (cid && !state.overviewByConv[cid]) {
        await loadConversationOverview(cid);
      }
      const arts = cid ? state.overviewByConv[cid]?.artifacts || [] : [];
      if (
        cid &&
        !state.selectedArtifactPreview &&
        arts.length > 0 &&
        client.readConversationBrainItem
      ) {
        try {
          const preview = await client.readConversationBrainItem(
            cid,
            "artifact",
            arts[0].filename,
          );
          if (!disposed) {
            state = { ...state, selectedArtifactPreview: preview };
          }
        } catch {
          // ignore
        }
      }
      if (!disposed && state.diffDrawerOpen && state.rightPanelTab === "artifacts") {
        refreshRightPanelOnly();
      }
    }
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
        maybePrewarmSession(convId);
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
    refreshModelMenuSlot();
    refreshPopoverSlot();
    await loadTokenAnalyticsData();
  }

  const olderLoadPendingConv: Record<string, boolean> = {};
  const transcriptEpochByConv: Record<string, number> = {};
  const copyResetTimerByBtn = new WeakMap<
    HTMLElement,
    ReturnType<typeof setTimeout>
  >();

  function getConvEpoch(convId: string): number {
    return transcriptEpochByConv[convId] || 0;
  }

  function bumpConvEpoch(convId: string): void {
    transcriptEpochByConv[convId] = (transcriptEpochByConv[convId] || 0) + 1;
  }

  function revealSearchTurnInWindow(cid: string, targetTurnIdx: number): void {
    const tr = state.transcripts[cid];
    if (!tr || tr.has_more_older || targetTurnIdx < 0) {
      return;
    }
    const curWin = state.visibleTurnWindowByConv[cid] || DEFAULT_CHAT_PAGE_SIZE;
    const neededWin = Math.max(curWin, tr.turns.length - targetTurnIdx);
    if (neededWin > curWin) {
      state = {
        ...state,
        visibleTurnWindowByConv: {
          ...state.visibleTurnWindowByConv,
          [cid]: neededWin,
        },
      };
    }
  }

  async function ensureTranscriptLoaded(
    convId: string,
    forceReload = false,
  ): Promise<boolean> {
    if (forceReload || !state.transcripts[convId]) {
      const transcript = client.getConversationTranscriptPage
        ? await client.getConversationTranscriptPage(
            convId,
            DEFAULT_CHAT_PAGE_SIZE,
            null,
            null,
          )
        : await client.getConversationTranscript(convId);
      if (disposed) {
        return false;
      }
      const prev = state.transcripts[convId];
      if (!forceReload && prev) {
        return false;
      }
      const nextTranscript = prev
        ? mergeLatestTranscriptTail(prev, transcript)
        : transcript;
      if (
        prev &&
        JSON.stringify(prev.turns) === JSON.stringify(nextTranscript.turns)
      ) {
        return false;
      }
      const isExternalRunning =
        !state.inFlightByConv[convId] &&
        state.conversations.some((c) => c.local_id === convId && c.is_running);
      const lastTurn = nextTranscript.turns[nextTranscript.turns.length - 1];
      state = {
        ...state,
        ...(isExternalRunning && lastTurn
          ? {
              turnStartedAtByConv: {
                ...state.turnStartedAtByConv,
                [convId]: lastTurn.created_at_ms,
              },
            }
          : {}),
        transcripts: {
          ...state.transcripts,
          [convId]: nextTranscript,
        },
      };
      return true;
    }
    return false;
  }

  function updateOlderLoaderDom(convId: string): void {
    if (state.activeConversationId !== convId) return;
    const loader = root.querySelector<HTMLElement>("#chat-older-loader");
    const html = renderOlderLoaderHtml(
      hasMoreOlderTurnsForConv(state, convId),
      Boolean(state.loadingOlderByConv[convId]),
    );
    if (loader) {
      loader.outerHTML = html;
    } else if (html) {
      const col = root.querySelector<HTMLElement>(
        "#chat-scroll-container > .rg-chat-column",
      );
      col?.insertAdjacentHTML("afterbegin", html);
    }
  }

  async function loadOlderTurnsForActiveConv(): Promise<void> {
    const convId = state.activeConversationId;
    if (!convId || olderLoadPendingConv[convId]) {
      return;
    }
    const tr = state.transcripts[convId];
    if (!tr || !hasMoreOlderTurnsForConv(state, convId, tr)) {
      return;
    }

    const curWindow = state.visibleTurnWindowByConv[convId] || DEFAULT_CHAT_PAGE_SIZE;
    const localHiddenCount =
      !tr.has_more_older && tr.turns.length > curWindow
        ? tr.turns.length - curWindow
        : 0;

    if (localHiddenCount > 0) {
      const scroller = root.querySelector<HTMLElement>("#chat-scroll-container");
      const prevHeight = scroller?.scrollHeight ?? 0;
      const prevTop = scroller?.scrollTop ?? 0;
      const nextWindow = Math.min(tr.turns.length, curWindow + DEFAULT_CHAT_PAGE_SIZE);
      const newlyRevealedStart = Math.max(0, tr.turns.length - nextWindow);
      const newlyRevealed = tr.turns.slice(newlyRevealedStart, localHiddenCount);
      state = {
        ...state,
        visibleTurnWindowByConv: {
          ...state.visibleTurnWindowByConv,
          [convId]: nextWindow,
        },
      };
      if (scroller && newlyRevealed.length > 0 && !state.chatSearch.open) {
        const loader = scroller.querySelector<HTMLElement>("#chat-older-loader");
        const olderHtml = newlyRevealed
          .map((t) =>
            renderTurn(state, convId, t, false, turnDurationMsByTurn),
          )
          .join("");
        const nextLoaderHtml = renderOlderLoaderHtml(
          hasMoreOlderTurnsForConv(state, convId),
          false,
        );
        if (loader) {
          loader.insertAdjacentHTML("afterend", olderHtml);
          loader.outerHTML = nextLoaderHtml;
        } else {
          refreshChatAreaOnly();
        }
        const delta = Math.max(0, scroller.scrollHeight - prevHeight);
        scroller.scrollTop = prevTop + delta;
        lastKnownChatScrollTop = scroller.scrollTop;
        chatPinnedToBottom = isScrollerNearBottom(scroller);
        syncScrollBottomBtn(scroller);
      } else {
        forceChatScrollBottom = false;
        chatPinnedToBottom = false;
        refreshChatAreaOnly();
      }
      return;
    }

    if (!tr.has_more_older || !client.getConversationTranscriptPage || tr.turns.length === 0) {
      return;
    }

    olderLoadPendingConv[convId] = true;
    const startEpoch = getConvEpoch(convId);
    state = {
      ...state,
      loadingOlderByConv: { ...state.loadingOlderByConv, [convId]: true },
    };
    updateOlderLoaderDom(convId);

    try {
      const oldestTurn = tr.turns[0];
      const olderPage = await client.getConversationTranscriptPage(
        convId,
        DEFAULT_CHAT_PAGE_SIZE,
        oldestTurn.turn_id,
        oldestTurn.created_at_ms,
      );
      if (
        disposed ||
        startEpoch !== getConvEpoch(convId) ||
        !state.conversations.some((c) => c.local_id === convId)
      ) {
        if (!disposed && state.loadingOlderByConv[convId]) {
          state = {
            ...state,
            loadingOlderByConv: { ...state.loadingOlderByConv, [convId]: false },
          };
          updateOlderLoaderDom(convId);
        }
        return;
      }
      const latestCur = state.transcripts[convId];
      const existingIds = new Set((latestCur?.turns ?? []).map((t) => t.turn_id));
      const newTurnsOnly = olderPage.turns.filter((t) => !existingIds.has(t.turn_id));
      const merged = prependOlderTranscriptPage(latestCur, olderPage);
      const nextWindow = Math.max(
        curWindow + DEFAULT_CHAT_PAGE_SIZE,
        merged.turns.length,
      );
      state = {
        ...state,
        loadingOlderByConv: { ...state.loadingOlderByConv, [convId]: false },
        visibleTurnWindowByConv: {
          ...state.visibleTurnWindowByConv,
          [convId]: nextWindow,
        },
        transcripts: {
          ...state.transcripts,
          [convId]: merged,
        },
      };
      if (state.activeConversationId !== convId) {
        return;
      }
      const scroller = root.querySelector<HTMLElement>("#chat-scroll-container");
      if (scroller && !state.chatSearch.open) {
        const prevHeight = scroller.scrollHeight;
        const prevTop = scroller.scrollTop;
        const loader = scroller.querySelector<HTMLElement>("#chat-older-loader");
        const col = scroller.querySelector<HTMLElement>(".rg-chat-column");
        const olderHtml = newTurnsOnly
          .map((t) => renderTurn(state, convId, t, false, turnDurationMsByTurn))
          .join("");
        const nextLoaderHtml = renderOlderLoaderHtml(
          hasMoreOlderTurnsForConv(state, convId, merged),
          false,
        );
        if (loader) {
          if (olderHtml) {
            loader.insertAdjacentHTML("afterend", olderHtml);
          }
          loader.outerHTML = nextLoaderHtml;
        } else if (col && olderHtml) {
          col.insertAdjacentHTML("afterbegin", `${nextLoaderHtml}${olderHtml}`);
        }
        const delta = Math.max(0, scroller.scrollHeight - prevHeight);
        scroller.scrollTop = prevTop + delta;
        lastKnownChatScrollTop = scroller.scrollTop;
        chatPinnedToBottom = isScrollerNearBottom(scroller);
        syncScrollBottomBtn(scroller);
      } else {
        forceChatScrollBottom = false;
        chatPinnedToBottom = false;
        refreshChatAreaOnly();
      }
    } catch {
      if (!disposed) {
        state = {
          ...state,
          loadingOlderByConv: { ...state.loadingOlderByConv, [convId]: false },
        };
        updateOlderLoaderDom(convId);
      }
    } finally {
      delete olderLoadPendingConv[convId];
    }
  }

  function syncLiveDraftFromDom(): string {
    const liveInput =
      root.querySelector<HTMLTextAreaElement>("#composer-input");
    if (liveInput) {
      state = setActiveDraft(state, liveInput.value);
      return liveInput.value;
    }
    return getActiveDraft(state);
  }

  function placeComposerCaretAtEnd(len: number): void {
    const inp = root.querySelector<HTMLTextAreaElement>("#composer-input");
    if (inp) {
      syncComposerEditorHeight();
      if (typeof inp.setSelectionRange === "function") {
        inp.setSelectionRange(len, len);
      }
    }
  }

  function markConvIdle(
    convId: string,
    clearStopped = true,
    clearBg = false,
  ): void {
    if (clearStopped) {
      delete stoppedByUser[convId];
    }
    const { [convId]: _droppedStart, ...restStartedAt } =
      state.turnStartedAtByConv;
    const { [convId]: _droppedEv, ...restLastEv } = state.lastEventAtByConv;
    const { [convId]: _droppedStall, ...restStall } = state.stalledByConv;
    let nextBg = state.bgActivityByConv;
    if (clearBg && state.bgActivityByConv[convId]) {
      const { [convId]: _droppedBg, ...restBg } = state.bgActivityByConv;
      nextBg = restBg;
    }
    state = {
      ...state,
      conversations: state.conversations.map((c) =>
        c.local_id === convId && c.is_running ? { ...c, is_running: false } : c,
      ),
      inFlightByConv: { ...state.inFlightByConv, [convId]: false },
      bgActivityByConv: nextBg,
      turnStartedAtByConv: restStartedAt,
      lastEventAtByConv: restLastEv,
      stalledByConv: restStall,
    };
  }

  function deleteConvLocalRefs(cid: string): void {
    delete stoppedByUser[cid];
    delete lastFailedTurnByConv[cid];
    for (const turn of state.transcripts[cid]?.turns ?? []) {
      delete turnDurationMsByTurn[turn.turn_id];
    }
  }

  function maybePrewarmSession(convId: string): void {
    if (state.settings.auto_prewarm === true) {
      void client.prewarmSession?.(convId);
    }
  }

  async function selectConversation(convId: string): Promise<void> {
    syncLiveDraftFromDom();
    forceChatScrollBottom = true;
    chatPinnedToBottom = true;
    const seq = ++selectSeq;
    const conv = state.conversations.find((c) => c.local_id === convId);
    const alreadyCached = Boolean(state.transcripts[convId]);
    state = clearConvUnread(
      {
        ...state,
        activeConversationId: convId,
        activeProjectId: conv ? conv.project_id : state.activeProjectId,
        loadingTranscriptId: alreadyCached ? null : convId,
        overviewOpen: false,
        convMenuOpen: false,
        selectedTaskId: null,
        selectedTaskLogPreview: null,
        selectedArtifactPreview: null,
        selectedFilePreview: null,
      },
      convId,
    );
    renderFullShell(true);
    maybePrewarmSession(convId);
    if (!alreadyCached || !state.inFlightByConv[convId]) {
      const updated = await ensureTranscriptLoaded(convId, alreadyCached);
      if (disposed || seq !== selectSeq || state.activeConversationId !== convId) {
        return;
      }
      state = { ...state, loadingTranscriptId: null };
      if (!alreadyCached || updated) {
        refreshChatAreaOnly();
      }
    }
    if (state.diffDrawerOpen) {
      await openRightPanel(state.rightPanelTab);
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
    const prevActiveId = state.activeConversationId;
    syncLiveDraftFromDom();
    forceChatScrollBottom = true;
    chatPinnedToBottom = true;
    const created = await client.createNewConversation({
      projectId,
      model: state.settings.default_model,
      effort: state.settings.default_effort,
      mode: state.settings.default_mode,
    });
    const migratedDraft = prevActiveId === null ? state.pendingNewDraft : "";
    const nextDraftByConv =
      migratedDraft !== ""
        ? { ...state.draftByConv, [created.local_id]: migratedDraft }
        : state.draftByConv;
    state = {
      ...state,
      conversations: [created, ...state.conversations],
      activeConversationId: created.local_id,
      activeProjectId: projectId,
      draftByConv: nextDraftByConv,
      pendingNewDraft: prevActiveId === null ? "" : state.pendingNewDraft,
      overviewOpen: false,
      convMenuOpen: false,
      selectedTaskId: null,
      selectedTaskLogPreview: null,
      selectedArtifactPreview: null,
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
    if (convId === state.activeConversationId) {
      forceChatScrollBottom = true;
      chatPinnedToBottom = true;
    }
    const existingTranscript = state.transcripts[convId] || {
      local_id: convId,
      turns: [],
    };
    const nowTs = Date.now();
    const tempTurnId = `pending-${nowTs}`;
    state = {
      ...state,
      conversations: state.conversations.map((c) =>
        c.local_id === convId ? { ...c, updated_at_ms: nowTs } : c,
      ),
      transcripts: {
        ...state.transcripts,
        [convId]: {
          local_id: convId,
          turns: [
            ...existingTranscript.turns,
            {
              turn_id: tempTurnId,
              user_text: promptText,
              created_at_ms: nowTs,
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
      const cliPrompt = normalizeSlashLinksForCli(promptText);
      const realTurnId = await client.sendChatMessage(convId, cliPrompt);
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
        if (convId === state.activeConversationId) {
          root
            .querySelectorAll<HTMLElement>(`[data-turn-id="${tempTurnId}"]`)
            .forEach((el) => el.setAttribute("data-turn-id", realTurnId));
        }
      }
    } catch (err) {
      // Roll back unsent optimistic turn on failure
      lastFailedTurnByConv[convId] = { prompt: promptText, turnId: null };
      const currentTranscript = state.transcripts[convId];
      const nextStarted = { ...state.turnStartedAtByConv };
      delete nextStarted[convId];
      state = {
        ...state,
        inFlightByConv: { ...state.inFlightByConv, [convId]: false },
        turnStartedAtByConv: nextStarted,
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
    const currentDraft = syncLiveDraftFromDom();
    let convId = state.activeConversationId;
    const isBusy = convId ? isConvBusy(convId) : false;

    if (isBusy && currentDraft.trim().length === 0 && convId) {
      stoppedByUser[convId] = true;
      try {
        await client.stopChatGeneration(convId);
      } finally {
        if (!disposed) {
          markConvIdle(convId, false, true);
          syncLiveElapsedTimer();
          renderFullShell(true);
        }
      }
      return;
    }

    const pendingAtts = convId ? state.pendingAttachmentsByConv[convId] || [] : [];
    const trimmedDraft = currentDraft.trim();
    if (!trimmedDraft && pendingAtts.length === 0) {
      return;
    }
    const normalizedBuiltin = normalizeSlashLinksForCli(trimmedDraft);

    if (normalizedBuiltin === "/clear") {
      state = setActiveDraft(state, "");
      popover = { kind: "none" };
      await createConversationForProject(state.activeProjectId);
      renderFullShell(true);
      return;
    }

    if (normalizedBuiltin === "/usage" || normalizedBuiltin === "/quota") {
      state = setActiveDraft(state, "");
      await openUsageView();
      return;
    }

    const attPrefix =
      pendingAtts.length > 0
        ? pendingAtts.map((a) => `@${a.path}`).join("\n") + (trimmedDraft ? "\n\n" : "")
        : "";
    const trimmed = `${attPrefix}${trimmedDraft}`.trim();
    if (!trimmed) {
      return;
    }

    if (state.agyHealth.found && state.agyHealth.authenticated === false) {
      pendingPromptAfterLogin = trimmed;
      authUi.hasQueuedSend = true;
      state = setActiveDraft(state, "");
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
      const orphanedAtts = pendingAtts;
      convId = await createConversationForProject(state.activeProjectId);
      if (orphanedAtts.length > 0) {
        state = {
          ...state,
          pendingAttachmentsByConv: {
            ...state.pendingAttachmentsByConv,
            [convId]: orphanedAtts,
          },
        };
      }
    }

    if (state.pendingAttachmentsByConv[convId]?.length) {
      const { [convId]: _cleared, ...restAtts } = state.pendingAttachmentsByConv;
      state = { ...state, pendingAttachmentsByConv: restAtts };
    }
    const result = submitComposerPrompt(state, convId, trimmed);
    state = setActiveDraft(result.nextState, "");
    popover = { kind: "none" };

    if (result.dispatchNow) {
      await dispatchPromptToBackend(convId, result.dispatchNow);
    } else {
      renderFullShell(true);
    }
  }

  function updateStepStatusBadgeDom(domKey: string, status: string): void {
    const badges = root.querySelectorAll<HTMLElement>(
      `[data-step-status-key="${domKey}"]`,
    );
    const label = status === "active" ? "active" : status;
    badges.forEach((badge) => {
      if (badge.classList.contains("rg-step-state")) {
        badge.classList.toggle("is-active", status === "active");
        badge.classList.toggle("is-error", status === "error");
        badge.innerHTML =
          status === "active"
            ? `<span class="rg-spinner" aria-hidden="true"></span>`
            : status === "error"
              ? ICONS.shield
              : "";
        badge.closest(".rg-step-row")?.classList.toggle("is-error", status === "error");
        return;
      }
      badge.textContent = badge.closest("#diff-drawer-slot") && status === "active" ? "running" : label;
      badge.classList.toggle("is-active", status === "active");
      badge.classList.toggle("is-error", status === "error");
    });
  }

  function handleStreamEvent(ev: FrontendStreamEvent): void {
    if (ev.type === "conversation_updated") {
      state = {
        ...state,
        conversations: state.conversations.map((c) =>
          c.local_id === ev.conversation.local_id ? ev.conversation : c,
        ),
      };
      refreshSidebarOnly();
      if (ev.conversation.local_id === state.activeConversationId) {
        const crumbEl = root.querySelector<HTMLElement>(".rg-breadcrumb-conv");
        if (crumbEl) {
          crumbEl.textContent =
            ev.conversation.title || "Untitled conversation";
        }
      }
      if (state.settingsOpen) {
        refreshSettingsOnly();
      }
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
            user_text: ev.user_text || "(Continued turn)",
            created_at_ms: Date.now(),
            steps: [],
            usage: null,
            denied_actions: [],
          });
        }
      }
      const { [convId]: _droppedStallStart, ...restStallStart } = state.stalledByConv;
      state = clearConvUnread(
        {
          ...state,
          inFlightByConv: { ...state.inFlightByConv, [convId]: true },
          turnStartedAtByConv: {
            ...state.turnStartedAtByConv,
            [convId]: state.turnStartedAtByConv[convId] || Date.now(),
          },
          lastEventAtByConv: {
            ...state.lastEventAtByConv,
            [convId]: Date.now(),
          },
          stalledByConv: restStallStart,
          transcripts: {
            ...state.transcripts,
            [convId]: { local_id: convId, turns },
          },
        },
        convId,
      );
      if (convId === state.activeConversationId) {
        renderFullShell();
      } else {
        refreshSidebarOnly();
      }
      return;
    }

    if (ev.type === "session_bound") {
      state = {
        ...state,
        lastEventAtByConv: {
          ...state.lastEventAtByConv,
          [convId]: Date.now(),
        },
        conversations: state.conversations.map((c) =>
          c.local_id === convId
            ? { ...c, agy_conversation_id: ev.agy_conversation_id }
            : c,
        ),
      };
      return;
    }

    if (ev.type === "background_activity") {
      const hasAny =
        ev.holding || ev.timers.length > 0 || ev.tasks.length > 0;
      let nextBg = state.bgActivityByConv;
      if (!hasAny) {
        const { [convId]: _droppedBg, ...restBg } = state.bgActivityByConv;
        nextBg = restBg;
      } else {
        nextBg = {
          ...state.bgActivityByConv,
          [convId]: {
            timers: ev.timers,
            tasks: ev.tasks,
            holding: ev.holding,
          },
        };
      }
      const { [convId]: _clearedStallBg, ...restStallBg } =
        state.stalledByConv;
      state = {
        ...state,
        bgActivityByConv: nextBg,
        stalledByConv: ev.holding ? restStallBg : state.stalledByConv,
      };
      syncLiveElapsedTimer();
      refreshSidebarOnly();
      if (convId === state.activeConversationId) {
        refreshChatAreaOnly();
        refreshComposerMenusOnly();
      }
      return;
    }

    if (ev.type === "turn_heartbeat") {
      if (!isConvRunning(convId)) {
        return;
      }
      const effectiveStalled =
        ev.is_stalled && !hasActiveToolOrBgWait(convId);
      state = {
        ...state,
        stalledByConv: {
          ...state.stalledByConv,
          [convId]: {
            idleSeconds: ev.idle_seconds,
            isStalled: effectiveStalled,
          },
        },
      };
      refreshSidebarOnly();
      if (convId === state.activeConversationId) {
        refreshChatAreaOnly();
      }
      return;
    }

    if (ev.type === "step_delta") {
      const wasStalled = Boolean(state.stalledByConv[convId]?.isStalled);
      const { [convId]: _clearedStall, ...restStalled } = state.stalledByConv;
      const domKey = stepDomKey(ev.turn_id, ev.step.step_index, ev.step.kind);
      const existingNode =
        convId === state.activeConversationId
          ? root.querySelector<HTMLElement>(`[data-step-key="${domKey}"]`)
          : null;

      let nextStepStarted = state.stepStartedAtByKey;
      let normalizedStep = ev.step;
      if (
        (ev.step.kind === "tool" || ev.step.kind === "permission-denied") &&
        ev.step.status === "active"
      ) {
        if (!nextStepStarted[domKey]) {
          nextStepStarted = { ...nextStepStarted, [domKey]: Date.now() };
        }
      } else if (
        (ev.step.kind === "tool" || ev.step.kind === "permission-denied") &&
        ev.step.status !== "active" &&
        ev.step.duration_seconds == null &&
        nextStepStarted[domKey]
      ) {
        normalizedStep = {
          ...ev.step,
          duration_seconds: Math.max(
            0.1,
            (Date.now() - nextStepStarted[domKey]) / 1000,
          ),
        };
      }

      const normalizedEv =
        normalizedStep === ev.step ? ev : { ...ev, step: normalizedStep };

      state = {
        ...state,
        lastEventAtByConv: {
          ...state.lastEventAtByConv,
          [convId]: Date.now(),
        },
        stepStartedAtByKey: nextStepStarted,
        stalledByConv: restStalled,
        transcripts: {
          ...state.transcripts,
          [convId]: applyStreamEventToTranscript(current, normalizedEv),
        },
      };

      if (wasStalled) {
        refreshSidebarOnly();
      }

      if (convId !== state.activeConversationId) {
        return;
      }

      if (wasStalled) {
        const bar = root.querySelector<HTMLElement>("#live-turn-progress-bar");
        bar?.classList.remove("is-stalled");
        bar?.querySelector(".rg-stall-stop-btn")?.remove();
      }

      if (
        normalizedStep.tool_name === "update_steps" ||
        normalizedStep.tool_name === "update_focus"
      ) {
        refreshTurnInChatDom(convId, ev.turn_id);
        return;
      }

      if (existingNode && normalizedStep.kind === "agent-response") {
        const targetText = normalizedStep.text;
        batcher.enqueue(domKey, targetText, (latestText) => {
          const scroller = root.querySelector<HTMLElement>(
            "#chat-scroll-container",
          );
          const shouldFollow = syncChatPinFromScroller(scroller);
          const liveNode = root.querySelector<HTMLElement>(
            `[data-step-key="${domKey}"]`,
          );
          if (liveNode) {
            liveNode.innerHTML = renderSafeMarkdown(latestText);
          }
          if (shouldFollow && scroller) {
            pinScrollerToBottom(scroller, false);
          }
        });
      } else if (existingNode && normalizedStep.kind === "thinking") {
        updateStepStatusBadgeDom(domKey, normalizedStep.status);
        const labelEl = root.querySelector<HTMLElement>(
          `[data-step-label-key="${domKey}"]`,
        );
        if (labelEl) {
          labelEl.textContent = formatThinkingRowLabel(normalizedStep);
        }
        const targetText = normalizedStep.text;
        batcher.enqueue(domKey, targetText, (latestText) => {
          const scroller = root.querySelector<HTMLElement>(
            "#chat-scroll-container",
          );
          const shouldFollow = syncChatPinFromScroller(scroller);
          const liveNode = root.querySelector<HTMLElement>(
            `[data-step-key="${domKey}"]`,
          );
          if (liveNode) {
            liveNode.textContent = latestText;
          }
          if (shouldFollow && scroller) {
            pinScrollerToBottom(scroller, false);
          }
        });
      } else if (
        existingNode &&
        (normalizedStep.kind === "tool" ||
          normalizedStep.kind === "permission-denied")
      ) {
        updateStepStatusBadgeDom(domKey, normalizedStep.status);
        const labelEl = root.querySelector<HTMLElement>(
          `[data-step-label-key="${domKey}"]`,
        );
        if (labelEl) {
          labelEl.innerHTML = formatToolRowLabelHtml(normalizedStep);
          const summaryEl = labelEl.closest("summary");
          if (summaryEl) {
            summaryEl.setAttribute(
              "title",
              formatToolActivity(normalizedStep).fullTitle,
            );
          }
        }
        const elapsedEl = root.querySelector<HTMLElement>(
          `[data-step-elapsed-key="${domKey}"]`,
        );
        if (elapsedEl) {
          if (normalizedStep.status === "active") {
            elapsedEl.classList.add("is-live");
            if (nextStepStarted[domKey]) {
              elapsedEl.setAttribute(
                "data-step-started-at",
                String(nextStepStarted[domKey]),
              );
            }
          } else {
            elapsedEl.classList.remove("is-live");
            elapsedEl.removeAttribute("data-step-started-at");
            if (normalizedStep.duration_seconds != null) {
              elapsedEl.textContent =
                normalizedStep.duration_seconds >= 1
                  ? formatElapsedDuration(
                      Math.round(normalizedStep.duration_seconds * 1000),
                    )
                  : `${normalizedStep.duration_seconds.toFixed(1)}s`;
            }
          }
        }
        const targetHtml = renderToolStepBodyHtml(normalizedStep);
        const hasOut = Boolean(
          (normalizedStep.tool_output &&
            normalizedStep.tool_output.trim().length > 0) ||
            normalizedStep.error_message,
        );
        const liveOutputText = hasOut
          ? [
              normalizedStep.tool_output || "",
              normalizedStep.error_message
                ? `Error: ${normalizedStep.error_message}`
                : "",
            ]
              .filter(Boolean)
              .join("\n\n")
          : normalizedStep.status === "active"
            ? "Running — waiting for output..."
            : "Empty log (no output)";
        batcher.enqueue(domKey, targetHtml, (latestHtml) => {
          const scroller = root.querySelector<HTMLElement>(
            "#chat-scroll-container",
          );
          const shouldFollow = syncChatPinFromScroller(scroller);
          const liveNode = root.querySelector<HTMLElement>(
            `[data-step-key="${domKey}"]`,
          );
          if (liveNode) {
            liveNode.innerHTML = latestHtml;
          }
          if (shouldFollow && scroller) {
            pinScrollerToBottom(scroller, false);
          }
          const rightTerm = root.querySelector<HTMLElement>(
            `#right-panel-task-output[data-active-task-step-key="${domKey}"]`,
          );
          if (rightTerm) {
            rightTerm.classList.toggle("is-empty", !hasOut);
            rightTerm.textContent = liveOutputText;
          }
        });
        if (state.overviewOpen && !state.diffDrawerOpen) {
          refreshOverviewOnly();
        }
      } else {
        refreshTurnInChatDom(convId, ev.turn_id);
        if (
          state.diffDrawerOpen &&
          state.rightPanelTab === "tasks" &&
          (normalizedStep.kind === "tool" ||
            normalizedStep.kind === "permission-denied")
        ) {
          refreshRightPanelOnly();
        }
      }
      if (existingNode) {
        const liveLabel = root.querySelector<HTMLElement>(
          `#live-turn-progress-label`,
        );
        const activeTurn = state.transcripts[convId]?.turns.find(
          (t) => t.turn_id === ev.turn_id,
        );
        if (liveLabel && activeTurn) {
          liveLabel.textContent = describeLiveTurnProgress(activeTurn);
        }
      }
      return;
    }

    if (ev.type === "turn_finished") {
      batcher.flushNow();
      const updatedTranscript = applyStreamEventToTranscript(current, ev);
      const hasFinishedTurn = updatedTranscript.turns.some(
        (t) => t.turn_id === ev.turn_id,
      );
      const latestTurnId =
        updatedTranscript.turns[updatedTranscript.turns.length - 1]?.turn_id;

      // Turn was undone while in flight; clear stale inFlight state quietly
      if (!hasFinishedTurn) {
        delete stoppedByUser[convId];
        if (!latestTurnId && state.inFlightByConv[convId]) {
          markConvIdle(convId);
          syncLiveElapsedTimer();
          refreshSidebarOnly();
          if (convId === state.activeConversationId) {
            refreshChatAreaOnly();
          }
        }
        return;
      }

      const finishedAtMs = Date.now();
      const startedAt = state.turnStartedAtByConv[convId];
      if (startedAt && turnDurationMsByTurn[ev.turn_id] == null) {
        turnDurationMsByTurn[ev.turn_id] = Math.max(0, finishedAtMs - startedAt);
      }
      state = {
        ...state,
        conversations: state.conversations.map((c) =>
          c.local_id === convId ? { ...c, updated_at_ms: finishedAtMs } : c,
        ),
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

      if (ev.status === "ERROR") {
        const failedTurn =
          updatedTranscript.turns.find((t) => t.turn_id === ev.turn_id) ||
          updatedTranscript.turns[updatedTranscript.turns.length - 1];
        lastFailedTurnByConv[convId] = {
          prompt: failedTurn?.user_text || "",
          turnId: failedTurn?.turn_id || ev.turn_id,
        };
      } else if (ev.status === "SUCCESS") {
        delete lastFailedTurnByConv[convId];
      }

      const wasUserStopped = Boolean(stoppedByUser[convId]);
      stoppedByUser[convId] = false;

      if (ev.status === "SUCCESS" && !wasUserStopped) {
        const dq = onTurnFinishedDequeue(state, convId);
        state = dq.nextState;
        if (!dq.dispatchNext) {
          state = markConvUnreadOnFinish(
            state,
            convId,
            convId === state.activeConversationId,
          );
        }
        if (convId === state.activeConversationId) {
          refreshChatAreaOnly();
          refreshComposerMenusOnly();
        } else {
          syncLiveElapsedTimer();
        }
        refreshSidebarOnly();
        void refreshUsageInBackground();
        triggerAgentNotification(
          state.settings,
          "RustGravity",
          ev.denied_actions.length > 0
            ? `Action requires approval (${ev.denied_actions.join(", ")})`
            : "Agent turn completed",
        );
        if (state.overviewOpen || state.diffDrawerOpen) {
          void loadConversationOverview(convId);
        }
        if (state.diffDrawerOpen && state.rightPanelTab === "review" && convId === state.activeConversationId) {
          void loadGitDiff().then(() => refreshRightPanelOnly());
        } else if (state.diffDrawerOpen && state.rightPanelTab === "tasks" && convId === state.activeConversationId) {
          refreshRightPanelOnly();
        }
        if (dq.dispatchNext) {
          void dispatchPromptToBackend(convId, dq.dispatchNext);
        }
      } else {
        markConvIdle(convId);
        if (!wasUserStopped && ev.status !== "INTERRUPTED") {
          state = markConvUnreadOnFinish(
            state,
            convId,
            convId === state.activeConversationId,
          );
        }
        if (convId === state.activeConversationId) {
          refreshChatAreaOnly();
          refreshComposerMenusOnly();
        } else {
          syncLiveElapsedTimer();
        }
        refreshSidebarOnly();
        if (ev.status === "ERROR") {
          triggerAgentNotification(
            state.settings,
            "RustGravity",
            ev.error || "Agent turn failed",
          );
        }
        if (state.diffDrawerOpen && state.rightPanelTab === "tasks" && convId === state.activeConversationId) {
          refreshRightPanelOnly();
        }
      }
    }
  }

  // Fast non-blocking bootstrap: render shell immediately, then load transcript & warm agy in background
  const boot = await client.getBootstrapState();
  const firstConv = boot.conversations[0] || null;
  state = {
    ...state,
    settings: { ...state.settings, ...boot.settings },
    rightDrawerWidth:
      boot.settings.right_drawer_width || state.rightDrawerWidth,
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
  applyAppearanceToDom(state.settings);
  reconcileExternalRunningState([], boot.conversations);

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
      maybePrewarmSession(firstConv.local_id);
    })();
  }

  // Asynchronous post-render local Antigravity sync, CLI health, models, & quota snapshot refresh
  void (async () => {
    try {
      if (client.syncAntigravityState) {
        const synced = await client.syncAntigravityState();
        if (!disposed) {
          const prevConvs = state.conversations;
          state = {
            ...state,
            projects: synced.projects,
            conversations: synced.conversations,
          };
          reconcileExternalRunningState(prevConvs, synced.conversations);
          syncLiveElapsedTimer();
          refreshSidebarOnly();
          if (
            state.activeConversationId &&
            !state.inFlightByConv[state.activeConversationId]
          ) {
            const cid = state.activeConversationId;
            const changed = await ensureTranscriptLoaded(cid, true);
            if (!disposed && state.activeConversationId === cid && changed) {
              refreshChatAreaOnly();
            }
          }
        }
      }
      if (client.probeAgyHealth) {
        const health = await client.probeAgyHealth();
        if (!disposed) {
          state = { ...state, agyHealth: health };
          refreshChatAreaOnly();
          if (state.settingsOpen) {
            refreshSettingsOnly();
          }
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
      if (state.agyHealth.found) {
        try {
          const remoteSt = await client.remoteControl("status");
          if (!disposed) {
            state = { ...state, remoteStatus: remoteSt };
            const badgeDot = root.querySelector<HTMLElement>(".rg-remote-badge .rg-remote-dot");
            const badgeLabel = root.querySelector<HTMLElement>(".rg-remote-badge span:last-child");
            const on = remoteSt.running || state.settings.remote_control_on_session;
            badgeDot?.classList.toggle("is-on", on);
            if (badgeLabel) badgeLabel.textContent = `Remote ${on ? "ON" : "OFF"}`;
            if (state.settingsOpen) refreshSettingsOnly();
          }
        } catch {
          // ignore if daemon status unavailable
        }
      }
      void refreshUsageInBackground();
      void loadCustomizations(false);
    } catch {
      // Offline / missing CLI already handled by bootstrap health card
    }
  })();

  async function executeUndoTurn(
    cid: string,
    tid: string,
    utext: string,
  ): Promise<void> {
    bumpConvEpoch(cid);
    syncLiveDraftFromDom();
    if (state.inFlightByConv[cid]) {
      stoppedByUser[cid] = true;
    }
    try {
      let nextTranscript = state.transcripts[cid] || {
        local_id: cid,
        turns: [],
      };
      let restored = utext;
      if (client.undoConversationTurn) {
        const res = await client.undoConversationTurn(cid, tid, utext);
        if (disposed) return;
        nextTranscript = res.transcript;
        restored = res.restored_prompt;
      } else {
        const cutIdx = nextTranscript.turns.findIndex(
          (t) => t.turn_id === tid,
        );
        if (cutIdx >= 0) {
          restored = nextTranscript.turns[cutIdx].user_text;
          nextTranscript = {
            ...nextTranscript,
            turns: nextTranscript.turns.slice(0, cutIdx),
          };
        }
      }
      const stillActive = state.activeConversationId === cid;
      const currentDraft = stillActive
        ? syncLiveDraftFromDom()
        : (state.draftByConv[cid] ?? "");
      const { [cid]: _droppedStartedAt, ...restTurnStartedAt } =
        state.turnStartedAtByConv;
      const undone = restorePromptOnUndo(
        {
          ...state,
          inFlightByConv: { ...state.inFlightByConv, [cid]: false },
          turnStartedAtByConv: restTurnStartedAt,
          lastErrorByConv: { ...state.lastErrorByConv, [cid]: null },
          transcripts: { ...state.transcripts, [cid]: nextTranscript },
        },
        cid,
        restored,
        currentDraft,
      );
      state = undone.nextState;
      syncLiveElapsedTimer();
      renderFullShell(stillActive);
      if (stillActive) {
        placeComposerCaretAtEnd(undone.nextDraft.length);
      }
    } catch (err) {
      if (disposed) return;
      syncLiveDraftFromDom();
      state = {
        ...state,
        lastErrorByConv: {
          ...state.lastErrorByConv,
          [cid]: err instanceof Error ? err.message : String(err),
        },
      };
      renderFullShell();
    }
  }

  // Delegated Event Listeners
  const onClick = async (e: MouseEvent) => {
    const rawTarget = e.target as HTMLElement | null;
    if (!rawTarget) return;

    // 1. Intercept ALL anchor clicks anywhere in the WebView so untrusted links never navigate the window
    const anchor = rawTarget.closest<HTMLAnchorElement>("a[href]");
    if (anchor) {
      e.preventDefault();
      const href = anchor.getAttribute("href") || "";
      if (/^file:\/\//i.test(href)) {
        await openLocalFileInViewer(href, state.settingsOpen);
      } else if (/^https?:\/\//i.test(href)) {
        try {
          if (state.settings.link_open_mode === "copy-only" && navigator.clipboard) {
            await navigator.clipboard.writeText(href);
          } else if (
            (state.settings.link_open_mode || "side-panel") === "side-panel" &&
            typeof client.openWebPreview === "function"
          ) {
            await openUrlInWebTab(
              href,
              state.settingsOpen ||
                anchor.getAttribute("data-close-settings") === "true",
            );
          } else {
            await client.openExternalUrl(href);
          }
        } catch {
          // ignore
        }
      } else if (
        href &&
        !href.startsWith("#") &&
        !/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(href)
      ) {
        const viewerBase = anchor
          .closest<HTMLElement>("[data-viewer-base-path]")
          ?.getAttribute("data-viewer-base-path");
        const activeConv = state.conversations.find(
          (c) => c.local_id === state.activeConversationId,
        );
        const effProjId = activeConv ? activeConv.project_id : state.activeProjectId;
        const projPath = state.projects.find((p) => p.id === effProjId)?.path || null;
        const targetPath = viewerBase
          ? resolveRelativePath(viewerBase, href, projPath)
          : href;
        if (!targetPath) return;
        await openLocalFileInViewer(targetPath, state.settingsOpen);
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
        const cur = syncLiveDraftFromDom();
        state = setActiveDraft(
          state,
          `${cur ? `${cur}\n` : ""}\`\`\`\n${code}\n\`\`\`\n`,
        );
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
      if (
        rawTarget.closest(".rg-composer-box") &&
        !rawTarget.closest(
          "button, a, select, input, textarea, .rg-popover, .rg-model-menu, .rg-mode-menu, .rg-context-menu, .rg-draft-stash-bar",
        )
      ) {
        const inp = root.querySelector<HTMLTextAreaElement>("#composer-input");
        if (inp) {
          inp.focus();
          const len = inp.value.length;
          if (typeof inp.setSelectionRange === "function") {
            inp.setSelectionRange(len, len);
          }
        }
      }
      return;
    }

    const tabAttr = target.getAttribute(
      "data-settings-tab",
    ) as SettingsTab | null;
    if (tabAttr) {
      state = { ...state, settingsTab: tabAttr, remoteQrModalOpen: false };
      refreshSettingsOnly(true);
      if (tabAttr === "models") {
        if (!state.usageSnapshot) {
          void refreshUsageInBackground();
        }
        if (!state.tokenAnalytics) {
          void loadTokenAnalyticsData();
        }
      } else if (tabAttr === "conversations" && !state.customizations) {
        void loadCustomizations(false);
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
          state = { ...state, settingsOpen: true, convMenuOpen: false };
          refreshConvMoreMenuOnly();
          refreshSettingsOnly();
          if (state.settingsTab === "models" && !state.tokenAnalytics) {
            void loadTokenAnalyticsData();
          } else if (state.settingsTab === "conversations" && !state.customizations) {
            void loadCustomizations(false);
          }
          break;
        }
        case "open-project-settings": {
          const pid = target.getAttribute("data-project-id");
          state = {
            ...state,
            settingsOpen: true,
            settingsTab: "project-detail",
            selectedSettingsProjectId: pid,
          };
          refreshSettingsOnly();
          break;
        }
        case "settings-project-new-conv": {
          const pid = target.getAttribute("data-project-id");
          state = { ...state, settingsOpen: false };
          await createConversationForProject(pid);
          renderFullShell(true);
          break;
        }
        case "open-plugins-settings": {
          state = {
            ...state,
            settingsOpen: true,
            settingsTab: "conversations",
            convMenuOpen: false,
          };
          refreshConvMoreMenuOnly();
          refreshSettingsOnly();
          void loadCustomizations(false);
          break;
        }
        case "give-feedback": {
          await client.openExternalUrl(
            "https://github.com/muktiaji13/rustgravity/issues",
          );
          break;
        }
        case "close-settings":
        case "backdrop-close": {
          state = { ...state, settingsOpen: false, remoteQrModalOpen: false };
          refreshSettingsOnly();
          break;
        }
        case "open-remote-qr-modal": {
          settingsAux.remoteUrlCopied = false;
          state = { ...state, remoteQrModalOpen: true };
          refreshSettingsOnly();
          break;
        }
        case "close-remote-qr-modal": {
          if (
            target.classList.contains("rg-qr-modal-backdrop") &&
            e.target !== target
          ) {
            break;
          }
          state = { ...state, remoteQrModalOpen: false };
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
          const latestProjConv = state.conversations
            .filter((c) => c.project_id === pid)
            .sort((a, b) => b.updated_at_ms - a.updated_at_ms)[0];
          state = { ...state, activeProjectId: pid };
          if (latestProjConv) {
            await selectConversation(latestProjConv.local_id);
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
            bumpConvEpoch(cid);
            deleteConvLocalRefs(cid);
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
            state = cleanupConvUiState(
              {
                ...state,
                conversations: remaining,
                activeConversationId: nextActiveConv?.local_id || null,
                activeProjectId: nextActiveConv
                  ? nextActiveConv.project_id
                  : state.activeProjectId,
              },
              cid,
            );
            syncLiveElapsedTimer();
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
        case "edit-queued": {
          const idx = Number(target.getAttribute("data-queue-idx") || "-1");
          const cid = state.activeConversationId;
          if (idx >= 0 && cid) {
            const currentDraft = syncLiveDraftFromDom();
            const edited = editQueuedPrompt(state, cid, idx, currentDraft);
            state = edited.nextState;
            popover = { kind: "none" };
            renderFullShell(true);
            if (edited.nextDraft !== null) {
              placeComposerCaretAtEnd(edited.nextDraft.length);
            }
          }
          break;
        }
        case "remove-queued": {
          const idx = Number(target.getAttribute("data-queue-idx") || "-1");
          if (idx >= 0 && state.activeConversationId) {
            syncLiveDraftFromDom();
            state = removeQueuedPrompt(state, state.activeConversationId, idx);
            renderFullShell(true);
          }
          break;
        }
        case "restore-stashed-draft": {
          const cid = state.activeConversationId;
          if (cid) {
            const currentDraft = syncLiveDraftFromDom();
            const res = restoreStashedDraft(state, cid, currentDraft);
            state = res.nextState;
            popover = { kind: "none" };
            renderFullShell(true);
            placeComposerCaretAtEnd(res.nextDraft.length);
          }
          break;
        }
        case "dismiss-stashed-draft": {
          const cid = state.activeConversationId;
          if (cid) {
            syncLiveDraftFromDom();
            state = discardStashedDraft(state, cid);
            renderFullShell(true);
          }
          break;
        }
        case "toggle-context-menu": {
          e.stopPropagation();
          contextMenuOpen = !contextMenuOpen;
          if (contextMenuOpen) {
            modeMenuOpen = false;
            modelMenu.open = false;
            modelMenu.activeSubmenu = null;
          }
          refreshComposerMenusOnly();
          break;
        }
        case "context-add-files":
        case "attach-file": {
          e.stopPropagation();
          contextMenuOpen = false;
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
            const cur = syncLiveDraftFromDom();
            state = setActiveDraft(
              state,
              `${cur}${cur.endsWith(" ") || !cur ? "" : " "}@${filePath} `,
            );
          }
          renderFullShell(true);
          break;
        }
        case "context-add-folder": {
          e.stopPropagation();
          contextMenuOpen = false;
          const folderPath = await client.pickProjectFolderDialog();
          if (folderPath) {
            const activeConv = state.conversations.find(
              (c) => c.local_id === state.activeConversationId,
            );
            if (activeConv && client.updateConversationExtra) {
              const nextDirs = [...(activeConv.additional_dirs || []), folderPath.trim()];
              const updated = await client.updateConversationExtra(
                activeConv.local_id,
                nextDirs,
                activeConv.agent ?? null,
              );
              if (!disposed) {
                state = {
                  ...state,
                  conversations: state.conversations.map((c) =>
                    c.local_id === updated.local_id ? updated : c,
                  ),
                };
              }
            } else {
              const cur = syncLiveDraftFromDom();
              state = setActiveDraft(
                state,
                `${cur}${cur.endsWith(" ") || !cur ? "" : " "}@${folderPath} `,
              );
            }
          }
          renderFullShell(true);
          break;
        }
        case "context-add-image": {
          e.stopPropagation();
          contextMenuOpen = false;
          refreshComposerMenusOnly();
          const imgInput = root.querySelector<HTMLInputElement>(
            "#composer-image-file-input",
          );
          if (imgInput) {
            imgInput.value = "";
            imgInput.click();
          }
          break;
        }
        case "remove-composer-attachment": {
          const cid = state.activeConversationId;
          const idx = Number(target.getAttribute("data-att-idx") || "-1");
          if (cid && idx >= 0) {
            const cur = state.pendingAttachmentsByConv[cid] || [];
            const next = cur.filter((_, i) => i !== idx);
            state = {
              ...state,
              pendingAttachmentsByConv: {
                ...state.pendingAttachmentsByConv,
                [cid]: next,
              },
            };
            refreshComposerMenusOnly();
          }
          break;
        }
        case "remove-conv-extra-dir": {
          const dirPath = target.getAttribute("data-dir-path");
          const activeConv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          if (activeConv && dirPath && client.updateConversationExtra) {
            const nextDirs = (activeConv.additional_dirs || []).filter((d) => d !== dirPath);
            const updated = await client.updateConversationExtra(
              activeConv.local_id,
              nextDirs,
              activeConv.agent ?? null,
            );
            if (!disposed) {
              state = {
                ...state,
                conversations: state.conversations.map((c) =>
                  c.local_id === updated.local_id ? updated : c,
                ),
              };
              refreshComposerMenusOnly();
            }
          }
          break;
        }
        case "pick-conv-agent": {
          e.stopPropagation();
          contextMenuOpen = false;
          const agentName = target.getAttribute("data-agent-name")?.trim() || null;
          const activeConv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          if (activeConv && client.updateConversationExtra) {
            const updated = await client.updateConversationExtra(
              activeConv.local_id,
              activeConv.additional_dirs || [],
              agentName,
            );
            if (!disposed) {
              state = {
                ...state,
                conversations: state.conversations.map((c) =>
                  c.local_id === updated.local_id ? updated : c,
                ),
              };
            }
          }
          refreshComposerMenusOnly();
          break;
        }
        case "context-add-mentions": {
          e.stopPropagation();
          contextMenuOpen = false;
          let cur = syncLiveDraftFromDom();
          const needsSpace =
            cur.length > 0 && !/\s$/.test(cur) && !cur.endsWith("@");
          if (!cur.endsWith("@")) {
            cur = `${cur}${needsSpace ? " " : ""}@`;
            state = setActiveDraft(state, cur);
          }
          const activeConv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          const projId = activeConv ? activeConv.project_id : state.activeProjectId;
          if (projId) {
            try {
              const files = await client.listProjectFiles(projId, "", 15);
              const atIndex = cur.lastIndexOf("@");
              popover = {
                kind: "files",
                atIndex,
                queryEnd: cur.length,
                selectedIndex: 0,
                files,
              };
            } catch {
              popover = { kind: "none" };
            }
          }
          renderFullShell(true);
          break;
        }
        case "context-add-actions": {
          e.stopPropagation();
          contextMenuOpen = false;
          const cur = syncLiveDraftFromDom();
          const curTa =
            root.querySelector<HTMLTextAreaElement>("#composer-input");
          const curPos = curTa ? getComposerCursorPos(curTa, cur) : cur.length;
          const existing = extractActiveTrigger(cur, curPos);
          let slashIndex: number;
          let queryEnd: number;
          let query = "";
          if (existing && existing.kind === "slash") {
            slashIndex = existing.startIndex;
            queryEnd = existing.endIndex;
            query = existing.query;
          } else {
            const spacer = cur.length > 0 && !/\s$/.test(cur) ? " " : "";
            const nextDraft = `${cur}${spacer}/`;
            slashIndex = cur.length + spacer.length;
            queryEnd = nextDraft.length;
            state = setActiveDraft(state, nextDraft);
          }
          if (!state.customizations) {
            void loadCustomizations(false);
          }
          const items = buildSlashAutocompleteItems(query, state.customizations);
          popover = {
            kind: "slash",
            slashIndex,
            queryEnd,
            query,
            selectedIndex: 0,
            navigated: false,
            visibleCount: Math.min(SLASH_POPOVER_PAGE_SIZE, items.length),
            items,
          };
          renderFullShell(true);
          break;
        }
        case "toggle-mode-menu": {
          e.stopPropagation();
          modeMenuOpen = !modeMenuOpen;
          if (modeMenuOpen) {
            contextMenuOpen = false;
            modelMenu.open = false;
            modelMenu.activeSubmenu = null;
          }
          refreshComposerMenusOnly();
          break;
        }
        case "pick-composer-mode": {
          e.stopPropagation();
          const chosenMode = target.getAttribute("data-mode-value") as
            | ExecutionMode
            | null;
          if (!chosenMode) break;
          modeMenuOpen = false;
          const activeConv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          const chosenModel = activeConv?.model || state.settings.default_model;
          const chosenEffort =
            activeConv?.effort || state.settings.default_effort;
          await applyComposerConfig(chosenModel, chosenEffort, chosenMode);
          refreshComposerMenusOnly();
          break;
        }
        case "popover-load-more": {
          e.stopPropagation();
          if (popover.kind === "slash") {
            popover = {
              ...popover,
              visibleCount: Math.min(
                popover.items.length,
                popover.visibleCount + SLASH_POPOVER_PAGE_SIZE,
              ),
            };
            refreshPopoverSlot(false);
            root.querySelector<HTMLTextAreaElement>("#composer-input")?.focus();
          }
          break;
        }
        case "pick-slash": {
          const cmd = target.getAttribute("data-slash-cmd") || "";
          if (popover.kind === "slash") {
            applyPopoverSelection(cmd, popover.slashIndex, popover.queryEnd);
          } else {
            applyPopoverSelection(cmd, 0, syncLiveDraftFromDom().length);
          }
          break;
        }
        case "pick-file-mention": {
          const rel = target.getAttribute("data-file-mention") || "";
          if (popover.kind === "files") {
            applyPopoverSelection(
              `@${rel}`,
              popover.atIndex,
              popover.queryEnd,
            );
          } else {
            popover = { kind: "none" };
            renderFullShell(true);
          }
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
            const currentEffort =
              activeConv?.effort || state.settings.default_effort;
            modelMenu.activeSubmenu = resolveInitialModelSubmenu(
              state.models,
              currentModel,
              currentEffort,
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
        case "load-older-turns": {
          await loadOlderTurnsForActiveConv();
          break;
        }
        case "scroll-chat-bottom": {
          const scroller = root.querySelector<HTMLElement>("#chat-scroll-container");
          if (scroller) {
            pinScrollerToBottom(scroller, true);
          }
          break;
        }
        case "copy-turn": {
          const txt = target.getAttribute("data-turn-text") || "";
          if (txt && navigator.clipboard) {
            await navigator.clipboard.writeText(txt);
            if (!disposed) {
              const prevTimer = copyResetTimerByBtn.get(target);
              if (prevTimer) {
                clearTimeout(prevTimer);
              }
              target.classList.add("is-copied");
              const label = target.querySelector("span");
              if (label) {
                label.textContent = "Copied";
              }
              const timerId = setTimeout(() => {
                copyResetTimerByBtn.delete(target);
                if (target.isConnected) {
                  target.classList.remove("is-copied");
                  const liveLabel = target.querySelector("span");
                  if (liveLabel) {
                    liveLabel.textContent = "Copy";
                  }
                }
              }, 1400);
              copyResetTimerByBtn.set(target, timerId);
            }
          }
          break;
        }
        case "dismiss-conv-error": {
          const cid = state.activeConversationId;
          if (cid) {
            state = {
              ...state,
              lastErrorByConv: {
                ...state.lastErrorByConv,
                [cid]: null,
              },
            };
            refreshComposerMenusOnly();
          }
          break;
        }
        case "copy-error-log": {
          const cid = state.activeConversationId;
          const logText =
            root.querySelector<HTMLElement>("#composer-error-log-text")
              ?.textContent ||
            (cid ? state.lastErrorByConv[cid] : "") ||
            "";
          if (logText && navigator.clipboard) {
            await navigator.clipboard.writeText(logText);
          }
          break;
        }
        case "retry-failed-turn": {
          const cid = state.activeConversationId;
          if (!cid || state.inFlightByConv[cid]) {
            break;
          }
          const failedInfo = lastFailedTurnByConv[cid];
          const curTr = state.transcripts[cid] || { local_id: cid, turns: [] };
          const lastTurn = curTr.turns[curTr.turns.length - 1];
          const targetTurn =
            (failedInfo?.turnId &&
              curTr.turns.find((t) => t.turn_id === failedInfo.turnId)) ||
            (lastTurn &&
            lastTurn.steps.some(
              (s) => s.status === "error" && s.kind !== "permission-denied",
            )
              ? lastTurn
              : null);
          const promptToRetry = (
            failedInfo?.prompt ||
            targetTurn?.user_text ||
            lastTurn?.user_text ||
            ""
          ).trim();
          if (!promptToRetry) {
            state = {
              ...state,
              lastErrorByConv: { ...state.lastErrorByConv, [cid]: null },
            };
            refreshComposerMenusOnly();
            break;
          }

          let nextTranscript = curTr;
          if (targetTurn) {
            if (client.undoConversationTurn) {
              try {
                const undone = await client.undoConversationTurn(
                  cid,
                  targetTurn.turn_id,
                  targetTurn.user_text,
                );
                if (disposed) return;
                nextTranscript = undone.transcript;
              } catch {
                nextTranscript = {
                  ...curTr,
                  turns: curTr.turns.filter(
                    (t) => t.turn_id !== targetTurn.turn_id,
                  ),
                };
              }
            } else {
              nextTranscript = {
                ...curTr,
                turns: curTr.turns.filter(
                  (t) => t.turn_id !== targetTurn.turn_id,
                ),
              };
            }
          }

          delete lastFailedTurnByConv[cid];
          state = {
            ...state,
            transcripts: {
              ...state.transcripts,
              [cid]: nextTranscript,
            },
            lastErrorByConv: {
              ...state.lastErrorByConv,
              [cid]: null,
            },
          };
          const sub = submitComposerPrompt(state, cid, promptToRetry);
          state = sub.nextState;
          if (sub.dispatchNow) {
            await dispatchPromptToBackend(cid, sub.dispatchNow);
          } else {
            renderFullShell(true);
          }
          break;
        }
        case "undo-turn": {
          const cid =
            target.getAttribute("data-conv-id") || state.activeConversationId;
          const tid = target.getAttribute("data-turn-id") || "";
          const utext = target.getAttribute("data-user-text") || "";
          if (!cid || !tid) {
            break;
          }
          const turns = state.transcripts[cid]?.turns ?? [];
          const idx = turns.findIndex((t) => t.turn_id === tid);
          const followingTurnsCount =
            idx >= 0 ? Math.max(0, turns.length - 1 - idx) : 0;
          state = {
            ...state,
            pendingUndoConfirm: {
              convId: cid,
              turnId: tid,
              userText: utext,
              followingTurnsCount,
            },
          };
          refreshUndoConfirmOnly();
          break;
        }
        case "cancel-undo-turn": {
          if (
            target.classList.contains("rg-modal-backdrop") &&
            e.target !== target
          ) {
            break;
          }
          if (state.pendingUndoConfirm) {
            state = { ...state, pendingUndoConfirm: null };
            refreshUndoConfirmOnly();
          }
          break;
        }
        case "confirm-undo-turn": {
          const pending = state.pendingUndoConfirm;
          state = { ...state, pendingUndoConfirm: null };
          refreshUndoConfirmOnly();
          if (pending) {
            await executeUndoTurn(
              pending.convId,
              pending.turnId,
              pending.userText,
            );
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
            stoppedByUser[cid] = false;
            state = {
              ...state,
              inFlightByConv: { ...state.inFlightByConv, [cid]: true },
              turnStartedAtByConv: {
                ...state.turnStartedAtByConv,
                [cid]: Date.now(),
              },
              lastErrorByConv: { ...state.lastErrorByConv, [cid]: null },
            };
            renderFullShell();
            try {
              await client.retryTurnWithMode(cid, mode);
            } catch (err) {
              markConvIdle(cid);
              state = {
                ...state,
                lastErrorByConv: {
                  ...state.lastErrorByConv,
                  [cid]: err instanceof Error ? err.message : String(err),
                },
              };
              syncLiveElapsedTimer();
              renderFullShell();
            }
          }
          break;
        }
        case "toggle-conv-menu": {
          e.stopPropagation();
          state = { ...state, convMenuOpen: !state.convMenuOpen };
          refreshConvMoreMenuOnly();
          break;
        }
        case "toggle-overview-panel": {
          e.stopPropagation();
          if (state.diffDrawerOpen) {
            state = {
              ...state,
              diffDrawerOpen: false,
              overviewOpen: true,
              convMenuOpen: false,
            };
          } else {
            state = {
              ...state,
              overviewOpen: !state.overviewOpen,
              convMenuOpen: false,
            };
          }
          refreshConvMoreMenuOnly();
          refreshRightPanelOnly();
          refreshOverviewOnly();
          if (state.overviewOpen) {
            void loadConversationOverview(state.activeConversationId);
            void loadGitDiff().then(() => {
              if (!disposed && state.overviewOpen && !state.diffDrawerOpen) {
                refreshOverviewOnly();
              }
            });
          }
          break;
        }
        case "close-overview-panel": {
          state = { ...state, overviewOpen: false };
          refreshOverviewOnly();
          break;
        }
        case "open-right-tab":
        case "switch-right-tab": {
          const tab = (target.getAttribute("data-right-tab") ||
            "review") as RightPanelTab;
          await openRightPanel(tab);
          break;
        }
        case "inspect-step-task": {
          e.preventDefault();
          e.stopPropagation();
          const taskId = target.getAttribute("data-task-id");
          if (taskId) {
            state = {
              ...state,
              selectedTaskId: taskId,
              selectedTaskLogPreview: null,
            };
            await openRightPanel("tasks");
          }
          break;
        }
        case "inspect-task":
        case "select-task-item": {
          const taskId = target.getAttribute("data-task-id");
          if (taskId) {
            state = {
              ...state,
              selectedTaskId: taskId,
              selectedTaskLogPreview: null,
            };
            await openRightPanel("tasks");
            if (
              taskId.startsWith("brain:") &&
              state.activeConversationId &&
              client.readConversationBrainItem
            ) {
              const fname = taskId.slice("brain:".length);
              try {
                const preview = await client.readConversationBrainItem(
                  state.activeConversationId,
                  "task",
                  fname,
                );
                if (!disposed) {
                  state = { ...state, selectedTaskLogPreview: preview };
                  refreshRightPanelOnly();
                }
              } catch {
                // ignore
              }
            }
          }
          break;
        }
        case "inspect-artifact": {
          const fname = target.getAttribute("data-artifact-file");
          if (fname && state.activeConversationId) {
            const ov = state.overviewByConv[state.activeConversationId];
            const artItem = ov?.artifacts.find((a) => a.filename === fname);
            if (
              artItem?.full_path &&
              artItem.media_kind &&
              ["image", "video", "audio", "pdf"].includes(artItem.media_kind) &&
              client.openLocalPathViewer
            ) {
              await openLocalFileInViewer(artItem.full_path);
              break;
            }
            await openRightPanel("artifacts");
            if (client.readConversationBrainItem) {
              try {
                const preview = await client.readConversationBrainItem(
                  state.activeConversationId,
                  "artifact",
                  fname,
                );
                if (!disposed) {
                  state = { ...state, selectedArtifactPreview: preview };
                  refreshRightPanelOnly();
                }
              } catch {
                // ignore
              }
            }
          }
          break;
        }
        case "open-local-file": {
          e.preventDefault();
          e.stopPropagation();
          const fp = target.getAttribute("data-file-path");
          const closeSettings = target.getAttribute("data-close-settings") === "true";
          if (fp) {
            await openLocalFileInViewer(fp, closeSettings);
          }
          break;
        }
        case "stop-stalled-conv":
        case "stop-bg-conv": {
          const cid = target.getAttribute("data-conv-id") || state.activeConversationId;
          if (cid) {
            stoppedByUser[cid] = true;
            try {
              await client.stopChatGeneration(cid);
            } finally {
              if (!disposed) {
                markConvIdle(cid, false, true);
                syncLiveElapsedTimer();
                renderFullShell(true);
              }
            }
          }
          break;
        }
        case "viewer-nav-back": {
          if (state.viewerHistoryIdx > 0) {
            const nextIdx = state.viewerHistoryIdx - 1;
            state = {
              ...state,
              viewerHistoryIdx: nextIdx,
              viewer: state.viewerHistory[nextIdx],
              rightPanelTab: "viewer",
              diffDrawerOpen: true,
            };
            refreshRightPanelOnly();
          }
          break;
        }
        case "viewer-nav-forward": {
          if (state.viewerHistoryIdx >= 0 && state.viewerHistoryIdx < state.viewerHistory.length - 1) {
            const nextIdx = state.viewerHistoryIdx + 1;
            state = {
              ...state,
              viewerHistoryIdx: nextIdx,
              viewer: state.viewerHistory[nextIdx],
              rightPanelTab: "viewer",
              diffDrawerOpen: true,
            };
            refreshRightPanelOnly();
          }
          break;
        }
        case "set-viewer-raw": {
          const rawMode = target.getAttribute("data-viewer-raw") === "true";
          if (state.viewer) {
            const nextViewer = { ...state.viewer, rawMode };
            state = pushViewerHistoryState(state, nextViewer);
            refreshRightPanelOnly();
          }
          break;
        }
        case "viewer-zoom": {
          const op = target.getAttribute("data-zoom-op");
          if (state.viewer) {
            const cur = state.viewer.zoom || 0;
            const nextZoom =
              op === "fit"
                ? 0
                : op === "in"
                  ? Math.min(400, (cur === 0 ? 100 : cur) + 25)
                  : Math.max(25, (cur === 0 ? 100 : cur) - 25);
            state = {
              ...state,
              viewer: { ...state.viewer, zoom: nextZoom },
            };
            refreshRightPanelOnly();
          }
          break;
        }
        case "copy-viewer-path": {
          if (state.viewer?.payload.path && navigator.clipboard) {
            await navigator.clipboard.writeText(state.viewer.payload.path);
          }
          break;
        }
        case "open-viewer-external": {
          const fp = state.viewer?.payload.path;
          if (fp && client.openLocalPathExternally) {
            const activeConv = state.conversations.find(
              (c) => c.local_id === state.activeConversationId,
            );
            await client.openLocalPathExternally(
              activeConv ? activeConv.project_id : state.activeProjectId,
              fp,
            );
          }
          break;
        }
        case "jump-to-diff-file": {
          const fp = target.getAttribute("data-file-path") || "";
          diffFileFilter = fp || null;
          await openRightPanel("review");
          break;
        }
        case "web-go-url": {
          const inp = root.querySelector<HTMLInputElement>("#right-web-url-input");
          const raw = inp?.value.trim() || state.webPreview?.url || "https://antigravity.google";
          const normalized = /^https?:\/\//i.test(raw) ? raw : `https://${raw}`;
          await openUrlInWebTab(normalized);
          break;
        }
        case "web-reload":
        case "web-nav-back":
        case "web-nav-forward": {
          const op = action === "web-reload" ? "reload" : action === "web-nav-back" ? "back" : "forward";
          await client.webPreviewControl?.(op);
          break;
        }
        case "web-open-external": {
          if (state.webPreview?.url) {
            await client.openExternalUrl(state.webPreview.url);
          }
          break;
        }
        case "web-close-tab": {
          await client.webPreviewControl?.("close");
          state = {
            ...state,
            webPreview: null,
            rightPanelTab: state.viewer ? "viewer" : "review",
          };
          refreshRightPanelOnly();
          break;
        }
        case "git-stage-all":
        case "git-unstage-all":
        case "git-stage-file":
        case "git-unstage-file":
        case "git-discard-file":
        case "git-commit": {
          if (!client.gitFileAction) break;
          const activeConv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          const projId = activeConv ? activeConv.project_id : state.activeProjectId;
          const relPath = target.getAttribute("data-file-path") || null;
          const gitOp =
            action === "git-stage-all"
              ? "stage-all"
              : action === "git-unstage-all"
                ? "unstage-all"
                : action === "git-stage-file"
                  ? "stage"
                  : action === "git-unstage-file"
                    ? "unstage"
                    : action === "git-discard-file"
                      ? "discard"
                      : "commit";
          const commitMsg =
            gitOp === "commit"
              ? root.querySelector<HTMLInputElement>("#git-commit-message-input")?.value || ""
              : null;
          try {
            const diff = await client.gitFileAction(projId, gitOp, relPath, commitMsg);
            if (!disposed) {
              state = { ...state, gitDiff: diff };
              refreshRightPanelOnly();
            }
          } catch (err) {
            if (state.activeConversationId && !disposed) {
              state = {
                ...state,
                lastErrorByConv: {
                  ...state.lastErrorByConv,
                  [state.activeConversationId]:
                    err instanceof Error ? err.message : String(err),
                },
              };
              refreshComposerMenusOnly();
            }
          }
          break;
        }
        case "preview-workspace-file": {
          const fp = target.getAttribute("data-file-path");
          const activeConv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          const projId = activeConv ? activeConv.project_id : state.activeProjectId;
          if (fp && client.readProjectFile) {
            try {
              const preview = await client.readProjectFile(projId, fp);
              if (!disposed) {
                state = { ...state, selectedFilePreview: preview };
                refreshRightPanelOnly();
              }
            } catch (err) {
              if (!disposed) {
                state = {
                  ...state,
                  selectedFilePreview: {
                    path: fp,
                    content: err instanceof Error ? err.message : String(err),
                    truncated: false,
                    size_bytes: 0,
                  },
                };
                refreshRightPanelOnly();
              }
            }
          }
          break;
        }
        case "mention-preview-file": {
          const fp = target.getAttribute("data-file-path");
          if (fp) {
            const cur = syncLiveDraftFromDom();
            state = setActiveDraft(
              state,
              `${cur}${cur.endsWith(" ") || !cur ? "" : " "}@${fp} `,
            );
            renderFullShell(true);
          }
          break;
        }
        case "noop-command-pill": {
          break;
        }
        case "open-skill-doc": {
          const skillName = target.getAttribute("data-skill-name")?.trim() || "";
          const closeSettings = target.getAttribute("data-close-settings") === "true";
          if (!skillName) break;
          if (closeSettings && state.settingsOpen) {
            state = { ...state, settingsOpen: false };
            refreshSettingsOnly();
          }
          if (!state.customizations) {
            await loadCustomizations(false);
          }
          const meta = state.customizations?.skills.find(
            (s) => s.name.toLowerCase() === skillName.toLowerCase(),
          );
          state = {
            ...state,
            diffDrawerOpen: true,
            rightPanelTab: "skill",
            overviewOpen: false,
            convMenuOpen: false,
            selectedSkillPreview: {
              name: meta?.name || skillName,
              description: meta?.description || "",
              path: meta?.path || "",
              content: "Loading SKILL.md...",
              rawMode: false,
            },
          };
          refreshConvMoreMenuOnly();
          refreshOverviewOnly();
          refreshRightPanelOnly();
          if (client.readSkillPreview) {
            const activeConv = state.conversations.find(
              (c) => c.local_id === state.activeConversationId,
            );
            const effProjId = activeConv ? activeConv.project_id : state.activeProjectId;
            try {
              const preview = await client.readSkillPreview(skillName, effProjId);
              if (!disposed) {
                state = {
                  ...state,
                  selectedSkillPreview: {
                    name: meta?.name || skillName,
                    description: meta?.description || "",
                    path: preview.path || meta?.path || "",
                    content: preview.content,
                    rawMode: false,
                  },
                };
                refreshRightPanelOnly();
              }
            } catch (err) {
              if (!disposed) {
                state = {
                  ...state,
                  selectedSkillPreview: {
                    name: meta?.name || skillName,
                    description: meta?.description || "",
                    path: meta?.path || "",
                    content:
                      meta?.description ||
                      (err instanceof Error ? err.message : String(err)),
                    rawMode: false,
                  },
                };
                refreshRightPanelOnly();
              }
            }
          } else {
            state = {
              ...state,
              selectedSkillPreview: {
                name: meta?.name || skillName,
                description: meta?.description || "",
                path: meta?.path || "",
                content: meta?.description || `# ${skillName}`,
                rawMode: false,
              },
            };
            refreshRightPanelOnly();
          }
          break;
        }
        case "set-skill-preview-mode": {
          const rawMode = target.getAttribute("data-skill-raw") === "true";
          if (state.selectedSkillPreview) {
            state = {
              ...state,
              selectedSkillPreview: {
                ...state.selectedSkillPreview,
                rawMode,
              },
            };
            refreshRightPanelOnly();
          }
          break;
        }
        case "copy-right-preview": {
          const txt =
            state.rightPanelTab === "viewer"
              ? state.viewer?.payload.content
              : state.rightPanelTab === "skill"
                ? state.selectedSkillPreview?.content
                : state.rightPanelTab === "artifacts"
                  ? state.selectedArtifactPreview?.content
                  : state.rightPanelTab === "files"
                    ? state.selectedFilePreview?.content
                    : "";
          if (txt && navigator.clipboard) {
            await navigator.clipboard.writeText(txt);
          }
          break;
        }
        case "conv-menu-rename": {
          const cid = state.activeConversationId;
          const current = state.conversations.find((c) => c.local_id === cid);
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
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
        case "conv-menu-pin": {
          const cid = state.activeConversationId;
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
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
        case "conv-menu-remote": {
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
          const op = state.remoteStatus?.running ? "stop" : "start";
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
        case "conv-menu-copy-markdown": {
          const cid = state.activeConversationId;
          const tr = cid ? state.transcripts[cid] : undefined;
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
          if (tr && navigator.clipboard) {
            const md = tr.turns
              .map((t) => {
                const ans = t.steps
                  .filter((s) => s.kind === "agent-response")
                  .map((s) => s.text)
                  .join("\n\n");
                return `## User\n${t.user_text}\n\n## Assistant\n${ans}`;
              })
              .join("\n\n---\n\n");
            await navigator.clipboard.writeText(md);
          }
          break;
        }
        case "conv-menu-export-markdown": {
          const cid = state.activeConversationId;
          const conv = state.conversations.find((c) => c.local_id === cid);
          const tr = cid ? state.transcripts[cid] : undefined;
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
          if (conv && tr && client.exportTranscriptMarkdown) {
            const md = [
              `# ${conv.title}`,
              "",
              ...tr.turns.map((t) => {
                const ans = t.steps
                  .filter((s) => s.kind === "agent-response")
                  .map((s) => s.text)
                  .join("\n\n");
                return `## User\n${t.user_text}\n\n## Assistant\n${ans}`;
              }),
            ].join("\n\n---\n\n");
            const safeSlug = (conv.title || "conversation")
              .replace(/[^a-zA-Z0-9._-]+/g, "-")
              .replace(/^-+|-+$/g, "")
              .slice(0, 48);
            await client.exportTranscriptMarkdown(`${safeSlug || "conversation"}.md`, md);
          }
          break;
        }
        case "conv-menu-fork": {
          const cid = state.activeConversationId;
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
          if (cid && client.forkConversation) {
            const forked = await client.forkConversation(cid);
            if (!disposed) {
              state = {
                ...state,
                conversations: [forked, ...state.conversations],
              };
              await selectConversation(forked.local_id);
            }
          }
          break;
        }
        case "conv-menu-copy-id": {
          const conv = state.conversations.find(
            (c) => c.local_id === state.activeConversationId,
          );
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
          const idToCopy = conv?.agy_conversation_id || conv?.local_id || "";
          if (idToCopy && navigator.clipboard) {
            await navigator.clipboard.writeText(idToCopy);
          }
          break;
        }
        case "conv-menu-sync-ide": {
          const cid = state.activeConversationId;
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
          if (cid && client.syncIdeConversationSnapshot) {
            try {
              const synced = await client.syncIdeConversationSnapshot(cid);
              if (!disposed) {
                state = {
                  ...state,
                  transcripts: { ...state.transcripts, [cid]: synced },
                  lastErrorByConv: { ...state.lastErrorByConv, [cid]: null },
                };
                refreshChatAreaOnly();
                refreshComposerMenusOnly();
              }
            } catch (err) {
              if (!disposed) {
                state = {
                  ...state,
                  lastErrorByConv: {
                    ...state.lastErrorByConv,
                    [cid]: err instanceof Error ? err.message : String(err),
                  },
                };
                refreshChatAreaOnly();
                refreshComposerMenusOnly();
              }
            }
          }
          break;
        }
        case "conv-menu-delete": {
          const cid = state.activeConversationId;
          state = { ...state, convMenuOpen: false };
          if (cid) {
            deleteConvLocalRefs(cid);
            await client.deleteConversation(cid);
            const remaining = state.conversations.filter(
              (c) => c.local_id !== cid,
            );
            const nextActiveConv = remaining[0] || null;
            state = cleanupConvUiState(
              {
                ...state,
                conversations: remaining,
                activeConversationId: nextActiveConv?.local_id || null,
                activeProjectId: nextActiveConv
                  ? nextActiveConv.project_id
                  : state.activeProjectId,
                overviewOpen: false,
              },
              cid,
            );
            syncLiveElapsedTimer();
            if (nextActiveConv) {
              await ensureTranscriptLoaded(nextActiveConv.local_id);
            }
            renderFullShell();
          }
          break;
        }
        case "toggle-diff-drawer": {
          const nextOpen = !state.diffDrawerOpen;
          if (nextOpen) {
            await openRightPanel(state.rightPanelTab);
          } else {
            state = { ...state, diffDrawerOpen: false };
            refreshRightPanelOnly();
          }
          break;
        }
        case "refresh-diff": {
          if (state.rightPanelTab === "review") {
            await loadGitDiff();
          } else if (state.rightPanelTab === "files") {
            await loadWorkspaceFilesForPanel();
          } else {
            await loadConversationOverview(state.activeConversationId);
          }
          refreshRightPanelOnly();
          break;
        }
        case "filter-diff-file": {
          const fp = target.getAttribute("data-file-path") || "";
          diffFileFilter = fp ? fp : null;
          await loadGitDiff();
          refreshRightPanelOnly();
          break;
        }
        case "set-layout": {
          const layout = target.getAttribute("data-layout") as InterfaceLayout;
          await saveAndApplySettings({
            ...state.settings,
            interface_layout: layout,
          });
          if (layout === "knowledge-work") {
            state = { ...state, diffDrawerOpen: false };
          }
          renderFullShell();
          break;
        }
        case "set-queue-mode": {
          const qm = target.getAttribute("data-queue-mode") as QueueMode;
          await saveAndApplySettings({
            ...state.settings,
            queue_mode: qm,
          });
          refreshSettingsOnly();
          break;
        }
        case "set-send-key": {
          const sk = target.getAttribute("data-send-key") as SendKey;
          await saveAndApplySettings({
            ...state.settings,
            send_key: sk,
          });
          refreshSettingsOnly();
          break;
        }
        case "toggle-sandbox": {
          await saveAndApplySettings({
            ...state.settings,
            sandbox_enabled: !state.settings.sandbox_enabled,
          });
          refreshSettingsOnly();
          break;
        }
        case "toggle-prevent-sleep": {
          await saveAndApplySettings({
            ...state.settings,
            prevent_sleep: !state.settings.prevent_sleep,
          });
          refreshSettingsOnly();
          break;
        }
        case "toggle-auto-prewarm": {
          await saveAndApplySettings({
            ...state.settings,
            auto_prewarm: state.settings.auto_prewarm !== true,
          });
          refreshSettingsOnly();
          break;
        }
        case "copy-remote-url": {
          const remoteUrl = resolveRemoteControlUrl(state);
          if (navigator.clipboard) {
            await navigator.clipboard.writeText(remoteUrl);
          }
          settingsAux.remoteUrlCopied = true;
          refreshSettingsOnly();
          break;
        }
        case "save-remote-device-name": {
          const inp = root.querySelector<HTMLInputElement>(
            "#settings-remote-device-name",
          );
          const desired = inp?.value.trim() || "";
          if (!client.setRemoteDeviceName) break;
          settingsAux.remoteError = "";
          settingsAux.remoteStatusText = "Saving device name...";
          refreshSettingsOnly();
          try {
            const res = await client.setRemoteDeviceName(desired);
            if (!disposed) {
              state = { ...state, remoteStatus: res };
              settingsAux.remoteStatusText = `Device name saved: ${res.instance_name || desired}`;
              refreshSettingsOnly();
            }
          } catch (err) {
            if (!disposed) {
              settingsAux.remoteError =
                err instanceof Error ? err.message : String(err);
              settingsAux.remoteStatusText = "";
              refreshSettingsOnly();
            }
          }
          break;
        }
        case "set-conv-steps": {
          const cs = target.getAttribute("data-conv-steps") as
            | "default"
            | "verbose";
          await saveAndApplySettings({
            ...state.settings,
            conversation_steps: cs,
          });
          refreshChatAreaOnly();
          refreshSettingsOnly();
          break;
        }
        case "set-theme-mode": {
          const tm = target.getAttribute("data-theme-mode") as
            | "system"
            | "light"
            | "dark";
          const preset =
            tm === "light"
              ? THEME_PRESETS.find((p) => p.id === "light")!
              : THEME_PRESETS[0];
          await saveAndApplySettings({
            ...state.settings,
            theme_mode: tm,
            theme_preset: preset.id,
            custom_bg: preset.bg,
            custom_fg: preset.fg,
            custom_accent: preset.accent,
          });
          refreshSettingsOnly();
          break;
        }
        case "set-contrast": {
          const c = target.getAttribute("data-contrast") as
            | "default"
            | "strong";
          await saveAndApplySettings({
            ...state.settings,
            contrast: c,
          });
          refreshSettingsOnly();
          break;
        }
        case "toggle-notifications": {
          const next = state.settings.notifications_enabled === false;
          if (
            next &&
            typeof Notification !== "undefined" &&
            Notification.permission === "default"
          ) {
            void Notification.requestPermission();
          }
          await saveAndApplySettings({
            ...state.settings,
            notifications_enabled: next,
          });
          refreshSettingsOnly();
          break;
        }
        case "toggle-sounds": {
          const next = !state.settings.sound_enabled;
          await saveAndApplySettings({
            ...state.settings,
            sound_enabled: next,
          });
          if (next) {
            playAgentChime(state.settings.sound_volume ?? 80);
          }
          refreshSettingsOnly();
          break;
        }
        case "test-sound": {
          playAgentChime(state.settings.sound_volume ?? 80);
          break;
        }
        case "set-link-open-mode": {
          const lm = target.getAttribute("data-link-mode") as
            | "side-panel"
            | "external"
            | "copy-only";
          await saveAndApplySettings({
            ...state.settings,
            link_open_mode: lm,
          });
          refreshSettingsOnly();
          break;
        }
        case "pick-download-dir": {
          const picked = await client.pickProjectFolderDialog();
          if (picked && picked.trim()) {
            await saveAndApplySettings({
              ...state.settings,
              download_dir: picked.trim(),
            });
            refreshSettingsOnly();
          }
          break;
        }
        case "save-browser-domains": {
          const inp = root.querySelector<HTMLInputElement>(
            "#settings-browser-domains",
          );
          await saveAndApplySettings({
            ...state.settings,
            browser_allowed_domains: inp?.value.trim() || "",
          });
          refreshSettingsOnly();
          break;
        }
        case "refresh-customizations": {
          await loadCustomizations(true);
          refreshSettingsOnly();
          break;
        }
        case "toggle-agy-plugin": {
          const pname = target.getAttribute("data-plugin-name");
          const curEnabled = target.getAttribute("data-plugin-enabled") === "true";
          if (pname && client.toggleAgyPlugin) {
            try {
              const snap = await client.toggleAgyPlugin(pname, !curEnabled);
              if (!disposed) {
                state = { ...state, customizations: snap };
                refreshSettingsOnly();
              }
            } catch (err) {
              settingsAux.accountStatusText =
                err instanceof Error ? err.message : String(err);
              refreshSettingsOnly();
            }
          }
          break;
        }
        case "manage-plugin": {
          const op = target.getAttribute("data-plugin-op") as
            | "install"
            | "uninstall"
            | "validate"
            | null;
          const plugTarget =
            target.getAttribute("data-plugin-name") ||
            root.querySelector<HTMLInputElement>("#settings-plugin-install-input")?.value.trim() ||
            "";
          if (!op || !plugTarget || !client.manageAgyPlugin) break;
          settingsAux.pluginStatusText = `Running ${op} on ${plugTarget}...`;
          refreshSettingsOnly();
          try {
            const res = await client.manageAgyPlugin(op, plugTarget);
            if (!disposed) {
              settingsAux.pluginStatusText = res.output || `${op} completed.`;
              if (res.snapshot) {
                state = { ...state, customizations: res.snapshot };
              }
              refreshSettingsOnly();
            }
          } catch (err) {
            settingsAux.pluginStatusText =
              err instanceof Error ? err.message : String(err);
            refreshSettingsOnly();
          }
          break;
        }
        case "mcp-manage": {
          const op = target.getAttribute("data-mcp-op") as
            | "add"
            | "remove"
            | "enable"
            | "disable"
            | null;
          if (!op || !client.manageAgyMcp) break;
          settingsAux.mcpError = "";
          try {
            if (op === "add") {
              const name = root.querySelector<HTMLInputElement>("#mcp-add-name")?.value.trim() || "";
              const transport = (root.querySelector<HTMLSelectElement>("#mcp-add-transport")?.value || "stdio") as "stdio" | "http";
              const rawTarget = root.querySelector<HTMLInputElement>("#mcp-add-target")?.value.trim() || "";
              const tokens = transport === "http" ? [rawTarget] : rawTarget.split(/\s+/).filter(Boolean);
              const cmdTarget = tokens[0] || "";
              const args = tokens.slice(1);
              const snap = await client.manageAgyMcp("add", {
                name,
                transport,
                target: cmdTarget,
                args,
              });
              if (!disposed) {
                state = { ...state, customizations: snap };
                refreshSettingsOnly();
              }
            } else {
              const mName = target.getAttribute("data-mcp-name") || "";
              if (!mName) break;
              const snap = await client.manageAgyMcp(op, { name: mName });
              if (!disposed) {
                state = { ...state, customizations: snap };
                refreshSettingsOnly();
              }
            }
          } catch (err) {
            settingsAux.mcpError = err instanceof Error ? err.message : String(err);
            refreshSettingsOnly();
          }
          break;
        }
        case "import-skill-folder":
        case "import-skill-file": {
          const dirMode = action === "import-skill-folder";
          const picked = await client.pickSkillImportDialog?.(dirMode);
          if (picked && client.importUserSkill) {
            settingsAux.skillCreateError = "";
            try {
              const snap = await client.importUserSkill(picked);
              if (!disposed) {
                state = { ...state, customizations: snap };
                refreshSettingsOnly();
              }
            } catch (err) {
              settingsAux.skillCreateError =
                err instanceof Error ? err.message : String(err);
              refreshSettingsOnly();
            }
          }
          break;
        }
        case "toggle-skill-create": {
          settingsAux.skillCreateOpen = !settingsAux.skillCreateOpen;
          settingsAux.skillCreateError = "";
          refreshSettingsOnly();
          break;
        }
        case "submit-create-skill": {
          const sName = root.querySelector<HTMLInputElement>("#skill-create-name")?.value.trim() || "";
          const sDesc = root.querySelector<HTMLInputElement>("#skill-create-desc")?.value.trim() || "";
          const sBody = root.querySelector<HTMLTextAreaElement>("#skill-create-body")?.value || "";
          if (!client.createUserSkill) break;
          settingsAux.skillCreateError = "";
          try {
            const snap = await client.createUserSkill(sName, sDesc, sBody);
            if (!disposed) {
              settingsAux.skillCreateOpen = false;
              state = { ...state, customizations: snap };
              refreshSettingsOnly();
            }
          } catch (err) {
            settingsAux.skillCreateError =
              err instanceof Error ? err.message : String(err);
            refreshSettingsOnly();
          }
          break;
        }
        case "remove-user-skill": {
          const sName = target.getAttribute("data-skill-name")?.trim() || "";
          if (!sName || !client.removeUserSkill) break;
          settingsAux.skillCreateError = "";
          try {
            const snap = await client.removeUserSkill(sName);
            if (!disposed) {
              state = { ...state, customizations: snap };
              refreshSettingsOnly();
            }
          } catch (err) {
            settingsAux.skillCreateError =
              err instanceof Error ? err.message : String(err);
            refreshSettingsOnly();
          }
          break;
        }
        case "check-agy-updates": {
          if (!client.checkAntigravityUpdates || settingsAux.updateBusy) break;
          settingsAux.updateBusy = true;
          settingsAux.updateError = "";
          refreshSettingsOnly();
          try {
            const up = await client.checkAntigravityUpdates();
            if (!disposed) {
              state = { ...state, antigravityUpdate: up };
            }
          } catch (err) {
            settingsAux.updateError = err instanceof Error ? err.message : String(err);
          } finally {
            settingsAux.updateBusy = false;
            if (!disposed) refreshSettingsOnly();
          }
          break;
        }
        case "run-agy-update": {
          const op = target.getAttribute("data-update-op") as
            | "install-cli"
            | "update-cli"
            | "restart-server"
            | null;
          if (!op || !client.runAntigravityCliUpdate || settingsAux.updateBusy) break;
          settingsAux.updateBusy = true;
          settingsAux.updateError = "";
          refreshSettingsOnly();
          try {
            const up = await client.runAntigravityCliUpdate(op);
            if (!disposed) {
              state = { ...state, antigravityUpdate: up };
              if (client.probeAgyHealth) {
                const health = await client.probeAgyHealth();
                state = { ...state, agyHealth: health };
              }
            }
          } catch (err) {
            settingsAux.updateError = err instanceof Error ? err.message : String(err);
          } finally {
            settingsAux.updateBusy = false;
            if (!disposed) refreshSettingsOnly();
          }
          break;
        }
        case "close-quick-open": {
          if (
            target.classList.contains("rg-modal-backdrop") &&
            e.target !== target
          ) {
            break;
          }
          state = {
            ...state,
            quickOpen: { ...state.quickOpen, open: false },
          };
          refreshQuickOpenOnly();
          break;
        }
        case "quick-open-pick": {
          const fp = target.getAttribute("data-file-path");
          state = {
            ...state,
            quickOpen: { ...state.quickOpen, open: false },
          };
          refreshQuickOpenOnly();
          if (fp) {
            await openLocalFileInViewer(fp);
          }
          break;
        }
        case "close-chat-find": {
          state = {
            ...state,
            chatSearch: { open: false, query: "", matchIndices: [], activeMatch: 0 },
          };
          refreshChatAreaOnly();
          break;
        }
        case "chat-find-prev":
        case "chat-find-next": {
          const len = state.chatSearch.matchIndices.length;
          if (len > 0) {
            const delta = action === "chat-find-next" ? 1 : -1;
            const nextMatch = (state.chatSearch.activeMatch + delta + len) % len;
            const targetTurn = state.chatSearch.matchIndices[nextMatch];
            if (state.activeConversationId) {
              revealSearchTurnInWindow(state.activeConversationId, targetTurn);
            }
            state = {
              ...state,
              chatSearch: { ...state.chatSearch, activeMatch: nextMatch },
            };
            refreshChatAreaOnly();
            root
              .querySelector<HTMLElement>(`[data-search-turn-idx="${targetTurn}"]`)
              ?.scrollIntoView?.({ block: "center" });
          }
          break;
        }
        case "toggle-telemetry": {
          await saveAndApplySettings({
            ...state.settings,
            telemetry_enabled: !state.settings.telemetry_enabled,
          });
          refreshSettingsOnly();
          break;
        }
        case "toggle-marketing-emails": {
          await saveAndApplySettings({
            ...state.settings,
            marketing_emails: !state.settings.marketing_emails,
          });
          refreshSettingsOnly();
          break;
        }
        case "refresh-account-status": {
          if (client.probeAgyHealth) {
            const health = await client.probeAgyHealth();
            if (!disposed) {
              state = { ...state, agyHealth: health };
              settingsAux.accountStatusText = health.authenticated
                ? `Signed in${health.account_email ? ` as ${health.account_email}` : ""}.`
                : "Not signed in to agy CLI.";
              refreshChatAreaOnly();
              refreshSettingsOnly();
            }
          }
          break;
        }
        case "logout-agy": {
          if (client.logoutAgy) {
            const health = await client.logoutAgy();
            if (!disposed) {
              state = { ...state, agyHealth: health };
              settingsAux.accountStatusText = "Signed out of agy CLI.";
              refreshChatAreaOnly();
              refreshSettingsOnly();
            }
          }
          break;
        }
        case "clear-local-caches": {
          if (client.clearLocalCaches) {
            await client.clearLocalCaches();
          }
          state = { ...state, usageSnapshot: null, tokenAnalytics: null };
          settingsAux.usageText = "";
          settingsAux.accountStatusText = "Local caches cleared.";
          refreshSettingsOnly();
          break;
        }
        case "copy-token-table": {
          if (state.tokenAnalytics && navigator.clipboard) {
            await navigator.clipboard.writeText(
              formatTokenAnalyticsMarkdownTable(state.tokenAnalytics),
            );
          }
          break;
        }
        case "toggle-session-remote": {
          await saveAndApplySettings({
            ...state.settings,
            remote_control_on_session: !state.settings.remote_control_on_session,
          });
          renderFullShell();
          break;
        }
        case "remote-daemon": {
          const op = target.getAttribute("data-remote-op") as
            | "status"
            | "start"
            | "stop";
          settingsAux.remoteError = "";
          settingsAux.remoteStatusText = "";
          try {
            const res = await client.remoteControl(op);
            state = { ...state, remoteStatus: res };
          } catch (err) {
            const msg = err instanceof Error ? err.message : String(err);
            settingsAux.remoteError = msg;
            state = {
              ...state,
              remoteStatus: {
                running: false,
                raw_output: msg,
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
          await loadTokenAnalyticsData();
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

    if (el.id === "right-web-url-input") {
      if (state.webPreview) {
        state = {
          ...state,
          webPreview: {
            ...state.webPreview,
            draftUrl: (el as HTMLInputElement).value,
          },
        };
      }
      return;
    }

    if (el.id === "sidebar-search") {
      state = {
        ...state,
        searchQuery: (el as HTMLInputElement).value,
      };
      refreshSidebarOnly(true);
      return;
    }

    if (el.id === "right-files-filter") {
      state = {
        ...state,
        filesFilterQuery: (el as HTMLInputElement).value,
      };
      refreshRightPanelOnly();
      return;
    }

    if (el.id === "quick-open-input") {
      state = {
        ...state,
        quickOpen: {
          ...state.quickOpen,
          query: (el as HTMLInputElement).value,
          selectedIndex: 0,
        },
      };
      refreshQuickOpenOnly();
      return;
    }

    if (el.id === "chat-find-input") {
      const q = (el as HTMLInputElement).value;
      const cid = state.activeConversationId;
      const tr = cid ? state.transcripts[cid] : undefined;
      const matches = findTranscriptMatches(tr, q);
      if (cid && matches.length > 0) {
        revealSearchTurnInWindow(cid, matches[0]);
      }
      state = {
        ...state,
        chatSearch: {
          open: true,
          query: q,
          matchIndices: matches,
          activeMatch: 0,
        },
      };
      refreshChatAreaOnly();
      const inp = root.querySelector<HTMLInputElement>("#chat-find-input");
      if (inp) {
        inp.focus();
        inp.setSelectionRange(inp.value.length, inp.value.length);
      }
      if (matches.length > 0) {
        root
          .querySelector<HTMLElement>(`[data-search-turn-idx="${matches[0]}"]`)
          ?.scrollIntoView?.({ block: "center" });
      }
      return;
    }

    if (el.id === "settings-shortcuts-search") {
      state = {
        ...state,
        shortcutsQuery: (el as HTMLInputElement).value,
      };
      refreshSettingsOnly();
      return;
    }

    if (el.id === "settings-skills-search") {
      state = {
        ...state,
        skillsQuery: (el as HTMLInputElement).value,
      };
      refreshSettingsOnly();
      return;
    }

    if (el.id === "settings-sound-volume") {
      const vol = Number((el as HTMLInputElement).value || "80");
      state = {
        ...state,
        settings: { ...state.settings, sound_volume: vol },
      };
      refreshSettingsOnly();
      return;
    }

    if (el.id === "composer-input") {
      const ta = el as HTMLTextAreaElement;
      const nextDraft = ta.value;
      state = setActiveDraft(state, nextDraft);
      const backdrop = root.querySelector<HTMLElement>(
        "#composer-highlight-backdrop",
      );
      if (backdrop) {
        backdrop.innerHTML = renderComposerHighlightHtml(
          nextDraft,
          state.customizations,
        );
      }
      syncComposerEditorHeight();

      const sendBtn = root.querySelector<HTMLButtonElement>(
        "[data-action='send-or-stop']",
      );
      const isBusy = state.activeConversationId
        ? isConvBusy(state.activeConversationId)
        : false;
      if (sendBtn) {
        const showStop = isBusy && nextDraft.trim().length === 0;
        sendBtn.classList.toggle("is-stop", showStop);
        sendBtn.innerHTML = showStop ? ICONS.stop : ICONS.send;
      }

      const trigger = extractActiveTrigger(
        nextDraft,
        getComposerCursorPos(ta, nextDraft),
      );
      if (trigger?.kind === "slash") {
        if (fileLookupTimer) {
          clearTimeout(fileLookupTimer);
          fileLookupTimer = null;
        }
        if (!state.customizations) {
          void loadCustomizations(false);
        }
        const prevQuery = popover.kind === "slash" ? popover.query : null;
        const items = buildSlashAutocompleteItems(
          trigger.query,
          state.customizations,
        );
        const queryChanged = prevQuery !== trigger.query;
        popover = {
          kind: "slash",
          slashIndex: trigger.startIndex,
          queryEnd: trigger.endIndex,
          query: trigger.query,
          selectedIndex: 0,
          navigated: false,
          visibleCount: queryChanged
            ? Math.min(SLASH_POPOVER_PAGE_SIZE, items.length)
            : Math.min(
                items.length,
                Math.max(
                  SLASH_POPOVER_PAGE_SIZE,
                  popover.kind === "slash" ? popover.visibleCount : SLASH_POPOVER_PAGE_SIZE,
                ),
              ),
          items,
        };
        if (modelMenu.open) {
          modelMenu.open = false;
          modelMenu.activeSubmenu = null;
          refreshModelMenuSlot();
        }
        refreshPopoverSlot(queryChanged);
        return;
      }

      if (trigger?.kind === "files") {
        const query = trigger.query;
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
              popover = {
                kind: "files",
                atIndex: trigger.startIndex,
                queryEnd: trigger.endIndex,
                selectedIndex: 0,
                files,
              };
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
      if (el.id === "composer-image-file-input") {
        const inp = el as HTMLInputElement;
        if (inp.files && inp.files.length > 0) {
          await attachImageFiles(inp.files);
        }
        inp.value = "";
        return;
      }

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
        await saveAndApplySettings({
          ...state.settings,
          default_mode: val,
        });
        if (!state.activeConversationId) {
          refreshComposerMenusOnly();
        }
        refreshSettingsOnly();
        return;
      }

      if (el.id === "settings-remote-mode") {
        const val = (el as HTMLSelectElement).value as ExecutionMode;
        await saveAndApplySettings({
          ...state.settings,
          remote_mode: val,
        });
        refreshSettingsOnly();
        return;
      }

      if (el.id === "settings-font-family") {
        const val = (el as HTMLSelectElement).value as
          | "inter"
          | "google-sans"
          | "jetbrains-mono";
        await saveAndApplySettings({
          ...state.settings,
          font_family: val,
        });
        refreshSettingsOnly();
        return;
      }

      if (el.id === "settings-font-size") {
        const val = Number((el as HTMLSelectElement).value || "14");
        await saveAndApplySettings({
          ...state.settings,
          font_size: val,
        });
        refreshSettingsOnly();
        return;
      }

      if (el.id === "settings-theme-preset") {
        const val = (el as HTMLSelectElement).value;
        const preset =
          THEME_PRESETS.find((p) => p.id === val) || THEME_PRESETS[0];
        await saveAndApplySettings({
          ...state.settings,
          theme_mode: preset.mode,
          theme_preset: preset.id,
          custom_bg: preset.bg,
          custom_fg: preset.fg,
          custom_accent: preset.accent,
        });
        refreshSettingsOnly();
        return;
      }

      if (
        el.id === "settings-color-bg" ||
        el.id === "settings-color-fg" ||
        el.id === "settings-color-accent"
      ) {
        const val = (el as HTMLInputElement).value;
        const next = { ...state.settings };
        if (el.id === "settings-color-bg") next.custom_bg = val;
        if (el.id === "settings-color-fg") next.custom_fg = val;
        if (el.id === "settings-color-accent") next.custom_accent = val;
        await saveAndApplySettings(next);
        refreshSettingsOnly();
        return;
      }

      if (el.id === "settings-sound-volume") {
        const vol = Number((el as HTMLInputElement).value || "80");
        await saveAndApplySettings({
          ...state.settings,
          sound_volume: vol,
        });
        refreshSettingsOnly();
        return;
      }

      if (el.id === "settings-default-model") {
        const val = (el as HTMLSelectElement).value;
        const entry = state.models.find((m) => m.id === val);
        await saveAndApplySettings({
          ...state.settings,
          default_model: val,
          default_effort: entry?.effort || state.settings.default_effort,
        });
        if (!state.activeConversationId) {
          refreshComposerMenusOnly();
        }
        refreshSettingsOnly();
      }
    } catch {
      // handled safely
    }
  };

  const onKeyDown = async (e: KeyboardEvent) => {
    try {
      if (e.key === "Escape") {
        if (state.pendingUndoConfirm) {
          state = { ...state, pendingUndoConfirm: null };
          refreshUndoConfirmOnly();
          return;
        }
        if (modelMenu.open) {
          modelMenu.open = false;
          modelMenu.activeSubmenu = null;
          refreshModelMenuSlot();
          return;
        }
        if (modeMenuOpen || contextMenuOpen) {
          modeMenuOpen = false;
          contextMenuOpen = false;
          refreshComposerMenusOnly();
          return;
        }
        if (state.convMenuOpen) {
          state = { ...state, convMenuOpen: false };
          refreshConvMoreMenuOnly();
          return;
        }
        if (popover.kind !== "none") {
          popover = { kind: "none" };
          refreshPopoverSlot();
          return;
        }
        if (state.remoteQrModalOpen) {
          state = { ...state, remoteQrModalOpen: false };
          refreshSettingsOnly();
          return;
        }
        if (state.quickOpen.open) {
          state = {
            ...state,
            quickOpen: { ...state.quickOpen, open: false },
          };
          refreshQuickOpenOnly();
          return;
        }
        if (state.chatSearch.open) {
          state = {
            ...state,
            chatSearch: { open: false, query: "", matchIndices: [], activeMatch: 0 },
          };
          refreshChatAreaOnly();
          return;
        }
        if (state.settingsOpen) {
          state = { ...state, settingsOpen: false };
          refreshSettingsOnly();
          return;
        }
      }

      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        state = {
          ...state,
          quickOpen: {
            open: true,
            query: "",
            selectedIndex: 0,
            files: state.workspaceFiles,
          },
        };
        refreshQuickOpenOnly();
        void loadWorkspaceFilesForPanel().then(() => {
          if (!disposed && state.quickOpen.open) {
            state = {
              ...state,
              quickOpen: { ...state.quickOpen, files: state.workspaceFiles },
            };
            refreshQuickOpenOnly();
          }
        });
        return;
      }

      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        state = {
          ...state,
          chatSearch: { ...state.chatSearch, open: true },
        };
        refreshChatAreaOnly();
        root.querySelector<HTMLInputElement>("#chat-find-input")?.focus();
        return;
      }

      if (
        (e.ctrlKey || e.metaKey) &&
        (e.shiftKey || e.altKey) &&
        e.key.toLowerCase() === "b"
      ) {
        e.preventDefault();
        if (state.diffDrawerOpen) {
          state = { ...state, diffDrawerOpen: false };
          refreshRightPanelOnly();
        } else {
          await openRightPanel(state.rightPanelTab);
        }
        return;
      }

      if (e.altKey && e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        const cid = state.activeConversationId;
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
        return;
      }

      if (
        e.altKey &&
        !e.ctrlKey &&
        !e.metaKey &&
        (e.key === "ArrowUp" || e.key === "ArrowDown")
      ) {
        if (state.conversations.length > 1) {
          e.preventDefault();
          const idx = state.conversations.findIndex(
            (c) => c.local_id === state.activeConversationId,
          );
          const delta = e.key === "ArrowUp" ? -1 : 1;
          const nextIdx =
            idx < 0
              ? 0
              : (idx + delta + state.conversations.length) %
                state.conversations.length;
          await selectConversation(state.conversations[nextIdx].local_id);
        }
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.altKey && e.key.toLowerCase() === "o") {
        e.preventDefault();
        state = {
          ...state,
          overviewOpen: !state.overviewOpen,
          diffDrawerOpen: false,
        };
        refreshRightPanelOnly();
        refreshOverviewOnly();
        if (state.overviewOpen) {
          void loadConversationOverview(state.activeConversationId);
          void loadGitDiff().then(() => {
            if (!disposed && state.overviewOpen && !state.diffDrawerOpen) {
              refreshOverviewOnly();
            }
          });
        }
        return;
      }

      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "b") {
        e.preventDefault();
        state = { ...state, sidebarCollapsed: !state.sidebarCollapsed };
        renderFullShell();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        root.querySelector<HTMLInputElement>("#sidebar-search")?.focus();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "l") {
        e.preventDefault();
        root.querySelector<HTMLTextAreaElement>("#composer-input")?.focus();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === "/") {
        e.preventDefault();
        root.querySelector<HTMLButtonElement>("#composer-model-trigger")?.click();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "d") {
        const cid = state.activeConversationId;
        if (cid && isConvBusy(cid)) {
          e.preventDefault();
          stoppedByUser[cid] = true;
          try {
            await client.stopChatGeneration(cid);
          } finally {
            if (!disposed) {
              markConvIdle(cid, false, true);
              syncLiveElapsedTimer();
              renderFullShell(true);
            }
          }
        }
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n") {
        e.preventDefault();
        await createConversationForProject(state.activeProjectId);
        renderFullShell(true);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && (e.key === "," || e.key === "?")) {
        e.preventDefault();
        if (e.key === "?") {
          state = { ...state, settingsOpen: true, settingsTab: "shortcuts" };
        } else {
          state = { ...state, settingsOpen: !state.settingsOpen };
        }
        refreshSettingsOnly();
        return;
      }

      const active = document.activeElement;
      if (active && active.id === "right-web-url-input" && e.key === "Enter") {
        e.preventDefault();
        root.querySelector<HTMLButtonElement>("[data-action='web-go-url']")?.click();
        return;
      }
      if (active && active.id === "chat-find-input" && e.key === "Enter") {
        e.preventDefault();
        root
          .querySelector<HTMLButtonElement>(
            e.shiftKey
              ? "[data-action='chat-find-prev']"
              : "[data-action='chat-find-next']",
          )
          ?.click();
        return;
      }
      if (active && active.id === "quick-open-input" && state.quickOpen.open) {
        const q = state.quickOpen.query.trim().toLowerCase();
        const filtered = (q
          ? state.quickOpen.files.filter((f) => f.toLowerCase().includes(q))
          : state.quickOpen.files
        ).slice(0, 40);
        if ((e.key === "ArrowDown" || e.key === "ArrowUp") && filtered.length > 0) {
          e.preventDefault();
          const delta = e.key === "ArrowDown" ? 1 : -1;
          state = {
            ...state,
            quickOpen: {
              ...state.quickOpen,
              selectedIndex:
                (state.quickOpen.selectedIndex + delta + filtered.length) %
                filtered.length,
            },
          };
          refreshQuickOpenOnly();
          return;
        }
        if (e.key === "Enter" && filtered.length > 0) {
          e.preventDefault();
          const pick =
            filtered[
              Math.max(0, Math.min(state.quickOpen.selectedIndex, filtered.length - 1))
            ];
          state = {
            ...state,
            quickOpen: { ...state.quickOpen, open: false },
          };
          refreshQuickOpenOnly();
          if (pick) {
            await openLocalFileInViewer(pick);
          }
          return;
        }
      }
      if (active && active.id === "settings-remote-device-name" && e.key === "Enter") {
        e.preventDefault();
        root
          .querySelector<HTMLButtonElement>("[data-action='save-remote-device-name']")
          ?.click();
        return;
      }
      if (active && active.id === "agy-login-code-input" && e.key === "Enter") {
        e.preventDefault();
        root
          .querySelector<HTMLButtonElement>("[data-action='submit-agy-login']")
          ?.click();
        return;
      }
      if (active && active.id === "composer-input" && popover.kind !== "none") {
        const count =
          popover.kind === "slash" ? popover.items.length : popover.files.length;
        const commitSelectedItem = (allowInstantBuiltin: boolean): boolean => {
          if (count === 0) return false;
          if (popover.kind === "slash") {
            const idx = Math.max(0, Math.min(popover.selectedIndex, count - 1));
            const picked = popover.items[idx];
            if (!picked) return false;
            const typedToken = `/${popover.query}`;
            const isInstantBuiltin =
              allowInstantBuiltin &&
              !popover.navigated &&
              (typedToken === "/usage" ||
                typedToken === "/quota" ||
                typedToken === "/clear");
            if (isInstantBuiltin) return false;
            applyPopoverSelection(
              picked.cmd,
              popover.slashIndex,
              popover.queryEnd,
            );
            return true;
          }
          if (popover.kind === "files") {
            const idx = Math.max(0, Math.min(popover.selectedIndex, count - 1));
            const pickedFile = popover.files[idx];
            if (!pickedFile) return false;
            applyPopoverSelection(
              `@${pickedFile}`,
              popover.atIndex,
              popover.queryEnd,
            );
            return true;
          }
          return false;
        };

        if (count > 0 && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
          e.preventDefault();
          const delta = e.key === "ArrowDown" ? 1 : -1;
          const nextIdx = (popover.selectedIndex + delta + count) % count;
          if (popover.kind === "slash") {
            const nextVisible =
              nextIdx >= popover.visibleCount
                ? Math.min(popover.items.length, nextIdx + SLASH_POPOVER_PAGE_SIZE)
                : popover.visibleCount;
            popover = {
              ...popover,
              selectedIndex: nextIdx,
              navigated: true,
              visibleCount: nextVisible,
            };
          } else {
            popover = {
              ...popover,
              selectedIndex: nextIdx,
            };
          }
          refreshPopoverSlot(false);
          root
            .querySelector<HTMLElement>(".rg-popover-item.is-selected")
            ?.scrollIntoView?.({ block: "nearest" });
          return;
        }
        if (e.key === "Tab" && commitSelectedItem(false)) {
          e.preventDefault();
          return;
        }
        if (
          e.key === "Enter" &&
          !e.shiftKey &&
          !e.ctrlKey &&
          !e.metaKey &&
          commitSelectedItem(true)
        ) {
          e.preventDefault();
          return;
        }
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
    const rawTarget = e.target as HTMLElement | null;
    if (modelMenu.open && !rawTarget?.closest(".rg-model-picker")) {
      modelMenu.open = false;
      modelMenu.activeSubmenu = null;
      refreshModelMenuSlot();
    }
    if (
      (modeMenuOpen && !rawTarget?.closest("#composer-mode-slot")) ||
      (contextMenuOpen && !rawTarget?.closest("#composer-context-slot"))
    ) {
      if (modeMenuOpen && !rawTarget?.closest("#composer-mode-slot")) {
        modeMenuOpen = false;
      }
      if (contextMenuOpen && !rawTarget?.closest("#composer-context-slot")) {
        contextMenuOpen = false;
      }
      refreshComposerMenusOnly();
    }
    if (state.convMenuOpen && !rawTarget?.closest("#conv-more-menu-slot")) {
      state = { ...state, convMenuOpen: false };
      refreshConvMoreMenuOnly();
    }
  };

  const onScrollCapture = (e: Event) => {
    const el = e.target as HTMLElement | null;
    if (!el) return;
    if (el.id === "chat-scroll-container") {
      syncChatPinFromScroller(el);
      if (
        renderedChatConvId === state.activeConversationId &&
        el.scrollTop <= 120 &&
        el.scrollHeight > el.clientHeight
      ) {
        void loadOlderTurnsForActiveConv();
      }
      return;
    }
    if (el.id === "composer-input") {
      const backdrop = root.querySelector<HTMLElement>(
        "#composer-highlight-backdrop",
      );
      if (backdrop) {
        backdrop.scrollTop = el.scrollTop;
      }
      return;
    }
    if (!el.classList?.contains("rg-popover")) return;
    if (popover.kind !== "slash" || popover.visibleCount >= popover.items.length) {
      return;
    }
    if (el.scrollHeight - el.scrollTop - el.clientHeight <= 48) {
      popover = {
        ...popover,
        visibleCount: Math.min(
          popover.items.length,
          popover.visibleCount + SLASH_POPOVER_PAGE_SIZE,
        ),
      };
      refreshPopoverSlot(false);
    }
  };

  const onCopyOrCut = (e: ClipboardEvent) => {
    const targetEl = e.target as HTMLElement | null;
    const active = document.activeElement;
    const ta =
      active?.id === "composer-input"
        ? (active as HTMLTextAreaElement)
        : targetEl?.id === "composer-input"
          ? (targetEl as HTMLTextAreaElement)
          : null;
    if (ta && e.clipboardData) {
      const start = ta.selectionStart ?? 0;
      const end = ta.selectionEnd ?? 0;
      if (end > start) {
        const rawSlice = ta.value.slice(start, end);
        const formatted = serializeTextWithSlashLinks(
          rawSlice,
          state.customizations,
        );
        e.preventDefault();
        e.clipboardData.setData("text/plain", formatted);
        if (e.type === "cut") {
          const nextVal = ta.value.slice(0, start) + ta.value.slice(end);
          ta.value = nextVal;
          ta.setSelectionRange(start, start);
          ta.dispatchEvent(new Event("input", { bubbles: true }));
        }
      }
      return;
    }

    const sel = typeof window !== "undefined" ? window.getSelection() : null;
    if (sel && !sel.isCollapsed && sel.rangeCount > 0 && e.clipboardData) {
      const range = sel.getRangeAt(0);
      const commonEl =
        range.commonAncestorContainer.nodeType === Node.ELEMENT_NODE
          ? (range.commonAncestorContainer as HTMLElement)
          : range.commonAncestorContainer.parentElement;
      if (commonEl?.closest(".rg-user-msg")) {
        const frag = range.cloneContents();
        frag
          .querySelectorAll<HTMLElement>(".rg-slash-pill[data-slash-copy]")
          .forEach((pill) => {
            const copyToken = pill.getAttribute("data-slash-copy") || pill.textContent || "";
            pill.replaceWith(document.createTextNode(copyToken));
          });
        const text = frag.textContent || "";
        if (text) {
          e.preventDefault();
          e.clipboardData.setData("text/plain", text);
        }
      }
    }
  };

  const attachImageFiles = async (files: FileList | File[]) => {
    if (!client.saveComposerImage) return;
    let convId = state.activeConversationId;
    if (!convId) {
      convId = await createConversationForProject(state.activeProjectId);
    }
    const imgs = Array.from(files).filter((f) => f.type.startsWith("image/"));
    if (imgs.length === 0) return;
    for (const f of imgs) {
      try {
        const buf = new Uint8Array(await f.arrayBuffer());
        const att = await client.saveComposerImage(
          convId,
          f.name || "pasted.png",
          Array.from(buf),
        );
        if (!disposed) {
          const prev = state.pendingAttachmentsByConv[convId] || [];
          state = {
            ...state,
            pendingAttachmentsByConv: {
              ...state.pendingAttachmentsByConv,
              [convId]: [...prev, att],
            },
          };
        }
      } catch (err) {
        if (!disposed) {
          state = {
            ...state,
            lastErrorByConv: {
              ...state.lastErrorByConv,
              [convId]: err instanceof Error ? err.message : String(err),
            },
          };
        }
      }
    }
    if (!disposed) {
      refreshComposerMenusOnly();
    }
  };

  const onPaste = (e: ClipboardEvent) => {
    const dt = e.clipboardData;
    if (!dt || !dt.files || dt.files.length === 0) return;
    const hasImg = Array.from(dt.files).some((f) => f.type.startsWith("image/"));
    if (hasImg) {
      e.preventDefault();
      void attachImageFiles(dt.files);
    }
  };

  const onDragOver = (e: DragEvent) => {
    const rawTarget = e.target as HTMLElement | null;
    if (rawTarget?.closest(".rg-composer-box")) {
      e.preventDefault();
    }
  };

  const onDrop = (e: DragEvent) => {
    const rawTarget = e.target as HTMLElement | null;
    if (!rawTarget?.closest(".rg-composer-box")) return;
    const dt = e.dataTransfer;
    if (dt?.files && dt.files.length > 0) {
      const hasImg = Array.from(dt.files).some((f) => f.type.startsWith("image/"));
      if (hasImg) {
        e.preventDefault();
        void attachImageFiles(dt.files);
      }
    }
  };

  const onMouseDown = (e: MouseEvent) => {
    const rawTarget = e.target as HTMLElement | null;
    if (rawTarget?.closest("[data-action='resize-right-drawer']")) {
      e.preventDefault();
      draggingDrawer = true;
    }
  };

  const onDocMouseMove = (e: MouseEvent) => {
    if (!draggingDrawer) return;
    const nextWidth = Math.max(300, Math.min(820, window.innerWidth - e.clientX));
    pendingDrawerWidth = nextWidth;
    state = { ...state, rightDrawerWidth: nextWidth };
    const drawer = root.querySelector<HTMLElement>(".rg-drawer");
    if (drawer) {
      drawer.style.width = `${nextWidth}px`;
    }
    if (drawerResizeRaf === null && typeof requestAnimationFrame === "function") {
      drawerResizeRaf = requestAnimationFrame(() => {
        drawerResizeRaf = null;
        if (!disposed) {
          syncNativeWebPreviewVisibility();
        }
      });
    } else if (typeof requestAnimationFrame !== "function") {
      syncNativeWebPreviewVisibility();
    }
  };

  const onDocMouseUp = () => {
    if (!draggingDrawer) return;
    draggingDrawer = false;
    const finalWidth = pendingDrawerWidth ?? state.rightDrawerWidth;
    pendingDrawerWidth = null;
    if (drawerResizeRaf !== null && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(drawerResizeRaf);
      drawerResizeRaf = null;
    }
    syncNativeWebPreviewVisibility();
    if (finalWidth && finalWidth !== state.settings.right_drawer_width) {
      void saveAndApplySettings({
        ...state.settings,
        right_drawer_width: finalWidth,
      }).catch(() => {});
    }
  };

  const onWinResize = () => {
    if (disposed) return;
    if (winResizeTimer !== null) clearTimeout(winResizeTimer);
    winResizeTimer = setTimeout(() => {
      winResizeTimer = null;
      if (!disposed) {
        syncNativeWebPreviewVisibility();
      }
    }, 80);
  };

  if (client.onWebPreviewNav) {
    void client.onWebPreviewNav((navUrl) => {
      if (!disposed && state.webPreview) {
        state = {
          ...state,
          webPreview: {
            ...state.webPreview,
            url: navUrl,
            draftUrl: navUrl,
          },
        };
        const urlInp = root.querySelector<HTMLInputElement>("#right-web-url-input");
        if (urlInp && document.activeElement !== urlInp) {
          urlInp.value = navUrl;
        }
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenWebNav = fn;
      }
    });
  }

  root.addEventListener("click", onClick);
  root.addEventListener("input", onInput);
  root.addEventListener("change", onChange);
  root.addEventListener("mouseover", onMouseOver);
  root.addEventListener("mousedown", onMouseDown);
  root.addEventListener("paste", onPaste);
  root.addEventListener("dragover", onDragOver);
  root.addEventListener("drop", onDrop);
  root.addEventListener("copy", onCopyOrCut);
  root.addEventListener("cut", onCopyOrCut);
  root.addEventListener("scroll", onScrollCapture, { capture: true, passive: true });
  document.addEventListener("click", onDocClick);
  document.addEventListener("mousemove", onDocMouseMove);
  document.addEventListener("mouseup", onDocMouseUp);
  window.addEventListener("keydown", onKeyDown);
  window.addEventListener("resize", onWinResize);

  let livePollBusy = false;
  const livePollTimerId =
    client.pollAntigravityLive
      ? setInterval(() => {
          if (
            disposed ||
            livePollBusy ||
            (typeof document !== "undefined" &&
              document.visibilityState === "hidden")
          ) {
            return;
          }
          livePollBusy = true;
          const polledConvId = state.activeConversationId;
          void client
            .pollAntigravityLive!(polledConvId)
            .then((update) => {
              if (disposed || !update.changed) {
                return;
              }
              let sidebarDirty = false;
              let chatDirty = false;
              const prevConvs = state.conversations;
              const prevActiveRunning = polledConvId
                ? isConvRunning(polledConvId)
                : false;

              if (update.projects) {
                state = { ...state, projects: update.projects };
                sidebarDirty = true;
              }
              if (update.conversations) {
                state = { ...state, conversations: update.conversations };
                reconcileExternalRunningState(prevConvs, update.conversations);
                sidebarDirty = true;
              }

              if (
                update.active_transcript &&
                polledConvId &&
                polledConvId === state.activeConversationId &&
                !state.inFlightByConv[polledConvId]
              ) {
                const prevTr = state.transcripts[polledConvId];
                const nextTr = prevTr
                  ? mergeLatestTranscriptTail(prevTr, update.active_transcript)
                  : update.active_transcript;
                if (
                  !prevTr ||
                  JSON.stringify(prevTr.turns) !== JSON.stringify(nextTr.turns)
                ) {
                  const nextLast = nextTr.turns[nextTr.turns.length - 1];
                  const convStillRunning = state.conversations.some(
                    (c) => c.local_id === polledConvId && c.is_running,
                  );
                  state = {
                    ...state,
                    ...(convStillRunning && nextLast
                      ? {
                          turnStartedAtByConv: {
                            ...state.turnStartedAtByConv,
                            [polledConvId]: nextLast.created_at_ms,
                          },
                        }
                      : {}),
                    transcripts: {
                      ...state.transcripts,
                      [polledConvId]: nextTr,
                    },
                  };
                  const prevLast = prevTr?.turns[prevTr.turns.length - 1];
                  if (
                    prevTr &&
                    nextLast &&
                    prevLast?.turn_id === nextLast.turn_id &&
                    prevTr.turns.length === nextTr.turns.length
                  ) {
                    refreshTurnInChatDom(polledConvId, nextLast.turn_id);
                  } else {
                    chatDirty = true;
                  }
                }
              }

              const nextActiveRunning = polledConvId
                ? isConvRunning(polledConvId)
                : false;
              if (prevActiveRunning !== nextActiveRunning && !chatDirty) {
                const curTurns = polledConvId
                  ? state.transcripts[polledConvId]?.turns ?? []
                  : [];
                const lastTurn = curTurns[curTurns.length - 1];
                if (polledConvId && lastTurn) {
                  refreshTurnInChatDom(polledConvId, lastTurn.turn_id);
                } else {
                  chatDirty = true;
                }
              }

              if (sidebarDirty) {
                refreshSidebarOnly();
              }
              if (chatDirty) {
                refreshChatAreaOnly();
              } else {
                syncLiveElapsedTimer();
              }
            })
            .catch(() => {
              // ignore transient poll errors when Antigravity DB locks briefly
            })
            .finally(() => {
              livePollBusy = false;
            });
        }, 1500)
      : null;

  const ageTickId = setInterval(() => {
    if (
      disposed ||
      (typeof document !== "undefined" && document.visibilityState === "hidden")
    ) {
      return;
    }
    const nowMs = Date.now();
    const ageNodes = root.querySelectorAll<HTMLElement>(".rg-conv-age[data-age-ts]");
    ageNodes.forEach((node) => {
      const ts = Number(node.getAttribute("data-age-ts") || "0");
      if (ts > 0) {
        const nextAge = formatRelativeAge(ts, nowMs);
        if (node.textContent !== nextAge) {
          node.textContent = nextAge;
        }
      }
    });
  }, 30_000);

  return () => {
    disposed = true;
    clearInterval(ageTickId);
    if (livePollTimerId !== null) {
      clearInterval(livePollTimerId);
    }
    if (liveElapsedTimerId !== null) {
      clearInterval(liveElapsedTimerId);
      liveElapsedTimerId = null;
    }
    if (fileLookupTimer) {
      clearTimeout(fileLookupTimer);
      fileLookupTimer = null;
    }
    batcher.cancel();
    if (webStageObserver) {
      webStageObserver.disconnect();
      webStageObserver = null;
    }
    if (unlistenWebNav) {
      unlistenWebNav();
      unlistenWebNav = null;
    }
    if (winResizeTimer !== null) {
      clearTimeout(winResizeTimer);
      winResizeTimer = null;
    }
    if (drawerResizeRaf !== null && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(drawerResizeRaf);
      drawerResizeRaf = null;
    }
    if (state.webPreview && typeof client.webPreviewControl === "function") {
      void client.webPreviewControl("close").catch(() => {});
    }
    unlisten();
    root.removeEventListener("click", onClick);
    root.removeEventListener("input", onInput);
    root.removeEventListener("change", onChange);
    root.removeEventListener("mouseover", onMouseOver);
    root.removeEventListener("mousedown", onMouseDown);
    root.removeEventListener("paste", onPaste);
    root.removeEventListener("dragover", onDragOver);
    root.removeEventListener("drop", onDrop);
    root.removeEventListener("copy", onCopyOrCut);
    root.removeEventListener("cut", onCopyOrCut);
    root.removeEventListener("scroll", onScrollCapture, true);
    document.removeEventListener("click", onDocClick);
    document.removeEventListener("mousemove", onDocMouseMove);
    document.removeEventListener("mouseup", onDocMouseUp);
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("resize", onWinResize);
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
