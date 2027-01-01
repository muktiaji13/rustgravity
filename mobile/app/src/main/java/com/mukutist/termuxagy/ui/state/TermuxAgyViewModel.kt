package com.mukutist.termuxagy.ui.state

import android.app.Application
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Base64
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.mukutist.termuxagy.data.SettingsStore
import com.mukutist.termuxagy.model.ExecutionMode
import com.mukutist.termuxagy.model.PromptImageDto
import com.mukutist.termuxagy.model.SessionStatus
import com.mukutist.termuxagy.model.WsClientMessage
import com.mukutist.termuxagy.model.WsServerEvent
import com.mukutist.termuxagy.network.BridgeClient
import com.mukutist.termuxagy.network.SetupHttpServer
import com.mukutist.termuxagy.network.TermuxIntentLauncher
import com.mukutist.termuxagy.network.WakeResult
import com.mukutist.termuxagy.network.WsConnectionEvent
import com.mukutist.termuxagy.service.KeepAliveService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.util.UUID

class TermuxAgyViewModel(application: Application) : AndroidViewModel(application) {
    private val appContext = application.applicationContext
    private val settings = SettingsStore(appContext)
    private val pairingToken: String = settings.getOrCreatePairingToken()
    private val bridgeBaseUrl: String = "http://127.0.0.1:${settings.bridgePort}"

    private val bridgeClient = BridgeClient(bridgeBaseUrl) { pairingToken }
    private var setupServer: SetupHttpServer? = null
    private var setupPollJob: Job? = null

    @Volatile
    private var appInForeground: Boolean = true

    @Volatile
    private var pendingTargetSessionId: String? = null

    private val _uiState = MutableStateFlow(
        AppUiState(
            currentWorkspace = settings.lastWorkspacePath,
            keepAliveEnabled = settings.keepAliveEnabled,
            sendOnEnter = settings.sendOnEnter
        )
    )
    val uiState: StateFlow<AppUiState> = _uiState.asStateFlow()

    init {
        observeWebSocket()
        initializeConnection()
    }

    fun setAppForeground(inForeground: Boolean) {
        appInForeground = inForeground
    }

    fun initializeConnection() {
        viewModelScope.launch {
            _uiState.update { it.copy(connectionStage = ConnectionStage.CHECKING, lastError = null) }
            val initialHealth = bridgeClient.fetchHealth()
            if (initialHealth?.ok == true) {
                if (isBridgeVersionCompatible(initialHealth.bridgeVersion)) {
                    onBridgeReachable()
                    return@launch
                }
                attemptBridgeAutoUpgrade(initialHealth.bridgeVersion)
                return@launch
            }
            if (TermuxIntentLauncher.hasRunCommandPermission(appContext)) {
                val wake = TermuxIntentLauncher.wakeBridge(appContext)
                if (wake is WakeResult.Launched) {
                    repeat(6) {
                        delay(500)
                        val wokeHealth = bridgeClient.fetchHealth()
                        if (wokeHealth?.ok == true) {
                            if (isBridgeVersionCompatible(wokeHealth.bridgeVersion)) {
                                onBridgeReachable()
                                return@launch
                            }
                            attemptBridgeAutoUpgrade(wokeHealth.bridgeVersion)
                            return@launch
                        }
                    }
                }
            }
            enterSetupMode()
        }
    }

    private suspend fun attemptBridgeAutoUpgrade(foundVersion: String) {
        val cmd = startSetupServerCommand()
        if (cmd != null && TermuxIntentLauncher.hasRunCommandPermission(appContext)) {
            _uiState.update {
                it.copy(
                    connectionStage = ConnectionStage.CHECKING,
                    setupNote = "Updating Termux bridge v$foundVersion → v$MIN_BRIDGE_VERSION..."
                )
            }
            val res = TermuxIntentLauncher.runShellCommand(appContext, cmd)
            if (res is WakeResult.Launched) {
                repeat(16) {
                    delay(500)
                    val h = bridgeClient.fetchHealth()
                    if (h?.ok == true && isBridgeVersionCompatible(h.bridgeVersion)) {
                        onBridgeReachable()
                        return
                    }
                }
            }
        }
        enterSetupMode(
            customNote = "Bridge Termux perlu update ($foundVersion → $MIN_BRIDGE_VERSION) agar mode Auto & Turbo aktif. Ketuk Copy & Open Termux lalu tempel sekali."
        )
    }

    private fun startSetupServerCommand(): String? {
        val srv = setupServer ?: SetupHttpServer(
            assetLoader = { appContext.assets.open("bin/arm64-v8a/termux-agy-bridge") },
            token = pairingToken,
            preferredPort = 49219,
            bridgePort = settings.bridgePort
        ).also { setupServer = it }
        return runCatching { srv.start() }.getOrNull()?.let { port ->
            "curl -fsSL \"http://127.0.0.1:$port/install.sh?s=${srv.setupSecret}\" | sh"
        }
    }

