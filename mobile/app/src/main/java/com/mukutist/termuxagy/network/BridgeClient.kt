package com.mukutist.termuxagy.network

import com.mukutist.termuxagy.model.BridgeHealthDto
import com.mukutist.termuxagy.model.BridgeJson
import com.mukutist.termuxagy.model.BridgeLoginStartDto
import com.mukutist.termuxagy.model.BridgeStatusDto
import com.mukutist.termuxagy.model.CustomizationsSnapshotDto
import com.mukutist.termuxagy.model.FsListDto
import com.mukutist.termuxagy.model.ModelsCatalogDto
import com.mukutist.termuxagy.model.SessionsListDto
import com.mukutist.termuxagy.model.SkillImportResponseDto
import com.mukutist.termuxagy.model.SkillPreviewDto
import com.mukutist.termuxagy.model.SnapshotWrapperDto
import com.mukutist.termuxagy.model.UsageSnapshotDto
import com.mukutist.termuxagy.model.WsClientMessage
import com.mukutist.termuxagy.model.WsServerEvent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.io.IOException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

sealed class BridgeApiException(message: String) : Exception(message) {
    class Unauthorized(message: String = "Invalid or missing bearer token") : BridgeApiException(message)
    class HttpError(val code: Int, message: String) : BridgeApiException(message)
    class NetworkError(message: String) : BridgeApiException(message)
}

sealed interface WsConnectionEvent {
    data object Connecting : WsConnectionEvent
    data object Connected : WsConnectionEvent
    data class Event(val payload: WsServerEvent) : WsConnectionEvent
    data class Disconnected(val reason: String?) : WsConnectionEvent
}

