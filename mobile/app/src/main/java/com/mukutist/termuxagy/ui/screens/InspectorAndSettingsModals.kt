package com.mukutist.termuxagy.ui.screens

import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.mukutist.termuxagy.model.SessionStatus
import com.mukutist.termuxagy.model.SkillPreviewDto
import com.mukutist.termuxagy.network.TermuxIntentLauncher
import com.mukutist.termuxagy.ui.components.MarkdownContent
import com.mukutist.termuxagy.ui.state.AppUiState
import com.mukutist.termuxagy.ui.theme.RgMonoFont
import com.mukutist.termuxagy.ui.theme.RgPalette
import com.mukutist.termuxagy.ui.theme.RgSansFont
import com.mukutist.termuxagy.ui.state.ChatSessionState
import com.mukutist.termuxagy.ui.state.TimelineItem
import kotlin.math.roundToInt

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun InspectorModalSheet(
    state: AppUiState,
    activeSession: ChatSessionState?,
    onJumpToSession: (String) -> Unit,
    onDismiss: () -> Unit
) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = RgPalette.BgElevated,
        contentColor = RgPalette.TextPrimary
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Text("Overview & Context", fontWeight = FontWeight.SemiBold, fontSize = 16.sp)

            if (activeSession != null) {
                val ratio = if (activeSession.contextLimit > 0) {
                    (activeSession.usedTokens.toFloat() / activeSession.contextLimit.toFloat()).coerceIn(0f, 1f)
                } else 0f
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(RgPalette.BgCanvas)
                        .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                        .padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Text("Context Window", color = RgPalette.TextSecondary, fontSize = 12.sp)
                        Text(
                            text = "${formatCompact(activeSession.usedTokens)} / ${formatCompact(activeSession.contextLimit)}",
                            color = RgPalette.TextCode,
                            fontSize = 12.sp,
                            fontFamily = RgMonoFont
                        )
                    }
                    LinearProgressIndicator(
                        progress = { ratio },
                        color = RgPalette.AccentBlue,
                        trackColor = RgPalette.BgPill,
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            }

            Text("Active Background Sessions", color = RgPalette.TextMuted, fontSize = 12.sp)
            state.sessions.values.forEach { sess ->
                val badgeColor = when (sess.status) {
                    SessionStatus.WAITING_PERMISSION -> RgPalette.AccentAmber
                    SessionStatus.RUNNING -> RgPalette.AccentBlue
                    SessionStatus.IDLE -> RgPalette.TextMuted
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(8.dp))
                        .background(RgPalette.BgPill)
                        .clickable {
                            onJumpToSession(sess.sessionId)
                            onDismiss()
                        }
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(sess.title, color = RgPalette.TextPrimary, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(sess.executionMode.label, color = RgPalette.TextMuted, fontSize = 11.sp)
                    }
                    Text(
                        text = sess.status.name.lowercase().replace('_', ' '),
                        color = badgeColor,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium
                    )
                }
            }

            val tools = activeSession?.items?.filterIsInstance<TimelineItem.ToolStepItem>().orEmpty()
            if (tools.isNotEmpty()) {
                Text("Tools in Current Chat (${tools.size})", color = RgPalette.TextMuted, fontSize = 12.sp)
                tools.takeLast(5).forEach { t ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Text(
                            text = t.title,
                            color = RgPalette.TextSecondary,
                            fontSize = 12.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f)
                        )
                        Text(t.status, color = RgPalette.TextMuted, fontSize = 11.sp, fontFamily = RgMonoFont)
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SkillPreviewBottomSheet(
    preview: SkillPreviewDto?,
    isLoading: Boolean,
    onRemoveUserSkill: (String) -> Unit,
    onDismiss: () -> Unit
) {
    if (!isLoading && preview == null) return
    val clipboard = LocalClipboardManager.current
    var rawMode by remember(preview?.name) { mutableStateOf(false) }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = RgPalette.BgElevated,
        contentColor = RgPalette.TextPrimary
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(max = 580.dp)
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            if (isLoading && preview == null) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier.padding(vertical = 24.dp)
                ) {
                    CircularProgressIndicator(strokeWidth = 2.dp, modifier = Modifier.size(18.dp), color = RgPalette.AccentBlue)
                    Text("Loading SKILL.md...", color = RgPalette.TextSecondary, fontSize = 13.sp)
                }
            } else if (preview != null) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "/${preview.name}",
                            color = RgPalette.AccentBlue,
                            fontFamily = RgMonoFont,
                            fontSize = 16.sp,
                            fontWeight = FontWeight.Bold
                        )
                        Text(
                            text = "${preview.scope} · ${preview.path}",
                            color = RgPalette.TextMuted,
                            fontSize = 11.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        OutlinedButton(
                            onClick = { rawMode = !rawMode },
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)
                        ) {
                            Text(if (rawMode) "Preview" else "Raw", fontSize = 11.5.sp)
                        }
                        IconButton(onClick = { clipboard.setText(AnnotatedString(preview.content)) }, modifier = Modifier.size(32.dp)) {
                            Icon(Icons.Rounded.ContentCopy, contentDescription = "Copy SKILL.md", tint = RgPalette.TextSecondary, modifier = Modifier.size(16.dp))
                        }
                        if (preview.scope.equals("User", ignoreCase = true)) {
                            IconButton(onClick = { onRemoveUserSkill(preview.name) }, modifier = Modifier.size(32.dp)) {
                                Icon(Icons.Rounded.DeleteOutline, contentDescription = "Remove", tint = RgPalette.AccentRed, modifier = Modifier.size(17.dp))
                            }
                        }
                    }
                }

                if (preview.description.isNotBlank()) {
                    SelectionContainer {
                        Text(
                            text = preview.description,
                            color = RgPalette.TextSecondary,
                            fontSize = 12.sp,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .background(RgPalette.BgCanvas)
                                .padding(8.dp)
                        )
                    }
                }

                HorizontalDivider(color = RgPalette.BorderSubtle)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f, fill = false)
                        .verticalScroll(rememberScrollState())
                ) {
                    if (rawMode) {
                        SelectionContainer {
                            Text(
                                text = preview.content,
                                color = RgPalette.TextCode,
                                fontFamily = RgMonoFont,
                                fontSize = 11.5.sp,
                                lineHeight = 17.sp
                            )
                        }
                    } else {
                        MarkdownContent(markdown = preview.content, modifier = Modifier.fillMaxWidth())
                    }
                }
            }
        }
    }
}

