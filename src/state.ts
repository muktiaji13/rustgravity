import type {
  AgyHealth,
  AntigravityUpdateStatus,
  AppSettings,
  BackgroundActivityState,
  ComposerImageAttachment,
  ConversationMeta,
  ConversationOverview,
  CustomizationsSnapshot,
  FilePreviewContent,
  FrontendStreamEvent,
  GitDiffSummary,
  ModelEntry,
  Project,
  QuotaSnapshot,
  RemoteControlStatus,
  TokenAnalyticsSnapshot,
  Transcript,
} from "./types";
import type { ChatSearchState, QuickOpenModalState } from "./ui/quick_open";
import type { ViewerUiState, WebPreviewUiState } from "./ui/right_viewer";

export const DEFAULT_CHAT_PAGE_SIZE = 25;

export type SettingsTab =
  | "general"
  | "application"
  | "appearance"
  | "shortcuts"
  | "notifications"
  | "models"
  | "browser"
  | "conversations"
  | "projects"
  | "project-detail"
  | "account"
  | "storage"
  | "about";

export type RightPanelTab =
  | "review"
  | "files"
  | "tasks"
  | "artifacts"
  | "skill"
  | "viewer"
  | "web";

export interface SelectedSkillDocState {
  name: string;
  description: string;
  path: string;
  content: string;
  rawMode: boolean;
}

export interface PendingUndoConfirm {
  convId: string;
  turnId: string;
  userText: string;
  followingTurnsCount: number;
}

export interface AppState {
  settings: AppSettings;
  projects: Project[];
  conversations: ConversationMeta[];
  activeConversationId: string | null;
  activeProjectId: string | null;
  transcripts: Record<string, Transcript>;
  models: ModelEntry[];
  agyHealth: AgyHealth;
  remoteStatus: RemoteControlStatus | null;
  usageSnapshot: QuotaSnapshot | null;
  tokenAnalytics: TokenAnalyticsSnapshot | null;
  customizations: CustomizationsSnapshot | null;
  loadingTranscriptId: string | null;
  loadingOlderByConv: Record<string, boolean>;
  visibleTurnWindowByConv: Record<string, number>;
  gitDiff: GitDiffSummary | null;
  inFlightByConv: Record<string, boolean>;
  bgActivityByConv: Record<string, BackgroundActivityState>;
  stepStartedAtByKey: Record<string, number>;
  unreadByConv: Record<string, boolean>;
  turnStartedAtByConv: Record<string, number>;
  lastEventAtByConv: Record<string, number>;
  stalledByConv: Record<string, { idleSeconds: number; isStalled: boolean }>;
  queuedPromptsByConv: Record<string, string[]>;
  pendingAttachmentsByConv: Record<string, ComposerImageAttachment[]>;
  draftByConv: Record<string, string>;
  pendingNewDraft: string;
  stashedDraftsByConv: Record<string, string[]>;
  lastErrorByConv: Record<string, string | null>;
  dismissedDenialTurns: Record<string, boolean>;
  sidebarCollapsed: boolean;
  settingsOpen: boolean;
  remoteQrModalOpen: boolean;
  settingsTab: SettingsTab;
  selectedSettingsProjectId: string | null;
  shortcutsQuery: string;
  skillsQuery: string;
  convMenuOpen: boolean;
  overviewOpen: boolean;
  diffDrawerOpen: boolean;
  rightPanelTab: RightPanelTab;
  rightDrawerWidth: number;
  workspaceFiles: string[];
  filesFilterQuery: string;
  selectedFilePreview: FilePreviewContent | null;
  selectedTaskId: string | null;
  selectedTaskLogPreview: FilePreviewContent | null;
  selectedArtifactPreview: FilePreviewContent | null;
  selectedSkillPreview: SelectedSkillDocState | null;
  viewer: ViewerUiState | null;
  viewerHistory: ViewerUiState[];
  viewerHistoryIdx: number;
  webPreview: WebPreviewUiState | null;
  quickOpen: QuickOpenModalState;
  pendingUndoConfirm: PendingUndoConfirm | null;
  chatSearch: ChatSearchState;
  antigravityUpdate: AntigravityUpdateStatus | null;
  overviewByConv: Record<string, ConversationOverview>;
  searchQuery: string;
}