class BridgeClient(
    private val baseUrl: String,
    private val tokenProvider: () -> String
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val http: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(5, TimeUnit.SECONDS)
        .readTimeout(25, TimeUnit.SECONDS)
        .writeTimeout(15, TimeUnit.SECONDS)
        .pingInterval(20, TimeUnit.SECONDS)
        .build()

    private val _events = MutableSharedFlow<WsConnectionEvent>(
        extraBufferCapacity = 1024,
        onBufferOverflow = BufferOverflow.DROP_OLDEST
    )
    val events: SharedFlow<WsConnectionEvent> = _events.asSharedFlow()

    @Volatile
    private var activeSocket: WebSocket? = null
    private val wantConnected = AtomicBoolean(false)
    private val reconnectAttempt = AtomicInteger(0)

    @Volatile
    private var reconnectJob: Job? = null

    suspend fun fetchHealth(): BridgeHealthDto? = withContext(Dispatchers.IO) {
        runCatching {
            val req = Request.Builder().url("$baseUrl/health").get().build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return@runCatching null
                val body = resp.body?.string().orEmpty()
                BridgeJson.rest.decodeFromString(BridgeHealthDto.serializer(), body)
            }
        }.getOrNull()
    }

    suspend fun checkHealth(): Boolean = fetchHealth()?.ok == true

    suspend fun fetchStatus(): BridgeStatusDto =
        decodeRest("/api/status", BridgeStatusDto.serializer())

    suspend fun refreshAccountStatus(): BridgeStatusDto =
        postJson("$baseUrl/api/account/refresh", "{}", BridgeStatusDto.serializer())

    suspend fun logoutAccount(): BridgeStatusDto =
        postJson("$baseUrl/api/account/logout", "{}", BridgeStatusDto.serializer())

    suspend fun startAccountLogin(): BridgeLoginStartDto =
        postJson("$baseUrl/api/account/login/start", "{}", BridgeLoginStartDto.serializer())

    suspend fun completeAccountLogin(code: String): BridgeStatusDto {
        val payload = buildJsonObject { put("code", code) }.toString()
        return postJson("$baseUrl/api/account/login/complete", payload, BridgeStatusDto.serializer())
    }

    suspend fun fetchModels(): ModelsCatalogDto =
        decodeRest("/api/models", ModelsCatalogDto.serializer())

    suspend fun fetchUsage(): UsageSnapshotDto =
        decodeRest("/api/usage", UsageSnapshotDto.serializer())

    suspend fun listDirectory(path: String? = null): FsListDto {
        val urlBuilder = "$baseUrl/api/fs/list".toHttpUrl().newBuilder()
        if (!path.isNullOrBlank()) {
            urlBuilder.addQueryParameter("path", path)
        }
        return decodeRestUrl(urlBuilder.build().toString(), FsListDto.serializer())
    }

    suspend fun listSessions(cwd: String? = null): SessionsListDto {
        val urlBuilder = "$baseUrl/api/sessions".toHttpUrl().newBuilder()
        if (!cwd.isNullOrBlank()) {
            urlBuilder.addQueryParameter("cwd", cwd)
        }
        return decodeRestUrl(urlBuilder.build().toString(), SessionsListDto.serializer())
    }

    suspend fun fetchCustomizations(cwd: String? = null): CustomizationsSnapshotDto {
        val urlBuilder = "$baseUrl/api/customizations".toHttpUrl().newBuilder()
        if (!cwd.isNullOrBlank()) {
            urlBuilder.addQueryParameter("cwd", cwd)
        }
        return decodeRestUrl(urlBuilder.build().toString(), CustomizationsSnapshotDto.serializer())
    }

    suspend fun previewSkill(name: String, cwd: String? = null): SkillPreviewDto {
        val urlBuilder = "$baseUrl/api/skills/preview".toHttpUrl().newBuilder()
            .addQueryParameter("name", name)
        if (!cwd.isNullOrBlank()) {
            urlBuilder.addQueryParameter("cwd", cwd)
        }
        return decodeRestUrl(urlBuilder.build().toString(), SkillPreviewDto.serializer())
    }

    suspend fun importSkillBytes(
        filename: String,
        contentBase64: String,
        overwrite: Boolean = true
    ): SkillImportResponseDto {
        val payload = buildJsonObject {
            put("filename", filename)
            put("content_base64", contentBase64)
            put("overwrite", overwrite)
        }.toString()
        return postJson("$baseUrl/api/skills/import", payload, SkillImportResponseDto.serializer())
    }

    suspend fun installSkillFromPath(
        path: String,
        overwrite: Boolean = true
    ): SkillImportResponseDto {
        val payload = buildJsonObject {
            put("path", path)
            put("overwrite", overwrite)
        }.toString()
        return postJson("$baseUrl/api/skills/install-path", payload, SkillImportResponseDto.serializer())
    }

    suspend fun installSkillFromUrl(
        url: String,
        overwrite: Boolean = true
    ): SkillImportResponseDto {
        val payload = buildJsonObject {
            put("url", url)
            put("overwrite", overwrite)
        }.toString()
        return postJson("$baseUrl/api/skills/install-url", payload, SkillImportResponseDto.serializer())
    }

    suspend fun removeUserSkill(name: String): SnapshotWrapperDto {
        val payload = buildJsonObject { put("name", name) }.toString()
        return postJson("$baseUrl/api/skills/remove", payload, SnapshotWrapperDto.serializer())
    }

    suspend fun previewRule(target: String, cwd: String? = null): SkillPreviewDto {
        val urlBuilder = "$baseUrl/api/rules/preview".toHttpUrl().newBuilder()
            .addQueryParameter("target", target)
        if (!cwd.isNullOrBlank()) {
            urlBuilder.addQueryParameter("cwd", cwd)
        }
        return decodeRestUrl(urlBuilder.build().toString(), SkillPreviewDto.serializer())
    }

    suspend fun saveRule(name: String, content: String): SnapshotWrapperDto {
        val payload = buildJsonObject {
            put("name", name)
            put("content", content)
        }.toString()
        return postJson("$baseUrl/api/rules/save", payload, SnapshotWrapperDto.serializer())
    }

    suspend fun removeRule(name: String): SnapshotWrapperDto {
        val payload = buildJsonObject { put("name", name) }.toString()
        return postJson("$baseUrl/api/rules/remove", payload, SnapshotWrapperDto.serializer())
    }

    suspend fun manageMcp(
        op: String,
        name: String,
        transport: String? = null,
        target: String? = null,
        args: List<String> = emptyList()
    ): SnapshotWrapperDto {
        val payload = buildJsonObject {
            put("op", op)
            put("name", name)
            if (!transport.isNullOrBlank()) put("transport", transport)
            if (!target.isNullOrBlank()) put("target", target)
            if (args.isNotEmpty()) {
                putJsonArray("args") { args.forEach { add(it) } }
            }
        }.toString()
        return postJson("$baseUrl/api/mcp/manage", payload, SnapshotWrapperDto.serializer())
    }

    suspend fun togglePlugin(name: String, enabled: Boolean): SnapshotWrapperDto {
        val payload = buildJsonObject {
            put("name", name)
            put("enabled", enabled)
        }.toString()
        return postJson("$baseUrl/api/plugins/toggle", payload, SnapshotWrapperDto.serializer())
    }

    suspend fun installPlugin(target: String): SnapshotWrapperDto {
        val payload = buildJsonObject { put("target", target) }.toString()
        return postJson("$baseUrl/api/plugins/install", payload, SnapshotWrapperDto.serializer())
    }

    private suspend fun <T> postJson(
        fullUrl: String,
        jsonBody: String,
        serializer: kotlinx.serialization.KSerializer<T>
    ): T = withContext(Dispatchers.IO) {
        val tok = tokenProvider().trim()
        val req = Request.Builder()
            .url(fullUrl)
            .header("Authorization", "Bearer $tok")
            .post(jsonBody.toRequestBody("application/json; charset=utf-8".toMediaType()))
            .build()
        executeAndDecode(req, serializer)
    }

    private suspend fun <T> decodeRest(
        path: String,
        serializer: kotlinx.serialization.KSerializer<T>
    ): T = decodeRestUrl("$baseUrl$path", serializer)

    private suspend fun <T> decodeRestUrl(
        fullUrl: String,
        serializer: kotlinx.serialization.KSerializer<T>
    ): T = withContext(Dispatchers.IO) {
        val tok = tokenProvider().trim()
        val req = Request.Builder()
            .url(fullUrl)
            .header("Authorization", "Bearer $tok")
            .get()
            .build()
        executeAndDecode(req, serializer)
    }

    private fun <T> executeAndDecode(
        req: Request,
        serializer: kotlinx.serialization.KSerializer<T>
    ): T {
        try {
            http.newCall(req).execute().use { resp ->
                val raw = resp.body?.string().orEmpty()
                when {
                    resp.code == 401 ->
                        throw BridgeApiException.Unauthorized(raw.ifBlank { "Unauthorized (401)" })
                    !resp.isSuccessful -> {
                        val msg = runCatching {
                            BridgeJson.rest.parseToJsonElement(raw).jsonObject["message"]
                                ?.jsonPrimitive?.contentOrNull?.ifBlank { raw } ?: raw
                        }.getOrDefault(raw)
                        throw BridgeApiException.HttpError(resp.code, msg.ifBlank { "HTTP ${resp.code}" })
                    }
                    else -> return BridgeJson.rest.decodeFromString(serializer, raw)
                }
            }
        } catch (e: BridgeApiException) {
            throw e
        } catch (e: IOException) {
            throw BridgeApiException.NetworkError(e.message ?: "Bridge unreachable")
        }
    }

    fun connectWebSocket() {
        wantConnected.set(true)
        reconnectJob?.cancel()
        openSocketOnce()
    }

    private fun openSocketOnce() {
        if (!wantConnected.get()) return
        val old = activeSocket
        activeSocket = null
        old?.cancel()
        _events.tryEmit(WsConnectionEvent.Connecting)

        val wsSchemeUrl = when {
            baseUrl.startsWith("https://") -> "wss://${baseUrl.removePrefix("https://")}"
            baseUrl.startsWith("http://") -> "ws://${baseUrl.removePrefix("http://")}"
            else -> baseUrl
        }
        val tok = tokenProvider().trim()
        val req = Request.Builder()
            .url("$wsSchemeUrl/ws")
            .header("Authorization", "Bearer $tok")
            .build()

        activeSocket = http.newWebSocket(req, object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                if (activeSocket !== webSocket) return
                reconnectAttempt.set(0)
                _events.tryEmit(WsConnectionEvent.Connected)
            }

            override fun onMessage(webSocket: WebSocket, text: String) {
                if (activeSocket !== webSocket) return
                runCatching { BridgeJson.decodeServerEvent(text) }
                    .onSuccess { decoded -> _events.tryEmit(WsConnectionEvent.Event(decoded)) }
                    .onFailure { err ->
                        _events.tryEmit(
                            WsConnectionEvent.Event(
                                WsServerEvent.BridgeError(
                                    sessionId = null,
                                    code = "ws_decode_error",
                                    message = "Malformed bridge frame: ${err.message ?: "decode failed"}",
                                    recoverable = true
                                )
                            )
                        )
                    }
            }

            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                webSocket.close(1000, null)
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                if (activeSocket !== webSocket) return
                activeSocket = null
                _events.tryEmit(WsConnectionEvent.Disconnected(reason.ifBlank { null }))
                scheduleReconnect()
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                if (activeSocket !== webSocket) return
                activeSocket = null
                _events.tryEmit(WsConnectionEvent.Disconnected(t.message))
                scheduleReconnect()
            }
        })
    }

    private fun scheduleReconnect() {
        if (!wantConnected.get()) return
        if (reconnectJob?.isActive == true) return
        val attempt = reconnectAttempt.getAndIncrement().coerceAtMost(3)
        val delayMs = 1000L * (1L shl attempt)
        reconnectJob = scope.launch {
            delay(delayMs)
            if (wantConnected.get() && activeSocket == null) {
                openSocketOnce()
            }
        }
    }

    fun disconnectWebSocket() {
        wantConnected.set(false)
        reconnectJob?.cancel()
        reconnectJob = null
        val old = activeSocket
        activeSocket = null
        old?.close(1000, "client_disconnect")
    }

    fun close() {
        disconnectWebSocket()
        scope.cancel()
        http.dispatcher.executorService.shutdown()
        http.connectionPool.evictAll()
    }

    fun send(msg: WsClientMessage): Boolean {
        val sock = activeSocket ?: return false
        val encoded = BridgeJson.encodeClientMessage(msg)
        return sock.send(encoded)
    }
}