@Composable
fun AccountAvatarBadge(
    displayName: String,
    avatarBase64: String?,
    size: Dp = 36.dp
) {
    val bitmap = remember(avatarBase64) {
        avatarBase64?.takeIf { it.isNotBlank() }?.let { b64 ->
            runCatching {
                val bytes = Base64.decode(b64, Base64.DEFAULT)
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
            }.getOrNull()
        }
    }
    val initial = displayName.trim().firstOrNull()?.uppercaseChar()?.toString() ?: "G"
    if (bitmap != null) {
        Image(
            bitmap = bitmap,
            contentDescription = displayName,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .size(size)
                .clip(CircleShape)
                .border(1.dp, RgPalette.BorderCard, CircleShape)
        )
    } else {
        Box(
            modifier = Modifier
                .size(size)
                .clip(CircleShape)
                .background(RgPalette.AccentBlueSubtle)
                .border(1.dp, RgPalette.AccentBlue.copy(alpha = 0.45f), CircleShape),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = initial,
                color = RgPalette.AccentBlue,
                fontWeight = FontWeight.Bold,
                fontSize = (size.value * 0.42f).sp
            )
        }
    }
}

private enum class SettingsTab(val label: String) {
    GENERAL("Bridge & App"),
    ACCOUNT("Account"),
    SKILLS("Skills, Rules & MCP"),
    QUOTA("Quota & Usage")
}

