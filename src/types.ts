export type ExecutionMode = "request-review" | "accept-edits" | "plan" | "turbo";
export type QueueMode = "queue" | "immediate";
export type SendKey = "enter" | "ctrl-enter";
export type InterfaceLayout = "software-engineering" | "knowledge-work";
export type StepStatus = "active" | "done" | "error";
export type StepKind =
  | "user-input"
  | "thinking"
  | "agent-response"
  | "tool"
  | "permission-denied";

export interface AppSettings {
  agy_path: string | null;
  data_dir: string;
  default_model: string;
  default_effort: string;
  default_mode: ExecutionMode;
  remote_mode?: ExecutionMode;
  sandbox_enabled: boolean;
  remote_control_on_session: boolean;
  prevent_sleep?: boolean;
  auto_prewarm?: boolean;
  interface_layout: InterfaceLayout;
  queue_mode: QueueMode;
  send_key: SendKey;
  conversation_steps?: "default" | "verbose";
  theme_mode?: "system" | "light" | "dark";
  contrast?: "default" | "strong";
  font_family?: "inter" | "google-sans" | "jetbrains-mono";
  font_size?: number;
  theme_preset?: string;
  custom_bg?: string;
  custom_fg?: string;
  custom_accent?: string;
  notifications_enabled?: boolean;
  sound_enabled?: boolean;
  sound_volume?: number;
  link_open_mode?: "side-panel" | "external" | "copy-only";
  download_dir?: string;
  browser_allowed_domains?: string;
  profile_display_name?: string;
  telemetry_enabled?: boolean;
  marketing_emails?: boolean;
  right_drawer_width?: number;
}

export interface Project {
  id: string;
  name: string;
  path: string;
  created_at_ms: number;
}

export interface UsageStats {
  input_tokens: number;
  output_tokens: number;
  thinking_tokens: number;
  cache_read_tokens: number;
  total_tokens: number;
}

export interface ConversationMeta {
  local_id: string;
  agy_conversation_id: string | null;
  project_id: string | null;
  title: string;
  pinned: boolean;
  created_at_ms: number;
  updated_at_ms: number;
  model: string;
  effort: string;
  mode: ExecutionMode;
  last_usage: UsageStats | null;
  is_running?: boolean;
  title_source?: string;
  additional_dirs?: string[];
  agent?: string | null;
}

export interface StepRecord {
  step_index: number;
  kind: StepKind;
  status: StepStatus;
  text: string;
  tool_name: string | null;
  tool_params_json: string | null;
  tool_output?: string | null;
  error_message: string | null;
  duration_seconds: number | null;
}

export interface TurnRecord {
  turn_id: string;
  user_text: string;
  created_at_ms: number;
  steps: StepRecord[];
  usage: UsageStats | null;
  denied_actions: string[];
}

export interface Transcript {
  local_id: string;
  turns: TurnRecord[];
  has_more_older?: boolean;
  total_turns?: number;
  oldest_loaded_index?: number;
}

export interface ModelEntry {
  id: string;
  display_name: string;
  family_label: string;
  effort: string | null;
}

export interface AgyHealth {
  found: boolean;
  binary_path: string | null;
  version: string | null;
  install_hint: string;
  authenticated?: boolean;
  account_email?: string | null;
  detected_name?: string | null;
  avatar_url?: string | null;
  plan_label?: string | null;
}

export interface RemoteControlStatus {
  running: boolean;
  raw_output: string;
  instance_name?: string | null;
  signed_in_email?: string | null;
  remote_id?: string | null;
  remote_url?: string | null;
}

export interface GitFileChange {
  status: string;
  path: string;
}

export interface GitDiffSummary {
  files: GitFileChange[];
  diff_text: string;
  is_git_repo: boolean;
}

export interface QuotaBucket {
  id: string;
  name: string;
  description: string;
  window: string;
  remaining_fraction: number;
  reset_time: string | null;
  disabled: boolean;
}

export interface QuotaGroup {
  name: string;
  description: string;
  buckets: QuotaBucket[];
}

export interface QuotaSnapshot {
  fetched_at_ms: number;
  description: string;
  groups: QuotaGroup[];
  raw_text: string;
}

export interface SyncStateResult {
  projects: Project[];
  conversations: ConversationMeta[];
}

export interface BootstrapState {
  settings: AppSettings;
  projects: Project[];
  conversations: ConversationMeta[];
  models: ModelEntry[];
  agy_health: AgyHealth;
  cached_usage?: QuotaSnapshot | null;
}

export interface TokenWindowTotals {
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  direct_io_tokens: number;
}

export interface ModelTokenRow {
  model: string;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  direct_io_tokens: number;
  share_fraction: number;
}

