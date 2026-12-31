package com.mukutist.termuxagy.ui.state

import com.mukutist.termuxagy.model.EffortChoiceDto
import com.mukutist.termuxagy.model.ModelFamilyGroupDto
import com.mukutist.termuxagy.model.ModelOptionDto
import com.mukutist.termuxagy.model.ModelsCatalogDto
import com.mukutist.termuxagy.model.PendingPermissionDto
import com.mukutist.termuxagy.model.PermissionOptionDto
import com.mukutist.termuxagy.model.SessionStatus
import com.mukutist.termuxagy.model.WsServerEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BridgeReducerTest {

    @Test
    fun `backgroundSessionEventsDoNotPolluteActiveChat`() {
        var state = AppUiState(
            connectionStage = ConnectionStage.ONLINE,
            activeSessionId = "A",
            sessions = mapOf(
                "A" to ChatSessionState(sessionId = "A", title = "Chat A"),
                "B" to ChatSessionState(sessionId = "B", title = "Chat B")
            ),
            sessionOrder = listOf("A", "B")
        )

        state = reduceBridgeEvent(
            state,
            WsServerEvent.StepDelta(sessionId = "B", turnId = "tb1", textDelta = "Background output ")
        )
        state = reduceBridgeEvent(
            state,
            WsServerEvent.StepTool(
                sessionId = "B",
                turnId = "tb1",
                toolCallId = "tool-b",
                title = "ls -la",
                kind = "execute",
                status = "pending"
            )
        )
        state = reduceBridgeEvent(
            state,
            WsServerEvent.PermissionRequest(
                requestId = "perm-b1",
                sessionId = "B",
                title = "ls -la",
                command = "ls -la",
                options = listOf(PermissionOptionDto("allow", "Allow", "allow_once"))
            )
        )

        // Session A viewport remains clean.
        assertEquals(0, state.sessions["A"]!!.items.size)
        assertEquals(SessionStatus.IDLE, state.sessions["A"]!!.status)

        // Session B carries streamed items, waiting status, and triggers cross-session alert banner.
        val sessB = state.sessions["B"]!!
        assertEquals(SessionStatus.WAITING_PERMISSION, sessB.status)
        assertEquals(1, sessB.pendingPermissions.size)
        assertTrue(sessB.items.any { it is TimelineItem.AssistantMessage && it.text.contains("Background output") })
        assertTrue(sessB.items.any { it is TimelineItem.ToolStepItem && it.toolCallId == "tool-b" })
        assertTrue(sessB.items.any { it is TimelineItem.PermissionCardItem && it.requestId == "perm-b1" })

        assertNotNull(state.backgroundAlertBanner)
        assertEquals("B", state.backgroundAlertBanner!!.sessionId)
        assertEquals("perm-b1", state.backgroundAlertBanner!!.requestId)
    }

    @Test
    fun `sessionReplayRestoresMissedTurnAfterBackgrounding`() {
        var state = AppUiState(
            connectionStage = ConnectionStage.ONLINE,
            activeSessionId = "B",
            sessions = mapOf(
                "B" to ChatSessionState(sessionId = "B", title = "Chat B")
            )
        )
        state = appendOptimisticUserMessage(state, "B", "Check dir", 0)
        // Partial text already received prior to going background.
        state = reduceBridgeEvent(
            state,
            WsServerEvent.StepDelta(sessionId = "B", turnId = "t1", textDelta = "Reading ")
        )

        // Reconnect sends full buffered replay of turn t1 without duplicating "Reading ".
        state = reduceBridgeEvent(
            state,
            WsServerEvent.SessionReplay(
                sessionId = "B",
                events = listOf(
                    WsServerEvent.StepDelta(sessionId = "B", turnId = "t1", textDelta = "Reading "),
                    WsServerEvent.StepDelta(sessionId = "B", turnId = "t1", textDelta = "dir now."),
                    WsServerEvent.StepTool(
                        sessionId = "B",
                        turnId = "t1",
                        toolCallId = "call-1",
                        title = "ls",
                        kind = "execute",
                        status = "completed",
                        rawOutput = "ok"
                    )
                ),
                pendingPermissions = listOf(
                    PendingPermissionDto(
                        requestId = "perm-1",
                        sessionId = "B",
                        title = "Run pwd",
                        options = listOf(PermissionOptionDto("allow", "Allow", "allow_once"))
                    )
                )
            )
        )

        val sessB = state.sessions["B"]!!
        val userCount = sessB.items.count { it is TimelineItem.UserMessage }
        val assistantMsgs = sessB.items.filterIsInstance<TimelineItem.AssistantMessage>()
        val toolCards = sessB.items.filterIsInstance<TimelineItem.ToolStepItem>()
        val permCards = sessB.items.filterIsInstance<TimelineItem.PermissionCardItem>()

        assertEquals(1, userCount)
        assertEquals(1, assistantMsgs.size)
        assertEquals("Reading dir now.", assistantMsgs[0].text)
        assertEquals(1, toolCards.size)
        assertEquals("completed", toolCards[0].status)
        assertEquals(1, permCards.size)
        assertEquals(SessionStatus.WAITING_PERMISSION, sessB.status)
    }

    @Test
    fun `modelCatalogGroupsFamiliesAndEfforts`() {
        val catalog = ModelsCatalogDto(
            families = listOf(
                ModelFamilyGroupDto(
                    familyId = "gemini-4-neon",
                    familyName = "Gemini Neon",
                    variants = listOf(
                        ModelOptionDto("gemini-4-neon-low", "Gemini Neon (Low)", "gemini-4-neon", "Gemini Neon", "low"),
                        ModelOptionDto("gemini-4-neon-xhigh", "Gemini Neon (XHigh)", "gemini-4-neon", "Gemini Neon", "xhigh")
                    )
                ),
                ModelFamilyGroupDto(
                    familyId = "claude-opus-5-5",
                    familyName = "Claude Opus 5.5",
                    variants = listOf(
                        ModelOptionDto("claude-opus-5-5-high", "Claude Opus 5.5 (High)", "claude-opus-5-5", "Claude Opus 5.5", "high")
                    )
                )
            ),
            effortLevels = listOf(
                EffortChoiceDto("low", "Low"),
                EffortChoiceDto("high", "High"),
                EffortChoiceDto("xhigh", "Extra")
            )
        )

        val grouped = groupModelCatalog(catalog)
        assertEquals(2, grouped.size)
        assertEquals("gemini-4-neon", grouped[0].familyId)
        assertEquals(listOf("low", "xhigh"), grouped[0].supportedEfforts.map { it.value })
        assertEquals(listOf("high"), grouped[1].supportedEfforts.map { it.value })
    }

    @Test
    fun `multiTurnReplayPreservesChronologyAndRunningStatusAndAcpExitCancelsCards`() {
        var state = AppUiState(
            connectionStage = ConnectionStage.ONLINE,
            activeSessionId = "S",
            sessions = mapOf("S" to ChatSessionState(sessionId = "S", title = "Multi")),
            sessionOrder = listOf("S")
        )
        state = appendOptimisticUserMessage(state, "S", "First", 0)
        state = reduceBridgeEvent(state, WsServerEvent.StepDelta("S", "t1", textDelta = "Ans 1"))
        state = reduceBridgeEvent(state, WsServerEvent.TurnDone("S", "t1", "end_turn"))
        state = appendOptimisticUserMessage(state, "S", "Second", 0)
        state = reduceBridgeEvent(state, WsServerEvent.StepDelta("S", "t2", textDelta = "Ans 2 "))

        // Replay containing finished t1 AND still-running t2 must preserve U1 -> A1 -> U2 -> A2 and stay RUNNING.
        state = reduceBridgeEvent(
            state,
            WsServerEvent.SessionReplay(
                sessionId = "S",
                events = listOf(
                    WsServerEvent.StepDelta("S", "t1", textDelta = "Ans 1"),
                    WsServerEvent.TurnDone("S", "t1", "end_turn"),
                    WsServerEvent.StepDelta("S", "t2", textDelta = "Ans 2 "),
                    WsServerEvent.StepDelta("S", "t2", textDelta = "part 2")
                ),
                pendingPermissions = emptyList()
            )
        )
        val items = state.sessions["S"]!!.items
        assertEquals(4, items.size)
        assertTrue(items[0] is TimelineItem.UserMessage && (items[0] as TimelineItem.UserMessage).text == "First")
        assertTrue(items[1] is TimelineItem.AssistantMessage && (items[1] as TimelineItem.AssistantMessage).turnId == "t1")
        assertTrue(items[2] is TimelineItem.UserMessage && (items[2] as TimelineItem.UserMessage).text == "Second")
        assertTrue(items[3] is TimelineItem.AssistantMessage && (items[3] as TimelineItem.AssistantMessage).text == "Ans 2 part 2")
        assertEquals(SessionStatus.RUNNING, state.sessions["S"]!!.status)

        // Unknown session event must populate sessionOrder and permission card must resolve on acp_exited.
        state = reduceBridgeEvent(
            state,
            WsServerEvent.PermissionRequest(
                requestId = "perm-x",
                sessionId = "X",
                title = "rm",
                options = listOf(PermissionOptionDto("allow", "Allow", "allow_once"))
            )
        )
        assertTrue("X" in state.sessionOrder)
        state = reduceBridgeEvent(
            state,
            WsServerEvent.BridgeError(sessionId = null, code = "acp_exited", message = "died", recoverable = true)
        )
        val cardX = state.sessions["X"]!!.items.filterIsInstance<TimelineItem.PermissionCardItem>().first()
        assertNotNull(cardX.resolvedOptionName)
        assertEquals(SessionStatus.IDLE, state.sessions["X"]!!.status)
    }

    @Test
    fun `skillsCommandsWorkedGroupingQueueEditUndoAndOrchestratorEffortsWorkCleanly`() {
        var state = AppUiState(
            connectionStage = ConnectionStage.ONLINE,
            activeSessionId = "S1",
            sessions = mapOf("S1" to ChatSessionState(sessionId = "S1", title = "Work")),
            sessionOrder = listOf("S1")
        )

        // 1. Live session.commands populates slashCommands
        state = reduceBridgeEvent(
            state,
            WsServerEvent.SessionCommands(
                sessionId = "S1",
                commands = listOf(com.mukutist.termuxagy.model.SlashCommandDto("modv2", "MLBB"))
            )
        )
        assertEquals(1, state.sessions["S1"]!!.commands.size)

        // 2. Sequential StepDelta -> Tool -> AssistantResponse groups thoughts+tools into WorkedGroup above text
        state = appendOptimisticUserMessage(state, "S1", "Check /modv2", 0)
        state = reduceBridgeEvent(state, WsServerEvent.StepDelta("S1", "t1", thoughtDelta = "Thinking first"))
        state = reduceBridgeEvent(
            state,
            WsServerEvent.StepTool("S1", "t1", "c1", "ls -la", "execute", "completed", durationMs = 1500L)
        )
        state = reduceBridgeEvent(state, WsServerEvent.StepDelta("S1", "t1", textDelta = "Final answer below tools"))
        state = reduceBridgeEvent(state, WsServerEvent.TurnDone("S1", "t1", "end_turn", elapsedMs = 2000L))

        val blocks = groupTimelineForDisplay(state.sessions["S1"]!!.items)
        assertTrue(blocks[0] is DisplayBlock.User)
        assertTrue(blocks[1] is DisplayBlock.WorkedGroup)
        val wg = blocks[1] as DisplayBlock.WorkedGroup
        assertEquals(2, wg.entries.size)
        assertTrue(blocks[2] is DisplayBlock.AssistantResponse)

        // 3. Queue + Edit Queue stashes active unsent draft
        state = enqueuePromptItem(state, "S1", "Queued task 1")
        val qid = state.sessions["S1"]!!.queuedPrompts.first().id
        val (afterEdit, editedTxt) = editQueuedPromptItem(state, "S1", qid, "half typed draft")
        assertEquals("Queued task 1", editedTxt)
        assertEquals("half typed draft", afterEdit.sessions["S1"]!!.draftStash)
        assertEquals(0, afterEdit.sessions["S1"]!!.queuedPrompts.size)

        // 4. Undo removes target turn & restores prompt
        val userStableId = (blocks[0] as DisplayBlock.User).item.stableId
        val (afterUndo, restored) = undoUserTurnItem(afterEdit, "S1", userStableId, "")
        assertEquals("Check /modv2", restored)
        assertTrue(afterUndo.sessions["S1"]!!.items.isEmpty())

        // 5. BridgeError stops streaming and records retryable failedPromptText
        var errState = appendOptimisticUserMessage(state, "S1", "Retry this prompt", 0)
        errState = reduceBridgeEvent(errState, WsServerEvent.StepDelta("S1", "t-err", textDelta = "partial"))
        errState = reduceBridgeEvent(
            errState,
            WsServerEvent.BridgeError(sessionId = "S1", code = "prompt_failed", message = "Upstream 500", recoverable = true)
        )
        val errSess = errState.sessions["S1"]!!
        assertEquals(SessionStatus.IDLE, errSess.status)
        assertEquals("Upstream 500", errSess.lastErrorMessage)
        assertEquals("Retry this prompt", errSess.failedPromptText)
        assertTrue(errSess.items.filterIsInstance<TimelineItem.AssistantMessage>().none { it.isStreaming })

        // 6. Orchestrator family reports empty supportedEfforts
        val orchCat = ModelsCatalogDto(
            families = listOf(
                ModelFamilyGroupDto(
                    familyId = "gemini-pro-orchestrator",
                    familyName = "Orchestrator (Carbon)",
                    variants = listOf(
                        ModelOptionDto("gemini-pro-orchestrator", "Orchestrator (Carbon)", "gemini-pro-orchestrator", "Orchestrator (Carbon)", null)
                    )
                )
            ),
            effortLevels = listOf(EffortChoiceDto("high", "High"))
        )
        val groupedOrch = groupModelCatalog(orchCat)
        assertTrue(groupedOrch.first().supportedEfforts.isEmpty())
    }
}
