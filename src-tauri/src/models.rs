use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExecutionMode {
    RequestReview,
    AcceptEdits,
    Plan,
    Turbo,
}

impl Default for ExecutionMode {
    fn default() -> Self {
        Self::RequestReview
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QueueMode {
    Queue,
    Immediate,
}

impl Default for QueueMode {
    fn default() -> Self {
        Self::Queue
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SendKey {
    Enter,
    CtrlEnter,
}

impl Default for SendKey {
    fn default() -> Self {
        Self::Enter
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InterfaceLayout {
    SoftwareEngineering,
    KnowledgeWork,
}

impl Default for InterfaceLayout {
    fn default() -> Self {
        Self::SoftwareEngineering
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub agy_path: Option<String>,
    pub data_dir: String,
    pub default_model: String,
    pub default_effort: String,
    pub default_mode: ExecutionMode,
    pub sandbox_enabled: bool,
    pub remote_control_on_session: bool,
    pub interface_layout: InterfaceLayout,
    pub queue_mode: QueueMode,
    pub send_key: SendKey,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            agy_path: None,
            data_dir: crate::storage::resolve_default_data_dir()
                .to_string_lossy()
                .to_string(),
            default_model: "gemini-4-carbon-high".to_string(),
            default_effort: "high".to_string(),
            default_mode: ExecutionMode::RequestReview,
            sandbox_enabled: false,
            remote_control_on_session: false,
            interface_layout: InterfaceLayout::SoftwareEngineering,
            queue_mode: QueueMode::Queue,
            send_key: SendKey::Enter,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageStats {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub thinking_tokens: u64,
    pub cache_read_tokens: u64,
    pub total_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationMeta {
    pub local_id: String,
    pub agy_conversation_id: Option<String>,
    pub project_id: Option<String>,
    pub title: String,
    pub pinned: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub model: String,
    pub effort: String,
    pub mode: ExecutionMode,
    pub last_usage: Option<UsageStats>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepStatus {
    Active,
    Done,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepKind {
    UserInput,
    Thinking,
    AgentResponse,
    Tool,
    PermissionDenied,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRecord {
    pub step_index: usize,
    pub kind: StepKind,
    pub status: StepStatus,
    pub text: String,
    pub tool_name: Option<String>,
    pub tool_params_json: Option<String>,
    #[serde(default)]
    pub tool_output: Option<String>,
    pub error_message: Option<String>,
    pub duration_seconds: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnRecord {
    pub turn_id: String,
    pub user_text: String,
    pub created_at_ms: u64,
    pub steps: Vec<StepRecord>,
    pub usage: Option<UsageStats>,
    pub denied_actions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    pub local_id: String,
    pub turns: Vec<TurnRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub display_name: String,
    pub family_label: String,
    pub effort: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgyHealth {
    pub found: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub install_hint: String,
    #[serde(default = "default_true")]
    pub authenticated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteControlStatus {
    pub running: bool,
    pub raw_output: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitFileChange {
    pub status: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitDiffSummary {
    pub files: Vec<GitFileChange>,
    pub diff_text: String,
    pub is_git_repo: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FrontendStreamEvent {
    TurnStarted {
        local_id: String,
        turn_id: String,
        pid: u32,
    },
    SessionBound {
        local_id: String,
        agy_conversation_id: String,
    },
    ConversationUpdated {
        conversation: ConversationMeta,
    },
    StepDelta {
        local_id: String,
        turn_id: String,
        step: StepRecord,
        delta: Option<String>,
    },
    TurnFinished {
        local_id: String,
        turn_id: String,
        status: String,
        usage: Option<UsageStats>,
        denied_actions: Vec<String>,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaBucket {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub window: String,
    #[serde(default)]
    pub remaining_fraction: f64,
    #[serde(default)]
    pub reset_time: Option<String>,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaGroup {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub buckets: Vec<QuotaBucket>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaSnapshot {
    pub fetched_at_ms: u64,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub groups: Vec<QuotaGroup>,
    #[serde(default)]
    pub raw_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStateResult {
    pub projects: Vec<Project>,
    pub conversations: Vec<ConversationMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapState {
    pub settings: AppSettings,
    pub projects: Vec<Project>,
    pub conversations: Vec<ConversationMeta>,
    pub models: Vec<ModelEntry>,
    pub agy_health: AgyHealth,
    #[serde(default)]
    pub cached_usage: Option<QuotaSnapshot>,
}
