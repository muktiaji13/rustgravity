package com.mukutist.termuxagy.ui.state

import com.mukutist.termuxagy.data.SettingsStore
import com.mukutist.termuxagy.model.BridgeStatusDto
import com.mukutist.termuxagy.model.ChecklistStepDto
import com.mukutist.termuxagy.model.CustomizationsSnapshotDto
import com.mukutist.termuxagy.model.EffortChoiceDto
import com.mukutist.termuxagy.model.ExecutionMode
import com.mukutist.termuxagy.model.FsEntryDto
import com.mukutist.termuxagy.model.FsListDto
import com.mukutist.termuxagy.model.ModelOptionDto
import com.mukutist.termuxagy.model.ModelsCatalogDto
import com.mukutist.termuxagy.model.PendingPermissionDto
import com.mukutist.termuxagy.model.PermissionOptionDto
import com.mukutist.termuxagy.model.SessionListEntryDto
import com.mukutist.termuxagy.model.SessionStatus
import com.mukutist.termuxagy.model.SkillPreviewDto
import com.mukutist.termuxagy.model.SlashCommandDto
import com.mukutist.termuxagy.model.UsageSnapshotDto
import com.mukutist.termuxagy.model.WsServerEvent
import java.util.UUID

sealed interface TimelineItem {
    val stableId: String

    data class UserMessage(
        override val stableId: String,
        val text: String,
        val imageCount: Int = 0,
        val turnId: String? = null
    ) : TimelineItem

    data class AssistantMessage(
        override val stableId: String,
        val turnId: String,
        val text: String = "",
        val thought: String = "",
        val isStreaming: Boolean = true,
        val stopReason: String? = null,
        val inputTokens: Long? = null,
        val outputTokens: Long? = null,
        val elapsedMs: Long? = null
    ) : TimelineItem

    data class ToolStepItem(
        override val stableId: String,
        val turnId: String,
        val toolCallId: String,
        val title: String,
        val kind: String,
        val status: String,
        val rawInput: String? = null,
        val content: String? = null,
        val rawOutput: String? = null,
        val durationMs: Long? = null
    ) : TimelineItem

    data class PermissionCardItem(
        override val stableId: String,
        val requestId: String,
        val title: String,
        val description: String,
        val toolName: String? = null,
        val command: String? = null,
        val options: List<PermissionOptionDto> = emptyList(),
        val resolvedOptionName: String? = null
    ) : TimelineItem
}

data class QueuedPromptItem(
    val id: String,
    val text: String,
    val attachments: List<PendingAttachment> = emptyList()
)

sealed interface WorkedEntry {
    data class Thought(val text: String) : WorkedEntry
    data class Tool(val item: TimelineItem.ToolStepItem) : WorkedEntry
}

sealed interface DisplayBlock {
    val stableId: String

    data class User(override val stableId: String, val item: TimelineItem.UserMessage) : DisplayBlock

    data class WorkedGroup(
        override val stableId: String,
        val turnId: String,
        val isRunning: Boolean,
        val totalDurationMs: Long?,
        val entries: List<WorkedEntry>
    ) : DisplayBlock

    data class AssistantResponse(
        override val stableId: String,
        val item: TimelineItem.AssistantMessage
    ) : DisplayBlock

    data class Permission(
        override val stableId: String,
        val item: TimelineItem.PermissionCardItem
    ) : DisplayBlock
}

data class ChatSessionState(
    val sessionId: String,
    val title: String = "New Chat",
    val cwd: String = SettingsStore.DEFAULT_TERMUX_HOME,
    val status: SessionStatus = SessionStatus.IDLE,
    val items: List<TimelineItem> = emptyList(),
    val checklistSteps: List<ChecklistStepDto> = emptyList(),
    val activeToolIds: Set<String> = emptySet(),
    val pendingPermissions: List<PendingPermissionDto> = emptyList(),
    val modelId: String = "gemini-4-neon-high",
    val thoughtLevel: String = "high",
    val executionMode: ExecutionMode = ExecutionMode.REQUEST_REVIEW,
    val commands: List<SlashCommandDto> = emptyList(),
    val usedTokens: Long = 0L,
    val contextLimit: Long = 1_048_576L,
    val queuedPrompts: List<QueuedPromptItem> = emptyList(),
    val draftText: String = "",
    val draftStash: String? = null,
    val lastErrorMessage: String? = null,
    val failedPromptText: String? = null,
    val turnStartedAtMs: Long? = null,
    val updatedAtMs: Long = System.currentTimeMillis()
)

