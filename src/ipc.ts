import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AgyHealth,
  AntigravityUpdateStatus,
  AppSettings,
  BootstrapState,
  ComposerImageAttachment,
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
  ViewerPayload,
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
  getConversationTranscriptPage?(
    localId: string,
    limit?: number,
    beforeTurnId?: string | null,
    beforeCreatedAtMs?: number | null,
  ): Promise<Transcript>;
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
  getCustomizations?(
    forceRefresh?: boolean,
    projectId?: string | null,
  ): Promise<CustomizationsSnapshot>;
  toggleAgyPlugin?(
    pluginName: string,
    enabled: boolean,
  ): Promise<CustomizationsSnapshot>;
  manageAgyPlugin?(
    op: "install" | "uninstall" | "validate",
    target: string,
  ): Promise<{ snapshot: CustomizationsSnapshot | null; output: string }>;
  manageAgyMcp?(
    op: "add" | "remove" | "enable" | "disable",
    params: {
      name: string;
      transport?: string;
      target?: string;
      args?: string[];
      env?: string[];
    },
  ): Promise<CustomizationsSnapshot>;
  importUserSkill?(sourcePath: string): Promise<CustomizationsSnapshot>;
  createUserSkill?(
    name: string,
    description: string,
    instructions: string,
  ): Promise<CustomizationsSnapshot>;
  removeUserSkill?(name: string): Promise<CustomizationsSnapshot>;
  pickSkillImportDialog?(directoryMode: boolean): Promise<string | null>;
  checkAntigravityUpdates?(): Promise<AntigravityUpdateStatus>;
  runAntigravityCliUpdate?(
    action: "update-cli" | "restart-server" | "install-cli",
  ): Promise<AntigravityUpdateStatus>;
  gitFileAction?(
    projectId: string | null,
    action: "stage" | "unstage" | "discard" | "stage-all" | "unstage-all" | "commit",
    relPath?: string | null,
    commitMessage?: string | null,
  ): Promise<GitDiffSummary>;
  exportTranscriptMarkdown?(
    defaultFilename: string,
    content: string,
  ): Promise<string | null>;
  forkConversation?(localId: string): Promise<ConversationMeta>;
  updateConversationExtra?(
    localId: string,
    additionalDirs: string[],
    agent: string | null,
  ): Promise<ConversationMeta>;
  openLocalPathViewer?(
    projectId: string | null,
    target: string,
  ): Promise<ViewerPayload>;
  openLocalPathExternally?(
    projectId: string | null,
    target: string,
  ): Promise<void>;
  saveComposerImage?(
    convId: string,
    filename: string,
    bytes: number[],
  ): Promise<ComposerImageAttachment>;
  openWebPreview?(
    url: string,
    x: number,
    y: number,
    width: number,
    height: number,
  ): Promise<string>;
  updateWebPreviewBounds?(
    x: number,
    y: number,
    width: number,
    height: number,
    visible: boolean,
  ): Promise<void>;
  setWebPreviewVisible?(visible: boolean): Promise<void>;
  webPreviewControl?(
    action: "reload" | "back" | "forward" | "close",
  ): Promise<void>;
  onWebPreviewNav?(handler: (url: string) => void): Promise<() => void>;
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
  readSkillPreview?(
    skillName: string,
    projectId?: string | null,
  ): Promise<FilePreviewContent>;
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
    getConversationTranscriptPage: (
      localId,
      limit,
      beforeTurnId,
      beforeCreatedAtMs,
    ) =>
      invoke<Transcript>("get_conversation_transcript_page", {
        localId,
        limit: limit ?? 25,
        beforeTurnId: beforeTurnId ?? null,
        beforeCreatedAtMs: beforeCreatedAtMs ?? null,
      }),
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
    getCustomizations: (forceRefresh, projectId) =>
      invoke<CustomizationsSnapshot>("get_customizations_cmd", {
        forceRefresh: forceRefresh ?? false,
        projectId: projectId ?? null,
      }),
    toggleAgyPlugin: (pluginName, enabled) =>
      invoke<CustomizationsSnapshot>("toggle_agy_plugin_cmd", {
        pluginName,
        enabled,
      }),
    manageAgyPlugin: (op, target) =>
      invoke<{ snapshot: CustomizationsSnapshot | null; output: string }>(
        "manage_agy_plugin_cmd",
        { op, target },
      ),
    manageAgyMcp: (op, params) =>
      invoke<CustomizationsSnapshot>("manage_agy_mcp_cmd", {
        op,
        name: params.name,
        transport: params.transport ?? null,
        target: params.target ?? null,
        args: params.args ?? [],
        env: params.env ?? [],
      }),
    importUserSkill: (sourcePath) =>
      invoke<CustomizationsSnapshot>("import_user_skill_cmd", { sourcePath }),
    createUserSkill: (name, description, instructions) =>
      invoke<CustomizationsSnapshot>("create_user_skill_cmd", {
        name,
        description,
        instructions,
      }),
    removeUserSkill: (name) =>
      invoke<CustomizationsSnapshot>("remove_user_skill_cmd", { name }),
    async pickSkillImportDialog(directoryMode) {
      if (!isTauriRuntime()) {
        return window.prompt(
          directoryMode
            ? "Enter path to skill folder:"
            : "Enter path to .zip or SKILL.md:",
        );
      }
      const picked = await openDialog({
        directory: directoryMode,
        multiple: false,
        title: directoryMode
          ? "Select Skill Folder (containing SKILL.md)"
          : "Select Skill (.zip or SKILL.md)",
        filters: directoryMode
          ? undefined
          : [{ name: "Skills", extensions: ["zip", "md", "markdown"] }],
      });
      return typeof picked === "string" ? picked : null;
    },
    checkAntigravityUpdates: () =>
      invoke<AntigravityUpdateStatus>("check_antigravity_updates_cmd"),
    runAntigravityCliUpdate: (action) =>
      invoke<AntigravityUpdateStatus>("run_antigravity_cli_update_cmd", {
        action,
      }),
    gitFileAction: (projectId, action, relPath, commitMessage) =>
      invoke<GitDiffSummary>("git_file_action_cmd", {
        projectId,
        action,
        relPath: relPath ?? null,
        commitMessage: commitMessage ?? null,
      }),
    async exportTranscriptMarkdown(defaultFilename, content) {
      if (!isTauriRuntime()) {
        return null;
      }
      const dest = await saveDialog({
        defaultPath: defaultFilename,
        filters: [{ name: "Markdown", extensions: ["md"] }],
        title: "Export Conversation as Markdown",
      });
      if (!dest) return null;
      return invoke<string>("export_markdown_file_cmd", { destPath: dest, content });
    },
    forkConversation: (localId) =>
      invoke<ConversationMeta>("fork_conversation_cmd", { localId }),
    updateConversationExtra: (localId, additionalDirs, agent) =>
      invoke<ConversationMeta>("update_conversation_extra_cmd", {
        localId,
        additionalDirs,
        agent,
      }),
    openLocalPathViewer: (projectId, target) =>
      invoke<ViewerPayload>("open_local_path_viewer_cmd", {
        projectId,
        target,
      }),
    openLocalPathExternally: (projectId, target) =>
      invoke<void>("open_local_path_externally_cmd", {
        projectId,
        target,
      }),
    saveComposerImage: (convId, filename, bytes) =>
      invoke<ComposerImageAttachment>("save_composer_image_cmd", {
        convId,
        filename,
        bytes,
      }),
    openWebPreview: (url, x, y, width, height) =>
      invoke<string>("open_web_preview_cmd", { url, x, y, width, height }),
    updateWebPreviewBounds: (x, y, width, height, visible) =>
      invoke<void>("update_web_preview_bounds_cmd", {
        x,
        y,
        width,
        height,
        visible,
      }),
    setWebPreviewVisible: (visible) =>
      invoke<void>("set_web_preview_visible_cmd", { visible }),
    webPreviewControl: (action) =>
      invoke<void>("web_preview_control_cmd", { action }),
    async onWebPreviewNav(handler) {
      if (!isTauriRuntime()) {
        return () => {};
      }
      return listen<string>("rg://web-preview-nav", (ev) =>
        handler(ev.payload),
      );
    },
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
    readSkillPreview: (skillName, projectId) =>
      invoke<FilePreviewContent>("read_skill_preview_cmd", {
        skillName,
        projectId: projectId ?? null,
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
