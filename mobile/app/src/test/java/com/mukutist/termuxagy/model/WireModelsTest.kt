package com.mukutist.termuxagy.model

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WireModelsTest {

    @Test
    fun `decodes all server event variants and tolerates unknown fields`() {
        val readyJson = """{"event":"session.ready","session_id":"s1","client_req_id":"c1","cwd":"/data/data/com.termux/files/home","model_id":"gemini-4-neon-high","thought_level":"high","execution_mode":"request_review","status":"idle","commands":[{"name":"compact","description":"Compact context"}],"future_field":123}"""
        val ready = BridgeJson.decodeServerEvent(readyJson) as WsServerEvent.SessionReady
        assertEquals("s1", ready.sessionId)
        assertEquals(ExecutionMode.REQUEST_REVIEW, ready.executionMode)
        assertEquals(SessionStatus.IDLE, ready.status)
        assertEquals("compact", ready.commands.first().name)

        val deltaJson = """{"event":"step.delta","session_id":"s2","turn_id":"t9","text_delta":"hello ","thought_delta":null}"""
        val delta = BridgeJson.decodeServerEvent(deltaJson) as WsServerEvent.StepDelta
        assertEquals("s2", delta.sessionId)
        assertEquals("hello ", delta.textDelta)

        val toolJson = """{"event":"step.tool","session_id":"s2","turn_id":"t9","tool_call_id":"call-1","title":"ls -la","kind":"execute","status":"completed","raw_output":"total 0"}"""
        val tool = BridgeJson.decodeServerEvent(toolJson) as WsServerEvent.StepTool
        assertEquals("completed", tool.status)
        assertEquals("total 0", tool.rawOutput)

        val permJson = """{"event":"permission.request","request_id":"req-1","session_id":"s1","title":"echo hi","description":"{\"CommandLine\":\"echo hi\"}","tool_name":"run_command","command":"echo hi","options":[{"option_id":"allow","name":"Allow","kind":"allow_once"},{"option_id":"deny","name":"Deny","kind":"reject_once"}]}"""
        val perm = BridgeJson.decodeServerEvent(permJson) as WsServerEvent.PermissionRequest
        assertEquals("s1", perm.sessionId)
        assertEquals(2, perm.options.size)

        val usageJson = """{"event":"usage.update","session_id":"s1","used_tokens":4200,"context_limit":1048576}"""
        val usage = BridgeJson.decodeServerEvent(usageJson) as WsServerEvent.UsageUpdate
        assertEquals(4200L, usage.usedTokens)

        val doneJson = """{"event":"turn.done","session_id":"s1","turn_id":"t1","stop_reason":"end_turn","input_tokens":100,"output_tokens":50}"""
        val done = BridgeJson.decodeServerEvent(doneJson) as WsServerEvent.TurnDone
        assertEquals("end_turn", done.stopReason)

        val errJson = """{"event":"bridge.error","session_id":null,"code":"auth_required","message":"Run agy login","recoverable":true}"""
        val err = BridgeJson.decodeServerEvent(errJson) as WsServerEvent.BridgeError
        assertTrue(err.recoverable)

        val replayJson = """{"event":"session.replay","session_id":"s1","events":[$deltaJson],"pending_permissions":[${permJson.replace("\"event\":\"permission.request\",", "")}]}"""
        val replay = BridgeJson.decodeServerEvent(replayJson) as WsServerEvent.SessionReplay
        assertEquals(1, replay.events.size)
        assertEquals(1, replay.pendingPermissions.size)

        val cmdsJson = """{"event":"session.commands","session_id":"s1","commands":[{"name":"brainstorming","description":"Design specs"}]}"""
        val cmds = BridgeJson.decodeServerEvent(cmdsJson) as WsServerEvent.SessionCommands
        assertEquals("brainstorming", cmds.commands.first().name)

        val usrHistJson = """{"event":"session.user_message","session_id":"s1","turn_id":"t1","text":"Analyze"}"""
        val usrHist = BridgeJson.decodeServerEvent(usrHistJson) as WsServerEvent.UserHistory
        assertEquals("Analyze", usrHist.text)

        val stepsJson = """{"event":"steps.update","session_id":"s1","turn_id":"t1","steps":[{"title":"Read code","status":"done"}]}"""
        val steps = BridgeJson.decodeServerEvent(stepsJson) as WsServerEvent.StepsUpdate
        assertEquals("Read code", steps.steps.first().title)
    }

    @Test
    fun `encodes client websocket commands with type discriminator`() {
        val raw = BridgeJson.encodeClientMessage(
            WsClientMessage.SessionPrompt(
                sessionId = "s1",
                text = "Check git status",
                images = listOf(PromptImageDto("image/jpeg", "YWJj"))
            )
        )
        assertTrue(raw.contains("\"type\":\"session.prompt\""))
        assertTrue(raw.contains("\"session_id\":\"s1\""))
        assertTrue(raw.contains("\"images\""))

        val delRaw = BridgeJson.encodeClientMessage(WsClientMessage.SessionDelete("s1"))
        assertTrue(delRaw.contains("\"type\":\"session.delete\""))
    }
}
