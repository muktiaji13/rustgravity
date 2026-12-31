package com.mukutist.termuxagy.ui.components

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkdownRendererTest {

    @Test
    fun `parses headings bullets paragraphs and fenced code blocks`() {
        val sample = """
            ## Summary
            Here is a quick status line.
            - First bullet
            - Second bullet
            ```bash
            echo "hello"
            ```
        """.trimIndent()

        val blocks = parseMarkdownBlocks(sample)
        assertEquals(5, blocks.size)
        assertTrue(blocks[0] is MarkdownBlock.Heading)
        assertEquals(2, (blocks[0] as MarkdownBlock.Heading).level)
        assertTrue(blocks[1] is MarkdownBlock.Paragraph)
        assertTrue(blocks[2] is MarkdownBlock.Bullet)
        assertTrue(blocks[3] is MarkdownBlock.Bullet)
        val code = blocks[4] as MarkdownBlock.CodeBlock
        assertEquals("bash", code.language)
        assertEquals("echo \"hello\"", code.code)
    }
}
