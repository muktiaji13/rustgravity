import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AgyHealth,
  AppSettings,
  BootstrapState,
  ConversationMeta,
  ConversationOverview,
  CustomizationsSnapshot,
  ExecutionMode,
  FilePreviewContent,
  FrontendStreamEvent,
  GitDiffSummary,
  LiveAntigravityUpdate,
  ModelEntry,
  Project,
  QuotaSnapshot,
  RemoteControlStatus,
  SyncStateResult,
  TokenAnalyticsSnapshot,
  Transcript,
  UndoTurnResult,
} from "./types";

export interface ApiClient {
  getBootstrapState(): Promise<BootstrapState>;
  syncAntigravityState?(): Promise<SyncStateResult>;
  pollAntigravityLive?(
    activeLocalId: string | null,
  ): Promise<LiveAntigravityUpdate>;
  probeAgyHealth?(): Promise<AgyHealth>;
  startAgyLogin?(): Promise<string>;
  completeAgyLogin?(code: string): Promise<AgyHealth>;
  cancelAgyLogin?(): Promise<void>;
  saveAppSettings(settings: AppSettings): Promise<AppSettings>;
  addProjectFolder(path: string): Promise<Project>;
  pickProjectFolderDialog(): Promise<string | null>;
  pickContextFileDialog(defaultDir?: string | null): Promise<string | null>;
  openExternalUrl(url: string): Promise<void>;
  removeProjectFolder(projectId: string): Promise<void>;
  createNewConversation(params: {
    projectId: string | null;
    title?: string;
    model?: string;
    effort?: string;
    mode?: ExecutionMode;
  }): Promise<ConversationMeta>;
  renameConversation(localId: string, title: string): Promise<ConversationMeta>;
  togglePinConversation(localId: string): Promise<ConversationMeta>;
  updateConversationConfig(
    localId: string,
    model: string,
    effort: string,
    mode: ExecutionMode,
  ): Promise<ConversationMeta>;
  deleteConversation(localId: string): Promise<void>;
  getConversationTranscript(localId: string): Promise<Transcript>;
  undoConversationTurn?(
    localId: string,
    turnId: string,
    userText: string,
  ): Promise<UndoTurnResult>;
  syncIdeConversationSnapshot?(localId: string): Promise<Transcript>;
  prewarmSession?(localId: string): Promise<void>;
  sendChatMessage(localId: string, prompt: string): Promise<string>;
  stopChatGeneration(localId: string): Promise<void>;
  retryTurnWithMode(localId: string, mode: ExecutionMode): Promise<string>;
  listProjectFiles(
    projectId: string | null,
    query?: string,
    limit?: number,
  ): Promise<string[]>;
  getProjectGitDiff(
    projectId: string | null,
    fileFilter?: string | null,
  ): Promise<GitDiffSummary>;
  refreshModels(): Promise<ModelEntry[]>;
  remoteControl(action: "status" | "start" | "stop"): Promise<RemoteControlStatus>;
  setRemoteDeviceName?(name: string): Promise<RemoteControlStatus>;
  refreshUsageSnapshot?(): Promise<QuotaSnapshot>;
  getUsage(): Promise<string>;
  conversationsMaintenance(action: "list" | "compact"): Promise<string>;
  logoutAgy?(): Promise<AgyHealth>;
  getTokenAnalytics?(): Promise<TokenAnalyticsSnapshot>;
  getCustomizations?(forceRefresh?: boolean): Promise<CustomizationsSnapshot>;
  toggleAgyPlugin?(
    pluginName: string,
    enabled: boolean,
  ): Promise<CustomizationsSnapshot>;
  clearLocalCaches?(): Promise<void>;
  getConversationOverview?(localId: string): Promise<ConversationOverview>;
  readConversationBrainItem?(
    localId: string,
    kind: "artifact" | "task",
    filename: string,
  ): Promise<FilePreviewContent>;
  readProjectFile?(
    projectId: string | null,
    relPath: string,
  ): Promise<FilePreviewContent>;
  readSkillPreview?(skillName: string): Promise<FilePreviewContent>;
  onStreamEvent(
    handler: (event: FrontendStreamEvent) => void,
  ): Promise<() => void>;
}

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function createTauriApiClient(): ApiClient {
  return {
    getBootstrapState: () => invoke<BootstrapState>("get_bootstrap_state"),
    syncAntigravityState: () =>
      invoke<SyncStateResult>("sync_antigravity_state_cmd"),
    pollAntigravityLive: (activeLocalId) =>
      invoke<LiveAntigravityUpdate>("poll_antigravity_live_cmd", {
        activeLocalId,
      }),
    probeAgyHealth: () => invoke<AgyHealth>("probe_agy_health_cmd"),
    startAgyLogin: () => invoke<string>("start_agy_login_cmd"),
    completeAgyLogin: (code) =>
      invoke<AgyHealth>("complete_agy_login_cmd", { code }),
    cancelAgyLogin: () => invoke<void>("cancel_agy_login_cmd"),
    saveAppSettings: (settings) =>
      invoke<AppSettings>("save_app_settings", { settings }),
    addProjectFolder: (path) =>
      invoke<Project>("add_project_folder", { path }),
    async pickProjectFolderDialog() {
      if (!isTauriRuntime()) {
        return window.prompt("Enter project directory path:");
      }
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: "Add Project Workspace Folder",
      });
      return typeof picked === "string" ? picked : null;
    },
    async pickContextFileDialog(defaultDir) {
      if (!isTauriRuntime()) {
        return window.prompt("Enter file path to attach:");
      }
      const picked = await openDialog({
        directory: false,
        multiple: false,
        defaultPath: defaultDir || undefined,
        title: "Attach File Reference",
      });
      return typeof picked === "string" ? picked : null;
    },
    async openExternalUrl(url) {
      if (isTauriRuntime()) {
        await openUrl(url);
      } else {
        window.open(url, "_blank", "noopener,noreferrer");
      }
    },
    removeProjectFolder: (projectId) =>
      invoke<void>("remove_project_folder", { projectId }),
    createNewConversation: ({ projectId, title, model, effort, mode }) =>
      invoke<ConversationMeta>("create_new_conversation", {
        projectId,
        title,
        model,
        effort,
        mode,
      }),
    renameConversation: (localId, title) =>
      invoke<ConversationMeta>("rename_conversation", { localId, title }),
    togglePinConversation: (localId) =>
      invoke<ConversationMeta>("toggle_pin_conversation", { localId }),
    updateConversationConfig: (localId, model, effort, mode) =>
      invoke<ConversationMeta>("update_conversation_config", {
        localId,
        model,
        effort,
        mode,
      }),
    deleteConversation: (localId) =>
      invoke<void>("delete_conversation_cmd", { localId }),
    getConversationTranscript: (localId) =>
      invoke<Transcript>("get_conversation_transcript", { localId }),
    undoConversationTurn: (localId, turnId, userText) =>
      invoke<UndoTurnResult>("undo_conversation_turn_cmd", {
        localId,
        turnId,
        userText,
      }),
    syncIdeConversationSnapshot: (localId) =>
      invoke<Transcript>("sync_ide_conversation_snapshot_cmd", { localId }),
    prewarmSession: (localId) =>
      invoke<void>("prewarm_session_cmd", { localId }),
    sendChatMessage: (localId, prompt) =>
      invoke<string>("send_chat_message", { localId, prompt }),
    stopChatGeneration: (localId) =>
      invoke<void>("stop_chat_generation", { localId }),
    retryTurnWithMode: (localId, mode) =>
      invoke<string>("retry_turn_with_mode", { localId, mode }),
    listProjectFiles: (projectId, query, limit) =>
      invoke<string[]>("list_project_files", { projectId, query, limit }),
    getProjectGitDiff: (projectId, fileFilter) =>
      invoke<GitDiffSummary>("get_project_git_diff", {
        projectId,
        fileFilter: fileFilter ?? null,
      }),
    refreshModels: () => invoke<ModelEntry[]>("refresh_models_cmd"),
    remoteControl: (action) =>
      invoke<RemoteControlStatus>("remote_control_cmd", { action }),
    setRemoteDeviceName: (name) =>
      invoke<RemoteControlStatus>("set_remote_device_name_cmd", { name }),
    refreshUsageSnapshot: () =>
      invoke<QuotaSnapshot>("refresh_usage_snapshot_cmd"),
    getUsage: () => invoke<string>("get_usage_cmd"),
    conversationsMaintenance: (action) =>
      invoke<string>("conversations_maintenance_cmd", { action }),
    logoutAgy: () => invoke<AgyHealth>("logout_agy_cmd"),
    getTokenAnalytics: () =>
      invoke<TokenAnalyticsSnapshot>("get_token_analytics_cmd"),
    getCustomizations: (forceRefresh) =>
      invoke<CustomizationsSnapshot>("get_customizations_cmd", {
        forceRefresh: forceRefresh ?? false,
      }),
    toggleAgyPlugin: (pluginName, enabled) =>
      invoke<CustomizationsSnapshot>("toggle_agy_plugin_cmd", {
        pluginName,
        enabled,
      }),
    clearLocalCaches: () => invoke<void>("clear_local_caches_cmd"),
    getConversationOverview: (localId) =>
      invoke<ConversationOverview>("get_conversation_overview_cmd", {
        localId,
      }),
    readConversationBrainItem: (localId, kind, filename) =>
      invoke<FilePreviewContent>("read_conversation_brain_item_cmd", {
        localId,
        kind,
        filename,
      }),
    readProjectFile: (projectId, relPath) =>
      invoke<FilePreviewContent>("read_project_file_cmd", {
        projectId,
        relPath,
      }),
    readSkillPreview: (skillName) =>
      invoke<FilePreviewContent>("read_skill_preview_cmd", {
        skillName,
      }),
    async onStreamEvent(handler) {
      if (!isTauriRuntime()) {
        return () => {};
      }
      const unlisten = await listen<FrontendStreamEvent>("agy://stream", (ev) => {
        handler(ev.payload);
      });
      return unlisten;
    },
  };
}
