import type {
  AgyHealth,
  AppSettings,
  ConversationMeta,
  FrontendStreamEvent,
  GitDiffSummary,
  ModelEntry,
  Project,
  QuotaSnapshot,
  RemoteControlStatus,
  Transcript,
} from "./types";

export type SettingsTab = "general" | "models" | "storage" | "projects" | "about";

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
  loadingTranscriptId: string | null;
  gitDiff: GitDiffSummary | null;
  inFlightByConv: Record<string, boolean>;
  queuedPromptsByConv: Record<string, string[]>;
  lastErrorByConv: Record<string, string | null>;
  dismissedDenialTurns: Record<string, boolean>;
  sidebarCollapsed: boolean;
  settingsOpen: boolean;
  settingsTab: SettingsTab;
  diffDrawerOpen: boolean;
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
      sandbox_enabled: false,
      remote_control_on_session: false,
      interface_layout: "software-engineering",
      queue_mode: "queue",
      send_key: "enter",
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
    },
    remoteStatus: null,
    usageSnapshot: null,
    loadingTranscriptId: null,
    gitDiff: null,
    inFlightByConv: {},
    queuedPromptsByConv: {},
    lastErrorByConv: {},
    dismissedDenialTurns: {},
    sidebarCollapsed: false,
    settingsOpen: false,
    settingsTab: "general",
    diffDrawerOpen: false,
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
