package com.mukutist.termuxagy.ui.screens

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.CallSplit
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mukutist.termuxagy.model.SessionStatus
import com.mukutist.termuxagy.ui.state.AppUiState
import com.mukutist.termuxagy.ui.theme.RgMonoFont
import com.mukutist.termuxagy.ui.theme.RgPalette
import com.mukutist.termuxagy.ui.theme.RgSansFont
import kotlin.math.roundToInt

private data class DrawerSessionRow(
    val sessionId: String,
    val title: String,
    val cwd: String,
    val status: SessionStatus,
    val isLive: Boolean,
    val updatedAtMs: Long,
    val unread: Boolean
)

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun DrawerContent(
    state: AppUiState,
    onNewChat: () -> Unit,
    onSelectSession: (sessionId: String, cwd: String) -> Unit,
    onForkSession: (sessionId: String) -> Unit,
    onDeleteSession: (sessionId: String) -> Unit,
    onOpenWorkspacePicker: () -> Unit,
    onOpenSettings: () -> Unit
) {
    var search by remember { mutableStateOf("") }

    val mergedRows = remember(state.sessions, state.sessionOrder, state.remoteHistory, state.unreadSessionIds, search) {
        val map = LinkedHashMap<String, DrawerSessionRow>()
        for (sid in state.sessionOrder) {
            val live = state.sessions[sid] ?: continue
            map[sid] = DrawerSessionRow(
                sid,
                live.title,
                live.cwd,
                live.status,
                true,
                live.updatedAtMs,
                sid in state.unreadSessionIds
            )
        }
        state.sessions.values.forEach { live ->
            if (!map.containsKey(live.sessionId)) {
                map[live.sessionId] = DrawerSessionRow(
                    live.sessionId,
                    live.title,
                    live.cwd,
                    live.status,
                    true,
                    live.updatedAtMs,
                    live.sessionId in state.unreadSessionIds
                )
            }
        }
        state.remoteHistory.forEach { item ->
            val existing = map[item.sessionId]
            if (existing == null) {
                map[item.sessionId] = DrawerSessionRow(
                    item.sessionId,
                    item.title,
                    item.cwd,
                    item.status,
                    false,
                    0L,
                    false
                )
            }
        }
        map.values.filter {
            search.isBlank() ||
                it.title.contains(search, ignoreCase = true) ||
                it.cwd.contains(search, ignoreCase = true)
        }.toList()
    }

    val quotaPct = state.usageSnapshot?.quota?.groups?.firstOrNull()?.buckets
        ?.firstOrNull()?.remainingFraction?.times(100)?.roundToInt()

    Column(
        modifier = Modifier
            .width(304.dp)
            .fillMaxHeight()
            .background(RgPalette.BgSidebar)
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
            modifier = Modifier.fillMaxWidth()
        ) {
            Column {
                Text("RustGravity", color = RgPalette.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                Text("Mobile · Antigravity CLI (Termux)", color = RgPalette.TextMuted, fontSize = 11.sp)
            }
        }

        Button(
            onClick = onNewChat,
            colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
            shape = RoundedCornerShape(10.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(modifier = Modifier.width(6.dp))
            Text("New Chat", fontWeight = FontWeight.Medium)
        }

        // Active Workspace Card
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(RgPalette.BgElevated)
                .border(1.dp, RgPalette.BorderCard, RoundedCornerShape(10.dp))
                .clickable(onClick = onOpenWorkspacePicker)
                .padding(horizontal = 10.dp, vertical = 9.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Icon(Icons.Rounded.Folder, contentDescription = null, tint = RgPalette.AccentAmber, modifier = Modifier.size(18.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text("Workspace", color = RgPalette.TextMuted, fontSize = 10.5.sp)
                Text(
                    text = state.currentWorkspace,
                    color = RgPalette.TextPrimary,
                    fontSize = 12.sp,
                    fontFamily = RgMonoFont,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }

        // Search conversations
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(8.dp))
                .background(RgPalette.BgPill)
                .padding(horizontal = 10.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Icon(Icons.Rounded.Search, contentDescription = null, tint = RgPalette.TextMuted, modifier = Modifier.size(16.dp))
            Box(modifier = Modifier.weight(1f)) {
                if (search.isEmpty()) {
                    Text("Filter sessions...", color = RgPalette.TextMuted, fontSize = 12.5.sp)
                }
                BasicTextField(
                    value = search,
                    onValueChange = { search = it },
                    textStyle = TextStyle(color = RgPalette.TextPrimary, fontSize = 12.5.sp, fontFamily = RgSansFont),
                    cursorBrush = SolidColor(RgPalette.AccentBlue),
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
            }
        }

        LazyColumn(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            items(mergedRows, key = { it.sessionId }) { row ->
                val active = row.sessionId == state.activeSessionId
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(9.dp))
                        .background(if (active) RgPalette.AccentBlueSubtle else Color.Transparent)
                        .combinedClickable(
                            onClick = { onSelectSession(row.sessionId, row.cwd) },
                            onLongClick = { onForkSession(row.sessionId) }
                        )
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = row.title,
                            color = RgPalette.TextPrimary,
                            fontSize = 13.sp,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        val folder = row.cwd.trimEnd('/').substringAfterLast('/').ifBlank { "~" }
                        Text(
                            text = folder,
                            color = RgPalette.TextMuted,
                            fontSize = 11.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }

                    when {
                        row.status == SessionStatus.WAITING_PERMISSION -> StatusChip("! Perm", RgPalette.AccentAmber)
                        row.status == SessionStatus.RUNNING -> StatusChip("Run", RgPalette.AccentBlue)
                        row.unread -> Box(
                            modifier = Modifier
                                .size(8.dp)
                                .clip(CircleShape)
                                .background(RgPalette.AccentBlue)
                        )
                        row.updatedAtMs > 0L -> Text(
                            text = formatRelativeAgeMobile(row.updatedAtMs),
                            color = RgPalette.TextMuted,
                            fontSize = 10.5.sp
                        )
                    }

                    if (row.isLive) {
                        IconButton(
                            onClick = { onForkSession(row.sessionId) },
                            modifier = Modifier.size(24.dp)
                        ) {
                            Icon(
                                Icons.AutoMirrored.Rounded.CallSplit,
                                contentDescription = "Fork",
                                tint = RgPalette.TextMuted,
                                modifier = Modifier.size(14.dp)
                            )
                        }
                        IconButton(
                            onClick = { onDeleteSession(row.sessionId) },
                            modifier = Modifier.size(24.dp)
                        ) {
                            Icon(
                                Icons.Rounded.DeleteOutline,
                                contentDescription = "Delete",
                                tint = RgPalette.TextMuted,
                                modifier = Modifier.size(14.dp)
                            )
                        }
                    }
                }
            }
        }

        HorizontalDivider(color = RgPalette.BorderSubtle)
        val st = state.bridgeStatus
        val acctName = st?.accountName?.takeIf { it.isNotBlank() }
            ?: st?.accountEmail?.takeIf { it.isNotBlank() }?.substringBefore('@')
            ?: "Settings & Account"
        val acctSub = st?.accountEmail?.takeIf { it.isNotBlank() }
            ?: st?.authTier
            ?: "Account, bridge & analytics"
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(RgPalette.BgElevated)
                .clickable(onClick = onOpenSettings)
                .padding(horizontal = 10.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Row(
                modifier = Modifier.weight(1f),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                AccountAvatarBadge(displayName = acctName, avatarBase64 = st?.avatarBase64, size = 32.dp)
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = acctName,
                        color = RgPalette.TextPrimary,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = acctSub,
                        color = RgPalette.TextMuted,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                if (quotaPct != null) {
                    Box(
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(RgPalette.BgPill)
                            .padding(horizontal = 8.dp, vertical = 3.dp)
                    ) {
                        Text("$quotaPct%", color = RgPalette.AccentGreen, fontSize = 11.sp, fontWeight = FontWeight.SemiBold)
                    }
                }
                Icon(Icons.Rounded.Settings, contentDescription = null, tint = RgPalette.TextSecondary, modifier = Modifier.size(17.dp))
            }
        }
    }
}

@Composable
private fun StatusChip(label: String, color: Color) {
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(999.dp))
            .background(color.copy(alpha = 0.16f))
            .padding(horizontal = 6.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .clip(CircleShape)
                .background(color)
        )
        Text(label, color = color, fontSize = 10.sp, fontWeight = FontWeight.SemiBold)
    }
}

private fun formatRelativeAgeMobile(tsMs: Long): String {
    val diffSec = ((System.currentTimeMillis() - tsMs) / 1000L).coerceAtLeast(0L)
    return when {
        diffSec < 60 -> "now"
        diffSec < 3600 -> "${diffSec / 60}m"
        diffSec < 86400 -> "${diffSec / 3600}h"
        else -> "${diffSec / 86400}d"
    }
}