data class BackgroundAlert(
    val sessionId: String,
    val sessionTitle: String,
    val requestId: String,
    val summary: String
)

enum class ConnectionStage {
    CHECKING,
    NEEDS_SETUP,
    CONNECTING,
    ONLINE,
    RECONNECTING,
    AUTH_REQUIRED
}

data class ModelFamilyOption(
    val familyId: String,
    val familyName: String,
    val variants: List<ModelOptionDto>,
    val supportedEfforts: List<EffortChoiceDto>
)

data class PendingAttachment(
    val id: String,
    val name: String,
    val mimeType: String,
    val base64: String,
    val sizeBytes: Int
)

data class AppUiState(
    val connectionStage: ConnectionStage = ConnectionStage.CHECKING,
    val bridgeStatus: BridgeStatusDto? = null,
    val setupCommand: String = "",
    val activeSessionId: String? = null,
    val pendingNewSessionReqId: String? = null,
    val currentWorkspace: String = SettingsStore.DEFAULT_TERMUX_HOME,
    val sessions: Map<String, ChatSessionState> = emptyMap(),
    val sessionOrder: List<String> = emptyList(),
    val remoteHistory: List<SessionListEntryDto> = emptyList(),
    val modelsCatalog: ModelsCatalogDto = ModelsCatalogDto(),
    val modelFamilies: List<ModelFamilyOption> = emptyList(),
    val usageSnapshot: UsageSnapshotDto? = null,
    val fsListing: FsListDto? = null,
    val workspaceMentionFiles: List<FsEntryDto> = emptyList(),
    val pendingAttachments: List<PendingAttachment> = emptyList(),
    val backgroundAlertBanner: BackgroundAlert? = null,
    val unreadSessionIds: Set<String> = emptySet(),
    val customizations: CustomizationsSnapshotDto? = null,
    val selectedSkillPreview: SkillPreviewDto? = null,
    val skillPreviewLoading: Boolean = false,
    val skillActionBusy: Boolean = false,
    val skillActionError: String? = null,
    val skillActionMessage: String? = null,
    val accountActionBusy: Boolean = false,
    val accountActionError: String? = null,
    val accountActionMessage: String? = null,
    val accountLoginUrl: String? = null,
    val keepAliveEnabled: Boolean = true,
    val sendOnEnter: Boolean = true,
    val lastError: String? = null,
    val setupNote: String? = null
)