    private fun isBridgeVersionCompatible(version: String): Boolean {
        val cur = version.trim().split('.').mapNotNull { it.toIntOrNull() }
        val min = MIN_BRIDGE_VERSION.split('.').mapNotNull { it.toIntOrNull() }
        if (cur.isEmpty()) return false
        for (i in min.indices) {
            val c = cur.getOrElse(i) { 0 }
            val m = min[i]
            if (c != m) return c > m
        }
        return true
    }

    private fun enterSetupMode(customNote: String? = null) {
        val srv = setupServer ?: SetupHttpServer(
            assetLoader = { appContext.assets.open("bin/arm64-v8a/termux-agy-bridge") },
            token = pairingToken,
            preferredPort = 49219,
            bridgePort = settings.bridgePort
        ).also { setupServer = it }
        val startResult = runCatching { srv.start() }
        val port = startResult.getOrNull()
        val cmd = if (port != null) {
            "curl -fsSL \"http://127.0.0.1:$port/install.sh?s=${srv.setupSecret}\" | sh"
        } else {
            TermuxIntentLauncher.manualStartCommand()
        }
        val baseNote = when {
            startResult.isFailure ->
                "Gagal membuka server pairing lokal (${startResult.exceptionOrNull()?.message ?: "port unavailable"})."
            customNote != null -> customNote
            TermuxIntentLauncher.isTermuxInstalled(appContext) ->
                "Salin perintah setup di bawah lalu tempel sekali di Termux."
            else ->
                "Aplikasi Termux belum terpasang di HP ini."
        }
        _uiState.update {
            it.copy(
                connectionStage = ConnectionStage.NEEDS_SETUP,
                setupCommand = cmd,
                setupNote = baseNote
            )
        }
        startSetupPolling()
    }

    private fun startSetupPolling() {
        setupPollJob?.cancel()
        setupPollJob = viewModelScope.launch {
            while (isActive) {
                delay(1200)
                val health = bridgeClient.fetchHealth()
                if (health?.ok == true && isBridgeVersionCompatible(health.bridgeVersion)) {
                    onBridgeReachable()
                    break
                }
            }
        }
    }

    private fun onBridgeReachable() {
        setupPollJob?.cancel()
        setupServer?.stop()
        setupServer = null
        _uiState.update { it.copy(connectionStage = ConnectionStage.CONNECTING, setupNote = null) }
        bridgeClient.connectWebSocket()
    }

    private fun observeWebSocket() {
        viewModelScope.launch {
            bridgeClient.events.collect { wsEv ->
                when (wsEv) {
                    WsConnectionEvent.Connecting -> {
                        if (_uiState.value.connectionStage != ConnectionStage.NEEDS_SETUP) {
                            _uiState.update { it.copy(connectionStage = ConnectionStage.CONNECTING) }
                        }
                    }

                    WsConnectionEvent.Connected -> {
                        _uiState.update { it.copy(connectionStage = ConnectionStage.ONLINE, lastError = null) }
                        refreshMetadataAndReattach()
                    }

                    is WsConnectionEvent.Disconnected -> {
                        _uiState.update { cur ->
                            if (cur.connectionStage == ConnectionStage.NEEDS_SETUP) cur
                            else cur.copy(connectionStage = ConnectionStage.RECONNECTING)
                        }
                    }

                    is WsConnectionEvent.Event -> {
                        handleIncomingEvent(wsEv.payload)
                    }
                }
            }
        }
    }

    private fun handleIncomingEvent(ev: WsServerEvent) {
        val prevState = _uiState.value
        val nextState = reduceBridgeEvent(prevState, ev)
        _uiState.value = nextState

        val runningCount = nextState.sessions.values.count { it.status == SessionStatus.RUNNING }
        val waitingCount = nextState.sessions.values.count { it.status == SessionStatus.WAITING_PERMISSION }
        KeepAliveService.syncForeground(appContext, nextState.keepAliveEnabled, runningCount, waitingCount)

        when (ev) {
            is WsServerEvent.PermissionRequest -> {
                if (!appInForeground || ev.sessionId != nextState.activeSessionId) {
                    val title = nextState.sessions[ev.sessionId]?.title ?: "Session"
                    KeepAliveService.notifyBackgroundEvent(
                        context = appContext,
                        sessionId = ev.sessionId,
                        title = "$title butuh persetujuan",
                        body = ev.command ?: ev.title,
                        isPermissionAlert = true
                    )
                }
            }

            is WsServerEvent.TurnDone -> {
                if (!appInForeground) {
                    val title = nextState.sessions[ev.sessionId]?.title ?: "Session"
                    KeepAliveService.notifyBackgroundEvent(
                        context = appContext,
                        sessionId = ev.sessionId,
                        title = "$title selesai",
                        body = "Agent selesai memproses perintah (${ev.stopReason}).",
                        isPermissionAlert = false
                    )
                }
                refreshUsageAndHistory()
                if (!ev.stopReason.equals("cancelled", ignoreCase = true) &&
                    ev.stopReason != "history_loaded"
                ) {
                    dispatchNextQueuedIfIdle(ev.sessionId)
                }
            }

            is WsServerEvent.SessionReady -> {
                refreshUsageAndHistory()
                refreshCustomizations(ev.cwd)
            }

            else -> {}
        }
    }

