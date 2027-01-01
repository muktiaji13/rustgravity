package com.mukutist.termuxagy.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.DisableSelection
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Undo
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CheckBox
import androidx.compose.material.icons.rounded.CheckBoxOutlineBlank
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.SuggestionChip
import androidx.compose.material3.SuggestionChipDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mukutist.termuxagy.model.ChecklistStepDto
import com.mukutist.termuxagy.model.SessionStatus
import com.mukutist.termuxagy.model.SkillDto
import com.mukutist.termuxagy.ui.state.ChatSessionState
import com.mukutist.termuxagy.ui.state.DisplayBlock
import com.mukutist.termuxagy.ui.state.TimelineItem
import com.mukutist.termuxagy.ui.theme.RgMonoFont
import com.mukutist.termuxagy.ui.state.WorkedEntry
import com.mukutist.termuxagy.ui.state.groupTimelineForDisplay
import com.mukutist.termuxagy.ui.state.segmentPromptForPills
import com.mukutist.termuxagy.ui.state.serializePromptWithSlashLinks
import com.mukutist.termuxagy.ui.theme.RgPalette
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ChatTimeline(
    session: ChatSessionState?,
    currentWorkspace: String,
    installedSkills: List<SkillDto>,
    onQuickPrompt: (String) -> Unit,
    onUndoTurn: (String) -> Unit,
    onClickSkillPill: (String) -> Unit,
    onReplyPermission: (sessionId: String, requestId: String, optionId: String, optionLabel: String) -> Unit,
    modifier: Modifier = Modifier
) {
    val rawItems = session?.items.orEmpty()
    val blocks = remember(rawItems) { groupTimelineForDisplay(rawItems) }
    val checklistSteps = session?.checklistSteps.orEmpty()
    val knownSkillNames = remember(installedSkills, session?.commands) {
        buildSet {
            installedSkills.forEach { add(it.name) }
            session?.commands?.forEach { add(it.name.trimStart('/')) }
        }
    }

    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()

    val isAtBottom by remember {
        derivedStateOf {
            val info = listState.layoutInfo
            val lastVisible = info.visibleItemsInfo.lastOrNull()?.index ?: 0
            info.totalItemsCount == 0 || lastVisible >= info.totalItemsCount - 2
        }
    }

    // Jump straight to bottom when opening or switching conversation.
    LaunchedEffect(session?.sessionId) {
        if (blocks.isNotEmpty()) {
            listState.scrollToItem(blocks.lastIndex)
        }
    }

    val lastBlockTextLen = (blocks.lastOrNull() as? DisplayBlock.AssistantResponse)?.item?.text?.length ?: 0
    LaunchedEffect(blocks.size, lastBlockTextLen) {
        if (blocks.isNotEmpty() && isAtBottom) {
            listState.animateScrollToItem(blocks.lastIndex)
        }
    }

    var liveElapsedSec by remember(session?.turnStartedAtMs) { mutableLongStateOf(0L) }
    LaunchedEffect(session?.status, session?.turnStartedAtMs) {
        val started = session?.turnStartedAtMs
        if (session?.status == SessionStatus.RUNNING && started != null) {
            while (true) {
                liveElapsedSec = ((System.currentTimeMillis() - started) / 1000L).coerceAtLeast(0L)
                delay(1000)
            }
        } else {
            liveElapsedSec = 0L
        }
    }

    Box(modifier = modifier.fillMaxSize()) {
        if (blocks.isEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(24.dp),
                verticalArrangement = Arrangement.Center,
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Text(
                    text = "RustGravity",
                    color = RgPalette.TextPrimary,
                    fontSize = 22.sp,
                    fontWeight = FontWeight.Bold
                )
                Spacer(modifier = Modifier.height(4.dp))
                Text(
                    text = "Mobile Edition · Local Termux + Antigravity CLI",
                    color = RgPalette.TextMuted,
                    fontSize = 12.sp
                )
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = currentWorkspace,
                    color = RgPalette.TextCode,
                    fontSize = 11.5.sp,
                    fontFamily = RgMonoFont
                )
                Spacer(modifier = Modifier.height(18.dp))
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    listOf(
                        "Cek tools & skills aktif",
                        "Inspect git status",
                        "Ringkas project ini",
                        "Cek port & service"
                    ).forEach { prompt ->
                        SuggestionChip(
                            onClick = { onQuickPrompt(prompt) },
                            label = { Text(prompt, fontSize = 12.sp, color = RgPalette.TextSecondary) },
                            colors = SuggestionChipDefaults.suggestionChipColors(
                                containerColor = RgPalette.BgElevated
                            ),
                            border = SuggestionChipDefaults.suggestionChipBorder(
                                enabled = true,
                                borderColor = RgPalette.BorderCard
                            )
                        )
                    }
                }
            }
        } else {
            Column(modifier = Modifier.fillMaxSize()) {
                if (checklistSteps.isNotEmpty()) {
                    ChecklistBannerCard(
                        steps = checklistSteps,
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp)
                    )
                }

                LazyColumn(
                    state = listState,
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    items(blocks, key = { it.stableId }) { block ->
                        when (block) {
                            is DisplayBlock.User -> UserBubble(
                                item = block.item,
                                knownSkillNames = knownSkillNames,
                                onClickSkillPill = onClickSkillPill,
                                onUndo = { onUndoTurn(block.item.stableId) }
                            )

                            is DisplayBlock.WorkedGroup -> WorkedGroupCard(
                                group = block,
                                liveElapsedSec = liveElapsedSec
                            )

                            is DisplayBlock.AssistantResponse -> AssistantResponseCard(block.item)

                            is DisplayBlock.Permission -> PermissionCard(
                                item = block.item,
                                onReply = { optId, optLabel ->
                                    if (session != null) {
                                        onReplyPermission(session.sessionId, block.item.requestId, optId, optLabel)
                                    }
                                }
                            )
                        }
                    }

                    if (session?.status == SessionStatus.RUNNING && liveElapsedSec > 0) {
                        item(key = "live-turn-progress") {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(RgPalette.BgElevated)
                                    .padding(horizontal = 12.dp, vertical = 8.dp)
                            ) {
                                CircularProgressIndicator(strokeWidth = 2.dp, modifier = Modifier.size(14.dp), color = RgPalette.AccentBlue)
                                Text(
                                    text = "Running task · ${formatDurationSecs(liveElapsedSec)}",
                                    color = RgPalette.TextSecondary,
                                    fontSize = 12.sp
                                )
                            }
                        }
                    }
                }
            }

            if (!isAtBottom && blocks.isNotEmpty()) {
                SmallFloatingActionButton(
                    onClick = {
                        scope.launch {
                            listState.animateScrollToItem(blocks.lastIndex)
                        }
                    },
                    containerColor = RgPalette.BgPill,
                    contentColor = RgPalette.TextPrimary,
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(14.dp)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.ArrowDownward,
                        contentDescription = "Scroll to bottom",
                        modifier = Modifier.size(18.dp)
                    )
                }
            }
        }
    }
}