fun reduceBridgeEvent(state: AppUiState, event: WsServerEvent): AppUiState {
    return when (event) {
        is WsServerEvent.SessionReady -> {
            val prev = state.sessions[event.sessionId]
            val title = prev?.title ?: deriveFolderTitle(event.cwd)
            val updated = (prev ?: ChatSessionState(sessionId = event.sessionId)).copy(
                title = title,
                cwd = event.cwd,
                modelId = event.modelId,
                thoughtLevel = event.thoughtLevel,
                executionMode = event.executionMode,
                status = event.status,
                commands = event.commands
            )
            val order = if (event.sessionId in state.sessionOrder) state.sessionOrder
            else listOf(event.sessionId) + state.sessionOrder

            val shouldFocus = state.activeSessionId == null ||
                (event.clientReqId != null && event.clientReqId == state.pendingNewSessionReqId)
            state.copy(
                sessions = state.sessions + (event.sessionId to updated),
                sessionOrder = order,
                activeSessionId = if (shouldFocus) event.sessionId else state.activeSessionId,
                pendingNewSessionReqId = if (event.clientReqId == state.pendingNewSessionReqId) null else state.pendingNewSessionReqId,
                currentWorkspace = if (shouldFocus) event.cwd else state.currentWorkspace
            )
        }

        is WsServerEvent.SessionCommands -> {
            val prev = state.sessions[event.sessionId] ?: return state
            val updated = prev.copy(commands = event.commands)
            state.copy(sessions = state.sessions + (event.sessionId to updated))
        }

        is WsServerEvent.SessionReplay -> {
            val baseSession = state.sessions[event.sessionId]
                ?: ChatSessionState(sessionId = event.sessionId)
            val replayedTurnIds = linkedSetOf<String>()
            val turnEvents = linkedMapOf<String, MutableList<WsServerEvent>>()
            for (ev in event.events) {
                val tid = when (ev) {
                    is WsServerEvent.UserHistory -> ev.turnId
                    is WsServerEvent.StepsUpdate -> ev.turnId
                    is WsServerEvent.StepDelta -> ev.turnId
                    is WsServerEvent.StepTool -> ev.turnId
                    is WsServerEvent.TurnDone -> ev.turnId
                    else -> null
                }
                if (tid != null) {
                    replayedTurnIds.add(tid)
                    turnEvents.getOrPut(tid) { mutableListOf() }.add(ev)
                }
            }

            // Replay each turn into its own list so existing User1 -> Ast1 -> User2 -> Ast2 chronology is preserved.
            val rebuiltByTurn = mutableMapOf<String, List<TimelineItem>>()
            var latestChecklist = baseSession.checklistSteps
            for ((tid, evList) in turnEvents) {
                var scratch = ChatSessionState(sessionId = event.sessionId, checklistSteps = latestChecklist)
                for (ev in evList) {
                    scratch = applySingleSessionEvent(scratch, ev)
                }
                rebuiltByTurn[tid] = scratch.items
                latestChecklist = scratch.checklistSteps
            }

            val anchors = mutableMapOf<String, Int>()
            baseSession.items.forEachIndexed { idx, item ->
                val tid = when (item) {
                    is TimelineItem.AssistantMessage -> item.turnId
                    is TimelineItem.ToolStepItem -> item.turnId
                    is TimelineItem.UserMessage -> item.turnId
                    else -> null
                }
                if (tid != null && tid in replayedTurnIds && tid !in anchors) {
                    anchors[tid] = idx
                }
            }

            val mergedItems = mutableListOf<TimelineItem>()
            baseSession.items.forEachIndexed { idx, item ->
                val tid = when (item) {
                    is TimelineItem.AssistantMessage -> item.turnId
                    is TimelineItem.ToolStepItem -> item.turnId
                    is TimelineItem.UserMessage -> item.turnId
                    else -> null
                }
                if (tid != null && tid in replayedTurnIds) {
                    if (anchors[tid] == idx) {
                        val turnItems = rebuiltByTurn[tid].orEmpty()
                        mergedItems.addAll(turnItems)
                    }
                } else if (item is TimelineItem.PermissionCardItem && item.resolvedOptionName == null) {
                    // Unresolved permission cards are reconciled below from authoritative snapshot.
                } else {
                    mergedItems.add(item)
                }
            }
            for (tid in replayedTurnIds) {
                if (tid !in anchors) {
                    mergedItems.addAll(rebuiltByTurn[tid].orEmpty())
                }
            }
            // Deduplicate adjacent identical UserMessage if optimistic UserMessage without turnId preceded replayed UserHistory.
            val dedupedItems = mutableListOf<TimelineItem>()
            for (it in mergedItems) {
                val prev = dedupedItems.lastOrNull()
                if (it is TimelineItem.UserMessage && prev is TimelineItem.UserMessage && prev.text.trim() == it.text.trim() && prev.turnId == null) {
                    dedupedItems[dedupedItems.lastIndex] = prev.copy(turnId = it.turnId)
                } else {
                    dedupedItems.add(it)
                }
            }
            for (perm in event.pendingPermissions) {
                val exists = dedupedItems.any {
                    it is TimelineItem.PermissionCardItem && it.requestId == perm.requestId
                }
                if (!exists) {
                    dedupedItems.add(perm.toCardItem())
                }
            }

            val lastTurnId = event.events.lastOrNull {
                it is WsServerEvent.StepDelta || it is WsServerEvent.StepTool || it is WsServerEvent.TurnDone
            }?.let {
                when (it) {
                    is WsServerEvent.StepDelta -> it.turnId
                    is WsServerEvent.StepTool -> it.turnId
                    is WsServerEvent.TurnDone -> it.turnId
                    else -> null
                }
            }
            val lastTurnDone = lastTurnId != null && event.events.any {
                it is WsServerEvent.TurnDone && it.turnId == lastTurnId
            }
            val nextStatus = when {
                event.pendingPermissions.isNotEmpty() -> SessionStatus.WAITING_PERMISSION
                lastTurnId != null -> if (lastTurnDone) SessionStatus.IDLE else SessionStatus.RUNNING
                baseSession.status == SessionStatus.RUNNING -> SessionStatus.RUNNING
                else -> SessionStatus.IDLE
            }
            val activeTools = if (nextStatus == SessionStatus.IDLE) {
                emptySet()
            } else {
                dedupedItems
                    .filterIsInstance<TimelineItem.ToolStepItem>()
                    .filter { it.status !in setOf("completed", "failed", "cancelled", "done", "error") }
                    .map { it.toolCallId }
                    .toSet()
            }

            val rebuilt = baseSession.copy(
                items = dedupedItems,
                checklistSteps = latestChecklist,
                activeToolIds = activeTools,
                pendingPermissions = event.pendingPermissions,
                status = nextStatus,
                updatedAtMs = System.currentTimeMillis()
            )
            state.copy(
                sessions = state.sessions + (event.sessionId to rebuilt),
                sessionOrder = ensureOrderContains(state.sessionOrder, event.sessionId)
            )
        }

        is WsServerEvent.UserHistory -> {
            val existing = state.sessions[event.sessionId]
                ?: ChatSessionState(sessionId = event.sessionId)
            val updated = applySingleSessionEvent(existing, event)
            state.copy(
                sessions = state.sessions + (event.sessionId to updated),
                sessionOrder = ensureOrderContains(state.sessionOrder, event.sessionId)
            )
        }

        is WsServerEvent.StepsUpdate -> {
            val existing = state.sessions[event.sessionId] ?: return state
            val updated = applySingleSessionEvent(existing, event)
            state.copy(sessions = state.sessions + (event.sessionId to updated))
        }

        is WsServerEvent.StepDelta -> {
            val existing = state.sessions[event.sessionId]
                ?: ChatSessionState(sessionId = event.sessionId)
            val updated = applySingleSessionEvent(existing, event)
            state.copy(
                sessions = state.sessions + (event.sessionId to updated),
                sessionOrder = ensureOrderContains(state.sessionOrder, event.sessionId)
            )
        }

        is WsServerEvent.StepTool -> {
            val existing = state.sessions[event.sessionId]
                ?: ChatSessionState(sessionId = event.sessionId)
            val updated = applySingleSessionEvent(existing, event)
            state.copy(
                sessions = state.sessions + (event.sessionId to updated),
                sessionOrder = ensureOrderContains(state.sessionOrder, event.sessionId)
            )
        }

        is WsServerEvent.PermissionRequest -> {
            val existing = state.sessions[event.sessionId]
                ?: ChatSessionState(sessionId = event.sessionId)
            val updated = applySingleSessionEvent(existing, event)
            val banner = if (state.activeSessionId != event.sessionId) {
                BackgroundAlert(
                    sessionId = event.sessionId,
                    sessionTitle = updated.title,
                    requestId = event.requestId,
                    summary = event.command ?: event.title
                )
            } else {
                state.backgroundAlertBanner
            }
            state.copy(
                sessions = state.sessions + (event.sessionId to updated),
                sessionOrder = ensureOrderContains(state.sessionOrder, event.sessionId),
                backgroundAlertBanner = banner
            )
        }

        is WsServerEvent.UsageUpdate -> {
            val existing = state.sessions[event.sessionId] ?: return state
            val updated = existing.copy(
                usedTokens = event.usedTokens,
                contextLimit = event.contextLimit
            )
            state.copy(sessions = state.sessions + (event.sessionId to updated))
        }

        is WsServerEvent.TurnDone -> {
            val existing = state.sessions[event.sessionId] ?: return state
            val updated = applySingleSessionEvent(existing, event)
            val unread = if (state.activeSessionId != event.sessionId) {
                state.unreadSessionIds + event.sessionId
            } else {
                state.unreadSessionIds
            }
            state.copy(
                sessions = state.sessions + (event.sessionId to updated),
                unreadSessionIds = unread
            )
        }

        is WsServerEvent.BridgeError -> {
            var next = state.copy(lastError = event.message)
            if (event.code == "auth_required") {
                next = next.copy(connectionStage = ConnectionStage.AUTH_REQUIRED)
            }
            if (event.sessionId != null) {
                val sess = next.sessions[event.sessionId]
                if (sess != null) {
                    val stoppedItems = sess.items.map { item ->
                        if (item is TimelineItem.AssistantMessage && item.isStreaming) {
                            item.copy(isStreaming = false)
                        } else {
                            item
                        }
                    }
                    val lastUserPrompt = sess.items.filterIsInstance<TimelineItem.UserMessage>().lastOrNull()?.text
                    val updated = sess.copy(
                        items = stoppedItems,
                        status = if (sess.pendingPermissions.isEmpty()) SessionStatus.IDLE else SessionStatus.WAITING_PERMISSION,
                        activeToolIds = emptySet(),
                        turnStartedAtMs = null,
                        lastErrorMessage = event.message,
                        failedPromptText = lastUserPrompt ?: sess.failedPromptText,
                        updatedAtMs = System.currentTimeMillis()
                    )
                    next = next.copy(sessions = next.sessions + (event.sessionId to updated))
                }
            } else if (event.code == "acp_exited") {
                val reset = next.sessions.mapValues { (_, s) ->
                    val cleanedItems = s.items.map { item ->
                        if (item is TimelineItem.PermissionCardItem && item.resolvedOptionName == null) {
                            item.copy(resolvedOptionName = "Cancelled (bridge restarted)")
                        } else if (item is TimelineItem.AssistantMessage && item.isStreaming) {
                            item.copy(isStreaming = false)
                        } else {
                            item
                        }
                    }
                    s.copy(
                        items = cleanedItems,
                        status = SessionStatus.IDLE,
                        activeToolIds = emptySet(),
                        pendingPermissions = emptyList(),
                        turnStartedAtMs = null
                    )
                }
                next = next.copy(sessions = reset, backgroundAlertBanner = null)
            }
            next
        }
    }
}