    fun openNotificationSession(sessionId: String) {
        pendingTargetSessionId = sessionId
        if (_uiState.value.connectionStage == ConnectionStage.ONLINE) {
            selectSession(sessionId)
            pendingTargetSessionId = null
        }
    }

    private fun refreshMetadataAndReattach() {
        viewModelScope.launch {
            runCatching { bridgeClient.fetchStatus() }.onSuccess { st ->
                _uiState.update { it.copy(bridgeStatus = st) }
            }
            runCatching { bridgeClient.fetchModels() }.onSuccess { cat ->
                _uiState.update {
                    it.copy(
                        modelsCatalog = cat,
                        modelFamilies = groupModelCatalog(cat)
                    )
                }
            }
            refreshUsageAndHistory()
            refreshCustomizations(_uiState.value.currentWorkspace)

            val targetFromNotif = pendingTargetSessionId
            pendingTargetSessionId = null
            val liveIds = _uiState.value.sessions.keys.toList()
            when {
                !targetFromNotif.isNullOrBlank() -> {
                    for (sid in liveIds) {
                        if (sid != targetFromNotif) {
                            bridgeClient.send(WsClientMessage.SessionAttach(sid))
                        }
                    }
                    selectSession(targetFromNotif)
                }
                liveIds.isNotEmpty() -> {
                    for (sid in liveIds) {
                        bridgeClient.send(WsClientMessage.SessionAttach(sid))
                    }
                }
                else -> {
                    createNewSession(_uiState.value.currentWorkspace)
                }
            }
        }
    }

    fun refreshUsageAndModels() {
        viewModelScope.launch {
            runCatching { bridgeClient.fetchStatus() }.onSuccess { st ->
                _uiState.update { it.copy(bridgeStatus = st) }
            }
            runCatching { bridgeClient.fetchModels() }.onSuccess { cat ->
                _uiState.update {
                    it.copy(modelsCatalog = cat, modelFamilies = groupModelCatalog(cat))
                }
            }
            refreshUsageAndHistory()
        }
    }

