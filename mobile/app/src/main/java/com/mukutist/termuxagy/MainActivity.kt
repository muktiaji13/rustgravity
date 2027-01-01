package com.mukutist.termuxagy

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.core.content.ContextCompat
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Dashboard
import androidx.compose.material.icons.rounded.Menu
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mukutist.termuxagy.model.ExecutionMode
import com.mukutist.termuxagy.model.SessionStatus
import com.mukutist.termuxagy.network.TermuxIntentLauncher
import com.mukutist.termuxagy.service.KeepAliveService
import com.mukutist.termuxagy.ui.components.ChatTimeline
import com.mukutist.termuxagy.ui.components.ComposerBar
import com.mukutist.termuxagy.ui.screens.DrawerContent
import com.mukutist.termuxagy.ui.screens.InspectorModalSheet
import com.mukutist.termuxagy.ui.screens.SettingsAndQuotaDialog
import com.mukutist.termuxagy.ui.screens.SetupOnboardingOverlay
import com.mukutist.termuxagy.ui.screens.SkillPreviewBottomSheet
import com.mukutist.termuxagy.ui.screens.WorkspacePickerDialog
import com.mukutist.termuxagy.ui.state.ConnectionStage
import com.mukutist.termuxagy.ui.state.TermuxAgyViewModel
import com.mukutist.termuxagy.ui.theme.RgPalette
import com.mukutist.termuxagy.ui.theme.TermuxAgyTheme
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val viewModel: TermuxAgyViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.parseColor("#0B0C0F")),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.parseColor("#050608"))
        )
        handleTargetSessionIntent(intent)

        setContent {
            TermuxAgyTheme {
                TermuxAgyRootScreen(viewModel = viewModel)
            }
        }
    }

    override fun onStart() {
        super.onStart()
        viewModel.setAppForeground(true)
    }

    override fun onStop() {
        viewModel.setAppForeground(false)
        super.onStop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleTargetSessionIntent(intent)
    }

    private fun handleTargetSessionIntent(intent: Intent?) {
        val targetSid = intent?.getStringExtra(KeepAliveService.EXTRA_SESSION_ID)
        if (!targetSid.isNullOrBlank()) {
            viewModel.openNotificationSession(targetSid)
        }
    }
}