private fun applySingleSessionEvent(session: ChatSessionState, event: WsServerEvent): ChatSessionState {
    return when (event) {
        is WsServerEvent.UserHistory -> {
            val items = session.items.toMutableList()
            val prevLast = items.lastOrNull()
            if (prevLast is TimelineItem.UserMessage && prevLast.turnId == event.turnId) {
                items[items.lastIndex] = prevLast.copy(text = prevLast.text + event.text)
            } else {
                items.add(
                    TimelineItem.UserMessage(
                        stableId = "usr-${event.turnId}-${items.size}",
                        text = event.text,
                        turnId = event.turnId
                    )
                )
            }
            session.copy(items = items, updatedAtMs = System.currentTimeMillis())
        }

        is WsServerEvent.StepsUpdate -> {
            session.copy(checklistSteps = event.steps, updatedAtMs = System.currentTimeMillis())
        }

        is WsServerEvent.StepDelta -> {
            val items = session.items.toMutableList()
            val lastItem = items.lastOrNull()
            // Keep response text after subsequent tool steps inside the same turn instead of appending above tool cards.
            val canAppendToLast = lastItem is TimelineItem.AssistantMessage && lastItem.turnId == event.turnId
            if (canAppendToLast) {
                val cur = lastItem as TimelineItem.AssistantMessage
                items[items.lastIndex] = cur.copy(
                    text = cur.text + (event.textDelta ?: ""),
                    thought = cur.thought + (event.thoughtDelta ?: ""),
                    isStreaming = true
                )
            } else {
                items.add(
                    TimelineItem.AssistantMessage(
                        stableId = "ast-${event.turnId}-${items.size}",
                        turnId = event.turnId,
                        text = event.textDelta ?: "",
                        thought = event.thoughtDelta ?: "",
                        isStreaming = true
                    )
                )
            }
            session.copy(
                items = items,
                lastErrorMessage = null,
                turnStartedAtMs = session.turnStartedAtMs ?: System.currentTimeMillis(),
                status = if (session.pendingPermissions.isEmpty()) SessionStatus.RUNNING else SessionStatus.WAITING_PERMISSION,
                updatedAtMs = System.currentTimeMillis()
            )
        }

        is WsServerEvent.StepTool -> {
            val items = session.items.toMutableList()
            val idx = items.indexOfLast {
                it is TimelineItem.ToolStepItem &&
                    it.turnId == event.turnId &&
                    it.toolCallId == event.toolCallId
            }
            val nextActiveTools = session.activeToolIds.toMutableSet()
            val isTerminal = event.status in setOf("completed", "failed", "cancelled", "done", "error")
            if (isTerminal) nextActiveTools.remove(event.toolCallId) else nextActiveTools.add(event.toolCallId)

            if (idx >= 0) {
                val prev = items[idx] as TimelineItem.ToolStepItem
                items[idx] = prev.copy(
                    title = event.title.ifBlank { prev.title },
                    kind = event.kind,
                    status = event.status,
                    rawInput = event.rawInput ?: prev.rawInput,
                    content = event.content ?: prev.content,
                    rawOutput = event.rawOutput ?: prev.rawOutput,
                    durationMs = event.durationMs ?: prev.durationMs
                )
            } else {
                // Close streaming cursor on previous assistant text before appending a tool step below it.
                val tailIdx = items.lastIndex
                if (tailIdx >= 0 && items[tailIdx] is TimelineItem.AssistantMessage) {
                    val prevAst = items[tailIdx] as TimelineItem.AssistantMessage
                    if (prevAst.isStreaming && prevAst.turnId == event.turnId) {
                        items[tailIdx] = prevAst.copy(isStreaming = false)
                    }
                }
                items.add(
                    TimelineItem.ToolStepItem(
                        stableId = "tool-${event.turnId}-${event.toolCallId}",
                        turnId = event.turnId,
                        toolCallId = event.toolCallId,
                        title = event.title,
                        kind = event.kind,
                        status = event.status,
                        rawInput = event.rawInput,
                        content = event.content,
                        rawOutput = event.rawOutput,
                        durationMs = event.durationMs
                    )
                )
            }
            session.copy(
                items = items,
                activeToolIds = nextActiveTools,
                turnStartedAtMs = session.turnStartedAtMs ?: System.currentTimeMillis(),
                status = if (session.pendingPermissions.isEmpty()) SessionStatus.RUNNING else SessionStatus.WAITING_PERMISSION,
                updatedAtMs = System.currentTimeMillis()
            )
        }

        is WsServerEvent.PermissionRequest -> {
            val dto = PendingPermissionDto(
                requestId = event.requestId,
                sessionId = event.sessionId,
                title = event.title,
                description = event.description,
                toolName = event.toolName,
                command = event.command,
                options = event.options
            )
            val perms = if (session.pendingPermissions.any { it.requestId == event.requestId }) {
                session.pendingPermissions
            } else {
                session.pendingPermissions + dto
            }
            val items = session.items.toMutableList()
            if (items.none { it is TimelineItem.PermissionCardItem && it.requestId == event.requestId }) {
                items.add(dto.toCardItem())
            }
            session.copy(
                items = items,
                pendingPermissions = perms,
                status = SessionStatus.WAITING_PERMISSION
            )
        }

        is WsServerEvent.TurnDone -> {
            val items = session.items.map { item ->
                if (item is TimelineItem.AssistantMessage && item.turnId == event.turnId) {
                    item.copy(
                        isStreaming = false,
                        stopReason = event.stopReason,
                        inputTokens = event.inputTokens ?: item.inputTokens,
                        outputTokens = event.outputTokens ?: item.outputTokens,
                        elapsedMs = event.elapsedMs ?: item.elapsedMs
                    )
                } else {
                    item
                }
            }
            session.copy(
                items = items,
                activeToolIds = emptySet(),
                turnStartedAtMs = null,
                status = if (session.pendingPermissions.isEmpty()) SessionStatus.IDLE else SessionStatus.WAITING_PERMISSION,
                updatedAtMs = System.currentTimeMillis()
            )
        }

        else -> session
    }
}

