package com.mukutist.termuxagy.network

import com.mukutist.termuxagy.model.WsClientMessage
import com.mukutist.termuxagy.model.WsServerEvent
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.flow.take
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class BridgeClientTest {
    private lateinit var server: MockWebServer

    @Before
    fun setup() {
        server = MockWebServer()
        server.start()
    }

    @After
    fun teardown() {
        server.shutdown()
    }

    @Test
    fun `fetchStatus attaches bearer auth and distinguishes 401 from 403`() = runBlocking {
        server.enqueue(
            MockResponse().setResponseCode(200).setBody(
                """{"agy_version":"1.6.4","bridge_version":"0.1.0","auth_tier":"Google AI Ultra","acp_ready":true,"home_dir":"/data/data/com.termux/files/home","active_sessions":[]}"""
            )
        )
        server.enqueue(MockResponse().setResponseCode(401).setBody("""{"error":"unauthorized"}"""))
        server.enqueue(MockResponse().setResponseCode(403).setBody("""{"error":"forbidden","message":"Path outside allowed roots"}"""))

        val client = BridgeClient(server.url("/").toString().trimEnd('/')) { "secret-tok-123" }
        val status = client.fetchStatus()
        assertEquals("1.6.4", status.agyVersion)
        assertEquals("Google AI Ultra", status.authTier)

        val recorded = server.takeRequest(2, TimeUnit.SECONDS)!!
        assertEquals("Bearer secret-tok-123", recorded.getHeader("Authorization"))
        assertEquals("/api/status", recorded.path)

        var unauthorizedCaught = false
        try {
            client.fetchStatus()
        } catch (_: BridgeApiException.Unauthorized) {
            unauthorizedCaught = true
        }
        assertTrue(unauthorizedCaught)

        var forbiddenHttpCode: Int? = null
        try {
            client.listDirectory("/etc")
        } catch (e: BridgeApiException.HttpError) {
            forbiddenHttpCode = e.code
        }
        assertEquals(403, forbiddenHttpCode)
        client.close()
    }

    @Test
    fun `connectWebSocket receives streamed events forwards outgoing prompt and surfaces decode errors`() = runBlocking {
        val serverMsg = CompletableDeferred<String>()
        val closedLatch = CountDownLatch(1)
        server.enqueue(
            MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                override fun onOpen(webSocket: WebSocket, response: Response) {
                    webSocket.send("""{"event":"step.delta","session_id":"s1","turn_id":"t1","text_delta":"hi"}""")
                    webSocket.send("""{"event":"permission.request","request_id":"r1","session_id":"s1","title":"echo ok","options":[{"option_id":"allow","name":"Allow","kind":"allow_once"}]}""")
                    webSocket.send("""{malformed json payload""")
                }

                override fun onMessage(webSocket: WebSocket, text: String) {
                    serverMsg.complete(text)
                }

                override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                    webSocket.close(code, reason)
                }

                override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                    closedLatch.countDown()
                }
            })
        )

        val client = BridgeClient(server.url("/").toString().trimEnd('/')) { "tok-ws" }
        val eventsJob = async {
            withTimeout(5_000) {
                client.events.filterIsInstance<WsConnectionEvent.Event>().take(3).toList()
            }
        }
        kotlinx.coroutines.yield()
        client.connectWebSocket()

        val list = eventsJob.await()
        assertTrue(list[0].payload is WsServerEvent.StepDelta)
        assertTrue(list[1].payload is WsServerEvent.PermissionRequest)
        val err = list[2].payload as WsServerEvent.BridgeError
        assertEquals("ws_decode_error", err.code)

        // Verify Authorization header was sent cleanly without ?token= query string leak.
        val wsReq = server.takeRequest(2, TimeUnit.SECONDS)!!
        assertEquals("Bearer tok-ws", wsReq.getHeader("Authorization"))
        assertEquals("/ws", wsReq.path)

        assertTrue(client.send(WsClientMessage.SessionPrompt("s1", "hello")))
        val sent = withTimeout(2_000) { serverMsg.await() }
        assertTrue(sent.contains("\"session.prompt\""))
        client.close()
        assertTrue(closedLatch.await(2, TimeUnit.SECONDS))
    }

    @Test
    fun `skills rules and mcp endpoints send bearer auth and parse snapshots`() = runBlocking {
        server.enqueue(
            MockResponse().setResponseCode(200).setBody(
                """{"rules_tokens":40,"skills_tokens":120,"mcp_tokens":120,"plugins_tokens":0,"token_budget":20000,"rules":[{"name":"style.md","scope":"Global","path":"/home/u/.gemini/config/rules/style.md","preview":"Always be concise","estimated_tokens":40,"removable":true}],"skills":[{"name":"modv2","description":"MLBB pipeline","scope":"User","path":"/home/u/.gemini/config/skills/modv2/SKILL.md","estimated_tokens":120,"excluded":false,"removable":true}],"mcp_servers":[{"name":"context7","transport":"http","target":"https://mcp.context7.com/mcp","args":[],"enabled":true,"source":"Global"}],"plugins":[]}"""
            )
        )
        server.enqueue(
            MockResponse().setResponseCode(200).setBody(
                """{"name":"modv2","description":"MLBB pipeline","scope":"User","path":"/home/u/.gemini/config/skills/modv2/SKILL.md","content":"# Modv2 Docs","size_bytes":12,"truncated":false}"""
            )
        )
        server.enqueue(
            MockResponse().setResponseCode(200).setBody(
                """{"output":"ok","snapshot":{"rules_tokens":40,"skills_tokens":120,"mcp_tokens":120,"plugins_tokens":0,"token_budget":20000,"rules":[],"skills":[],"mcp_servers":[{"name":"context7","transport":"http","target":"https://mcp.context7.com/mcp","args":[],"enabled":true,"source":"Global"}],"plugins":[]}}"""
            )
        )

        val client = BridgeClient(server.url("/").toString().trimEnd('/')) { "tok-sk" }
        val cust = client.fetchCustomizations("/data/data/com.termux/files/home/proj")
        assertEquals(1, cust.skills.size)
        assertEquals("modv2", cust.skills[0].name)
        assertEquals(1, cust.rules.size)
        assertEquals("style.md", cust.rules[0].name)
        assertEquals(1, cust.mcpServers.size)
        assertEquals(120, cust.mcpTokens)

        val r1 = server.takeRequest(2, TimeUnit.SECONDS)!!
        assertEquals("Bearer tok-sk", r1.getHeader("Authorization"))
        assertTrue(r1.path!!.startsWith("/api/customizations"))

        val prev = client.previewSkill("modv2")
        assertEquals("# Modv2 Docs", prev.content)
        server.takeRequest(2, TimeUnit.SECONDS)!!

        val mcpRes = client.manageMcp("add", "context7", "http", "https://mcp.context7.com/mcp")
        assertEquals(1, mcpRes.snapshot.mcpServers.size)
        val r3 = server.takeRequest(2, TimeUnit.SECONDS)!!
        assertEquals("/api/mcp/manage", r3.path)
        assertTrue(r3.body.readUtf8().contains("context7"))
        client.close()
    }

    @Test
    fun `account endpoints decode email name avatar plan and login url cleanly`() = runBlocking {
        server.enqueue(
            MockResponse().setResponseCode(200).setBody(
                """{"agy_version":"1.6.4","bridge_version":"0.3.4","auth_tier":"Google AI Ultra","acp_ready":true,"home_dir":"/data/data/com.termux/files/home","active_sessions":[],"authenticated":true,"account_email":"mukti.dev@gmail.com","account_name":"Mukti Aji","avatar_base64":"iVBORw0KGgo=","plan_label":"Google AI Ultra"}"""
            )
        )
        server.enqueue(
            MockResponse().setResponseCode(200).setBody(
                """{"agy_version":"1.6.4","bridge_version":"0.3.4","auth_tier":null,"acp_ready":false,"home_dir":"/data/data/com.termux/files/home","active_sessions":[],"authenticated":false,"account_email":null,"account_name":null,"avatar_base64":null,"plan_label":null}"""
            )
        )
        server.enqueue(
            MockResponse().setResponseCode(200).setBody(
                """{"url":"https://accounts.google.com/o/oauth2/auth?state=xyz"}"""
            )
        )
        server.enqueue(
            MockResponse().setResponseCode(200).setBody(
                """{"agy_version":"1.6.4","bridge_version":"0.3.4","auth_tier":null,"acp_ready":false,"home_dir":"/data/data/com.termux/files/home","active_sessions":[],"authenticated":true,"account_email":"mukti.dev@gmail.com","account_name":"Mukti Aji","avatar_base64":null,"plan_label":"Google Antigravity (Google OAuth)"}"""
            )
        )

        val client = BridgeClient(server.url("/").toString().trimEnd('/')) { "tok-acc" }
        val refreshed = client.refreshAccountStatus()
        assertTrue(refreshed.authenticated)
        assertEquals("mukti.dev@gmail.com", refreshed.accountEmail)
        assertEquals("Mukti Aji", refreshed.accountName)
        assertEquals("iVBORw0KGgo=", refreshed.avatarBase64)
        assertEquals("Google AI Ultra", refreshed.planLabel)
        assertEquals("/api/account/refresh", server.takeRequest(2, TimeUnit.SECONDS)!!.path)

        val loggedOut = client.logoutAccount()
        assertTrue(!loggedOut.authenticated)
        assertEquals("/api/account/logout", server.takeRequest(2, TimeUnit.SECONDS)!!.path)

        val loginStart = client.startAccountLogin()
        assertTrue(loginStart.url.startsWith("https://accounts.google.com/"))
        assertEquals("/api/account/login/start", server.takeRequest(2, TimeUnit.SECONDS)!!.path)

        val completed = client.completeAccountLogin("4/test-auth-code")
        assertTrue(completed.authenticated)
        val completeReq = server.takeRequest(2, TimeUnit.SECONDS)!!
        assertEquals("/api/account/login/complete", completeReq.path)
        assertTrue(completeReq.body.readUtf8().contains("4/test-auth-code"))
        client.close()
    }
}