@Composable
private fun ChecklistBannerCard(steps: List<ChecklistStepDto>, modifier: Modifier = Modifier) {
    var expanded by remember { mutableStateOf(false) }
    val doneCount = steps.count { it.status.equals("done", ignoreCase = true) || it.status.equals("completed", ignoreCase = true) }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(RgPalette.BgElevated)
            .border(1.dp, RgPalette.BorderCard, RoundedCornerShape(10.dp))
            .clickable { expanded = !expanded }
            .padding(horizontal = 10.dp, vertical = 7.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "Progress Checklist · $doneCount / ${steps.size}",
                color = RgPalette.TextPrimary,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold
            )
            Icon(
                imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                contentDescription = null,
                tint = RgPalette.TextMuted,
                modifier = Modifier.size(16.dp)
            )
        }
        AnimatedVisibility(visible = expanded) {
            Column(
                modifier = Modifier.padding(top = 6.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                steps.forEach { st ->
                    val isDone = st.status.equals("done", ignoreCase = true) || st.status.equals("completed", ignoreCase = true)
                    val isInProg = st.status.equals("in_progress", ignoreCase = true) || st.status.equals("active", ignoreCase = true)
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(
                            imageVector = if (isDone) Icons.Rounded.CheckBox else Icons.Rounded.CheckBoxOutlineBlank,
                            contentDescription = null,
                            tint = when {
                                isDone -> RgPalette.AccentGreen
                                isInProg -> RgPalette.AccentBlue
                                else -> RgPalette.TextMuted
                            },
                            modifier = Modifier.size(14.dp)
                        )
                        Text(
                            text = st.title,
                            color = if (isInProg) RgPalette.TextPrimary else RgPalette.TextSecondary,
                            fontSize = 11.5.sp
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun UserBubble(
    item: TimelineItem.UserMessage,
    knownSkillNames: Set<String>,
    onClickSkillPill: (String) -> Unit,
    onUndo: () -> Unit
) {
    val clipboard = LocalClipboardManager.current
    val segments = remember(item.text, knownSkillNames) {
        segmentPromptForPills(item.text, knownSkillNames)
    }
    var copied by remember { mutableStateOf(false) }

    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
        Column(
            modifier = Modifier
                .widthIn(max = 320.dp)
                .clip(RoundedCornerShape(14.dp))
                .background(Color(0xFF172236))
                .border(1.dp, Color(0xFF28426E), RoundedCornerShape(14.dp))
                .padding(horizontal = 12.dp, vertical = 9.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            if (item.imageCount > 0) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Image,
                        contentDescription = null,
                        tint = RgPalette.AccentBlue,
                        modifier = Modifier.size(14.dp)
                    )
                    Text(
                        text = "${item.imageCount} image attached",
                        color = RgPalette.TextCode,
                        fontSize = 11.sp
                    )
                }
            }

            if (segments.any { it.skillName != null }) {
                SelectionContainer {
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        segments.forEach { seg ->
                            val sName = seg.skillName
                            if (sName != null) {
                                DisableSelection {
                                    Text(
                                        text = seg.text,
                                        color = RgPalette.AccentBlue,
                                        fontSize = 12.5.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        fontFamily = RgMonoFont,
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(6.dp))
                                            .background(RgPalette.AccentBlueSubtle)
                                            .border(1.dp, RgPalette.AccentBlue.copy(alpha = 0.5f), RoundedCornerShape(6.dp))
                                            .clickable { onClickSkillPill(sName) }
                                            .padding(horizontal = 6.dp, vertical = 2.dp)
                                    )
                                }
                            } else if (seg.text.isNotBlank()) {
                                Text(
                                    text = seg.text.trim(),
                                    color = RgPalette.TextPrimary,
                                    fontSize = 14.sp,
                                    lineHeight = 20.sp
                                )
                            }
                        }
                    }
                }
            } else {
                SelectionContainer {
                    Text(
                        text = item.text,
                        color = RgPalette.TextPrimary,
                        fontSize = 14.sp,
                        lineHeight = 20.sp
                    )
                }
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Row(
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .clickable {
                            clipboard.setText(
                                AnnotatedString(serializePromptWithSlashLinks(item.text, knownSkillNames))
                            )
                            copied = true
                        }
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(3.dp)
                ) {
                    Icon(Icons.Rounded.ContentCopy, contentDescription = "Copy prompt", tint = RgPalette.TextMuted, modifier = Modifier.size(12.dp))
                    Text(if (copied) "Copied" else "Copy", color = RgPalette.TextMuted, fontSize = 10.5.sp)
                }
                Spacer(modifier = Modifier.size(6.dp))
                Row(
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .clickable(onClick = onUndo)
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(3.dp)
                ) {
                    Icon(Icons.AutoMirrored.Rounded.Undo, contentDescription = "Undo turn", tint = RgPalette.TextMuted, modifier = Modifier.size(12.dp))
                    Text("Undo", color = RgPalette.TextMuted, fontSize = 10.5.sp)
                }
            }
        }
    }
}