private fun PendingPermissionDto.toCardItem(): TimelineItem.PermissionCardItem =
    TimelineItem.PermissionCardItem(
        stableId = "perm-$requestId",
        requestId = requestId,
        title = title,
        description = description,
        toolName = toolName,
        command = command,
        options = options
    )

fun appendOptimisticUserMessage(
    state: AppUiState,
    sessionId: String,
    text: String,
    imageCount: Int = 0
): AppUiState {
    val sess = state.sessions[sessionId] ?: ChatSessionState(sessionId = sessionId, cwd = state.currentWorkspace)
    val nextTitle = if (sess.items.isEmpty() && text.isNotBlank()) {
        text.lines().firstOrNull { it.isNotBlank() }?.trim()?.take(42) ?: sess.title
    } else {
        sess.title
    }
    val item = TimelineItem.UserMessage(
        stableId = "usr-${UUID.randomUUID()}",
        text = text,
        imageCount = imageCount
    )
    val updated = sess.copy(
        title = nextTitle,
        items = sess.items + item,
        status = SessionStatus.RUNNING,
        lastErrorMessage = null,
        failedPromptText = null,
        turnStartedAtMs = System.currentTimeMillis(),
        updatedAtMs = System.currentTimeMillis()
    )
    return state.copy(
        sessions = state.sessions + (sessionId to updated),
        pendingAttachments = emptyList()
    )
}