export function createInitialState(): AppState {
  return {
    settings: {
      agy_path: null,
      data_dir: "",
      default_model: "gemini-4-carbon-high",
      default_effort: "high",
      default_mode: "request-review",
      remote_mode: "request-review",
      sandbox_enabled: false,
      remote_control_on_session: false,
      prevent_sleep: false,
      auto_prewarm: false,
      interface_layout: "software-engineering",
      queue_mode: "queue",
      send_key: "enter",
      conversation_steps: "default",
      theme_mode: "dark",
      contrast: "default",
      font_family: "inter",
      font_size: 14,
      theme_preset: "default-dark",
      custom_bg: "#050608",
      custom_fg: "#e8eaed",
      custom_accent: "#3b82f6",
      notifications_enabled: true,
      sound_enabled: false,
      sound_volume: 80,
      link_open_mode: "side-panel",
      download_dir: "",
      browser_allowed_domains: "",
      profile_display_name: "",
      telemetry_enabled: false,
      marketing_emails: false,
    },
    projects: [],
    conversations: [],
    activeConversationId: null,
    activeProjectId: null,
    transcripts: {},
    models: [],
    agyHealth: {
      found: true,
      binary_path: null,
      version: null,
      install_hint: "curl -fsSL https://antigravity.google/cli/install.sh | bash",
      authenticated: true,
      account_email: null,
      detected_name: null,
      avatar_url: null,
      plan_label: null,
    },
    remoteStatus: null,
    usageSnapshot: null,
    tokenAnalytics: null,
    customizations: null,
    loadingTranscriptId: null,
    loadingOlderByConv: {},
    visibleTurnWindowByConv: {},
    gitDiff: null,
    inFlightByConv: {},
    bgActivityByConv: {},
    stepStartedAtByKey: {},
    unreadByConv: {},
    turnStartedAtByConv: {},
    lastEventAtByConv: {},
    stalledByConv: {},
    queuedPromptsByConv: {},
    pendingAttachmentsByConv: {},
    draftByConv: {},
    pendingNewDraft: "",
    stashedDraftsByConv: {},
    lastErrorByConv: {},
    dismissedDenialTurns: {},
    sidebarCollapsed: false,
    settingsOpen: false,
    remoteQrModalOpen: false,
    settingsTab: "general",
    selectedSettingsProjectId: null,
    shortcutsQuery: "",
    skillsQuery: "",
    convMenuOpen: false,
    overviewOpen: false,
    diffDrawerOpen: false,
    rightPanelTab: "review",
    rightDrawerWidth: 420,
    workspaceFiles: [],
    filesFilterQuery: "",
    selectedFilePreview: null,
    selectedTaskId: null,
    selectedTaskLogPreview: null,
    selectedArtifactPreview: null,
    selectedSkillPreview: null,
    viewer: null,
    viewerHistory: [],
    viewerHistoryIdx: -1,
    webPreview: null,
    quickOpen: { open: false, query: "", selectedIndex: 0, files: [] },
    pendingUndoConfirm: null,
    chatSearch: { open: false, query: "", matchIndices: [], activeMatch: 0 },
    antigravityUpdate: null,
    overviewByConv: {},
    searchQuery: "",
  };
}

function omitKey<T>(map: Record<string, T>, key: string): Record<string, T> {
  if (!(key in map)) {
    return map;
  }
  const next = { ...map };
  delete next[key];
  return next;
}

export function getActiveDraft(state: AppState): string {
  if (state.activeConversationId) {
    return state.draftByConv[state.activeConversationId] ?? "";
  }
  return state.pendingNewDraft;
}

export function setActiveDraft(state: AppState, text: string): AppState {
  if (state.activeConversationId) {
    const cid = state.activeConversationId;
    const nextDrafts =
      text.length > 0
        ? { ...state.draftByConv, [cid]: text }
        : omitKey(state.draftByConv, cid);
    return { ...state, draftByConv: nextDrafts };
  }
  return { ...state, pendingNewDraft: text };
}

function setConvDraft(state: AppState, convId: string, text: string): AppState {
  const nextDrafts =
    text.length > 0
      ? { ...state.draftByConv, [convId]: text }
      : omitKey(state.draftByConv, convId);
  return { ...state, draftByConv: nextDrafts };
}

export function pushStashedDraft(
  state: AppState,
  convId: string,
  draft: string,
): AppState {
  if (!draft.trim()) {
    return state;
  }
  const existing = state.stashedDraftsByConv[convId] || [];
  if (existing.length > 0 && existing[existing.length - 1] === draft) {
    return state;
  }
  return {
    ...state,
    stashedDraftsByConv: {
      ...state.stashedDraftsByConv,
      [convId]: [...existing, draft],
    },
  };
}