@Composable
fun SettingsAndQuotaDialog(
    state: AppUiState,
    onWakeBridge: () -> Unit,
    onOpenTermux: () -> Unit,
    onOpenSetupGuide: () -> Unit,
    onRefreshAccount: () -> Unit,
    onStartAccountLogin: () -> Unit,
    onCompleteAccountLogin: (String) -> Unit,
    onLogoutAccount: () -> Unit,
    onClearAccountBanner: () -> Unit,
    onRefreshUsage: () -> Unit,
    onRefreshCustomizations: () -> Unit,
    onPickSkillDocument: () -> Unit,
    onInstallSkillPath: (String) -> Unit,
    onInstallSkillUrl: (String) -> Unit,
    onPreviewSkill: (String) -> Unit,
    onRemoveSkill: (String) -> Unit,
    onPreviewRule: (String) -> Unit,
    onSaveRule: (String, String) -> Unit,
    onRemoveRule: (String) -> Unit,
    onAddMcp: (String, String, String, String) -> Unit,
    onToggleMcp: (String, Boolean) -> Unit,
    onRemoveMcp: (String) -> Unit,
    onTogglePlugin: (String, Boolean) -> Unit,
    onInstallPlugin: (String) -> Unit,
    onClearSkillBanner: () -> Unit,
    onToggleKeepAlive: (Boolean) -> Unit,
    onToggleSendOnEnter: (Boolean) -> Unit,
    onDismiss: () -> Unit
) {
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    var activeTab by remember { mutableStateOf(SettingsTab.GENERAL) }
    var accountCodeDraft by remember { mutableStateOf("") }
    var skillSearch by remember { mutableStateOf("") }
    var pathInput by remember { mutableStateOf("/sdcard/Download/") }
    var urlInput by remember { mutableStateOf("") }
    var ruleNameInput by remember { mutableStateOf("") }
    var ruleBodyInput by remember { mutableStateOf("") }
    var mcpNameInput by remember { mutableStateOf("") }
    var mcpTransport by remember { mutableStateOf("http") }
    var mcpTargetInput by remember { mutableStateOf("") }
    var mcpArgsInput by remember { mutableStateOf("") }
    var pluginInput by remember { mutableStateOf("") }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            color = RgPalette.BgElevated,
            shape = RoundedCornerShape(16.dp),
            border = androidx.compose.foundation.BorderStroke(1.dp, RgPalette.BorderCard),
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp)
                .heightIn(max = 700.dp)
        ) {
            Column(modifier = Modifier.fillMaxWidth()) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(RgPalette.BgTopBar)
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = "RustGravity Settings",
                        color = RgPalette.TextPrimary,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 16.sp
                    )
                    IconButton(onClick = onDismiss, modifier = Modifier.size(30.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = "Close", tint = RgPalette.TextSecondary)
                    }
                }

                // Tabs row
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                        .background(RgPalette.BgTopBar)
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    SettingsTab.entries.forEach { tab ->
                        FilterChip(
                            selected = activeTab == tab,
                            onClick = {
                                activeTab = tab
                                if (tab == SettingsTab.SKILLS) onRefreshCustomizations()
                                if (tab == SettingsTab.QUOTA) onRefreshUsage()
                            },
                            label = { Text(tab.label, fontSize = 12.sp) },
                            colors = FilterChipDefaults.filterChipColors(
                                selectedContainerColor = RgPalette.AccentBlueSubtle,
                                selectedLabelColor = RgPalette.AccentBlue
                            )
                        )
                    }
                }
                HorizontalDivider(color = RgPalette.BorderSubtle)

                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .verticalScroll(rememberScrollState())
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp)
                ) {
                    when (activeTab) {
                        SettingsTab.GENERAL -> {
                            val st = state.bridgeStatus
                            val acctEmail = st?.accountEmail?.takeIf { it.isNotBlank() }
                            val isAuthed = st?.authenticated == true || !st?.authTier.isNullOrBlank() || acctEmail != null
                            val acctName = st?.accountName?.takeIf { it.isNotBlank() }
                                ?: acctEmail?.substringBefore('@')
                                ?: if (isAuthed) "Google Account" else "Not signed in"
                            val planText = st?.planLabel?.takeIf { it.isNotBlank() }
                                ?: st?.authTier?.takeIf { it.isNotBlank() }
                                ?: if (isAuthed) "Google Antigravity (OAuth)" else "Sign in required"

                            Text("Account", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(RgPalette.BgCanvas)
                                    .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                    .clickable { activeTab = SettingsTab.ACCOUNT }
                                    .padding(12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp)
                            ) {
                                AccountAvatarBadge(displayName = acctName, avatarBase64 = st?.avatarBase64, size = 38.dp)
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(acctName, color = RgPalette.TextPrimary, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Text(
                                        text = acctEmail ?: if (isAuthed) planText else "Tap to sign in via agy",
                                        color = RgPalette.TextSecondary,
                                        fontSize = 11.5.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                    Text(planText, color = if (isAuthed) RgPalette.AccentGreen else RgPalette.AccentAmber, fontSize = 11.sp)
                                }
                                OutlinedButton(
                                    onClick = { activeTab = SettingsTab.ACCOUNT },
                                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)
                                ) {
                                    Text("Manage", fontSize = 11.5.sp)
                                }
                            }

                            Text("Termux Bridge", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(RgPalette.BgCanvas)
                                    .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                    .padding(12.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Text(
                                    text = "Status: ${state.connectionStage} · bridge v${st?.bridgeVersion.orEmpty().ifBlank { "?" }} · agy ${st?.agyVersion.orEmpty().ifBlank { "?" }}",
                                    color = RgPalette.TextSecondary,
                                    fontSize = 12.5.sp
                                )
                                if (st?.authTier != null) {
                                    Text("Account Tier: ${st.authTier}", color = RgPalette.AccentGreen, fontSize = 12.sp)
                                }
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Button(
                                        onClick = onWakeBridge,
                                        colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
                                        modifier = Modifier.weight(1f)
                                    ) {
                                        Text("Wake Bridge", fontSize = 12.sp)
                                    }
                                    OutlinedButton(onClick = onOpenTermux) {
                                        Icon(Icons.Rounded.Terminal, contentDescription = null, modifier = Modifier.size(15.dp))
                                        Spacer(modifier = Modifier.size(4.dp))
                                        Text("Termux", fontSize = 12.sp)
                                    }
                                    OutlinedButton(
                                        onClick = {
                                            clipboard.setText(AnnotatedString(TermuxIntentLauncher.manualStartCommand()))
                                        }
                                    ) {
                                        Icon(Icons.Rounded.ContentCopy, contentDescription = "Copy start", modifier = Modifier.size(15.dp))
                                    }
                                }
                                OutlinedButton(
                                    onClick = {
                                        onDismiss()
                                        onOpenSetupGuide()
                                    },
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Text("Buka Panduan Full Setup Termux & Storage", fontSize = 12.sp)
                                }
                            }

                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text("Background Keep-Alive Alerts", color = RgPalette.TextPrimary, fontSize = 13.5.sp)
                                    Text("Notify when background chats finish or ask approval", color = RgPalette.TextMuted, fontSize = 11.5.sp)
                                }
                                Switch(checked = state.keepAliveEnabled, onCheckedChange = onToggleKeepAlive)
                            }

                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text("Enter Key Sends Prompt", color = RgPalette.TextPrimary, fontSize = 13.5.sp)
                                    Text("Switch off for multiline Enter key behavior", color = RgPalette.TextMuted, fontSize = 11.5.sp)
                                }
                                Switch(checked = state.sendOnEnter, onCheckedChange = onToggleSendOnEnter)
                            }

                            HorizontalDivider(color = RgPalette.BorderSubtle)
                            Text("About", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                            Text(
                                text = "RustGravity Mobile v0.3.3 · Local Termux ACP Bridge + Google Antigravity OAuth",
                                color = RgPalette.TextMuted,
                                fontSize = 12.sp
                            )
                        }

                        SettingsTab.ACCOUNT -> {
                            val st = state.bridgeStatus
                            val acctEmail = st?.accountEmail?.takeIf { it.isNotBlank() }
                            val isAuthed = st?.authenticated == true || !st?.authTier.isNullOrBlank() || acctEmail != null
                            val acctName = st?.accountName?.takeIf { it.isNotBlank() }
                                ?: acctEmail?.substringBefore('@')
                                ?: if (isAuthed) "Google Account" else "Not signed in"
                            val planText = st?.planLabel?.takeIf { it.isNotBlank() }
                                ?: st?.authTier?.takeIf { it.isNotBlank() }
                                ?: if (isAuthed) "Google Antigravity (Google OAuth)" else "Not signed in"

                            if (!state.accountActionError.isNullOrBlank()) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(Color(0x28EF4444))
                                        .padding(10.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Text(state.accountActionError, color = RgPalette.AccentRed, fontSize = 12.sp, modifier = Modifier.weight(1f))
                                    IconButton(onClick = onClearAccountBanner, modifier = Modifier.size(20.dp)) {
                                        Icon(Icons.Rounded.Close, contentDescription = null, tint = RgPalette.AccentRed, modifier = Modifier.size(14.dp))
                                    }
                                }
                            }
                            if (!state.accountActionMessage.isNullOrBlank()) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(Color(0x2222C55E))
                                        .padding(10.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Text(state.accountActionMessage, color = RgPalette.AccentGreen, fontSize = 12.sp, modifier = Modifier.weight(1f))
                                    IconButton(onClick = onClearAccountBanner, modifier = Modifier.size(20.dp)) {
                                        Icon(Icons.Rounded.Close, contentDescription = null, tint = RgPalette.AccentGreen, modifier = Modifier.size(14.dp))
                                    }
                                }
                            }

                            Text("Account", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
                            Text(
                                text = "Google OAuth profile & agy CLI credentials running inside Termux.",
                                color = RgPalette.TextMuted,
                                fontSize = 12.sp
                            )

                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(RgPalette.BgCanvas)
                                    .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                    .padding(12.dp),
                                verticalArrangement = Arrangement.spacedBy(10.dp)
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text("Your plan: $planText", color = RgPalette.TextPrimary, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                                        Text(
                                            text = if (isAuthed) "Authenticated via official agy CLI credentials." else "Sign in to access Antigravity models.",
                                            color = RgPalette.TextMuted,
                                            fontSize = 11.5.sp
                                        )
                                    }
                                    OutlinedButton(
                                        onClick = onRefreshAccount,
                                        enabled = !state.accountActionBusy,
                                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp)
                                    ) {
                                        if (state.accountActionBusy) {
                                            CircularProgressIndicator(strokeWidth = 2.dp, modifier = Modifier.size(14.dp), color = RgPalette.AccentBlue)
                                        } else {
                                            Text("Refresh", fontSize = 11.5.sp)
                                        }
                                    }
                                }

                                HorizontalDivider(color = RgPalette.BorderSubtle)

                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Row(
                                        modifier = Modifier.weight(1f),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                                    ) {
                                        AccountAvatarBadge(displayName = acctName, avatarBase64 = st?.avatarBase64, size = 42.dp)
                                        Column(modifier = Modifier.weight(1f)) {
                                            Text(acctName, color = RgPalette.TextPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                            Text(
                                                text = acctEmail ?: if (isAuthed) "Signed in (email not exposed by CLI)" else "Not signed in",
                                                color = RgPalette.TextSecondary,
                                                fontSize = 11.5.sp,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis
                                            )
                                        }
                                    }
                                    Spacer(modifier = Modifier.width(8.dp))
                                    if (isAuthed) {
                                        OutlinedButton(
                                            onClick = onLogoutAccount,
                                            enabled = !state.accountActionBusy,
                                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp)
                                        ) {
                                            Text("Sign Out", fontSize = 12.sp)
                                        }
                                    } else {
                                        Button(
                                            onClick = onStartAccountLogin,
                                            enabled = !state.accountActionBusy,
                                            colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
                                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp)
                                        ) {
                                            Text(if (state.accountActionBusy) "Starting..." else "Sign In", fontSize = 12.sp)
                                        }
                                    }
                                }

                                val loginUrl = state.accountLoginUrl
                                if (!isAuthed && !loginUrl.isNullOrBlank()) {
                                    HorizontalDivider(color = RgPalette.BorderSubtle)
                                    SelectionContainer {
                                        Text(
                                            text = loginUrl,
                                            color = RgPalette.TextCode,
                                            fontFamily = RgMonoFont,
                                            fontSize = 11.sp,
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .clip(RoundedCornerShape(8.dp))
                                                .background(RgPalette.BgCode)
                                                .padding(8.dp)
                                        )
                                    }
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        OutlinedButton(
                                            onClick = { clipboard.setText(AnnotatedString(loginUrl)) },
                                            modifier = Modifier.weight(1f)
                                        ) {
                                            Icon(Icons.Rounded.ContentCopy, contentDescription = null, modifier = Modifier.size(14.dp))
                                            Spacer(modifier = Modifier.size(4.dp))
                                            Text("Copy Link", fontSize = 11.5.sp)
                                        }
                                        Button(
                                            onClick = {
                                                runCatching {
                                                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(loginUrl)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                                                }
                                            },
                                            colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
                                            modifier = Modifier.weight(1f)
                                        ) {
                                            Icon(Icons.AutoMirrored.Rounded.OpenInNew, contentDescription = null, modifier = Modifier.size(14.dp))
                                            Spacer(modifier = Modifier.size(4.dp))
                                            Text("Open Browser", fontSize = 11.5.sp)
                                        }
                                    }
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                        verticalAlignment = Alignment.CenterVertically
                                    ) {
                                        StyledInputField(
                                            value = accountCodeDraft,
                                            onValueChange = { accountCodeDraft = it },
                                            placeholder = "Paste authorization code or URL...",
                                            modifier = Modifier.weight(1f)
                                        )
                                        Button(
                                            onClick = {
                                                onCompleteAccountLogin(accountCodeDraft)
                                                accountCodeDraft = ""
                                            },
                                            enabled = !state.accountActionBusy && accountCodeDraft.isNotBlank(),
                                            colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White)
                                        ) {
                                            Text("Verify", fontSize = 12.sp)
                                        }
                                    }
                                }
                            }

                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OutlinedButton(
                                    onClick = {
                                        clipboard.setText(AnnotatedString("agy login"))
                                        onOpenTermux()
                                    },
                                    modifier = Modifier.weight(1f)
                                ) {
                                    Icon(Icons.Rounded.Terminal, contentDescription = null, modifier = Modifier.size(14.dp))
                                    Spacer(modifier = Modifier.size(4.dp))
                                    Text("Login via Termux", fontSize = 11.5.sp)
                                }
                                OutlinedButton(
                                    onClick = {
                                        activeTab = SettingsTab.QUOTA
                                        onRefreshUsage()
                                    },
                                    modifier = Modifier.weight(1f)
                                ) {
                                    Text("Quota & Usage →", fontSize = 11.5.sp)
                                }
                            }
                        }

                        SettingsTab.SKILLS -> {
                            val cust = state.customizations
                            if (!state.skillActionError.isNullOrBlank()) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(Color(0x28EF4444))
                                        .padding(10.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Text(state.skillActionError, color = RgPalette.AccentRed, fontSize = 12.sp, modifier = Modifier.weight(1f))
                                    IconButton(onClick = onClearSkillBanner, modifier = Modifier.size(20.dp)) {
                                        Icon(Icons.Rounded.Close, contentDescription = null, tint = RgPalette.AccentRed, modifier = Modifier.size(14.dp))
                                    }
                                }
                            } else if (!state.skillActionMessage.isNullOrBlank()) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(Color(0x2222C55E))
                                        .padding(10.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Text(state.skillActionMessage, color = RgPalette.AccentGreen, fontSize = 12.sp, modifier = Modifier.weight(1f))
                                    IconButton(onClick = onClearSkillBanner, modifier = Modifier.size(20.dp)) {
                                        Icon(Icons.Rounded.Close, contentDescription = null, tint = RgPalette.AccentGreen, modifier = Modifier.size(14.dp))
                                    }
                                }
                            }

                            // Quick Guide for Skills vs Rules vs MCP
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(RgPalette.BgCanvas)
                                    .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                    .padding(11.dp),
                                verticalArrangement = Arrangement.spacedBy(4.dp)
                            ) {
                                Text("Apa bedanya Skill, Rules, dan MCP?", color = RgPalette.AccentBlue, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
                                Text("• Skill: Resep tugas siap pakai (dipanggil lewat /nama-skill; cuma nama & ringkasan yang masuk budget, jadi 100+ skill muat).", color = RgPalette.TextSecondary, fontSize = 11.sp, lineHeight = 16.sp)
                                Text("• Rules (.md / AGENTS.md): Aturan permanen yang selalu dibaca AI di setiap chat (misal gaya bahasa atau aturan coding).", color = RgPalette.TextSecondary, fontSize = 11.sp, lineHeight = 16.sp)
                                Text("• MCP (Model Context Protocol): Koneksi ke alat/server eksternal (misal context7 docs, Playwright, GitHub, database) supaya AI bisa memakai tool tambahan.", color = RgPalette.TextSecondary, fontSize = 11.sp, lineHeight = 16.sp)
                            }

                            // Easy Skill Installer card
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(RgPalette.BgCanvas)
                                    .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                    .padding(12.dp),
                                verticalArrangement = Arrangement.spacedBy(10.dp)
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Text("Install / Import Skill", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 13.5.sp)
                                    if (state.skillActionBusy) {
                                        CircularProgressIndicator(strokeWidth = 2.dp, modifier = Modifier.size(16.dp), color = RgPalette.AccentBlue)
                                    }
                                }

                                Button(
                                    onClick = onPickSkillDocument,
                                    enabled = !state.skillActionBusy,
                                    colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Icon(Icons.Rounded.FolderOpen, contentDescription = null, modifier = Modifier.size(16.dp))
                                    Spacer(modifier = Modifier.width(6.dp))
                                    Text("Pilih File .zip / SKILL.md dari HP", fontSize = 12.5.sp)
                                }

                                Text("Atau install dari folder/file Termux atau /sdcard:", color = RgPalette.TextMuted, fontSize = 11.sp)
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    StyledInputField(
                                        value = pathInput,
                                        onValueChange = { pathInput = it },
                                        placeholder = "/sdcard/Download/my-skill.zip",
                                        modifier = Modifier.weight(1f)
                                    )
                                    OutlinedButton(
                                        onClick = { onInstallSkillPath(pathInput) },
                                        enabled = !state.skillActionBusy && pathInput.isNotBlank()
                                    ) {
                                        Text("Install", fontSize = 12.sp)
                                    }
                                }

                                Text("Atau install dari HTTPS URL / Repo GitHub:", color = RgPalette.TextMuted, fontSize = 11.sp)
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    StyledInputField(
                                        value = urlInput,
                                        onValueChange = { urlInput = it },
                                        placeholder = "https://github.com/user/skill-repo",
                                        modifier = Modifier.weight(1f)
                                    )
                                    OutlinedButton(
                                        onClick = { onInstallSkillUrl(urlInput) },
                                        enabled = !state.skillActionBusy && urlInput.isNotBlank()
                                    ) {
                                        Icon(Icons.Rounded.Link, contentDescription = null, modifier = Modifier.size(14.dp))
                                        Spacer(modifier = Modifier.width(4.dp))
                                        Text("Get", fontSize = 12.sp)
                                    }
                                }
                            }

                            // Budget meter + search
                            if (cust != null) {
                                val usedManifest = cust.skillsTokens + cust.mcpTokens
                                val frac = (usedManifest.toFloat() / cust.tokenBudget.coerceAtLeast(1).toFloat()).coerceIn(0f, 1f)
                                val activeCount = cust.skills.count { !it.excluded }
                                val excludedCount = cust.skills.size - activeCount
                                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.SpaceBetween
                                    ) {
                                        Text(
                                            text = "Manifest ($activeCount active${if (excludedCount > 0) ", $excludedCount over" else ""} · ${cust.mcpServers.count { it.enabled }} MCP)",
                                            color = RgPalette.TextSecondary,
                                            fontSize = 11.5.sp
                                        )
                                        Text(
                                            text = "${formatCompact(usedManifest.toLong())} / ${formatCompact(cust.tokenBudget.toLong())}",
                                            color = RgPalette.TextCode,
                                            fontSize = 11.5.sp,
                                            fontFamily = RgMonoFont
                                        )
                                    }
                                    LinearProgressIndicator(
                                        progress = { frac },
                                        color = if (frac > 0.85f) RgPalette.AccentAmber else RgPalette.AccentBlue,
                                        trackColor = RgPalette.BgPill,
                                        modifier = Modifier.fillMaxWidth()
                                    )
                                    Text(
                                        text = "Rules aktif: ${cust.rules.size} file (${formatCompact(cust.rulesTokens.toLong())} tokens, di luar budget skill)",
                                        color = RgPalette.TextMuted,
                                        fontSize = 11.sp
                                    )
                                }
                            }

                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(RgPalette.BgCanvas)
                                    .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(8.dp))
                                    .padding(horizontal = 10.dp, vertical = 7.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp)
                            ) {
                                Icon(Icons.Rounded.Search, contentDescription = null, tint = RgPalette.TextMuted, modifier = Modifier.size(15.dp))
                                Box(modifier = Modifier.weight(1f)) {
                                    if (skillSearch.isEmpty()) {
                                        Text("Cari skill yang terpasang...", color = RgPalette.TextMuted, fontSize = 12.sp)
                                    }
                                    BasicTextField(
                                        value = skillSearch,
                                        onValueChange = { skillSearch = it },
                                        textStyle = TextStyle(color = RgPalette.TextPrimary, fontSize = 12.sp, fontFamily = RgSansFont),
                                        cursorBrush = SolidColor(RgPalette.AccentBlue),
                                        singleLine = true,
                                        modifier = Modifier.fillMaxWidth()
                                    )
                                }
                                IconButton(onClick = onRefreshCustomizations, modifier = Modifier.size(22.dp)) {
                                    Icon(Icons.Rounded.Refresh, contentDescription = "Refresh skills", tint = RgPalette.AccentBlue, modifier = Modifier.size(15.dp))
                                }
                            }

                            val skills = cust?.skills.orEmpty().filter {
                                skillSearch.isBlank() ||
                                    it.name.contains(skillSearch, ignoreCase = true) ||
                                    it.description.contains(skillSearch, ignoreCase = true)
                            }
                            if (skills.isEmpty()) {
                                Text("Belum ada skill yang cocok di ~/.gemini/config/skills.", color = RgPalette.TextMuted, fontSize = 12.sp)
                            } else {
                                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    skills.forEach { sk ->
                                        Row(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .clip(RoundedCornerShape(9.dp))
                                                .background(RgPalette.BgCanvas)
                                                .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(9.dp))
                                                .clickable { onPreviewSkill(sk.name) }
                                                .padding(horizontal = 10.dp, vertical = 8.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                                        ) {
                                            Icon(Icons.Rounded.AutoAwesome, contentDescription = null, tint = RgPalette.AccentBlue, modifier = Modifier.size(16.dp))
                                            Column(modifier = Modifier.weight(1f)) {
                                                Row(
                                                    verticalAlignment = Alignment.CenterVertically,
                                                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                                                ) {
                                                    Text(
                                                        text = "/${sk.name}",
                                                        color = RgPalette.TextPrimary,
                                                        fontFamily = RgMonoFont,
                                                        fontSize = 12.5.sp,
                                                        fontWeight = FontWeight.SemiBold
                                                    )
                                                    Text(
                                                        text = sk.scope,
                                                        color = if (sk.scope == "User") RgPalette.AccentGreen else RgPalette.TextMuted,
                                                        fontSize = 10.sp
                                                    )
                                                    if (sk.excluded) {
                                                        Text("Over Budget", color = RgPalette.AccentAmber, fontSize = 10.sp)
                                                    }
                                                }
                                                if (sk.description.isNotBlank()) {
                                                    Text(
                                                        text = sk.description,
                                                        color = RgPalette.TextMuted,
                                                        fontSize = 11.sp,
                                                        maxLines = 2,
                                                        overflow = TextOverflow.Ellipsis
                                                    )
                                                }
                                            }
                                            IconButton(onClick = { onPreviewSkill(sk.name) }, modifier = Modifier.size(26.dp)) {
                                                Icon(Icons.Rounded.Description, contentDescription = "View SKILL.md", tint = RgPalette.TextSecondary, modifier = Modifier.size(15.dp))
                                            }
                                            if (sk.removable) {
                                                IconButton(onClick = { onRemoveSkill(sk.name) }, modifier = Modifier.size(26.dp)) {
                                                    Icon(Icons.Rounded.DeleteOutline, contentDescription = "Remove skill", tint = RgPalette.AccentRed, modifier = Modifier.size(15.dp))
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            HorizontalDivider(color = RgPalette.BorderSubtle)
                            Text("Rules (${cust?.rules?.size ?: 0})", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 13.5.sp)
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(RgPalette.BgCanvas)
                                    .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                    .padding(10.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Text("Tambah Global Rule (~/.gemini/config/rules/*.md):", color = RgPalette.TextMuted, fontSize = 11.sp)
                                StyledInputField(
                                    value = ruleNameInput,
                                    onValueChange = { ruleNameInput = it },
                                    placeholder = "Nama rule (mis: bahasa-indo)"
                                )
                                StyledInputField(
                                    value = ruleBodyInput,
                                    onValueChange = { ruleBodyInput = it },
                                    placeholder = "Isi aturan (mis: Selalu balas singkat & langsung ke inti)",
                                    singleLine = false
                                )
                                Button(
                                    onClick = {
                                        onSaveRule(ruleNameInput, ruleBodyInput)
                                        ruleNameInput = ""
                                        ruleBodyInput = ""
                                    },
                                    enabled = !state.skillActionBusy && ruleNameInput.isNotBlank() && ruleBodyInput.isNotBlank(),
                                    colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(15.dp))
                                    Spacer(modifier = Modifier.width(4.dp))
                                    Text("Simpan Rule", fontSize = 12.sp)
                                }
                            }
                            cust?.rules.orEmpty().forEach { rule ->
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(RgPalette.BgCanvas)
                                        .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(8.dp))
                                        .clickable { onPreviewRule(rule.path.ifBlank { rule.name }) }
                                        .padding(horizontal = 10.dp, vertical = 7.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    Icon(Icons.Rounded.Description, contentDescription = null, tint = RgPalette.AccentGreen, modifier = Modifier.size(15.dp))
                                    Column(modifier = Modifier.weight(1f)) {
                                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                                            Text(rule.name, color = RgPalette.TextPrimary, fontFamily = RgMonoFont, fontSize = 12.sp, fontWeight = FontWeight.Medium)
                                            Text("${rule.scope} · ${rule.estimatedTokens}t", color = RgPalette.TextMuted, fontSize = 10.sp)
                                        }
                                        if (rule.preview.isNotBlank()) {
                                            Text(rule.preview, color = RgPalette.TextMuted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        }
                                    }
                                    if (rule.removable) {
                                        IconButton(onClick = { onRemoveRule(rule.name) }, modifier = Modifier.size(26.dp)) {
                                            Icon(Icons.Rounded.DeleteOutline, contentDescription = "Remove rule", tint = RgPalette.AccentRed, modifier = Modifier.size(15.dp))
                                        }
                                    }
                                }
                            }

                            HorizontalDivider(color = RgPalette.BorderSubtle)
                            Text("MCP Servers (${cust?.mcpServers?.size ?: 0})", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 13.5.sp)
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(RgPalette.BgCanvas)
                                    .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                    .padding(10.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    FilterChip(
                                        selected = mcpTransport == "http",
                                        onClick = { mcpTransport = "http" },
                                        label = { Text("HTTP URL", fontSize = 11.5.sp) }
                                    )
                                    FilterChip(
                                        selected = mcpTransport == "stdio",
                                        onClick = { mcpTransport = "stdio" },
                                        label = { Text("Stdio CLI", fontSize = 11.5.sp) }
                                    )
                                }
                                StyledInputField(
                                    value = mcpNameInput,
                                    onValueChange = { mcpNameInput = it },
                                    placeholder = "Nama server (mis: context7)"
                                )
                                StyledInputField(
                                    value = mcpTargetInput,
                                    onValueChange = { mcpTargetInput = it },
                                    placeholder = if (mcpTransport == "http") "https://mcp.context7.com/mcp" else "Command (mis: npx)"
                                )
                                if (mcpTransport == "stdio") {
                                    StyledInputField(
                                        value = mcpArgsInput,
                                        onValueChange = { mcpArgsInput = it },
                                        placeholder = "Args (mis: -y @modelcontextprotocol/server-filesystem /sdcard)"
                                    )
                                }
                                Button(
                                    onClick = {
                                        onAddMcp(mcpNameInput, mcpTransport, mcpTargetInput, mcpArgsInput)
                                        mcpNameInput = ""
                                        mcpTargetInput = ""
                                        mcpArgsInput = ""
                                    },
                                    enabled = !state.skillActionBusy && mcpNameInput.isNotBlank() && mcpTargetInput.isNotBlank(),
                                    colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(15.dp))
                                    Spacer(modifier = Modifier.width(4.dp))
                                    Text("Pasang MCP Server", fontSize = 12.sp)
                                }
                            }
                            cust?.mcpServers.orEmpty().forEach { srv ->
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(RgPalette.BgCanvas)
                                        .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(8.dp))
                                        .padding(horizontal = 10.dp, vertical = 7.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                                            Text(srv.name, color = RgPalette.TextPrimary, fontFamily = RgMonoFont, fontSize = 12.5.sp, fontWeight = FontWeight.Medium)
                                            Text("${srv.transport} · ${srv.source}", color = RgPalette.AccentBlue, fontSize = 10.sp)
                                        }
                                        val cmdLine = listOf(srv.target).plus(srv.args).filter { it.isNotBlank() }.joinToString(" ")
                                        if (cmdLine.isNotBlank()) {
                                            Text(cmdLine, color = RgPalette.TextMuted, fontFamily = RgMonoFont, fontSize = 10.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        }
                                    }
                                    Switch(checked = srv.enabled, onCheckedChange = { onToggleMcp(srv.name, it) })
                                    IconButton(onClick = { onRemoveMcp(srv.name) }, modifier = Modifier.size(26.dp)) {
                                        Icon(Icons.Rounded.DeleteOutline, contentDescription = "Remove MCP", tint = RgPalette.AccentRed, modifier = Modifier.size(15.dp))
                                    }
                                }
                            }

                            HorizontalDivider(color = RgPalette.BorderSubtle)
                            Text("Antigravity Plugins (${cust?.plugins?.size ?: 0})", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 13.5.sp)
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                StyledInputField(
                                    value = pluginInput,
                                    onValueChange = { pluginInput = it },
                                    placeholder = "owner/plugin-name",
                                    modifier = Modifier.weight(1f)
                                )
                                OutlinedButton(
                                    onClick = { onInstallPlugin(pluginInput) },
                                    enabled = !state.skillActionBusy && pluginInput.isNotBlank()
                                ) {
                                    Icon(Icons.Rounded.Download, contentDescription = null, modifier = Modifier.size(14.dp))
                                    Spacer(modifier = Modifier.width(4.dp))
                                    Text("Add", fontSize = 12.sp)
                                }
                            }
                            cust?.plugins.orEmpty().forEach { plug ->
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(RgPalette.BgCanvas)
                                        .padding(horizontal = 10.dp, vertical = 6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(plug.name, color = RgPalette.TextPrimary, fontSize = 12.5.sp, fontWeight = FontWeight.Medium)
                                        Text(plug.description, color = RgPalette.TextMuted, fontSize = 11.sp)
                                    }
                                    Switch(checked = plug.enabled, onCheckedChange = { onTogglePlugin(plug.name, it) })
                                }
                            }
                        }

                        SettingsTab.QUOTA -> {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text("Account Quota (agy usage)", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                                IconButton(onClick = onRefreshUsage, modifier = Modifier.size(28.dp)) {
                                    Icon(Icons.Rounded.Refresh, contentDescription = "Refresh", tint = RgPalette.AccentBlue, modifier = Modifier.size(18.dp))
                                }
                            }

                            val quota = state.usageSnapshot?.quota
                            if (quota == null || quota.groups.isEmpty()) {
                                Text(
                                    text = quota?.rawText?.ifBlank { "No quota data loaded yet." } ?: "Loading quota...",
                                    color = RgPalette.TextMuted,
                                    fontSize = 12.sp
                                )
                            } else {
                                quota.groups.forEach { group ->
                                    Column(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clip(RoundedCornerShape(10.dp))
                                            .background(RgPalette.BgCanvas)
                                            .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                            .padding(10.dp),
                                        verticalArrangement = Arrangement.spacedBy(8.dp)
                                    ) {
                                        Text(group.name, color = RgPalette.TextPrimary, fontWeight = FontWeight.Medium, fontSize = 13.sp)
                                        group.buckets.forEach { bucket ->
                                            val frac = bucket.remainingFraction.toFloat().coerceIn(0f, 1f)
                                            val pct = (frac * 100).roundToInt()
                                            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                                Row(
                                                    modifier = Modifier.fillMaxWidth(),
                                                    horizontalArrangement = Arrangement.SpaceBetween
                                                ) {
                                                    Text(bucket.name, color = RgPalette.TextSecondary, fontSize = 12.sp)
                                                    Text(
                                                        text = if (bucket.disabled) "disabled" else "$pct%",
                                                        color = if (pct > 30) RgPalette.AccentGreen else RgPalette.AccentAmber,
                                                        fontSize = 12.sp,
                                                        fontFamily = RgMonoFont
                                                    )
                                                }
                                                LinearProgressIndicator(
                                                    progress = { frac },
                                                    color = if (pct > 30) RgPalette.AccentGreen else RgPalette.AccentAmber,
                                                    trackColor = RgPalette.BgPill,
                                                    modifier = Modifier.fillMaxWidth()
                                                )
                                                if (!bucket.resetTime.isNullOrBlank()) {
                                                    Text("Reset: ${bucket.resetTime}", color = RgPalette.TextMuted, fontSize = 10.5.sp)
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            val analytics = state.usageSnapshot?.analytics
                            if (analytics != null) {
                                HorizontalDivider(color = RgPalette.BorderSubtle)
                                Text("Local Token Analytics (~/.gemini)", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    TokenSummaryBox(
                                        title = "Last 24h",
                                        value = "in ${formatCompact(analytics.last24hInput)} · out ${formatCompact(analytics.last24hOutput)}",
                                        modifier = Modifier.weight(1f)
                                    )
                                    TokenSummaryBox(
                                        title = "All-Time",
                                        value = "in ${formatCompact(analytics.allTimeInput)} · out ${formatCompact(analytics.allTimeOutput)}",
                                        modifier = Modifier.weight(1f)
                                    )
                                }
                                if (analytics.byModel.isNotEmpty()) {
                                    Column(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clip(RoundedCornerShape(10.dp))
                                            .background(RgPalette.BgCanvas)
                                            .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                            .padding(10.dp),
                                        verticalArrangement = Arrangement.spacedBy(6.dp)
                                    ) {
                                        analytics.byModel.take(6).forEach { row ->
                                            Row(
                                                modifier = Modifier.fillMaxWidth(),
                                                horizontalArrangement = Arrangement.SpaceBetween
                                            ) {
                                                Text(
                                                    text = row.model,
                                                    color = RgPalette.TextSecondary,
                                                    fontSize = 11.5.sp,
                                                    fontFamily = RgMonoFont,
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                    modifier = Modifier.weight(1f)
                                                )
                                                Text(
                                                    text = "${formatCompact(row.inputTokens)} / ${formatCompact(row.outputTokens)}",
                                                    color = RgPalette.TextCode,
                                                    fontSize = 11.5.sp,
                                                    fontFamily = RgMonoFont
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Spacer(modifier = Modifier.height(6.dp))
                }
            }
        }
    }
}

@Composable
private fun StyledInputField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    singleLine: Boolean = true
) {
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(8.dp))
            .background(RgPalette.BgElevated)
            .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(8.dp))
            .padding(horizontal = 10.dp, vertical = 8.dp)
    ) {
        if (value.isEmpty()) {
            Text(placeholder, color = RgPalette.TextMuted, fontSize = 12.sp, maxLines = if (singleLine) 1 else 3, overflow = TextOverflow.Ellipsis)
        }
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            textStyle = TextStyle(color = RgPalette.TextPrimary, fontSize = 12.sp, fontFamily = RgMonoFont),
            cursorBrush = SolidColor(RgPalette.AccentBlue),
            singleLine = singleLine,
            maxLines = if (singleLine) 1 else 5,
            modifier = Modifier.fillMaxWidth()
        )
    }
}

@Composable
private fun TokenSummaryBox(title: String, value: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(10.dp))
            .background(RgPalette.BgCanvas)
            .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
            .padding(10.dp)
    ) {
        Text(title, color = RgPalette.TextMuted, fontSize = 11.sp)
        Text(value, color = RgPalette.TextPrimary, fontSize = 12.sp, fontFamily = RgMonoFont)
    }
}

fun formatCompact(v: Long): String = when {
    v >= 1_000_000 -> String.format("%.1fM", v / 1_000_000.0)
    v >= 1_000 -> String.format("%.1fK", v / 1_000.0)
    else -> v.toString()
}
