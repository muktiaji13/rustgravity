package com.mukutist.termuxagy.ui.state

import com.mukutist.termuxagy.model.SkillDto
import com.mukutist.termuxagy.model.SlashCommandDto
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class SlashTokensTest {

    @Test
    fun `extracts triggers mid-prompt without clobbering urls and replaces safely`() {
        val urlText = "check https://github.com/user/repo please"
        assertNull(extractActiveTrigger(urlText, urlText.length))

        val midPrompt = "tolong pakai /brain"
        val trig = extractActiveTrigger(midPrompt, midPrompt.length)
        assertNotNull(trig)
        assertEquals(TriggerKind.SLASH, trig!!.kind)
        assertEquals("brain", trig.query)
        assertEquals(13, trig.startIndex)

        val (replaced, cursor) = applyTriggerReplacement(midPrompt, trig, "/brainstorming")
        assertEquals("tolong pakai /brainstorming ", replaced)
        assertEquals(replaced.length, cursor)
    }

    @Test
    fun `ranks skill suggestions and serializes slashCommand markdown links cleanly`() {
        val skills = listOf(
            SkillDto(name = "modv2", description = "MLBB Modding Pipeline", scope = "User"),
            SkillDto(name = "brainstorming", description = "Creative plan", scope = "Built-in")
        )
        val cmds = listOf(
            SlashCommandDto(name = "compact", description = "Compact chat")
        )

        val ranked = buildSlashSuggestions("mod", cmds, skills)
        assertEquals(1, ranked.size)
        assertEquals("modv2", ranked[0].name)
        assertEquals(true, ranked[0].isSkill)

        val msg = "pakai /modv2 lalu /compact ya"
        val pills = segmentPromptForPills(msg, setOf("modv2", "brainstorming"))
        assertEquals(3, pills.size)
        assertEquals("modv2", pills[1].skillName)

        val copied = serializePromptWithSlashLinks(msg, setOf("modv2"))
        assertEquals("pakai [modv2](slashCommand;modv2) lalu /compact ya", copied)
    }
}