export function submitComposerPrompt(
  state: AppState,
  convId: string,
  text: string,
): { nextState: AppState; dispatchNow: string | null } {
  const trimmed = text.trim();
  if (!trimmed) {
    return { nextState: state, dispatchNow: null };
  }
  const isBusy = Boolean(state.inFlightByConv[convId]);
  if (isBusy && state.settings.queue_mode === "queue") {
    const existingQueue = state.queuedPromptsByConv[convId] || [];
    return {
      nextState: {
        ...state,
        queuedPromptsByConv: {
          ...state.queuedPromptsByConv,
          [convId]: [...existingQueue, trimmed],
        },
      },
      dispatchNow: null,
    };
  }

  return {
    nextState: {
      ...state,
      inFlightByConv: {
        ...state.inFlightByConv,
        [convId]: true,
      },
      unreadByConv: omitKey(state.unreadByConv, convId),
      turnStartedAtByConv: {
        ...state.turnStartedAtByConv,
        [convId]: Date.now(),
      },
      lastEventAtByConv: {
        ...state.lastEventAtByConv,
        [convId]: Date.now(),
      },
      stalledByConv: omitKey(state.stalledByConv, convId),
      lastErrorByConv: {
        ...state.lastErrorByConv,
        [convId]: null,
      },
    },
    dispatchNow: trimmed,
  };
}

export function onTurnFinishedDequeue(
  state: AppState,
  convId: string,
): { nextState: AppState; dispatchNext: string | null } {
  const queue = state.queuedPromptsByConv[convId] || [];
  if (queue.length === 0) {
    return {
      nextState: {
        ...state,
        inFlightByConv: {
          ...state.inFlightByConv,
          [convId]: false,
        },
        turnStartedAtByConv: omitKey(state.turnStartedAtByConv, convId),
        lastEventAtByConv: omitKey(state.lastEventAtByConv, convId),
        stalledByConv: omitKey(state.stalledByConv, convId),
      },
      dispatchNext: null,
    };
  }

  const [head, ...rest] = queue;
  return {
    nextState: {
      ...state,
      inFlightByConv: {
        ...state.inFlightByConv,
        [convId]: true,
      },
      turnStartedAtByConv: {
        ...state.turnStartedAtByConv,
        [convId]: Date.now(),
      },
      lastEventAtByConv: {
        ...state.lastEventAtByConv,
        [convId]: Date.now(),
      },
      stalledByConv: omitKey(state.stalledByConv, convId),
      queuedPromptsByConv: {
        ...state.queuedPromptsByConv,
        [convId]: rest,
      },
    },
    dispatchNext: head,
  };
}

export function removeQueuedPrompt(
  state: AppState,
  convId: string,
  index: number,
): AppState {
  const existing = state.queuedPromptsByConv[convId] || [];
  const next = existing.filter((_, idx) => idx !== index);
  return {
    ...state,
    queuedPromptsByConv: {
      ...state.queuedPromptsByConv,
      [convId]: next,
    },
  };
}

export function editQueuedPrompt(
  state: AppState,
  convId: string,
  index: number,
  currentDraft: string,
): { nextState: AppState; nextDraft: string | null } {
  const existing = state.queuedPromptsByConv[convId] || [];
  if (index < 0 || index >= existing.length) {
    return { nextState: state, nextDraft: null };
  }
  const target = existing[index];
  let nextState = removeQueuedPrompt(state, convId, index);
  if (currentDraft.trim().length > 0 && currentDraft.trim() !== target.trim()) {
    nextState = pushStashedDraft(nextState, convId, currentDraft);
  }
  nextState = setConvDraft(nextState, convId, target);
  return { nextState, nextDraft: target };
}

export function restorePromptOnUndo(
  state: AppState,
  convId: string,
  restoredPrompt: string,
  currentDraft: string,
): { nextState: AppState; nextDraft: string } {
  let nextState: AppState = {
    ...state,
    inFlightByConv: {
      ...state.inFlightByConv,
      [convId]: false,
    },
    turnStartedAtByConv: omitKey(state.turnStartedAtByConv, convId),
    lastEventAtByConv: omitKey(state.lastEventAtByConv, convId),
    stalledByConv: omitKey(state.stalledByConv, convId),
    unreadByConv: omitKey(state.unreadByConv, convId),
    lastErrorByConv: {
      ...state.lastErrorByConv,
      [convId]: null,
    },
  };
  if (
    currentDraft.trim().length > 0 &&
    currentDraft.trim() !== restoredPrompt.trim()
  ) {
    nextState = pushStashedDraft(nextState, convId, currentDraft);
  }
  nextState = setConvDraft(nextState, convId, restoredPrompt);
  return { nextState, nextDraft: restoredPrompt };
}