@Composable
private fun WorkedGroupCard(
    group: DisplayBlock.WorkedGroup,
    liveElapsedSec: Long
) {
    var expanded by remember(group.stableId) { mutableStateOf(false) }
    val toolCount = group.entries.count { it is WorkedEntry.Tool }
    val hasThoughts = group.entries.any { it is WorkedEntry.Thought }
    val durationText = when {
        group.isRunning && liveElapsedSec > 0 -> "Working for ${formatDurationSecs(liveElapsedSec)}"
        group.isRunning -> "Working..."
        group.totalDurationMs != null && group.totalDurationMs >= 1000L ->
            "Worked for ${formatDurationSecs(group.totalDurationMs / 1000L)}"
        else -> "Worked"
    }
    val subText = buildString {
        if (hasThoughts) append("Thinking")
        if (hasThoughts && toolCount > 0) append(" · ")
        if (toolCount > 0) append("$toolCount tool${if (toolCount == 1) "" else "s"}")
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(RgPalette.BgElevated)
            .border(1.dp, RgPalette.BorderCard, RoundedCornerShape(12.dp))
            .padding(horizontal = 12.dp, vertical = 9.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable { expanded = !expanded },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            if (group.isRunning) {
                CircularProgressIndicator(strokeWidth = 2.dp, modifier = Modifier.size(14.dp), color = RgPalette.AccentBlue)
            } else {
                Icon(Icons.Rounded.Psychology, contentDescription = null, tint = RgPalette.AccentGreen, modifier = Modifier.size(16.dp))
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = durationText,
                    color = RgPalette.TextPrimary,
                    fontSize = 12.5.sp,
                    fontWeight = FontWeight.SemiBold
                )
                if (subText.isNotEmpty()) {
                    Text(subText, color = RgPalette.TextMuted, fontSize = 11.sp)
                }
            }
            Icon(
                imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                contentDescription = null,
                tint = RgPalette.TextMuted,
                modifier = Modifier.size(16.dp)
            )
        }

        AnimatedVisibility(visible = expanded) {
            Column(
                modifier = Modifier.padding(top = 8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                group.entries.forEach { entry ->
                    when (entry) {
                        is WorkedEntry.Thought -> {
                            SelectionContainer {
                                Text(
                                    text = entry.text,
                                    color = RgPalette.TextMuted,
                                    fontSize = 11.5.sp,
                                    fontStyle = FontStyle.Italic,
                                    lineHeight = 16.sp,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(RgPalette.BgCanvas)
                                        .padding(8.dp)
                                )
                            }
                        }
                        is WorkedEntry.Tool -> {
                            ToolActivityRow(entry.item)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ToolActivityRow(item: TimelineItem.ToolStepItem) {
    var detailOpen by remember(item.stableId) { mutableStateOf(false) }
    val kindIcon = when (item.kind.lowercase()) {
        "execute" -> Icons.Rounded.Terminal
        "edit", "write" -> Icons.Rounded.Edit
        else -> Icons.Rounded.FolderOpen
    }
    val isFailed = item.status in setOf("failed", "error", "cancelled")
    val isDone = item.status in setOf("completed", "done")

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .background(RgPalette.BgCanvas)
            .padding(horizontal = 8.dp, vertical = 7.dp)
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
            modifier = Modifier
                .fillMaxWidth()
                .clickable { detailOpen = !detailOpen }
        ) {
            Icon(kindIcon, contentDescription = null, tint = RgPalette.TextCode, modifier = Modifier.size(14.dp))
            Text(
                text = item.title,
                color = RgPalette.TextSecondary,
                fontSize = 12.sp,
                modifier = Modifier.weight(1f)
            )
            if (item.durationMs != null && item.durationMs >= 100L) {
                Text(
                    text = String.format("%.1fs", item.durationMs / 1000.0),
                    color = RgPalette.TextMuted,
                    fontSize = 10.5.sp,
                    fontFamily = RgMonoFont
                )
            }
            when {
                isFailed -> Icon(Icons.Rounded.ErrorOutline, contentDescription = "Failed", tint = RgPalette.AccentRed, modifier = Modifier.size(14.dp))
                isDone -> Icon(Icons.Rounded.CheckCircle, contentDescription = "Done", tint = RgPalette.AccentGreen, modifier = Modifier.size(14.dp))
                else -> CircularProgressIndicator(strokeWidth = 2.dp, color = RgPalette.AccentBlue, modifier = Modifier.size(12.dp))
            }
        }
        AnimatedVisibility(visible = detailOpen) {
            SelectionContainer {
                Column(
                    modifier = Modifier.padding(top = 6.dp),
                    verticalArrangement = Arrangement.spacedBy(5.dp)
                ) {
                    if (!item.rawInput.isNullOrBlank()) {
                        FencedCodeCard(language = "args", code = item.rawInput)
                    }
                    val outText = item.rawOutput ?: item.content
                    if (!outText.isNullOrBlank()) {
                        FencedCodeCard(language = "output", code = outText)
                    }
                }
            }
        }
    }
}

@Composable
private fun AssistantResponseCard(item: TimelineItem.AssistantMessage) {
    val clipboard = LocalClipboardManager.current
    var copied by remember(item.stableId) { mutableStateOf(false) }
    LaunchedEffect(copied) {
        if (copied) {
            delay(1500)
            copied = false
        }
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 2.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        if (item.text.isNotEmpty() || item.isStreaming) {
            MarkdownContent(
                markdown = item.text,
                isStreaming = item.isStreaming,
                modifier = Modifier.fillMaxWidth()
            )
        }

        if (!item.isStreaming && item.text.isNotBlank()) {
            val meta = listOfNotNull(
                item.inputTokens?.let { "in: $it" },
                item.outputTokens?.let { "out: $it" },
                item.elapsedMs?.takeIf { it >= 1000L }?.let { formatDurationSecs(it / 1000L) }
            ).joinToString(" · ")
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .clickable {
                            clipboard.setText(AnnotatedString(item.text))
                            copied = true
                        }
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Icon(
                        imageVector = if (copied) Icons.Rounded.Check else Icons.Rounded.ContentCopy,
                        contentDescription = "Copy response",
                        tint = if (copied) RgPalette.AccentGreen else RgPalette.TextMuted,
                        modifier = Modifier.size(12.dp)
                    )
                    Text(
                        text = if (copied) "Copied" else "Copy",
                        color = if (copied) RgPalette.AccentGreen else RgPalette.TextMuted,
                        fontSize = 10.5.sp
                    )
                }
                if (meta.isNotEmpty()) {
                    Text(
                        text = meta,
                        color = RgPalette.TextMuted,
                        fontSize = 10.5.sp,
                        fontFamily = RgMonoFont
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PermissionCard(
    item: TimelineItem.PermissionCardItem,
    onReply: (optionId: String, optionLabel: String) -> Unit
) {
    val resolved = item.resolvedOptionName != null
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(if (resolved) RgPalette.BgElevated else Color(0x18F59E0B))
            .border(
                1.dp,
                if (resolved) RgPalette.BorderCard else RgPalette.AccentAmber,
                RoundedCornerShape(12.dp)
            )
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        SelectionContainer {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    DisableSelection {
                        Icon(
                            imageVector = Icons.Rounded.Shield,
                            contentDescription = null,
                            tint = if (resolved) RgPalette.TextMuted else RgPalette.AccentAmber,
                            modifier = Modifier.size(18.dp)
                        )
                    }
                    Text(
                        text = item.title,
                        color = RgPalette.TextPrimary,
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.SemiBold
                    )
                }

                val cmdPreview = item.command ?: item.description
                if (cmdPreview.isNotBlank()) {
                    FencedCodeCard(language = item.toolName ?: "review", code = cmdPreview)
                }
            }
        }

        if (resolved) {
            Text(
                text = "Decision: ${item.resolvedOptionName}",
                color = RgPalette.AccentGreen,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium
            )
        } else {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                item.options.forEach { opt ->
                    val isReject = opt.kind.contains("reject", ignoreCase = true) ||
                        opt.optionId.contains("deny", ignoreCase = true)
                    if (isReject) {
                        OutlinedButton(
                            onClick = { onReply(opt.optionId, opt.name) },
                            colors = ButtonDefaults.outlinedButtonColors(contentColor = RgPalette.AccentRed),
                            border = androidx.compose.foundation.BorderStroke(1.dp, RgPalette.AccentRed),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp)
                        ) {
                            Text(opt.name, fontSize = 12.sp)
                        }
                    } else {
                        Button(
                            onClick = { onReply(opt.optionId, opt.name) },
                            colors = ButtonDefaults.buttonColors(
                                containerColor = RgPalette.AccentBlue,
                                contentColor = Color.White
                            ),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp)
                        ) {
                            Text(opt.name, fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }
}

private fun formatDurationSecs(secs: Long): String {
    val m = secs / 60L
    val s = secs % 60L
    return if (m > 0) "${m}m ${s}s" else "${s}s"
}
