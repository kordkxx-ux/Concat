// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import app.concat.editor.ui.icons.ConcatIcons
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MainMenuTest {
    private fun ids(page: MenuPage) = page.tools.map { it.id }

    @Test
    fun every_tool_is_on_one_page_and_every_section_has_some() {
        val pages = menuPages(emptyList(), emptySet(), emptyList())
        assertEquals(Section.entries.toList(), pages.map { it.section })
        val all = pages.flatMap(::ids)
        assertEquals(MAIN_TOOLS.size, all.size)
        assertEquals(all.size, all.toSet().size)
    }

    @Test
    fun the_last_used_come_first_and_tools_put_away_come_nowhere() {
        val pages = menuPages(emptyList(), setOf("text", "ai", "critic"), listOf("captions", "text", "gone", "beats"))
        assertNull(pages.first().section)
        assertEquals(listOf("captions", "beats"), ids(pages.first()))
        assertTrue(pages.none { "text" in ids(it) })
        // A section with nothing left is not a page.
        assertTrue(pages.none { it.section == Section.Ai })
    }

    @Test
    fun a_tool_moves_among_its_own_section_only() {
        val moved = movedTool(emptyList(), "captions", -1)
        val text = menuPages(moved, emptySet(), emptyList()).first { it.section == Section.Text }
        assertEquals(listOf("captions", "text"), ids(text).take(2))
        // The first of a section has nowhere further up.
        assertEquals(moved, movedTool(moved, "captions", -1))
        val kept = listOf("beats", "media")
        assertEquals(kept, movedTool(kept, "gone", 1))
    }

    @Test
    fun an_order_from_before_a_tool_was_there_still_shows_it() {
        val order = orderedTools(listOf("stickers", "gone", "stickers", "text")).map { it.id }
        assertEquals(listOf("stickers", "text"), order.take(2))
        assertEquals(MAIN_TOOLS.size, order.size)
    }

    @Test
    fun what_is_used_again_is_not_there_twice() {
        var recent = emptyList<String>()
        for (id in listOf("a", "b", "c", "d", "e", "f", "g", "c")) recent = usedTool(recent, id)
        assertEquals(listOf("c", "g", "f", "e", "d", "b"), recent)
    }

    @Test
    fun jobs_are_as_far_as_those_that_know() {
        fun job(done: Float?) = LongJob("a", ConcatIcons.Export, "", done, null)
        assertNull(together(emptyList()))
        assertNull(together(listOf(job(null))))
        assertEquals(0.5f, together(listOf(job(0.25f), job(null), job(0.75f)))!!, 1e-6f)
        assertEquals(1f, together(listOf(job(1.5f)))!!, 1e-6f)
    }
}
