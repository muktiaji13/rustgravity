package com.mukutist.termuxagy.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Restore
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mukutist.termuxagy.model.ExecutionMode
import com.mukutist.termuxagy.model.FsEntryDto
import com.mukutist.termuxagy.model.SkillDto
import com.mukutist.termuxagy.model.SlashCommandDto
import com.mukutist.termuxagy.ui.state.ModelFamilyOption
import com.mukutist.termuxagy.ui.state.PendingAttachment
import com.mukutist.termuxagy.ui.theme.RgMonoFont
import com.mukutist.termuxagy.ui.theme.RgSansFont
import com.mukutist.termuxagy.ui.state.QueuedPromptItem
import com.mukutist.termuxagy.ui.state.TriggerKind
import com.mukutist.termuxagy.ui.state.applyTriggerReplacement
import com.mukutist.termuxagy.ui.state.buildSlashSuggestions
import com.mukutist.termuxagy.ui.state.extractActiveTrigger
import com.mukutist.termuxagy.ui.state.highlightSlashVisualTransformation
import com.mukutist.termuxagy.ui.theme.RgPalette

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ComposerBar(
    inputValue: TextFieldValue,
    onInputChange: (TextFieldValue) -> Unit,
    isRunning: Boolean,
    isOnline: Boolean,
    sendOnEnter: Boolean,
    selectedModelId: String,
    selectedEffort: String,
    selectedMode: ExecutionMode,
    modelFamilies: List<ModelFamilyOption>,
    slashCommands: List<SlashCommandDto>,
    installedSkills: List<SkillDto>,
    mentionFiles: List<FsEntryDto>,
    attachments: List<PendingAttachment>,
    queuedPrompts: List<QueuedPromptItem>,
    draftStash: String?,
    sessionError: String?,
    canRetryError: Boolean,
    onEditQueued: (String) -> Unit,
    onRemoveQueued: (String) -> Unit,
    onRestoreStash: () -> Unit,
    onRetryError: () -> Unit,
    onDismissSessionError: () -> Unit,
    onPickPhoto: () -> Unit,
    onLoadMentions: () -> Unit,
    onRemoveAttachment: (String) -> Unit,
    onSelectModelAndEffort: (familyId: String, effort: String) -> Unit,
    onSelectMode: (ExecutionMode) -> Unit,
    onSend: () -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier
) {
    var showPlusMenu by remember { mutableStateOf(false) }
    var showModelSheet by remember { mutableStateOf(false) }
    var showModeSheet by remember { mutableStateOf(false) }
    var slashLimit by remember(inputValue.text) { mutableIntStateOf(10) }
    val clipboard = LocalClipboardManager.current

    val cursorPos = inputValue.selection.end.coerceIn(0, inputValue.text.length)
    val activeTrigger = remember(inputValue.text, cursorPos) {
        extractActiveTrigger(inputValue.text, cursorPos)
    }

    val knownCommandNames = remember(slashCommands, installedSkills) {
        buildSet {
            installedSkills.forEach { add(it.name) }
            slashCommands.forEach { add(it.name.trimStart('/')) }
        }
    }

    val activeModelFamily = remember(selectedModelId, modelFamilies) {
        modelFamilies.firstOrNull { f ->
            f.variants.any { it.id == selectedModelId } ||
                selectedModelId == f.familyId ||
                selectedModelId.startsWith("${f.familyId}-")
        }
    }

    val activeModelLabel = remember(selectedModelId, selectedEffort, activeModelFamily) {
        val fam = activeModelFamily?.familyName ?: selectedModelId
        if (activeModelFamily != null && activeModelFamily.supportedEfforts.isEmpty() || selectedEffort.isBlank()) {
            fam
        } else {
            "$fam · ${selectedEffort.replaceFirstChar { it.uppercase() }}"
        }
    }

    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(RgPalette.BgCanvas)
            .windowInsetsPadding(WindowInsets.ime.union(WindowInsets.navigationBars).only(WindowInsetsSides.Bottom))
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        // Error card directly above composer (Copy log left of Retry)
        if (!sessionError.isNullOrBlank()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color(0x1FEF4444))
                    .border(1.dp, RgPalette.AccentRed.copy(alpha = 0.65f), RoundedCornerShape(12.dp))
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.Rounded.ErrorOutline, contentDescription = null, tint = RgPalette.AccentRed, modifier = Modifier.size(16.dp))
                    Text(
                        text = "Agent stopped with an error",
                        color = RgPalette.AccentRed,
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(onClick = onDismissSessionError, modifier = Modifier.size(22.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = "Close", tint = RgPalette.TextMuted, modifier = Modifier.size(14.dp))
                    }
                }
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 90.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(RgPalette.BgCode)
                        .verticalScroll(rememberScrollState())
                        .padding(8.dp)
                ) {
                    Text(
                        text = sessionError,
                        color = RgPalette.TextCode,
                        fontFamily = RgMonoFont,
                        fontSize = 11.sp,
                        lineHeight = 15.sp
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    OutlinedButton(
                        onClick = { clipboard.setText(AnnotatedString(sessionError)) },
                        contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 10.dp, vertical = 4.dp)
                    ) {
                        Icon(Icons.Rounded.ContentCopy, contentDescription = null, modifier = Modifier.size(13.dp))
                        Spacer(modifier = Modifier.width(4.dp))
                        Text("Copy log", fontSize = 11.5.sp)
                    }
                    if (canRetryError) {
                        Spacer(modifier = Modifier.width(8.dp))
                        Button(
                            onClick = onRetryError,
                            colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
                            contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 12.dp, vertical = 4.dp)
                        ) {
                            Icon(Icons.Rounded.Refresh, contentDescription = null, modifier = Modifier.size(14.dp))
                            Spacer(modifier = Modifier.width(4.dp))
                            Text("Retry", fontSize = 11.5.sp)
                        }
                    }
                }
            }
        }

        // Separated Queued Messages card ABOVE composer box (Edit left, Trash right)
        if (queuedPrompts.isNotEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(RgPalette.BgElevated)
                    .border(1.dp, RgPalette.BorderCard, RoundedCornerShape(12.dp))
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Text(
                    text = "Queued (${queuedPrompts.size})",
                    color = RgPalette.AccentBlue,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold
                )
                queuedPrompts.forEachIndexed { idx, q ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .background(RgPalette.BgCanvas)
                            .padding(horizontal = 8.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Text(
                            text = "${idx + 1}.",
                            color = RgPalette.TextMuted,
                            fontSize = 11.sp,
                            fontFamily = RgMonoFont
                        )
                        Text(
                            text = q.text.ifBlank { "[Image attachment]" },
                            color = RgPalette.TextSecondary,
                            fontSize = 12.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f)
                        )
                        IconButton(onClick = { onEditQueued(q.id) }, modifier = Modifier.size(26.dp)) {
                            Icon(Icons.Rounded.Edit, contentDescription = "Edit queued", tint = RgPalette.AccentBlue, modifier = Modifier.size(15.dp))
                        }
                        IconButton(onClick = { onRemoveQueued(q.id) }, modifier = Modifier.size(26.dp)) {
                            Icon(Icons.Rounded.DeleteOutline, contentDescription = "Delete queued", tint = RgPalette.AccentRed, modifier = Modifier.size(15.dp))
                        }
                    }
                }
            }
        }

        // `/` Slash skills & commands autocomplete (works anywhere in prompt)
        if (activeTrigger?.kind == TriggerKind.SLASH) {
            val ranked = remember(activeTrigger.query, slashCommands, installedSkills) {
                buildSlashSuggestions(activeTrigger.query, slashCommands, installedSkills)
            }
            if (ranked.isNotEmpty()) {
                val visible = ranked.take(slashLimit)
                AutocompleteCard {
                    Column(modifier = Modifier.heightIn(max = 220.dp).verticalScroll(rememberScrollState())) {
                        visible.forEach { cmd ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable {
                                        val (nextTxt, nextPos) = applyTriggerReplacement(
                                            inputValue.text,
                                            activeTrigger,
                                            "/${cmd.name}"
                                        )
                                        onInputChange(TextFieldValue(nextTxt, TextRange(nextPos)))
                                    }
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text(
                                    text = "/${cmd.name}",
                                    color = if (cmd.isSkill) RgPalette.AccentBlue else RgPalette.TextCode,
                                    fontFamily = RgMonoFont,
                                    fontSize = 12.5.sp,
                                    fontWeight = FontWeight.SemiBold
                                )
                                if (cmd.isSkill && !cmd.scope.isNullOrBlank()) {
                                    Text(
                                        text = cmd.scope,
                                        color = RgPalette.AccentGreen,
                                        fontSize = 10.sp,
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(4.dp))
                                            .background(RgPalette.BgPill)
                                            .padding(horizontal = 5.dp, vertical = 1.dp)
                                    )
                                }
                                Text(
                                    text = cmd.description,
                                    color = RgPalette.TextMuted,
                                    fontSize = 11.5.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f)
                                )
                            }
                        }
                        if (ranked.size > visible.size) {
                            Text(
                                text = "Show more (${ranked.size - visible.size} remaining)...",
                                color = RgPalette.AccentBlue,
                                fontSize = 11.5.sp,
                                fontWeight = FontWeight.Medium,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { slashLimit += 20 }
                                    .padding(horizontal = 12.dp, vertical = 8.dp)
                            )
                        }
                    }
                }
            }
        }

        // `@` File mention autocomplete (cursor-aware)
        if (activeTrigger?.kind == TriggerKind.MENTION && mentionFiles.isNotEmpty()) {
            val filtered = mentionFiles.filter {
                it.name.contains(activeTrigger.query, ignoreCase = true)
            }.take(8)
            if (filtered.isNotEmpty()) {
                AutocompleteCard {
                    filtered.forEach { entry ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable {
                                    val (nextTxt, nextPos) = applyTriggerReplacement(
                                        inputValue.text,
                                        activeTrigger,
                                        "@${entry.name}"
                                    )
                                    onInputChange(TextFieldValue(nextTxt, TextRange(nextPos)))
                                }
                                .padding(horizontal = 12.dp, vertical = 8.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Icon(
                                imageVector = if (entry.isDir) Icons.Rounded.Folder else Icons.AutoMirrored.Rounded.InsertDriveFile,
                                contentDescription = null,
                                tint = if (entry.isDir) RgPalette.AccentAmber else RgPalette.TextCode,
                                modifier = Modifier.size(15.dp)
                            )
                            Text(
                                text = entry.name,
                                color = RgPalette.TextPrimary,
                                fontSize = 12.5.sp,
                                fontFamily = RgMonoFont
                            )
                        }
                    }
                }
            }
        }

        // Draft Stash restore chip when user edited queue or undid mid-draft
        if (!draftStash.isNullOrBlank()) {
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(8.dp))
                    .background(RgPalette.BgPill)
                    .clickable(onClick = onRestoreStash)
                    .padding(horizontal = 10.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(Icons.Rounded.Restore, contentDescription = null, tint = RgPalette.AccentBlue, modifier = Modifier.size(14.dp))
                Text(
                    text = "Restore stashed draft (${draftStash.take(28)}...)",
                    color = RgPalette.AccentBlue,
                    fontSize = 11.5.sp
                )
            }
        }

        // Attached photos preview strip
        if (attachments.isNotEmpty()) {
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                attachments.forEach { att ->
                    Row(
                        modifier = Modifier
                            .clip(RoundedCornerShape(8.dp))
                            .background(RgPalette.BgPill)
                            .border(1.dp, RgPalette.BorderCard, RoundedCornerShape(8.dp))
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Icon(
                            Icons.Rounded.PhotoLibrary,
                            contentDescription = null,
                            tint = RgPalette.AccentBlue,
                            modifier = Modifier.size(14.dp)
                        )
                        Text(att.name, color = RgPalette.TextSecondary, fontSize = 11.sp)
                        Icon(
                            Icons.Rounded.Close,
                            contentDescription = "Remove",
                            tint = RgPalette.TextMuted,
                            modifier = Modifier
                                .size(14.dp)
                                .clickable { onRemoveAttachment(att.id) }
                        )
                    }
                }
            }
        }

        // Composer Surface
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(RgPalette.BgElevated)
                .border(1.dp, RgPalette.BorderComposer, RoundedCornerShape(16.dp))
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                SelectorPill(
                    label = activeModelLabel,
                    accent = RgPalette.TextPrimary,
                    onClick = { showModelSheet = true }
                )
                val modeTint = when (selectedMode) {
                    ExecutionMode.TURBO -> RgPalette.AccentGreen
                    ExecutionMode.AUTO -> RgPalette.AccentBlue
                    ExecutionMode.PLAN -> RgPalette.AccentAmber
                    else -> RgPalette.TextSecondary
                }
                SelectorPill(
                    label = selectedMode.label,
                    accent = modeTint,
                    onClick = { showModeSheet = true }
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.Bottom,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Box {
                    IconButton(
                        onClick = { showPlusMenu = true },
                        modifier = Modifier.size(34.dp)
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Add,
                            contentDescription = "Add context",
                            tint = RgPalette.TextSecondary,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                    DropdownMenu(
                        expanded = showPlusMenu,
                        onDismissRequest = { showPlusMenu = false },
                        containerColor = RgPalette.BgElevated
                    ) {
                        DropdownMenuItem(
                            text = { Text("Attach Image", color = RgPalette.TextPrimary) },
                            leadingIcon = { Icon(Icons.Rounded.PhotoLibrary, null, tint = RgPalette.AccentBlue) },
                            onClick = {
                                showPlusMenu = false
                                onPickPhoto()
                            }
                        )
                        DropdownMenuItem(
                            text = { Text("@ Mention File", color = RgPalette.TextPrimary) },
                            leadingIcon = { Icon(Icons.AutoMirrored.Rounded.InsertDriveFile, null, tint = RgPalette.TextCode) },
                            onClick = {
                                showPlusMenu = false
                                onLoadMentions()
                                val t = inputValue.text
                                val pos = inputValue.selection.end.coerceIn(0, t.length)
                                val next = t.substring(0, pos) + "@" + t.substring(pos)
                                onInputChange(TextFieldValue(next, TextRange(pos + 1)))
                            }
                        )
                        DropdownMenuItem(
                            text = { Text("/ Skills & Commands", color = RgPalette.TextPrimary) },
                            leadingIcon = { Icon(Icons.Rounded.Terminal, null, tint = RgPalette.AccentAmber) },
                            onClick = {
                                showPlusMenu = false
                                val t = inputValue.text
                                val pos = inputValue.selection.end.coerceIn(0, t.length)
                                val prefixSpace = if (pos > 0 && !t[pos - 1].isWhitespace()) " " else ""
                                val next = t.substring(0, pos) + prefixSpace + "/" + t.substring(pos)
                                onInputChange(TextFieldValue(next, TextRange(pos + prefixSpace.length + 1)))
                            }
                        )
                    }
                }

                Box(
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 38.dp, max = 140.dp)
                        .padding(vertical = 6.dp),
                    contentAlignment = Alignment.CenterStart
                ) {
                    if (inputValue.text.isEmpty()) {
                        Text(
                            text = if (isOnline) "Ask RustGravity anything... (@file, /skill)" else "Waiting for Termux bridge...",
                            color = RgPalette.TextMuted,
                            fontSize = 14.sp
                        )
                    }
                    BasicTextField(
                        value = inputValue,
                        onValueChange = { next ->
                            if (next.text.contains('@') && !inputValue.text.contains('@')) {
                                onLoadMentions()
                            }
                            onInputChange(next)
                        },
                        textStyle = TextStyle(
                            color = RgPalette.TextPrimary,
                            fontSize = 14.sp,
                            lineHeight = 20.sp,
                            fontFamily = RgSansFont
                        ),
                        visualTransformation = highlightSlashVisualTransformation(
                            knownCommandNames = knownCommandNames,
                            accentBlue = RgPalette.AccentBlue,
                            pillBg = RgPalette.AccentBlueSubtle
                        ),
                        cursorBrush = SolidColor(RgPalette.AccentBlue),
                        maxLines = 6,
                        keyboardOptions = KeyboardOptions(
                            imeAction = if (sendOnEnter) ImeAction.Send else ImeAction.Default
                        ),
                        keyboardActions = KeyboardActions(
                            onSend = {
                                if (sendOnEnter && isOnline) onSend()
                            }
                        ),
                        modifier = Modifier.fillMaxWidth()
                    )
                }

                val hasPayload = inputValue.text.isNotBlank() || attachments.isNotEmpty()
                if (isRunning) {
                    IconButton(
                        onClick = onCancel,
                        modifier = Modifier
                            .size(34.dp)
                            .clip(CircleShape)
                            .background(Color(0x33EF4444))
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Stop,
                            contentDescription = "Stop turn",
                            tint = RgPalette.AccentRed,
                            modifier = Modifier.size(18.dp)
                        )
                    }
                }
                if (!isRunning || hasPayload) {
                    val canSend = isOnline && hasPayload
                    IconButton(
                        onClick = onSend,
                        enabled = canSend,
                        modifier = Modifier
                            .size(34.dp)
                            .clip(CircleShape)
                            .background(if (canSend) RgPalette.AccentBlue else RgPalette.BgPill)
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.ArrowUpward,
                            contentDescription = if (isRunning) "Queue prompt" else "Send prompt",
                            tint = if (canSend) Color.White else RgPalette.TextMuted,
                            modifier = Modifier.size(18.dp)
                        )
                    }
                }
            }
        }
    }

    if (showModelSheet) {
        ModalBottomSheet(
            onDismissRequest = { showModelSheet = false },
            containerColor = RgPalette.BgElevated,
            contentColor = RgPalette.TextPrimary
        ) {
            var draftFamily by remember(selectedModelId, modelFamilies) {
                mutableStateOf(
                    modelFamilies.firstOrNull { f ->
                        f.variants.any { it.id == selectedModelId } ||
                            selectedModelId == f.familyId ||
                            selectedModelId.startsWith("${f.familyId}-")
                    }?.familyId ?: modelFamilies.firstOrNull()?.familyId ?: selectedModelId
                )
            }
            var draftEffort by remember(selectedEffort) { mutableStateOf(selectedEffort) }
            val currentFam = modelFamilies.firstOrNull { it.familyId == draftFamily }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Text("Select Model & Effort", fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                val efforts = currentFam?.supportedEfforts.orEmpty()
                if (efforts.isNotEmpty()) {
                    Text("Thinking Effort", color = RgPalette.TextMuted, fontSize = 12.sp)
                    Row(
                        modifier = Modifier.horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        efforts.forEach { eff ->
                            val active = eff.value == draftEffort
                            FilterChip(
                                selected = active,
                                onClick = {
                                    draftEffort = eff.value
                                    onSelectModelAndEffort(draftFamily, eff.value)
                                },
                                label = { Text(eff.name) },
                                colors = FilterChipDefaults.filterChipColors(
                                    selectedContainerColor = RgPalette.AccentBlueSubtle,
                                    selectedLabelColor = RgPalette.AccentBlue
                                )
                            )
                        }
                    }
                } else {
                    Text("This model uses its fixed Orchestrator reasoning profile.", color = RgPalette.TextMuted, fontSize = 12.sp)
                }
                Text("Model Family", color = RgPalette.TextMuted, fontSize = 12.sp)
                LazyColumn(
                    modifier = Modifier.heightIn(max = 300.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    items(modelFamilies, key = { it.familyId }) { fam ->
                        val active = fam.familyId == draftFamily
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(if (active) RgPalette.AccentBlueSubtle else RgPalette.BgPill)
                                .clickable {
                                    draftFamily = fam.familyId
                                    val safeEffort = if (fam.supportedEfforts.isEmpty()) {
                                        ""
                                    } else if (fam.supportedEfforts.any { it.value == draftEffort }) {
                                        draftEffort
                                    } else {
                                        fam.supportedEfforts.first().value
                                    }
                                    draftEffort = safeEffort
                                    onSelectModelAndEffort(fam.familyId, safeEffort)
                                    showModelSheet = false
                                }
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column {
                                Text(fam.familyName, color = RgPalette.TextPrimary, fontSize = 14.sp)
                                Text(fam.familyId, color = RgPalette.TextMuted, fontSize = 11.sp, fontFamily = RgMonoFont)
                            }
                            if (active) {
                                Icon(Icons.Rounded.Check, contentDescription = null, tint = RgPalette.AccentBlue)
                            }
                        }
                    }
                }
            }
        }
    }

    if (showModeSheet) {
        ModalBottomSheet(
            onDismissRequest = { showModeSheet = false },
            containerColor = RgPalette.BgElevated,
            contentColor = RgPalette.TextPrimary
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Text("Execution Mode (This Session)", fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                ExecutionMode.entries.forEach { mode ->
                    val active = mode == selectedMode
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (active) RgPalette.AccentBlueSubtle else RgPalette.BgPill)
                            .clickable {
                                onSelectMode(mode)
                                showModeSheet = false
                            }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(mode.label, color = RgPalette.TextPrimary, fontWeight = FontWeight.Medium)
                            Text(mode.description, color = RgPalette.TextMuted, fontSize = 12.sp)
                        }
                        if (active) {
                            Icon(Icons.Rounded.Check, contentDescription = null, tint = RgPalette.AccentBlue)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SelectorPill(label: String, accent: Color, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(999.dp))
            .background(RgPalette.BgPill)
            .border(1.dp, RgPalette.BorderCard, RoundedCornerShape(999.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        Text(
            text = label,
            color = accent,
            fontSize = 11.5.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        Icon(
            imageVector = Icons.Rounded.KeyboardArrowDown,
            contentDescription = null,
            tint = RgPalette.TextMuted,
            modifier = Modifier.size(14.dp)
        )
    }
}

@Composable
private fun AutocompleteCard(content: @Composable () -> Unit) {
    Surface(
        color = RgPalette.BgElevated,
        shape = RoundedCornerShape(12.dp),
        border = androidx.compose.foundation.BorderStroke(1.dp, RgPalette.BorderCard),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column { content() }
    }
}