export function restoreStashedDraft(
  state: AppState,
  convId: string,
  currentDraft: string,
): { nextState: AppState; nextDraft: string } {
  const existing = state.stashedDraftsByConv[convId] || [];
  if (existing.length === 0) {
    return { nextState: state, nextDraft: currentDraft };
  }
  const restored = existing[existing.length - 1];
  const popped = existing.slice(0, -1);
  let nextState: AppState = {
    ...state,
    stashedDraftsByConv:
      popped.length > 0
        ? { ...state.stashedDraftsByConv, [convId]: popped }
        : omitKey(state.stashedDraftsByConv, convId),
  };
  if (
    currentDraft.trim().length > 0 &&
    currentDraft.trim() !== restored.trim()
  ) {
    nextState = pushStashedDraft(nextState, convId, currentDraft);
  }
  nextState = setConvDraft(nextState, convId, restored);
  return { nextState, nextDraft: restored };
}

export function discardStashedDraft(state: AppState, convId: string): AppState {
  const existing = state.stashedDraftsByConv[convId] || [];
  if (existing.length === 0) {
    return state;
  }
  const popped = existing.slice(0, -1);
  return {
    ...state,
    stashedDraftsByConv:
      popped.length > 0
        ? { ...state.stashedDraftsByConv, [convId]: popped }
        : omitKey(state.stashedDraftsByConv, convId),
  };
}

export function markConvUnreadOnFinish(
  state: AppState,
  convId: string,
  isActiveConv: boolean,
): AppState {
  if (isActiveConv) {
    return state;
  }
  return {
    ...state,
    unreadByConv: {
      ...state.unreadByConv,
      [convId]: true,
    },
  };
}

export function clearConvUnread(state: AppState, convId: string): AppState {
  if (!state.unreadByConv[convId]) {
    return state;
  }
  return {
    ...state,
    unreadByConv: omitKey(state.unreadByConv, convId),
  };
}

export function cleanupConvUiState(state: AppState, convId: string): AppState {
  return {
    ...state,
    pendingUndoConfirm:
      state.pendingUndoConfirm?.convId === convId
        ? null
        : state.pendingUndoConfirm,
    inFlightByConv: omitKey(state.inFlightByConv, convId),
    loadingOlderByConv: omitKey(state.loadingOlderByConv, convId),
    visibleTurnWindowByConv: omitKey(state.visibleTurnWindowByConv, convId),
    unreadByConv: omitKey(state.unreadByConv, convId),
    turnStartedAtByConv: omitKey(state.turnStartedAtByConv, convId),
    lastEventAtByConv: omitKey(state.lastEventAtByConv, convId),
    stalledByConv: omitKey(state.stalledByConv, convId),
    queuedPromptsByConv: omitKey(state.queuedPromptsByConv, convId),
    pendingAttachmentsByConv: omitKey(state.pendingAttachmentsByConv, convId),
    draftByConv: omitKey(state.draftByConv, convId),
    stashedDraftsByConv: omitKey(state.stashedDraftsByConv, convId),
    lastErrorByConv: omitKey(state.lastErrorByConv, convId),
  };
}

export function pushViewerHistoryState(
  state: AppState,
  nextViewer: ViewerUiState,
): AppState {
  const cur = state.viewerHistory[state.viewerHistoryIdx];
  const nextHistory =
    cur && cur.payload.path === nextViewer.payload.path
      ? state.viewerHistory.map((item, idx) =>
          idx === state.viewerHistoryIdx ? nextViewer : item,
        )
      : [
          ...state.viewerHistory.slice(0, state.viewerHistoryIdx + 1),
          nextViewer,
        ].slice(-30);
  const nextIdx =
    cur && cur.payload.path === nextViewer.payload.path
      ? state.viewerHistoryIdx
      : nextHistory.length - 1;
  return {
    ...state,
    viewer: nextViewer,
    viewerHistory: nextHistory,
    viewerHistoryIdx: nextIdx,
    diffDrawerOpen: true,
    rightPanelTab: "viewer",
    overviewOpen: false,
    convMenuOpen: false,
  };
}

