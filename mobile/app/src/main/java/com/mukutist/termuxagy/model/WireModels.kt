package com.mukutist.termuxagy.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

@Serializable
enum class ExecutionMode(val label: String, val description: String) {
    @SerialName("request_review")
    REQUEST_REVIEW("Request Review", "Ask before edits and commands"),
    @SerialName("accept_edits")
    ACCEPT_EDITS("Accept Edits", "Auto-approve file edits; ask for shell"),
    @SerialName("auto")
    AUTO("Auto", "Approve safe edits/commands; ask before risky ops"),
    @SerialName("plan")
    PLAN("Plan", "Plan carefully before running tasks"),
    @SerialName("turbo")
    TURBO("Turbo", "Auto-approve all tool calls in this session");
}

@Serializable
enum class SessionStatus {
    @SerialName("idle")
    IDLE,
    @SerialName("running")
    RUNNING,
    @SerialName("waiting_permission")
    WAITING_PERMISSION
}

@Serializable
data class BridgeHealthDto(
    val ok: Boolean = false,
    @SerialName("bridge_version") val bridgeVersion: String = ""
)

@Serializable
data class ActiveSessionSummary(
    @SerialName("session_id") val sessionId: String,
    val cwd: String,
    val title: String,
    val status: SessionStatus = SessionStatus.IDLE,
    @SerialName("pending_permission_count") val pendingPermissionCount: Int = 0,
    @SerialName("model_id") val modelId: String = "gemini-4-neon-high",
    @SerialName("execution_mode") val executionMode: ExecutionMode = ExecutionMode.REQUEST_REVIEW
)

@Serializable
data class BridgeStatusDto(
    @SerialName("agy_version") val agyVersion: String = "",
    @SerialName("bridge_version") val bridgeVersion: String = "",
    @SerialName("auth_tier") val authTier: String? = null,
    @SerialName("acp_ready") val acpReady: Boolean = false,
    @SerialName("home_dir") val homeDir: String = "/data/data/com.termux/files/home",
    @SerialName("active_sessions") val activeSessions: List<ActiveSessionSummary> = emptyList(),
    val authenticated: Boolean = false,
    @SerialName("account_email") val accountEmail: String? = null,
    @SerialName("account_name") val accountName: String? = null,
    @SerialName("avatar_base64") val avatarBase64: String? = null,
    @SerialName("plan_label") val planLabel: String? = null
)

@Serializable
data class BridgeLoginStartDto(
    val url: String = ""
)

@Serializable
data class ModelOptionDto(
    val id: String,
    val name: String,
    @SerialName("family_id") val familyId: String,
    @SerialName("family_name") val familyName: String,
    val effort: String? = null
)

@Serializable
data class EffortChoiceDto(
    val value: String,
    val name: String
)

@Serializable
data class ModelFamilyGroupDto(
    @SerialName("family_id") val familyId: String,
    @SerialName("family_name") val familyName: String,
    val variants: List<ModelOptionDto> = emptyList()
)

@Serializable
data class ModelsCatalogDto(
    val families: List<ModelFamilyGroupDto> = emptyList(),
    @SerialName("flat_models") val flatModels: List<ModelOptionDto> = emptyList(),
    @SerialName("effort_levels") val effortLevels: List<EffortChoiceDto> = emptyList()
)

@Serializable
data class QuotaBucketDto(
    val id: String = "",
    val name: String = "",
    val description: String = "",
    val window: String = "",
    @SerialName("remaining_fraction") val remainingFraction: Double = 0.0,
    @SerialName("reset_time") val resetTime: String? = null,
    val disabled: Boolean = false
)

@Serializable
data class QuotaGroupDto(
    val name: String = "",
    val description: String = "",
    val buckets: List<QuotaBucketDto> = emptyList()
)

@Serializable
data class QuotaSnapshotDto(
    @SerialName("fetched_at_ms") val fetchedAtMs: Long = 0L,
    val description: String = "",
    val groups: List<QuotaGroupDto> = emptyList(),
    @SerialName("raw_text") val rawText: String = ""
)