fun enqueuePromptItem(
    state: AppUiState,
    sessionId: String,
    text: String,
    attachments: List<PendingAttachment> = emptyList()
): AppUiState {
    val sess = state.sessions[sessionId] ?: return state
    val nextQueue = sess.queuedPrompts + QueuedPromptItem(
        id = UUID.randomUUID().toString(),
        text = text,
        attachments = attachments
    )
    return state.copy(
        sessions = state.sessions + (sessionId to sess.copy(queuedPrompts = nextQueue, updatedAtMs = System.currentTimeMillis())),
        pendingAttachments = emptyList()
    )
}

fun removeQueuedPromptItem(
    state: AppUiState,
    sessionId: String,
    queueId: String
): AppUiState {
    val sess = state.sessions[sessionId] ?: return state
    val nextQueue = sess.queuedPrompts.filterNot { it.id == queueId }
    return state.copy(sessions = state.sessions + (sessionId to sess.copy(queuedPrompts = nextQueue)))
}

fun editQueuedPromptItem(
    state: AppUiState,
    sessionId: String,
    queueId: String,
    currentUnsentDraft: String
): Pair<AppUiState, String?> {
    val sess = state.sessions[sessionId] ?: return state to null
    val target = sess.queuedPrompts.firstOrNull { it.id == queueId } ?: return state to null
    val stash = if (currentUnsentDraft.isNotBlank() && sess.draftStash == null) {
        currentUnsentDraft
    } else {
        sess.draftStash
    }
    val nextQueue = sess.queuedPrompts.filterNot { it.id == queueId }
    val updatedSess = sess.copy(
        queuedPrompts = nextQueue,
        draftText = target.text,
        draftStash = stash
    )
    return state.copy(
        sessions = state.sessions + (sessionId to updatedSess),
        pendingAttachments = target.attachments.ifEmpty { state.pendingAttachments }
    ) to target.text
}

