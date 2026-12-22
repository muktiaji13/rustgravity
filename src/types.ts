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
  sandbox_enabled: boolean;
  remote_control_on_session: boolean;
  interface_layout: InterfaceLayout;
  queue_mode: QueueMode;
  send_key: SendKey;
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
}

export interface RemoteControlStatus {
  running: boolean;
  raw_output: string;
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

export type FrontendStreamEvent =
  | {
      type: "turn_started";
      local_id: string;
      turn_id: string;
      pid: number;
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
      type: "turn_finished";
      local_id: string;
      turn_id: string;
      status: string;
      usage: UsageStats | null;
      denied_actions: string[];
      error: string | null;
    };