@Serializable
data class TokenModelStatsDto(
    val model: String,
    @SerialName("input_tokens") val inputTokens: Long = 0L,
    @SerialName("output_tokens") val outputTokens: Long = 0L,
    @SerialName("cache_read_tokens") val cacheReadTokens: Long = 0L
)

@Serializable
data class TokenAnalyticsSnapshotDto(
    @SerialName("last_24h_input") val last24hInput: Long = 0L,
    @SerialName("last_24h_output") val last24hOutput: Long = 0L,
    @SerialName("last_24h_cache_read") val last24hCacheRead: Long = 0L,
    @SerialName("all_time_input") val allTimeInput: Long = 0L,
    @SerialName("all_time_output") val allTimeOutput: Long = 0L,
    @SerialName("all_time_cache_read") val allTimeCacheRead: Long = 0L,
    @SerialName("by_model") val byModel: List<TokenModelStatsDto> = emptyList()
)

@Serializable
data class UsageSnapshotDto(
    val quota: QuotaSnapshotDto = QuotaSnapshotDto(),
    val analytics: TokenAnalyticsSnapshotDto = TokenAnalyticsSnapshotDto()
)

@Serializable
data class FsEntryDto(
    val name: String,
    val path: String,
    @SerialName("is_dir") val isDir: Boolean,
    @SerialName("size_bytes") val sizeBytes: Long = 0L
)

@Serializable
data class FsListDto(
    @SerialName("current_path") val currentPath: String,
    @SerialName("parent_path") val parentPath: String? = null,
    val entries: List<FsEntryDto> = emptyList()
)

@Serializable
data class SessionListEntryDto(
    @SerialName("session_id") val sessionId: String,
    val cwd: String = "",
    val title: String = "Conversation",
    @SerialName("updated_at") val updatedAt: String? = null,
    val status: SessionStatus = SessionStatus.IDLE,
    @SerialName("pending_permission_count") val pendingPermissionCount: Int = 0
)

@Serializable
data class SessionsListDto(
    val sessions: List<SessionListEntryDto> = emptyList()
)

@Serializable
data class SlashCommandDto(val name: String, val description: String = "")

@Serializable
data class ChecklistStepDto(
    val title: String,
    val status: String = "pending"
)

@Serializable
data class SkillDto(
    val name: String,
    val description: String = "",
    val scope: String = "User",
    val path: String = "",
    @SerialName("estimated_tokens") val estimatedTokens: Int = 0,
    val excluded: Boolean = false,
    val removable: Boolean = false
)

@Serializable
data class RuleDto(
    val name: String,
    val scope: String = "Global",
    val path: String = "",
    val preview: String = "",
    @SerialName("estimated_tokens") val estimatedTokens: Int = 0,
    val removable: Boolean = false
)

@Serializable
data class McpServerDto(
    val name: String,
    val transport: String = "http",
    val target: String = "",
    val args: List<String> = emptyList(),
    val enabled: Boolean = true,
    val source: String = "Global"
)

@Serializable
data class PluginDto(
    val name: String,
    val description: String = "",
    val version: String = "",
    val enabled: Boolean = true,
    val source: String = "plugins",
    @SerialName("install_path") val installPath: String = ""
)

@Serializable
data class CustomizationsSnapshotDto(
    @SerialName("rules_tokens") val rulesTokens: Int = 0,
    @SerialName("skills_tokens") val skillsTokens: Int = 0,
    @SerialName("mcp_tokens") val mcpTokens: Int = 0,
    @SerialName("plugins_tokens") val pluginsTokens: Int = 0,
    @SerialName("token_budget") val tokenBudget: Int = 20_000,
    val rules: List<RuleDto> = emptyList(),
    val skills: List<SkillDto> = emptyList(),
    @SerialName("mcp_servers") val mcpServers: List<McpServerDto> = emptyList(),
    val plugins: List<PluginDto> = emptyList()
)

