package com.mukutist.termuxagy.ui.state

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import com.mukutist.termuxagy.model.SkillDto
import com.mukutist.termuxagy.model.SlashCommandDto

enum class TriggerKind {
    SLASH,
    MENTION
}

data class ActiveTrigger(
    val kind: TriggerKind,
    val startIndex: Int,
    val endIndex: Int,
    val query: String
)

data class SlashEntry(
    val name: String,
    val description: String,
    val isSkill: Boolean,
    val scope: String? = null
)

data class PromptSegment(
    val text: String,
    val skillName: String? = null
)

private val SLASH_TOKEN_REGEX = Regex("""(?<=^|\s)/([a-zA-Z0-9._-]+)""")

/**
 * Extract active `/` or `@` autocomplete trigger at or right before [cursorPos] anywhere in prompt.
 */
fun extractActiveTrigger(text: String, cursorPos: Int = text.length): ActiveTrigger? {
    val safeCursor = cursorPos.coerceIn(0, text.length)
    var i = safeCursor - 1
    while (i >= 0) {
        val ch = text[i]
        if (ch.isWhitespace()) {
            return null
        }
        if (ch == '/' || ch == '@') {
            val prevIsBoundary = i == 0 || text[i - 1].isWhitespace()
            if (!prevIsBoundary) return null
            val kind = if (ch == '/') TriggerKind.SLASH else TriggerKind.MENTION
            return ActiveTrigger(
                kind = kind,
                startIndex = i,
                endIndex = safeCursor,
                query = text.substring(i + 1, safeCursor)
            )
        }
        i--
    }
    return null
}

/**
 * Replace an active trigger token safely inside [text] without clobbering surrounding prompts.
 */
fun applyTriggerReplacement(
    text: String,
    trigger: ActiveTrigger,
    tokenWithPrefix: String
): Pair<String, Int> {
    val before = text.substring(0, trigger.startIndex)
    val after = text.substring(trigger.endIndex)
    val needsTrailingSpace = after.isEmpty() || !after[0].isWhitespace()
    val inserted = if (needsTrailingSpace) "$tokenWithPrefix " else tokenWithPrefix
    val nextText = "$before$inserted$after"
    val nextCursor = (before.length + inserted.length).coerceIn(0, nextText.length)
    return nextText to nextCursor
}

/**
 * Merge ACP commands + installed Skills into a deduplicated, prefix-ranked list for composer autocomplete.
 */
fun buildSlashSuggestions(
    query: String,
    acpCommands: List<SlashCommandDto>,
    skills: List<SkillDto>
): List<SlashEntry> {
    val byKey = LinkedHashMap<String, SlashEntry>()
    for (s in skills) {
        val k = s.name.lowercase()
        byKey[k] = SlashEntry(
            name = s.name,
            description = s.description.ifBlank { "Skill (${s.scope})" },
            isSkill = true,
            scope = s.scope
        )
    }
    for (cmd in acpCommands) {
        val k = cmd.name.trimStart('/').lowercase()
        if (!byKey.containsKey(k)) {
            byKey[k] = SlashEntry(
                name = cmd.name.trimStart('/'),
                description = cmd.description,
                isSkill = false,
                scope = null
            )
        } else if (cmd.description.isNotBlank() && byKey[k]?.description.isNullOrBlank()) {
            val prev = byKey[k]!!
            byKey[k] = prev.copy(description = cmd.description)
        }
    }

    val q = query.trim().lowercase()
    val all = byKey.values.toList()
    if (q.isEmpty()) {
        return all.sortedWith(
            compareByDescending<SlashEntry> { it.isSkill }
                .thenBy { it.name.lowercase() }
        )
    }
    return all
        .filter {
            it.name.contains(q, ignoreCase = true) ||
                it.description.contains(q, ignoreCase = true)
        }
        .sortedWith(
            compareByDescending<SlashEntry> { it.name.equals(q, ignoreCase = true) }
                .thenByDescending { it.name.startsWith(q, ignoreCase = true) }
                .thenByDescending { it.isSkill }
                .thenBy { it.name.lowercase() }
        )
}

/**
 * Split user message into plain text spans and clickable `/skill` tokens for pill rendering.
 */
fun segmentPromptForPills(
    text: String,
    knownSkillNames: Set<String>
): List<PromptSegment> {
    if (text.isEmpty()) return emptyList()
    val out = mutableListOf<PromptSegment>()
    var cursor = 0
    for (m in SLASH_TOKEN_REGEX.findAll(text)) {
        val name = m.groupValues[1]
        if (knownSkillNames.any { it.equals(name, ignoreCase = true) }) {
            if (m.range.first > cursor) {
                out.add(PromptSegment(text = text.substring(cursor, m.range.first)))
            }
            out.add(PromptSegment(text = m.value, skillName = name))
            cursor = m.range.last + 1
        }
    }
    if (cursor < text.length) {
        out.add(PromptSegment(text = text.substring(cursor)))
    }
    return out
}

/**
 * Serialize `/skill` tokens in clipboard format matching Antigravity Desktop:
 * `[modv2](slashCommand;modv2)`.
 */
fun serializePromptWithSlashLinks(
    text: String,
    knownSkillNames: Set<String>
): String {
    if (text.isEmpty() || knownSkillNames.isEmpty()) return text
    return SLASH_TOKEN_REGEX.replace(text) { m ->
        val token = m.groupValues[1]
        val canonical = knownSkillNames.firstOrNull { it.equals(token, ignoreCase = true) }
        if (canonical != null) {
            "[$canonical](slashCommand;$canonical)"
        } else {
            m.value
        }
    }
}

/**
 * Live blue highlighting inside composer `BasicTextField` without shifting cursor offsets.
 */
fun highlightSlashVisualTransformation(
    knownCommandNames: Set<String>,
    accentBlue: Color,
    pillBg: Color
): VisualTransformation = VisualTransformation { annotated ->
    val raw = annotated.text
    val styled = buildAnnotatedString {
        append(raw)
        for (m in SLASH_TOKEN_REGEX.findAll(raw)) {
            val token = m.groupValues[1]
            val recognized = knownCommandNames.isEmpty() ||
                knownCommandNames.any { it.equals(token, ignoreCase = true) }
            if (recognized) {
                addStyle(
                    SpanStyle(
                        color = accentBlue,
                        background = pillBg,
                        fontWeight = FontWeight.Medium
                    ),
                    start = m.range.first,
                    end = m.range.last + 1
                )
            }
        }
    }
    TransformedText(styled, OffsetMapping.Identity)
}