@Composable
fun TermuxAgyRootScreen(viewModel: TermuxAgyViewModel) {
    val state by viewModel.uiState.collectAsState()
    val drawerState = rememberDrawerState(initialValue = DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val context = androidx.compose.ui.platform.LocalContext.current

    var inputValue by remember { mutableStateOf(TextFieldValue("")) }
    var showInspector by remember { mutableStateOf(false) }
    var showSettings by remember { mutableStateOf(false) }
    var showWorkspacePicker by remember { mutableStateOf(false) }
    var showSetupGuideOnly by remember { mutableStateOf(false) }

    val activeSession = state.activeSessionId?.let { state.sessions[it] }

    // Synchronize composer field when switching active session.
    LaunchedEffect(state.activeSessionId) {
        val sessionDraft = activeSession?.draftText.orEmpty()
        if (inputValue.text != sessionDraft) {
            inputValue = TextFieldValue(sessionDraft, TextRange(sessionDraft.length))
        }
    }

    val multiPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) {}
    val photoPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.PickVisualMedia()
    ) { uri ->
        if (uri != null) viewModel.attachPhoto(uri)
    }
    val skillDocPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) viewModel.importSkillFromDocumentUri(uri)
    }

    LaunchedEffect(Unit) {
        val toRequest = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
            ) {
                add(Manifest.permission.POST_NOTIFICATIONS)
            }
            if (ContextCompat.checkSelfPermission(context, TermuxIntentLauncher.PERMISSION_RUN_COMMAND) != PackageManager.PERMISSION_GRANTED) {
                add(TermuxIntentLauncher.PERMISSION_RUN_COMMAND)
            }
        }
        if (toRequest.isNotEmpty()) {
            multiPermissionLauncher.launch(toRequest.toTypedArray())
        }
    }

    val bgNeedsAttentionCount = state.sessions.values.count {
        it.sessionId != state.activeSessionId && it.status == SessionStatus.WAITING_PERMISSION
    }

    ModalNavigationDrawer(
        drawerState = drawerState,
        drawerContent = {
            ModalDrawerSheet(drawerContainerColor = RgPalette.BgSidebar) {
                DrawerContent(
                    state = state,
                    onNewChat = {
                        viewModel.createNewSession()
                        scope.launch { drawerState.close() }
                    },
                    onSelectSession = { sid, cwd ->
                        viewModel.selectSession(sid, cwd)
                        scope.launch { drawerState.close() }
                    },
                    onForkSession = { sid ->
                        viewModel.forkSession(sid)
                        scope.launch { drawerState.close() }
                    },
                    onDeleteSession = { sid ->
                        viewModel.deleteSession(sid)
                    },
                    onOpenWorkspacePicker = {
                        viewModel.browseFolder(state.currentWorkspace)
                        showWorkspacePicker = true
                        scope.launch { drawerState.close() }
                    },
                    onOpenSettings = {
                        viewModel.refreshUsageAndModels()
                        viewModel.refreshCustomizations()
                        showSettings = true
                        scope.launch { drawerState.close() }
                    }
                )
            }
        }
    ) {
        Box(modifier = Modifier.fillMaxSize().background(RgPalette.BgCanvas)) {
            Scaffold(
                containerColor = RgPalette.BgCanvas,
                modifier = Modifier.fillMaxSize(),
                topBar = {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(RgPalette.BgTopBar)
                            .statusBarsPadding()
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 8.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Box {
                                IconButton(onClick = { scope.launch { drawerState.open() } }) {
                                    Icon(Icons.Rounded.Menu, contentDescription = "Menu", tint = RgPalette.TextPrimary)
                                }
                                if (bgNeedsAttentionCount > 0) {
                                    Box(
                                        modifier = Modifier
                                            .size(9.dp)
                                            .align(Alignment.TopEnd)
                                            .padding(top = 2.dp, end = 2.dp)
                                            .clip(CircleShape)
                                            .background(RgPalette.AccentAmber)
                                    )
                                }
                            }

                            Column(modifier = Modifier.weight(1f)) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                                ) {
                                    Text(
                                        text = activeSession?.title ?: "RustGravity",
                                        color = RgPalette.TextPrimary,
                                        fontSize = 15.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                    if (activeSession?.status == SessionStatus.RUNNING) {
                                        CircularProgressIndicator(
                                            strokeWidth = 2.dp,
                                            color = RgPalette.AccentBlue,
                                            modifier = Modifier.size(13.dp)
                                        )
                                    }
                                }
                                Text(
                                    text = state.currentWorkspace,
                                    color = RgPalette.TextMuted,
                                    fontSize = 11.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }

                            val statusColor = when (state.connectionStage) {
                                ConnectionStage.ONLINE -> RgPalette.AccentGreen
                                ConnectionStage.AUTH_REQUIRED -> RgPalette.AccentAmber
                                ConnectionStage.CONNECTING, ConnectionStage.RECONNECTING -> RgPalette.AccentBlue
                                else -> RgPalette.AccentRed
                            }
                            Row(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(RgPalette.BgPill)
                                    .clickable {
                                        viewModel.refreshUsageAndModels()
                                        showSettings = true
                                    }
                                    .padding(horizontal = 8.dp, vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(5.dp)
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(7.dp)
                                        .clip(CircleShape)
                                        .background(statusColor)
                                )
                                Text(
                                    text = when (state.connectionStage) {
                                        ConnectionStage.ONLINE -> "Online"
                                        ConnectionStage.CONNECTING -> "Connecting"
                                        ConnectionStage.RECONNECTING -> "Retry"
                                        ConnectionStage.AUTH_REQUIRED -> "Login"
                                        else -> "Offline"
                                    },
                                    color = RgPalette.TextSecondary,
                                    fontSize = 11.sp
                                )
                            }

                            IconButton(onClick = { showInspector = true }) {
                                Icon(Icons.Rounded.Dashboard, contentDescription = "Overview", tint = RgPalette.TextSecondary)
                            }
                        }

                        // Background cross-session permission banner
                        val alert = state.backgroundAlertBanner
                        if (alert != null) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(Color(0x28F59E0B))
                                    .clickable { viewModel.selectSession(alert.sessionId) }
                                    .padding(horizontal = 14.dp, vertical = 7.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Icon(
                                    Icons.Rounded.NotificationsActive,
                                    contentDescription = null,
                                    tint = RgPalette.AccentAmber,
                                    modifier = Modifier.size(16.dp)
                                )
                                Text(
                                    text = "${alert.sessionTitle} needs approval: ${alert.summary}",
                                    color = RgPalette.AccentAmber,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f)
                                )
                                Text("Open", color = Color.White, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                            }
                        }

                        if (!state.lastError.isNullOrBlank()) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(Color(0x28EF4444))
                                    .padding(horizontal = 14.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween
                            ) {
                                Text(
                                    text = state.lastError.orEmpty(),
                                    color = RgPalette.AccentRed,
                                    fontSize = 12.sp,
                                    modifier = Modifier.weight(1f)
                                )
                                IconButton(onClick = { viewModel.dismissError() }, modifier = Modifier.size(22.dp)) {
                                    Icon(Icons.Rounded.Close, contentDescription = "Dismiss", tint = RgPalette.AccentRed, modifier = Modifier.size(15.dp))
                                }
                            }
                        }
                        HorizontalDivider(color = RgPalette.BorderSubtle)
                    }
                },
                bottomBar = {
                    val running = activeSession?.status == SessionStatus.RUNNING ||
                        activeSession?.status == SessionStatus.WAITING_PERMISSION
                    ComposerBar(
                        inputValue = inputValue,
                        onInputChange = { next ->
                            inputValue = next
                            viewModel.updateActiveDraft(next.text)
                        },
                        isRunning = running,
                        isOnline = state.connectionStage == ConnectionStage.ONLINE,
                        sendOnEnter = state.sendOnEnter,
                        selectedModelId = activeSession?.modelId ?: "gemini-4-neon-high",
                        selectedEffort = activeSession?.thoughtLevel ?: "high",
                        selectedMode = activeSession?.executionMode ?: ExecutionMode.REQUEST_REVIEW,
                        modelFamilies = state.modelFamilies,
                        slashCommands = activeSession?.commands.orEmpty(),
                        installedSkills = state.customizations?.skills.orEmpty(),
                        mentionFiles = state.workspaceMentionFiles,
                        attachments = state.pendingAttachments,
                        queuedPrompts = activeSession?.queuedPrompts.orEmpty(),
                        draftStash = activeSession?.draftStash,
                        sessionError = activeSession?.lastErrorMessage,
                        canRetryError = !activeSession?.failedPromptText.isNullOrBlank(),
                        onEditQueued = { qid ->
                            val restored = viewModel.editQueuedPrompt(qid)
                            if (restored != null) {
                                inputValue = TextFieldValue(restored, TextRange(restored.length))
                            }
                        },
                        onRemoveQueued = { qid -> viewModel.removeQueuedPrompt(qid) },
                        onRestoreStash = {
                            val restored = viewModel.restoreDraftStash()
                            if (restored != null) {
                                inputValue = TextFieldValue(restored, TextRange(restored.length))
                            }
                        },
                        onRetryError = { viewModel.retryFailedTurn() },
                        onDismissSessionError = { viewModel.clearSessionError() },
                        onPickPhoto = {
                            photoPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                        },
                        onLoadMentions = { viewModel.loadWorkspaceMentionFiles() },
                        onRemoveAttachment = { viewModel.removeAttachment(it) },
                        onSelectModelAndEffort = { fam, eff -> viewModel.updateModelAndEffort(fam, eff) },
                        onSelectMode = { viewModel.updateMode(it) },
                        onSend = {
                            if (viewModel.submitOrEnqueuePrompt(inputValue.text)) {
                                inputValue = TextFieldValue("")
                            }
                        },
                        onCancel = { viewModel.cancelTurn() }
                    )
                }
            ) { innerPadding ->
                ChatTimeline(
                    session = activeSession,
                    currentWorkspace = state.currentWorkspace,
                    installedSkills = state.customizations?.skills.orEmpty(),
                    onQuickPrompt = { prompt -> viewModel.submitOrEnqueuePrompt(prompt) },
                    onUndoTurn = { userStableId ->
                        val restored = viewModel.undoUserTurn(userStableId)
                        if (restored != null) {
                            inputValue = TextFieldValue(restored, TextRange(restored.length))
                        }
                    },
                    onClickSkillPill = { skillName -> viewModel.openSkillPreview(skillName) },
                    onReplyPermission = { sid, reqId, optId, label ->
                        viewModel.replyPermission(sid, reqId, optId, label)
                    },
                    modifier = Modifier.padding(innerPadding)
                )
            }

            if (showSetupGuideOnly || state.connectionStage in setOf(
                    ConnectionStage.CHECKING,
                    ConnectionStage.NEEDS_SETUP,
                    ConnectionStage.AUTH_REQUIRED
                )
            ) {
                SetupOnboardingOverlay(
                    stage = state.connectionStage,
                    setupCommand = state.setupCommand,
                    setupNote = state.setupNote,
                    onOpenTermux = { viewModel.openTermuxApp() },
                    onRetry = { viewModel.initializeConnection() },
                    onCloseGuideOnly = if (showSetupGuideOnly && state.connectionStage == ConnectionStage.ONLINE) {
                        { showSetupGuideOnly = false }
                    } else null
                )
            }
        }
    }

    if (showWorkspacePicker) {
        WorkspacePickerDialog(
            listing = state.fsListing,
            termuxHome = state.bridgeStatus?.homeDir ?: "/data/data/com.termux/files/home",
            onNavigate = { viewModel.browseFolder(it) },
            onSelectWorkspace = { viewModel.setWorkspace(it) },
            onDismiss = { showWorkspacePicker = false }
        )
    }

    if (showInspector) {
        InspectorModalSheet(
            state = state,
            activeSession = activeSession,
            onJumpToSession = { viewModel.selectSession(it) },
            onDismiss = { showInspector = false }
        )
    }

    if (showSettings) {
        SettingsAndQuotaDialog(
            state = state,
            onWakeBridge = { viewModel.wakeBridge() },
            onOpenTermux = { viewModel.openTermuxApp() },
            onOpenSetupGuide = { showSetupGuideOnly = true },
            onRefreshAccount = { viewModel.refreshAccountStatus() },
            onStartAccountLogin = { viewModel.startAccountLogin() },
            onCompleteAccountLogin = { viewModel.completeAccountLogin(it) },
            onLogoutAccount = { viewModel.logoutAccount() },
            onClearAccountBanner = { viewModel.clearAccountBanner() },
            onRefreshUsage = { viewModel.refreshUsageAndModels() },
            onRefreshCustomizations = { viewModel.refreshCustomizations() },
            onPickSkillDocument = {
                skillDocPicker.launch(arrayOf("application/zip", "text/markdown", "text/plain", "*/*"))
            },
            onInstallSkillPath = { viewModel.installSkillFromPath(it) },
            onInstallSkillUrl = { viewModel.installSkillFromUrl(it) },
            onPreviewSkill = { viewModel.openSkillPreview(it) },
            onRemoveSkill = { viewModel.removeUserSkill(it) },
            onPreviewRule = { viewModel.openRulePreview(it) },
            onSaveRule = { name, body -> viewModel.saveUserRule(name, body) },
            onRemoveRule = { viewModel.removeUserRule(it) },
            onAddMcp = { name, tr, target, args -> viewModel.manageMcpServer("add", name, tr, target, args) },
            onToggleMcp = { name, en -> viewModel.manageMcpServer(if (en) "enable" else "disable", name) },
            onRemoveMcp = { name -> viewModel.manageMcpServer("remove", name) },
            onTogglePlugin = { name, en -> viewModel.togglePlugin(name, en) },
            onInstallPlugin = { viewModel.installPlugin(it) },
            onClearSkillBanner = { viewModel.clearSkillBanner() },
            onToggleKeepAlive = { viewModel.toggleKeepAlive(it) },
            onToggleSendOnEnter = { viewModel.toggleSendOnEnter(it) },
            onDismiss = { showSettings = false }
        )
    }

    SkillPreviewBottomSheet(
        preview = state.selectedSkillPreview,
        isLoading = state.skillPreviewLoading,
        onRemoveUserSkill = { viewModel.removeUserSkill(it) },
        onDismiss = { viewModel.closeSkillPreview() }
    )
}