@Serializable
data class SkillPreviewDto(
    val name: String,
    val description: String = "",
    val scope: String = "User",
    val path: String = "",
    val content: String = "",
    @SerialName("size_bytes") val sizeBytes: Long = 0L,
    val truncated: Boolean = false
)

@Serializable
data class SkillImportResponseDto(
    val imported: SkillDto,
    val snapshot: CustomizationsSnapshotDto
)

@Serializable
data class SnapshotWrapperDto(
    val snapshot: CustomizationsSnapshotDto,
    val output: String? = null
)

@Serializable
data class PermissionOptionDto(
    @SerialName("option_id") val optionId: String,
    val name: String,
    val kind: String = ""
)

@Serializable
data class PendingPermissionDto(
    @SerialName("request_id") val requestId: String,
    @SerialName("session_id") val sessionId: String,
    val title: String,
    val description: String = "",
    @SerialName("tool_name") val toolName: String? = null,
    val command: String? = null,
    val options: List<PermissionOptionDto> = emptyList()
)

@Serializable
data class PromptImageDto(
    @SerialName("mime_type") val mimeType: String,
    val base64: String
)

@Serializable
sealed interface WsServerEvent {
    @Serializable
    @SerialName("session.ready")
    data class SessionReady(
        @SerialName("session_id") val sessionId: String,
        @SerialName("client_req_id") val clientReqId: String? = null,
        val cwd: String,
        @SerialName("model_id") val modelId: String = "gemini-4-neon-high",
        @SerialName("thought_level") val thoughtLevel: String = "high",
        @SerialName("execution_mode") val executionMode: ExecutionMode = ExecutionMode.REQUEST_REVIEW,
        val status: SessionStatus = SessionStatus.IDLE,
        val commands: List<SlashCommandDto> = emptyList()
    ) : WsServerEvent

    @Serializable
    @SerialName("session.replay")
    data class SessionReplay(
        @SerialName("session_id") val sessionId: String,
        val events: List<WsServerEvent> = emptyList(),
        @SerialName("pending_permissions") val pendingPermissions: List<PendingPermissionDto> = emptyList()
    ) : WsServerEvent

    @Serializable
    @SerialName("session.commands")
    data class SessionCommands(
        @SerialName("session_id") val sessionId: String,
        val commands: List<SlashCommandDto> = emptyList()
    ) : WsServerEvent

    @Serializable
    @SerialName("session.user_message")
    data class UserHistory(
        @SerialName("session_id") val sessionId: String,
        @SerialName("turn_id") val turnId: String,
        val text: String
    ) : WsServerEvent

    @Serializable
    @SerialName("steps.update")
    data class StepsUpdate(
        @SerialName("session_id") val sessionId: String,
        @SerialName("turn_id") val turnId: String,
        val steps: List<ChecklistStepDto> = emptyList()
    ) : WsServerEvent

    @Serializable
    @SerialName("step.delta")
    data class StepDelta(
        @SerialName("session_id") val sessionId: String,
        @SerialName("turn_id") val turnId: String,
        @SerialName("text_delta") val textDelta: String? = null,
        @SerialName("thought_delta") val thoughtDelta: String? = null
    ) : WsServerEvent

    @Serializable
    @SerialName("step.tool")
    data class StepTool(
        @SerialName("session_id") val sessionId: String,
        @SerialName("turn_id") val turnId: String,
        @SerialName("tool_call_id") val toolCallId: String,
        val title: String,
        val kind: String = "other",
        val status: String = "in_progress",
        @SerialName("raw_input") val rawInput: String? = null,
        val content: String? = null,
        @SerialName("raw_output") val rawOutput: String? = null,
        @SerialName("duration_ms") val durationMs: Long? = null
    ) : WsServerEvent