export function prependOlderTranscriptPage(
  prev: Transcript | undefined,
  older: Transcript,
): Transcript {
  if (!prev || prev.turns.length === 0) {
    return older;
  }
  const olderIds = new Set(older.turns.map((t) => t.turn_id));
  const mergedTurns = [
    ...older.turns,
    ...prev.turns.filter((t) => !olderIds.has(t.turn_id)),
  ];
  return {
    local_id: prev.local_id,
    turns: mergedTurns,
    has_more_older: Boolean(older.has_more_older),
    total_turns: Math.max(
      prev.total_turns ?? 0,
      older.total_turns ?? 0,
      mergedTurns.length,
    ),
    oldest_loaded_index: older.oldest_loaded_index ?? 0,
  };
}

export function mergeLatestTranscriptTail(
  prev: Transcript | undefined,
  nextTail: Transcript,
): Transcript {
  if (!prev || prev.turns.length === 0) {
    return nextTail;
  }
  if (nextTail.turns.length === 0) {
    return nextTail;
  }
  const firstTail = nextTail.turns[0];
  let overlapIdx = prev.turns.findIndex((t) => t.turn_id === firstTail.turn_id);
  if (overlapIdx < 0) {
    overlapIdx = prev.turns.findIndex(
      (t) =>
        t.created_at_ms === firstTail.created_at_ms &&
        t.user_text.trim() === firstTail.user_text.trim(),
    );
  }
  if (overlapIdx < 0) {
    overlapIdx = prev.turns.findIndex(
      (t) => t.created_at_ms > firstTail.created_at_ms,
    );
  }
  if (overlapIdx <= 0) {
    if (overlapIdx < 0 && nextTail.has_more_older) {
      const merged = [...prev.turns, ...nextTail.turns];
      return {
        ...nextTail,
        turns: merged,
        has_more_older: Boolean(prev.has_more_older),
        oldest_loaded_index: prev.oldest_loaded_index ?? 0,
        total_turns: Math.max(nextTail.total_turns ?? 0, merged.length),
      };
    }
    return nextTail;
  }
  const preservedPrefix = prev.turns.slice(0, overlapIdx);
  const mergedTurns = [...preservedPrefix, ...nextTail.turns];
  return {
    local_id: nextTail.local_id,
    turns: mergedTurns,
    has_more_older: Boolean(prev.has_more_older),
    oldest_loaded_index: prev.oldest_loaded_index ?? 0,
    total_turns: Math.max(nextTail.total_turns ?? 0, mergedTurns.length),
  };
}

export function applyStreamEventToTranscript(
  transcript: Transcript,
  event: FrontendStreamEvent,
): Transcript {
  if (event.type === "conversation_updated") {
    return transcript;
  }
  if (event.local_id !== transcript.local_id) {
    return transcript;
  }
  if (event.type === "step_delta") {
    const turns = transcript.turns.map((turn) => {
      if (turn.turn_id !== event.turn_id) {
        return turn;
      }
      const steps = [...turn.steps];
      const idx = steps.findIndex(
        (s) =>
          s.step_index === event.step.step_index &&
          (s.kind === event.step.kind ||
            (s.kind === "tool" && event.step.kind === "permission-denied")),
      );
      if (idx >= 0) {
        steps[idx] = event.step;
      } else {
        steps.push(event.step);
      }
      return { ...turn, steps };
    });
    return { ...transcript, turns };
  }
  if (event.type === "turn_finished") {
    const turns = transcript.turns.map((turn) => {
      if (turn.turn_id !== event.turn_id) {
        return turn;
      }
      return {
        ...turn,
        usage: event.usage ?? turn.usage,
        denied_actions:
          event.denied_actions.length > 0 ? event.denied_actions : turn.denied_actions,
      };
    });
    return { ...transcript, turns };
  }
  return transcript;
}

export function formatRelativeAge(timestampMs: number, nowMs = Date.now()): string {
  if (!timestampMs || timestampMs <= 0) {
    return "";
  }
  const diffSec = Math.max(0, Math.floor((nowMs - timestampMs) / 1000));
  if (diffSec < 60) {
    return "now";
  }
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) {
    return `${mins}m`;
  }
  const hours = Math.floor(mins / 60);
  if (hours < 24) {
    return `${hours}h`;
  }
  const days = Math.floor(hours / 24);
  if (days < 7) {
    return `${days}d`;
  }
  if (days < 30) {
    return `${Math.max(1, Math.floor(days / 7))}w`;
  }
  if (days < 365) {
    return `${Math.max(1, Math.floor(days / 30))}mo`;
  }
  return `${Math.max(1, Math.floor(days / 365))}y`;
}