export interface TokenAnalyticsSnapshot {
  fetched_at_ms: number;
  scanned_conversations: number;
  last_24h: TokenWindowTotals;
  all_time: TokenWindowTotals;
  models: ModelTokenRow[];
}

export interface CustomizationSkillItem {
  name: string;
  description: string;
  scope: string;
  estimated_tokens: number;
  excluded?: boolean;
  path?: string;
}

export interface CustomizationRuleItem {
  name: string;
  scope: string;
  preview: string;
  estimated_tokens: number;
  path?: string;
}

export interface CustomizationWorkflowItem {
  name: string;
  description: string;
  scope: string;
  path: string;
  estimated_tokens: number;
}

export interface McpServerItem {
  name: string;
  transport: string;
  target: string;
  args: string[];
  enabled: boolean;
  source: string;
  config_path?: string;
}

export interface AgentItem {
  name: string;
  description: string;
}

export interface CustomizationPluginItem {
  name: string;
  version: string | null;
  description: string;
  source: string;
  enabled: boolean;
}

export interface CustomizationsSnapshot {
  rules_tokens: number;
  skills_tokens: number;
  mcp_tokens: number;
  token_budget: number;
  skills: CustomizationSkillItem[];
  rules: CustomizationRuleItem[];
  plugins: CustomizationPluginItem[];
  workflows?: CustomizationWorkflowItem[];
  mcp_servers?: McpServerItem[];
  agents?: AgentItem[];
}

export interface SubagentSummaryItem {
  conversation_id: string;
  title: string;
  agent_name: string;
  status: string;
  updated_at_ms: number;
}

export interface BrainTaskLogItem {
  id: string;
  filename: string;
  updated_at_ms: number;
  size_bytes: number;
  preview_line: string;
}

export interface BrainArtifactItem {
  filename: string;
  title: string;
  summary: string;
  updated_at_ms: number;
  is_markdown: boolean;
  full_path?: string;
  media_kind?: string;
}

export interface ConversationOverview {
  subagents: SubagentSummaryItem[];
  brain_tasks: BrainTaskLogItem[];
  artifacts: BrainArtifactItem[];
}

export interface FilePreviewContent {
  path: string;
  content: string;
  truncated: boolean;
  size_bytes: number;
}

export interface ViewerPayload {
  path: string;
  display_name: string;
  kind: "markdown" | "code" | "image" | "video" | "audio" | "pdf" | "binary";
  content: string;
  media_url: string | null;
  mime_type: string;
  size_bytes: number;
  truncated: boolean;
  start_line: number | null;
  end_line: number | null;
  project_rel_path: string | null;
}

export interface ComposerImageAttachment {
  path: string;
  display_name: string;
  media_url: string;
  size_bytes: number;
}

export interface AntigravityUpdateStatus {
  agy_found: boolean;
  agy_version: string | null;
  agy_path: string | null;
  agy_update_message: string;
  agy_update_available: boolean;
  server_running: boolean;
  server_version: string | null;
  server_needs_restart: boolean;
  rustgravity_current: string;
  rustgravity_latest: string | null;
  rustgravity_update_available: boolean;
  rustgravity_release_url: string | null;
  install_hint: string;
}

export interface UndoTurnResult {
  transcript: Transcript;
  restored_prompt: string;
}

export interface LiveAntigravityUpdate {
  changed: boolean;
  conversations: ConversationMeta[] | null;
  projects: Project[] | null;
  active_transcript: Transcript | null;
}

export interface ActiveBgTimer {
  id: string;
  label: string;
  duration_seconds?: number | null;
  cron_expression?: string | null;
  started_at_ms: number;
  fire_at_ms?: number | null;
}

export interface ActiveBgTask {
  task_id: string;
  tool_name: string;
  label: string;
  started_at_ms: number;
}

export interface BackgroundActivityState {
  timers: ActiveBgTimer[];
  tasks: ActiveBgTask[];
  holding: boolean;
}

export type FrontendStreamEvent =
  | {
      type: "turn_started";
      local_id: string;
      turn_id: string;
      pid: number;
      user_text?: string | null;
    }
  | {
      type: "session_bound";
      local_id: string;
      agy_conversation_id: string;
    }
  | {
      type: "conversation_updated";
      conversation: ConversationMeta;
    }
  | {
      type: "step_delta";
      local_id: string;
      turn_id: string;
      step: StepRecord;
      delta: string | null;
    }
  | {
      type: "turn_heartbeat";
      local_id: string;
      turn_id: string;
      idle_seconds: number;
      is_stalled: boolean;
    }
  | {
      type: "background_activity";
      local_id: string;
      timers: ActiveBgTimer[];
      tasks: ActiveBgTask[];
      holding: boolean;
    }
  | {
      type: "turn_finished";
      local_id: string;
      turn_id: string;
      status: string;
      usage: UsageStats | null;
      denied_actions: string[];
      error: string | null;
    };