    @Serializable
    @SerialName("permission.request")
    data class PermissionRequest(
        @SerialName("request_id") val requestId: String,
        @SerialName("session_id") val sessionId: String,
        val title: String,
        val description: String = "",
        @SerialName("tool_name") val toolName: String? = null,
        val command: String? = null,
        val options: List<PermissionOptionDto> = emptyList()
    ) : WsServerEvent

    @Serializable
    @SerialName("usage.update")
    data class UsageUpdate(
        @SerialName("session_id") val sessionId: String,
        @SerialName("used_tokens") val usedTokens: Long,
        @SerialName("context_limit") val contextLimit: Long = 1_048_576L
    ) : WsServerEvent

    @Serializable
    @SerialName("turn.done")
    data class TurnDone(
        @SerialName("session_id") val sessionId: String,
        @SerialName("turn_id") val turnId: String,
        @SerialName("stop_reason") val stopReason: String,
        @SerialName("input_tokens") val inputTokens: Long? = null,
        @SerialName("output_tokens") val outputTokens: Long? = null,
        @SerialName("elapsed_ms") val elapsedMs: Long? = null
    ) : WsServerEvent

    @Serializable
    @SerialName("bridge.error")
    data class BridgeError(
        @SerialName("session_id") val sessionId: String? = null,
        val code: String,
        val message: String,
        val recoverable: Boolean = true
    ) : WsServerEvent
}

@Serializable
sealed interface WsClientMessage {
    @Serializable
    @SerialName("session.new")
    data class SessionNew(
        @SerialName("client_req_id") val clientReqId: String? = null,
        val cwd: String,
        val model: String? = null,
        @SerialName("thought_level") val thoughtLevel: String? = null,
        @SerialName("execution_mode") val executionMode: ExecutionMode? = null
    ) : WsClientMessage

    @Serializable
    @SerialName("session.attach")
    data class SessionAttach(
        @SerialName("session_id") val sessionId: String
    ) : WsClientMessage

    @Serializable
    @SerialName("session.load")
    data class SessionLoad(
        @SerialName("session_id") val sessionId: String,
        val cwd: String? = null
    ) : WsClientMessage

    @Serializable
    @SerialName("session.fork")
    data class SessionFork(
        @SerialName("session_id") val sessionId: String,
        val cwd: String
    ) : WsClientMessage

    @Serializable
    @SerialName("session.prompt")
    data class SessionPrompt(
        @SerialName("session_id") val sessionId: String,
        val text: String,
        val images: List<PromptImageDto> = emptyList()
    ) : WsClientMessage

    @Serializable
    @SerialName("session.cancel")
    data class SessionCancel(
        @SerialName("session_id") val sessionId: String
    ) : WsClientMessage

    @Serializable
    @SerialName("session.config")
    data class SessionConfig(
        @SerialName("session_id") val sessionId: String,
        @SerialName("model_family") val modelFamily: String? = null,
        @SerialName("thought_level") val thoughtLevel: String? = null,
        @SerialName("execution_mode") val executionMode: ExecutionMode? = null
    ) : WsClientMessage

    @Serializable
    @SerialName("permission.reply")
    data class PermissionReply(
        @SerialName("session_id") val sessionId: String,
        @SerialName("request_id") val requestId: String,
        @SerialName("option_id") val optionId: String
    ) : WsClientMessage

    @Serializable
    @SerialName("session.delete")
    data class SessionDelete(
        @SerialName("session_id") val sessionId: String
    ) : WsClientMessage
}

object BridgeJson {
    val rest: Json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    private val incomingEventJson: Json = Json {
        classDiscriminator = "event"
        ignoreUnknownKeys = true
    }

    private val outgoingClientJson: Json = Json {
        classDiscriminator = "type"
        encodeDefaults = false
        explicitNulls = false
    }

    fun decodeServerEvent(raw: String): WsServerEvent =
        incomingEventJson.decodeFromString(WsServerEvent.serializer(), raw)

    fun encodeClientMessage(msg: WsClientMessage): String =
        outgoingClientJson.encodeToString(WsClientMessage.serializer(), msg)
}
