import type {
  AgyHealth,
  AppSettings,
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

export type RightPanelTab = "review" | "files" | "tasks" | "artifacts";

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
  gitDiff: GitDiffSummary | null;
  inFlightByConv: Record<string, boolean>;
  queuedPromptsByConv: Record<string, string[]>;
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
  workspaceFiles: string[];
  filesFilterQuery: string;
  selectedFilePreview: FilePreviewContent | null;
  selectedTaskId: string | null;
  selectedTaskLogPreview: FilePreviewContent | null;
  selectedArtifactPreview: FilePreviewContent | null;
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
      auto_prewarm: true,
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
      link_open_mode: "external",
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
    gitDiff: null,
    inFlightByConv: {},
    queuedPromptsByConv: {},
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
    workspaceFiles: [],
    filesFilterQuery: "",
    selectedFilePreview: null,
    selectedTaskId: null,
    selectedTaskLogPreview: null,
    selectedArtifactPreview: null,
    overviewByConv: {},
    searchQuery: "",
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
  return `${days}d`;
}