fun undoUserTurnItem(
    state: AppUiState,
    sessionId: String,
    userStableId: String,
    currentUnsentDraft: String
): Pair<AppUiState, String?> {
    val sess = state.sessions[sessionId] ?: return state to null
    val idx = sess.items.indexOfFirst { it.stableId == userStableId && it is TimelineItem.UserMessage }
    if (idx < 0) return state to null
    val userItem = sess.items[idx] as TimelineItem.UserMessage
    val stash = if (currentUnsentDraft.isNotBlank() && sess.draftStash == null) {
        currentUnsentDraft
    } else {
        sess.draftStash
    }
    val trimmedItems = sess.items.subList(0, idx).toList()
    val updatedSess = sess.copy(
        items = trimmedItems,
        activeToolIds = emptySet(),
        pendingPermissions = emptyList(),
        status = SessionStatus.IDLE,
        turnStartedAtMs = null,
        draftText = userItem.text,
        draftStash = stash
    )
    return state.copy(
        sessions = state.sessions + (sessionId to updatedSess)
    ) to userItem.text
}

/**
 * Group consecutive thoughts & tool rows within a segment into unified RustGravity `Worked` blocks
 * while keeping final Markdown answers cleanly separated underneath.
 */
fun groupTimelineForDisplay(items: List<TimelineItem>): List<DisplayBlock> {
    val out = mutableListOf<DisplayBlock>()
    val pendingWorked = mutableListOf<WorkedEntry>()
    var workedTurnId: String? = null
    var workedKeySeed: String? = null
    var workedRunning = false
    var workedDurationSumMs = 0L
    var hasDurationData = false

    fun flushWorked() {
        if (pendingWorked.isEmpty()) return
        out.add(
            DisplayBlock.WorkedGroup(
                stableId = workedKeySeed ?: "worked-${out.size}",
                turnId = workedTurnId ?: "turn",
                isRunning = workedRunning,
                totalDurationMs = if (hasDurationData) workedDurationSumMs else null,
                entries = pendingWorked.toList()
            )
        )
        pendingWorked.clear()
        workedTurnId = null
        workedKeySeed = null
        workedRunning = false
        workedDurationSumMs = 0L
        hasDurationData = false
    }

    for (item in items) {
        when (item) {
            is TimelineItem.UserMessage -> {
                flushWorked()
                out.add(DisplayBlock.User(item.stableId, item))
            }

            is TimelineItem.PermissionCardItem -> {
                flushWorked()
                out.add(DisplayBlock.Permission(item.stableId, item))
            }

            is TimelineItem.ToolStepItem -> {
                if (workedTurnId != null && workedTurnId != item.turnId) {
                    flushWorked()
                }
                if (workedKeySeed == null) {
                    workedTurnId = item.turnId
                    workedKeySeed = "worked-${item.stableId}"
                }
                pendingWorked.add(WorkedEntry.Tool(item))
                if (item.status !in setOf("completed", "done", "failed", "error", "cancelled")) {
                    workedRunning = true
                }
                if (item.durationMs != null) {
                    workedDurationSumMs += item.durationMs
                    hasDurationData = true
                }
            }

            is TimelineItem.AssistantMessage -> {
                if (item.thought.isNotBlank()) {
                    if (workedTurnId != null && workedTurnId != item.turnId) {
                        flushWorked()
                    }
                    if (workedKeySeed == null) {
                        workedTurnId = item.turnId
                        workedKeySeed = "worked-${item.stableId}"
                    }
                    pendingWorked.add(WorkedEntry.Thought(item.thought))
                    if (item.isStreaming && item.text.isBlank()) {
                        workedRunning = true
                    }
                }
                if (item.elapsedMs != null) {
                    workedDurationSumMs = maxOf(workedDurationSumMs, item.elapsedMs)
                    hasDurationData = true
                }
                if (item.text.isNotEmpty() || item.isStreaming) {
                    flushWorked()
                    out.add(DisplayBlock.AssistantResponse(item.stableId, item))
                }
            }
        }
    }
    flushWorked()
    return out
}

