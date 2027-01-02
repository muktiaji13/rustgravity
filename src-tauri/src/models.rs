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
    pub remote_mode: ExecutionMode,
    pub sandbox_enabled: bool,
    pub remote_control_on_session: bool,
    pub prevent_sleep: bool,
    pub auto_prewarm: bool,
    pub interface_layout: InterfaceLayout,
    pub queue_mode: QueueMode,
    pub send_key: SendKey,
    pub conversation_steps: String,
    pub theme_mode: String,
    pub contrast: String,
    pub font_family: String,
    pub font_size: u8,
    pub theme_preset: String,
    pub custom_bg: String,
    pub custom_fg: String,
    pub custom_accent: String,
    pub notifications_enabled: bool,
    pub sound_enabled: bool,
    pub sound_volume: u8,
    pub link_open_mode: String,
    pub download_dir: String,
    pub browser_allowed_domains: String,
    pub profile_display_name: String,
    pub telemetry_enabled: bool,
    pub marketing_emails: bool,
    pub right_drawer_width: u16,
}

impl Default for AppSettings {
    fn default() -> Self {
        let default_download_dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        Self {
            agy_path: None,
            data_dir: crate::storage::resolve_default_data_dir()
                .to_string_lossy()
                .to_string(),
            default_model: "gemini-4-carbon-high".to_string(),
            default_effort: "high".to_string(),
            default_mode: ExecutionMode::RequestReview,
            remote_mode: ExecutionMode::RequestReview,
            sandbox_enabled: false,
            remote_control_on_session: false,
            prevent_sleep: false,
            auto_prewarm: false,
            interface_layout: InterfaceLayout::SoftwareEngineering,
            queue_mode: QueueMode::Queue,
            send_key: SendKey::Enter,
            conversation_steps: "default".to_string(),
            theme_mode: "dark".to_string(),
            contrast: "default".to_string(),
            font_family: "inter".to_string(),
            font_size: 14,
            theme_preset: "default-dark".to_string(),
            custom_bg: "#050608".to_string(),
            custom_fg: "#e8eaed".to_string(),
            custom_accent: "#3b82f6".to_string(),
            notifications_enabled: true,
            sound_enabled: false,
            sound_volume: 80,
            link_open_mode: "side-panel".to_string(),
            download_dir: default_download_dir,
            browser_allowed_domains: String::new(),
            profile_display_name: String::new(),
            telemetry_enabled: false,
            marketing_emails: false,
            right_drawer_width: 420,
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
    #[serde(default)]
    pub is_running: bool,
    #[serde(default)]
    pub title_source: String,
    #[serde(default)]
    pub additional_dirs: Vec<String>,
    #[serde(default)]
    pub agent: Option<String>,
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
    #[serde(default)]
    pub has_more_older: bool,
    #[serde(default)]
    pub total_turns: usize,
    #[serde(default)]
    pub oldest_loaded_index: usize,
}

impl Transcript {
    pub fn from_turns(local_id: impl Into<String>, turns: Vec<TurnRecord>) -> Self {
        let total = turns.len();
        Self {
            local_id: local_id.into(),
            turns,
            has_more_older: false,
            total_turns: total,
            oldest_loaded_index: 0,
        }
    }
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
    #[serde(default)]
    pub account_email: Option<String>,
    #[serde(default)]
    pub detected_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub plan_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteControlStatus {
    pub running: bool,
    pub raw_output: String,
    #[serde(default)]
    pub instance_name: Option<String>,
    #[serde(default)]
    pub signed_in_email: Option<String>,
    #[serde(default)]
    pub remote_id: Option<String>,
    #[serde(default)]
    pub remote_url: Option<String>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveBgTimer {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron_expression: Option<String>,
    pub started_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveBgTask {
    pub task_id: String,
    pub tool_name: String,
    pub label: String,
    pub started_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FrontendStreamEvent {
    TurnStarted {
        local_id: String,
        turn_id: String,
        pid: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        user_text: Option<String>,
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
    TurnHeartbeat {
        local_id: String,
        turn_id: String,
        idle_seconds: u64,
        is_stalled: bool,
    },
    BackgroundActivity {
        local_id: String,
        timers: Vec<ActiveBgTimer>,
        tasks: Vec<ActiveBgTask>,
        holding: bool,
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenWindowTotals {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub direct_io_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelTokenRow {
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub direct_io_tokens: u64,
    pub share_fraction: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TokenAnalyticsSnapshot {
    pub fetched_at_ms: u64,
    pub scanned_conversations: usize,
    pub last_24h: TokenWindowTotals,
    pub all_time: TokenWindowTotals,
    pub models: Vec<ModelTokenRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizationSkillItem {
    pub name: String,
    pub description: String,
    pub scope: String,
    pub estimated_tokens: usize,
    #[serde(default)]
    pub excluded: bool,
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizationRuleItem {
    pub name: String,
    pub scope: String,
    pub preview: String,
    pub estimated_tokens: usize,
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizationWorkflowItem {
    pub name: String,
    pub description: String,
    pub scope: String,
    pub path: String,
    pub estimated_tokens: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerItem {
    pub name: String,
    pub transport: String,
    pub target: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub enabled: bool,
    pub source: String,
    #[serde(default)]
    pub config_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentItem {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizationPluginItem {
    pub name: String,
    pub version: Option<String>,
    pub description: String,
    pub source: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizationsSnapshot {
    pub rules_tokens: usize,
    pub skills_tokens: usize,
    pub mcp_tokens: usize,
    pub token_budget: usize,
    pub skills: Vec<CustomizationSkillItem>,
    pub rules: Vec<CustomizationRuleItem>,
    pub plugins: Vec<CustomizationPluginItem>,
    #[serde(default)]
    pub workflows: Vec<CustomizationWorkflowItem>,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerItem>,
    #[serde(default)]
    pub agents: Vec<AgentItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubagentSummaryItem {
    pub conversation_id: String,
    pub title: String,
    pub agent_name: String,
    pub status: String,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainTaskLogItem {
    pub id: String,
    pub filename: String,
    pub updated_at_ms: u64,
    pub size_bytes: u64,
    pub preview_line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainArtifactItem {
    pub filename: String,
    pub title: String,
    pub summary: String,
    pub updated_at_ms: u64,
    pub is_markdown: bool,
    #[serde(default)]
    pub full_path: String,
    #[serde(default)]
    pub media_kind: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationOverview {
    pub subagents: Vec<SubagentSummaryItem>,
    pub brain_tasks: Vec<BrainTaskLogItem>,
    pub artifacts: Vec<BrainArtifactItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePreviewContent {
    pub path: String,
    pub content: String,
    pub truncated: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewerPayload {
    pub path: String,
    pub display_name: String,
    pub kind: String,
    pub content: String,
    pub media_url: Option<String>,
    pub mime_type: String,
    pub size_bytes: u64,
    pub truncated: bool,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub project_rel_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerImageAttachment {
    pub path: String,
    pub display_name: String,
    pub media_url: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntigravityUpdateStatus {
    pub agy_found: bool,
    pub agy_version: Option<String>,
    pub agy_path: Option<String>,
    pub agy_update_message: String,
    pub agy_update_available: bool,
    pub server_running: bool,
    pub server_version: Option<String>,
    pub server_needs_restart: bool,
    pub rustgravity_current: String,
    pub rustgravity_latest: Option<String>,
    pub rustgravity_update_available: bool,
    pub rustgravity_release_url: Option<String>,
    pub install_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UndoTurnResult {
    pub transcript: Transcript,
    pub restored_prompt: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveAntigravityUpdate {
    pub changed: bool,
    pub conversations: Option<Vec<ConversationMeta>>,
    pub projects: Option<Vec<Project>>,
    pub active_transcript: Option<Transcript>,
}