    fun refreshAccountStatus() {
        viewModelScope.launch {
            _uiState.update {
                it.copy(accountActionBusy = true, accountActionError = null, accountActionMessage = null)
            }
            runCatching { bridgeClient.refreshAccountStatus() }
                .onSuccess { st ->
                    _uiState.update {
                        it.copy(
                            bridgeStatus = st,
                            accountActionBusy = false,
                            accountActionMessage = if (st.authenticated) "Account refreshed." else "No active Google account detected."
                        )
                    }
                    refreshUsageAndHistory()
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(accountActionBusy = false, accountActionError = e.message ?: "Failed refreshing account")
                    }
                }
        }
    }

    fun logoutAccount() {
        viewModelScope.launch {
            _uiState.update {
                it.copy(
                    accountActionBusy = true,
                    accountActionError = null,
                    accountActionMessage = null,
                    accountLoginUrl = null
                )
            }
            runCatching { bridgeClient.logoutAccount() }
                .onSuccess { st ->
                    _uiState.update {
                        it.copy(
                            bridgeStatus = st,
                            accountActionBusy = false,
                            accountActionMessage = "Signed out of Google Antigravity CLI."
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(accountActionBusy = false, accountActionError = e.message ?: "Failed signing out")
                    }
                }
        }
    }

    fun startAccountLogin() {
        viewModelScope.launch {
            _uiState.update {
                it.copy(
                    accountActionBusy = true,
                    accountActionError = null,
                    accountActionMessage = null,
                    accountLoginUrl = null
                )
            }
            runCatching { bridgeClient.startAccountLogin() }
                .onSuccess { res ->
                    _uiState.update {
                        it.copy(
                            accountActionBusy = false,
                            accountLoginUrl = res.url,
                            accountActionMessage = "Open the login URL, complete Google Sign-In, then paste the code below."
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(accountActionBusy = false, accountActionError = e.message ?: "Failed starting login")
                    }
                }
        }
    }

    fun completeAccountLogin(code: String) {
        val clean = code.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            _uiState.update {
                it.copy(accountActionBusy = true, accountActionError = null, accountActionMessage = null)
            }
            runCatching { bridgeClient.completeAccountLogin(clean) }
                .onSuccess { st ->
                    _uiState.update {
                        it.copy(
                            bridgeStatus = st,
                            accountActionBusy = false,
                            accountLoginUrl = null,
                            accountActionMessage = "Signed in as ${st.accountEmail ?: st.accountName ?: "Google Account"}."
                        )
                    }
                    refreshUsageAndModels()
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(accountActionBusy = false, accountActionError = e.message ?: "Sign-in verification failed")
                    }
                }
        }
    }

    fun clearAccountBanner() {
        _uiState.update { it.copy(accountActionError = null, accountActionMessage = null) }
    }

    private fun refreshUsageAndHistory() {
        viewModelScope.launch {
            runCatching { bridgeClient.fetchUsage() }.onSuccess { u ->
                _uiState.update { it.copy(usageSnapshot = u) }
            }
            runCatching { bridgeClient.listSessions(null) }.onSuccess { res ->
                _uiState.update { it.copy(remoteHistory = res.sessions) }
            }
        }
    }

    fun createNewSession(workspacePath: String = _uiState.value.currentWorkspace) {
        val reqId = UUID.randomUUID().toString()
        settings.lastWorkspacePath = workspacePath
        _uiState.update {
            it.copy(pendingNewSessionReqId = reqId, currentWorkspace = workspacePath)
        }
        bridgeClient.send(
            WsClientMessage.SessionNew(
                clientReqId = reqId,
                cwd = workspacePath,
                model = settings.defaultModelFamily,
                thoughtLevel = settings.defaultEffort,
                executionMode = settings.defaultMode
            )
        )
    }

    fun selectSession(sessionId: String, cwd: String? = null) {
        val existing = _uiState.value.sessions[sessionId]
        val nextBanner = if (_uiState.value.backgroundAlertBanner?.sessionId == sessionId) {
            null
        } else {
            _uiState.value.backgroundAlertBanner
        }
        val nextCwd = existing?.cwd ?: cwd ?: _uiState.value.currentWorkspace
        _uiState.update {
            it.copy(
                activeSessionId = sessionId,
                currentWorkspace = nextCwd,
                backgroundAlertBanner = nextBanner,
                unreadSessionIds = it.unreadSessionIds - sessionId
            )
        }
        if (existing != null) {
            bridgeClient.send(WsClientMessage.SessionAttach(sessionId))
        } else {
            bridgeClient.send(WsClientMessage.SessionLoad(sessionId, nextCwd))
        }
        refreshCustomizations(nextCwd)
    }

    fun forkSession(sessionId: String) {
        val cwd = _uiState.value.sessions[sessionId]?.cwd ?: _uiState.value.currentWorkspace
        bridgeClient.send(WsClientMessage.SessionFork(sessionId, cwd))
    }

    fun deleteSession(sessionId: String) {
        bridgeClient.send(WsClientMessage.SessionDelete(sessionId))
        _uiState.update { cur ->
            val nextSessions = cur.sessions - sessionId
            val nextOrder = cur.sessionOrder.filterNot { it == sessionId }
            val nextActive = if (cur.activeSessionId == sessionId) nextOrder.firstOrNull() else cur.activeSessionId
            cur.copy(
                sessions = nextSessions,
                sessionOrder = nextOrder,
                activeSessionId = nextActive,
                unreadSessionIds = cur.unreadSessionIds - sessionId
            )
        }
    }

    fun updateActiveDraft(rawText: String) {
        val sid = _uiState.value.activeSessionId ?: return
        val sess = _uiState.value.sessions[sid] ?: return
        if (sess.draftText == rawText) return
        _uiState.update { cur ->
            val s = cur.sessions[sid] ?: return@update cur
            cur.copy(sessions = cur.sessions + (sid to s.copy(draftText = rawText)))
        }
    }

    fun submitOrEnqueuePrompt(rawText: String): Boolean {
        val sid = _uiState.value.activeSessionId ?: return false
        val sess = _uiState.value.sessions[sid]
        val isBusy = sess?.status == SessionStatus.RUNNING ||
            sess?.status == SessionStatus.WAITING_PERMISSION
        if (isBusy) {
            val trimmed = rawText.trim()
            val attachments = _uiState.value.pendingAttachments
            if (trimmed.isEmpty() && attachments.isEmpty()) return false
            _uiState.value = enqueuePromptItem(_uiState.value, sid, trimmed, attachments)
            updateActiveDraft("")
            return true
        }
        return sendPrompt(rawText)
    }

    fun removeQueuedPrompt(queueId: String) {
        val sid = _uiState.value.activeSessionId ?: return
        _uiState.value = removeQueuedPromptItem(_uiState.value, sid, queueId)
    }

    fun editQueuedPrompt(queueId: String): String? {
        val sid = _uiState.value.activeSessionId ?: return null
        val curDraft = _uiState.value.sessions[sid]?.draftText.orEmpty()
        val (nextState, editedText) = editQueuedPromptItem(_uiState.value, sid, queueId, curDraft)
        _uiState.value = nextState
        return editedText
    }

    fun undoUserTurn(userStableId: String): String? {
        val sid = _uiState.value.activeSessionId ?: return null
        val sess = _uiState.value.sessions[sid]
        if (sess?.status == SessionStatus.RUNNING || sess?.status == SessionStatus.WAITING_PERMISSION) {
            bridgeClient.send(WsClientMessage.SessionCancel(sid))
        }
        val curDraft = sess?.draftText.orEmpty()
        val (nextState, restoredText) = undoUserTurnItem(_uiState.value, sid, userStableId, curDraft)
        _uiState.value = nextState
        return restoredText
    }

    fun restoreDraftStash(): String? {
        val sid = _uiState.value.activeSessionId ?: return null
        val sess = _uiState.value.sessions[sid] ?: return null
        val stashed = sess.draftStash ?: return null
        _uiState.update { cur ->
            val s = cur.sessions[sid] ?: return@update cur
            cur.copy(
                sessions = cur.sessions + (sid to s.copy(draftText = stashed, draftStash = null))
            )
        }
        return stashed
    }

    fun clearSessionError() {
        val sid = _uiState.value.activeSessionId ?: return
        _uiState.update { cur ->
            val s = cur.sessions[sid] ?: return@update cur
            cur.copy(
                sessions = cur.sessions + (sid to s.copy(lastErrorMessage = null))
            )
        }
    }

    fun retryFailedTurn(): Boolean {
        val sid = _uiState.value.activeSessionId ?: return false
        val failedPrompt = _uiState.value.sessions[sid]?.failedPromptText?.trim().orEmpty()
        if (failedPrompt.isEmpty()) return false
        clearSessionError()
        return sendPrompt(failedPrompt)
    }

    private fun dispatchNextQueuedIfIdle(sessionId: String) {
        val sess = _uiState.value.sessions[sessionId] ?: return
        if (sess.status != SessionStatus.IDLE || sess.queuedPrompts.isEmpty()) return
        val first = sess.queuedPrompts.first()
        _uiState.update { cur ->
            val s = cur.sessions[sessionId] ?: return@update cur
            cur.copy(
                sessions = cur.sessions + (sessionId to s.copy(queuedPrompts = s.queuedPrompts.drop(1)))
            )
        }
        val ok = bridgeClient.send(
            WsClientMessage.SessionPrompt(
                sessionId = sessionId,
                text = first.text.ifEmpty { "Inspect attached image(s)." },
                images = first.attachments.map { PromptImageDto(it.mimeType, it.base64) }
            )
        )
        if (ok) {
            _uiState.value = appendOptimisticUserMessage(
                _uiState.value,
                sessionId,
                first.text,
                first.attachments.size
            )
        }
    }

    fun sendPrompt(rawText: String): Boolean {
        val text = rawText.trim()
        val attachments = _uiState.value.pendingAttachments
        if (text.isEmpty() && attachments.isEmpty()) return false
        val sid = _uiState.value.activeSessionId ?: return false

        val ok = bridgeClient.send(
            WsClientMessage.SessionPrompt(
                sessionId = sid,
                text = text.ifEmpty { "Inspect attached image(s)." },
                images = attachments.map { PromptImageDto(it.mimeType, it.base64) }
            )
        )
        if (!ok) {
            _uiState.update { it.copy(lastError = "Bridge offline; reconnect or wake Termux first.") }
            return false
        }
        _uiState.value = appendOptimisticUserMessage(_uiState.value, sid, text, attachments.size)
        updateActiveDraft("")
        return true
    }

    fun cancelTurn() {
        val sid = _uiState.value.activeSessionId ?: return
        bridgeClient.send(WsClientMessage.SessionCancel(sid))
    }

    fun updateModelAndEffort(modelFamilyId: String, effort: String) {
        val matchedFamily = _uiState.value.modelFamilies.firstOrNull { it.familyId == modelFamilyId }
        val effectiveEffort = if (matchedFamily != null && matchedFamily.supportedEfforts.isEmpty()) "" else effort
        settings.defaultModelFamily = modelFamilyId
        if (effectiveEffort.isNotBlank()) {
            settings.defaultEffort = effectiveEffort
        }
        val sid = _uiState.value.activeSessionId ?: return
        val resolvedModelId = matchedFamily?.variants
            ?.firstOrNull { effectiveEffort.isNotBlank() && it.effort.equals(effectiveEffort, ignoreCase = true) }
            ?.id
            ?: matchedFamily?.variants?.firstOrNull()?.id
            ?: modelFamilyId
        _uiState.update { cur ->
            val sess = cur.sessions[sid] ?: return@update cur
            cur.copy(
                sessions = cur.sessions + (
                    sid to sess.copy(
                        modelId = resolvedModelId,
                        thoughtLevel = effectiveEffort
                    )
                    )
            )
        }
        bridgeClient.send(
            WsClientMessage.SessionConfig(
                sessionId = sid,
                modelFamily = modelFamilyId,
                thoughtLevel = effectiveEffort.takeIf { it.isNotBlank() }
            )
        )
    }

    fun updateMode(mode: ExecutionMode) {
        settings.defaultMode = mode
        val sid = _uiState.value.activeSessionId ?: return
        _uiState.update { cur ->
            val sess = cur.sessions[sid] ?: return@update cur
            cur.copy(
                sessions = cur.sessions + (sid to sess.copy(executionMode = mode)),
                lastError = null
            )
        }
        bridgeClient.send(
            WsClientMessage.SessionConfig(
                sessionId = sid,
                executionMode = mode
            )
        )
    }

    fun replyPermission(sessionId: String, requestId: String, optionId: String, optionLabel: String) {
        _uiState.value = markPermissionResolved(_uiState.value, sessionId, requestId, optionLabel)
        bridgeClient.send(
            WsClientMessage.PermissionReply(
                sessionId = sessionId,
                requestId = requestId,
                optionId = optionId
            )
        )
    }

    fun browseFolder(path: String? = null) {
        viewModelScope.launch {
            runCatching { bridgeClient.listDirectory(path) }
                .onSuccess { listing ->
                    _uiState.update { it.copy(fsListing = listing) }
                }
                .onFailure { e ->
                    _uiState.update { it.copy(lastError = e.message ?: "Failed listing directory") }
                }
        }
    }

    fun loadWorkspaceMentionFiles() {
        val cwd = _uiState.value.currentWorkspace
        viewModelScope.launch {
            runCatching { bridgeClient.listDirectory(cwd) }
                .onSuccess { listing ->
                    _uiState.update { it.copy(workspaceMentionFiles = listing.entries) }
                }
        }
    }

    fun setWorkspace(path: String) {
        settings.lastWorkspacePath = path
        createNewSession(path)
    }

    fun attachPhoto(uri: Uri) {
        viewModelScope.launch {
            val encoded = withContext(Dispatchers.IO) { encodeScaledImage(uri) }
            if (encoded != null) {
                _uiState.update { it.copy(pendingAttachments = it.pendingAttachments + encoded) }
            } else {
                _uiState.update { it.copy(lastError = "Failed reading selected image") }
            }
        }
    }

    fun removeAttachment(id: String) {
        _uiState.update {
            it.copy(pendingAttachments = it.pendingAttachments.filterNot { a -> a.id == id })
        }
    }

    fun wakeBridge() {
        viewModelScope.launch {
            when (val res = TermuxIntentLauncher.wakeBridge(appContext)) {
                WakeResult.Launched -> {
                    _uiState.update { it.copy(setupNote = "Waking Termux bridge...") }
                    repeat(8) {
                        delay(500)
                        val h = bridgeClient.fetchHealth()
                        if (h?.ok == true) {
                            if (isBridgeVersionCompatible(h.bridgeVersion)) {
                                onBridgeReachable()
                                return@launch
                            }
                            attemptBridgeAutoUpgrade(h.bridgeVersion)
                            return@launch
                        }
                    }
                    _uiState.update { it.copy(lastError = "Bridge did not respond. Run `${TermuxIntentLauncher.manualStartCommand()}` in Termux.") }
                }
                WakeResult.MissingPermission -> {
                    _uiState.update { it.copy(lastError = "Allow 'Run commands in Termux environment' permission in Android Settings.") }
                }
                WakeResult.TermuxNotInstalled -> {
                    _uiState.update { it.copy(lastError = "Termux is not installed.") }
                }
                is WakeResult.Blocked -> {
                    _uiState.update { it.copy(lastError = "Background wake blocked: ${res.reason}") }
                }
            }
        }
    }

    fun openTermuxApp() {
        if (!TermuxIntentLauncher.openTermuxApp(appContext)) {
            _uiState.update { it.copy(lastError = "Unable to open Termux app.") }
        }
    }

    fun toggleKeepAlive(enabled: Boolean) {
        settings.keepAliveEnabled = enabled
        _uiState.update { it.copy(keepAliveEnabled = enabled) }
        val runningCount = _uiState.value.sessions.values.count { it.status == SessionStatus.RUNNING }
        val waitingCount = _uiState.value.sessions.values.count { it.status == SessionStatus.WAITING_PERMISSION }
        KeepAliveService.syncForeground(appContext, enabled, runningCount, waitingCount)
    }

    fun toggleSendOnEnter(enabled: Boolean) {
        settings.sendOnEnter = enabled
        _uiState.update { it.copy(sendOnEnter = enabled) }
    }

    fun dismissError() {
        _uiState.update { it.copy(lastError = null) }
    }

    fun refreshCustomizations(cwd: String? = _uiState.value.currentWorkspace) {
        viewModelScope.launch {
            runCatching { bridgeClient.fetchCustomizations(cwd) }
                .onSuccess { snap ->
                    _uiState.update { it.copy(customizations = snap) }
                }
        }
    }

    fun openSkillPreview(skillName: String) {
        val clean = skillName.trim().trimStart('/')
        if (clean.isEmpty()) return
        val cwd = _uiState.value.currentWorkspace
        viewModelScope.launch {
            _uiState.update { it.copy(skillPreviewLoading = true, skillActionError = null) }
            runCatching { bridgeClient.previewSkill(clean, cwd) }
                .onSuccess { prev ->
                    _uiState.update { it.copy(selectedSkillPreview = prev, skillPreviewLoading = false) }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillPreviewLoading = false,
                            skillActionError = e.message ?: "Failed loading SKILL.md"
                        )
                    }
                }
        }
    }

    fun closeSkillPreview() {
        _uiState.update { it.copy(selectedSkillPreview = null, skillPreviewLoading = false) }
    }

    fun clearSkillBanner() {
        _uiState.update { it.copy(skillActionError = null, skillActionMessage = null) }
    }

    fun importSkillFromDocumentUri(uri: Uri) {
        viewModelScope.launch {
            _uiState.update {
                it.copy(skillActionBusy = true, skillActionError = null, skillActionMessage = null)
            }
            val readResult = withContext(Dispatchers.IO) {
                runCatching {
                    val cr = appContext.contentResolver
                    var displayName = "skill.zip"
                    cr.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                        if (c.moveToFirst()) {
                            val idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                            if (idx >= 0) {
                                displayName = c.getString(idx)?.takeIf { it.isNotBlank() } ?: displayName
                            }
                        }
                    }
                    val bytes = cr.openInputStream(uri)?.use { stream ->
                        val maxCap = 10 * 1024 * 1024 + 1
                        val raw = ByteArrayOutputStream()
                        val buf = ByteArray(8192)
                        while (true) {
                            val read = stream.read(buf)
                            if (read <= 0) break
                            if (raw.size() + read > maxCap) {
                                throw IllegalStateException("Selected skill file exceeds 10 MiB limit")
                            }
                            raw.write(buf, 0, read)
                        }
                        raw.toByteArray()
                    } ?: throw IllegalStateException("Unable to read selected file")
                    displayName to Base64.encodeToString(bytes, Base64.NO_WRAP)
                }
            }
            readResult
                .onSuccess { (fname, b64) ->
                    runCatching { bridgeClient.importSkillBytes(fname, b64, overwrite = true) }
                        .onSuccess { res ->
                            _uiState.update {
                                it.copy(
                                    customizations = res.snapshot,
                                    skillActionBusy = false,
                                    skillActionMessage = "Skill '${res.imported.name}' installed!"
                                )
                            }
                        }
                        .onFailure { e ->
                            _uiState.update {
                                it.copy(
                                    skillActionBusy = false,
                                    skillActionError = e.message ?: "Failed importing skill"
                                )
                            }
                        }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "Failed reading file"
                        )
                    }
                }
        }
    }

    fun installSkillFromPath(path: String) {
        val clean = path.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            _uiState.update {
                it.copy(skillActionBusy = true, skillActionError = null, skillActionMessage = null)
            }
            runCatching { bridgeClient.installSkillFromPath(clean, overwrite = true) }
                .onSuccess { res ->
                    _uiState.update {
                        it.copy(
                            customizations = res.snapshot,
                            skillActionBusy = false,
                            skillActionMessage = "Skill '${res.imported.name}' installed!"
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "Failed installing skill from path"
                        )
                    }
                }
        }
    }

    fun installSkillFromUrl(url: String) {
        val clean = url.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            _uiState.update {
                it.copy(skillActionBusy = true, skillActionError = null, skillActionMessage = null)
            }
            runCatching { bridgeClient.installSkillFromUrl(clean, overwrite = true) }
                .onSuccess { res ->
                    _uiState.update {
                        it.copy(
                            customizations = res.snapshot,
                            skillActionBusy = false,
                            skillActionMessage = "Skill '${res.imported.name}' installed!"
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "Failed installing skill from URL"
                        )
                    }
                }
        }
    }

    fun removeUserSkill(name: String) {
        viewModelScope.launch {
            _uiState.update {
                it.copy(skillActionBusy = true, skillActionError = null, skillActionMessage = null)
            }
            runCatching { bridgeClient.removeUserSkill(name) }
                .onSuccess { res ->
                    _uiState.update { cur ->
                        val closePreview = cur.selectedSkillPreview?.name.equals(name, ignoreCase = true)
                        cur.copy(
                            customizations = res.snapshot,
                            selectedSkillPreview = if (closePreview) null else cur.selectedSkillPreview,
                            skillActionBusy = false,
                            skillActionMessage = "Removed skill '$name'"
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "Failed removing skill"
                        )
                    }
                }
        }
    }

    fun openRulePreview(target: String) {
        val clean = target.trim()
        if (clean.isEmpty()) return
        val cwd = _uiState.value.currentWorkspace
        viewModelScope.launch {
            _uiState.update { it.copy(skillPreviewLoading = true, skillActionError = null) }
            runCatching { bridgeClient.previewRule(clean, cwd) }
                .onSuccess { prev ->
                    _uiState.update { it.copy(selectedSkillPreview = prev, skillPreviewLoading = false) }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillPreviewLoading = false,
                            skillActionError = e.message ?: "Failed loading rule"
                        )
                    }
                }
        }
    }

    fun saveUserRule(name: String, content: String) {
        val cleanName = name.trim()
        val cleanContent = content.trim()
        if (cleanName.isEmpty() || cleanContent.isEmpty()) return
        viewModelScope.launch {
            _uiState.update {
                it.copy(skillActionBusy = true, skillActionError = null, skillActionMessage = null)
            }
            runCatching { bridgeClient.saveRule(cleanName, cleanContent) }
                .onSuccess { res ->
                    _uiState.update {
                        it.copy(
                            customizations = res.snapshot,
                            skillActionBusy = false,
                            skillActionMessage = res.output ?: "Rule '$cleanName' saved!"
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "Failed saving rule"
                        )
                    }
                }
        }
    }

    fun removeUserRule(name: String) {
        viewModelScope.launch {
            _uiState.update {
                it.copy(skillActionBusy = true, skillActionError = null, skillActionMessage = null)
            }
            runCatching { bridgeClient.removeRule(name) }
                .onSuccess { res ->
                    _uiState.update {
                        it.copy(
                            customizations = res.snapshot,
                            skillActionBusy = false,
                            skillActionMessage = "Removed rule '$name'"
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "Failed removing rule"
                        )
                    }
                }
        }
    }

    fun manageMcpServer(
        op: String,
        name: String,
        transport: String? = null,
        target: String? = null,
        argsRaw: String = ""
    ) {
        val cleanName = name.trim()
        if (cleanName.isEmpty()) return
        val splitArgs = argsRaw
            .trim()
            .split(Regex("\\s+"))
            .filter { it.isNotBlank() }
        viewModelScope.launch {
            _uiState.update {
                it.copy(skillActionBusy = true, skillActionError = null, skillActionMessage = null)
            }
            runCatching { bridgeClient.manageMcp(op, cleanName, transport, target, splitArgs) }
                .onSuccess { res ->
                    _uiState.update {
                        it.copy(
                            customizations = res.snapshot,
                            skillActionBusy = false,
                            skillActionMessage = "MCP '$cleanName' ($op) updated!"
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "MCP $op failed"
                        )
                    }
                }
        }
    }

    fun togglePlugin(name: String, enabled: Boolean) {
        viewModelScope.launch {
            _uiState.update { it.copy(skillActionBusy = true, skillActionError = null) }
            runCatching { bridgeClient.togglePlugin(name, enabled) }
                .onSuccess { res ->
                    _uiState.update {
                        it.copy(
                            customizations = res.snapshot,
                            skillActionBusy = false,
                            skillActionMessage = "Plugin '$name' ${if (enabled) "enabled" else "disabled"}"
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "Plugin toggle failed"
                        )
                    }
                }
        }
    }

    fun installPlugin(target: String) {
        val clean = target.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            _uiState.update { it.copy(skillActionBusy = true, skillActionError = null) }
            runCatching { bridgeClient.installPlugin(clean) }
                .onSuccess { res ->
                    _uiState.update {
                        it.copy(
                            customizations = res.snapshot,
                            skillActionBusy = false,
                            skillActionMessage = "Plugin installed!"
                        )
                    }
                }
                .onFailure { e ->
                    _uiState.update {
                        it.copy(
                            skillActionBusy = false,
                            skillActionError = e.message ?: "Plugin install failed"
                        )
                    }
                }
        }
    }

    private fun encodeScaledImage(uri: Uri): PendingAttachment? {
        return runCatching {
            val maxDim = 1280
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            appContext.contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, bounds)
            }
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null

            var sampleSize = 1
            while (bounds.outWidth / sampleSize > maxDim * 2 || bounds.outHeight / sampleSize > maxDim * 2) {
                sampleSize *= 2
            }

            val decodeOpts = BitmapFactory.Options().apply { inSampleSize = sampleSize }
            val decoded = appContext.contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, decodeOpts)
            } ?: return null

            val orientation = appContext.contentResolver.openInputStream(uri)?.use {
                ExifInterface(it).getAttributeInt(
                    ExifInterface.TAG_ORIENTATION,
                    ExifInterface.ORIENTATION_NORMAL
                )
            } ?: ExifInterface.ORIENTATION_NORMAL
            val rotated = rotateBitmapIfNeeded(decoded, orientation)
            if (rotated !== decoded) decoded.recycle()

            val scale = minOf(1.0f, maxDim.toFloat() / maxOf(rotated.width, rotated.height).toFloat())
            val finalBmp = if (scale < 1.0f) {
                Bitmap.createScaledBitmap(
                    rotated,
                    (rotated.width * scale).toInt().coerceAtLeast(1),
                    (rotated.height * scale).toInt().coerceAtLeast(1),
                    true
                )
            } else {
                rotated
            }
            val out = ByteArrayOutputStream()
            finalBmp.compress(Bitmap.CompressFormat.JPEG, 82, out)
            if (finalBmp !== rotated) finalBmp.recycle()
            rotated.recycle()

            val jpeg = out.toByteArray()
            PendingAttachment(
                id = UUID.randomUUID().toString(),
                name = "img-${jpeg.size / 1024}KB.jpg",
                mimeType = "image/jpeg",
                base64 = Base64.encodeToString(jpeg, Base64.NO_WRAP),
                sizeBytes = jpeg.size
            )
        }.getOrNull()
    }

    private fun rotateBitmapIfNeeded(bitmap: Bitmap, orientation: Int): Bitmap {
        val degrees = when (orientation) {
            ExifInterface.ORIENTATION_ROTATE_90 -> 90f
            ExifInterface.ORIENTATION_ROTATE_180 -> 180f
            ExifInterface.ORIENTATION_ROTATE_270 -> 270f
            else -> return bitmap
        }
        val matrix = Matrix().apply { postRotate(degrees) }
        return Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true)
    }

    override fun onCleared() {
        setupPollJob?.cancel()
        setupServer?.stop()
        bridgeClient.close()
        super.onCleared()
    }

    companion object {
        private const val MIN_BRIDGE_VERSION = "0.3.2"
    }
}