fun markPermissionResolved(
    state: AppUiState,
    sessionId: String,
    requestId: String,
    optionLabel: String
): AppUiState {
    val sess = state.sessions[sessionId] ?: return state
    val remaining = sess.pendingPermissions.filterNot { it.requestId == requestId }
    val updatedItems = sess.items.map { item ->
        if (item is TimelineItem.PermissionCardItem && item.requestId == requestId) {
            item.copy(resolvedOptionName = optionLabel)
        } else {
            item
        }
    }
    val nextStatus = if (remaining.isEmpty()) SessionStatus.RUNNING else SessionStatus.WAITING_PERMISSION
    val updatedSess = sess.copy(
        items = updatedItems,
        pendingPermissions = remaining,
        status = nextStatus
    )
    val clearBanner = if (state.backgroundAlertBanner?.requestId == requestId) {
        null
    } else {
        state.backgroundAlertBanner
    }
    return state.copy(
        sessions = state.sessions + (sessionId to updatedSess),
        backgroundAlertBanner = clearBanner
    )
}

fun groupModelCatalog(catalog: ModelsCatalogDto): List<ModelFamilyOption> {
    val fallbackMap = catalog.effortLevels.associateBy { it.value.lowercase() }
    return catalog.families.map { group ->
        val variantEfforts = group.variants
            .mapNotNull { it.effort?.lowercase() }
            .distinct()
            .map { eff ->
                fallbackMap[eff] ?: EffortChoiceDto(
                    value = eff,
                    name = eff.replaceFirstChar { it.uppercase() }
                )
            }
        val effortlessModel = group.familyId.contains("orchestrator", ignoreCase = true) ||
            (group.variants.isNotEmpty() && variantEfforts.isEmpty())
        val efforts = when {
            effortlessModel -> emptyList()
            variantEfforts.isNotEmpty() -> variantEfforts
            else -> catalog.effortLevels
        }
        ModelFamilyOption(
            familyId = group.familyId,
            familyName = group.familyName,
            variants = group.variants,
            supportedEfforts = efforts
        )
    }
}

private fun deriveFolderTitle(cwd: String): String =
    cwd.trimEnd('/').substringAfterLast('/').ifBlank { "New Chat" }

private fun ensureOrderContains(order: List<String>, sessionId: String): List<String> =
    if (sessionId in order) order else order + sessionId
