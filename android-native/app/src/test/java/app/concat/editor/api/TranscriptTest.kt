// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TranscriptTest {
    private fun word(id: String, start: Double, end: Double, filler: String? = null) = Piece(id, PieceKind.Word, id, start, end, filler)
    private fun pause(id: String, start: Double, end: Double) = Piece(id, PieceKind.Pause, "", start, end, null)

    private fun script(lines: List<List<Piece>>, spans: List<Pair<Double, Double>> = emptyList()) = Script(
        lines = lines.map { ScriptLine(it.first().start, it) }, pauses = Total(spans.size, spans.sumOf { it.second - it.first }), pauseSpans = spans,
        fillers = emptyMap(), soundKnown = true, unheard = 0.0, exact = false,
    )

    private val talk = script(
        listOf(
            listOf(word("so", 0.0, 0.4), word("um", 0.5, 1.0, "hesitation"), pause("p1", 1.0, 2.0), word("we", 2.0, 2.4)),
            listOf(word("go", 3.0, 3.5), word("home", 3.6, 4.0), pause("p2", 4.0, 6.0)),
        ),
        listOf(1.0 to 2.0, 4.0 to 6.0),
    )

    @Test
    fun a_phrase_is_all_between_two_taps_either_way_and_across_lines() {
        val wanted = setOf("p1", "we", "go")
        assertEquals(wanted, talk.between("p1", "go"))
        assertEquals(wanted, talk.between("go", "p1"))
        assertEquals(emptySet<String>(), talk.between("go", "gone"))
    }

    @Test
    fun the_word_said_at_a_moment() {
        assertEquals("so", talk.at(0.0)?.id)
        assertEquals("we", talk.at(2.2)?.id)
        assertNull(talk.at(0.45))
        assertNull(talk.at(9.0))
        assertNull(script(emptyList()).at(1.0))
    }

    @Test
    fun neighbours_go_in_one_stretch_whatever_picked_them() {
        assertEquals(listOf(0.5 to 2.0, 4.0 to 6.0), talk.spans(ScriptCut(pauses = true, fillers = setOf("hesitation"))))
        assertEquals(listOf(3.0 to 6.0), talk.spans(ScriptCut(ids = setOf("go", "home", "p2"))))
        assertEquals(emptyList<Pair<Double, Double>>(), talk.spans(ScriptCut()))
    }

    @Test
    fun pauses_go_though_no_word_is_known() {
        val quiet = script(emptyList(), listOf(1.0 to 2.0))
        assertEquals(listOf(1.0 to 2.0), quiet.spans(ScriptCut(pauses = true)))
        assertEquals(emptyList<Pair<Double, Double>>(), quiet.spans(ScriptCut(fillers = setOf("repeat"))))
    }

    @Test
    fun a_join_is_where_its_stretch_was_less_what_went_before_it() {
        val cut = ScriptCut(pauses = true)
        assertEquals(listOf(1.0, 3.0), talk.joins(cut, 3.0))
        // The engine took a little less than the text said.
        assertEquals(listOf(1.0, 3.1), talk.joins(cut, 2.7))
    }

    @Test
    fun what_a_cut_takes() {
        val cut = ScriptCut(ids = setOf("go"), fillers = setOf("hesitation"))
        assertEquals(listOf("um", "go"), talk.pieces.filter(cut::takes).map { it.id })
        assertFalse(cut.empty)
        assertTrue(ScriptCut().empty)
    }

    @Test
    fun the_engines_reply_is_read_and_its_edits_are_written() {
        val read = Script.from(
            JSONObject(
                """{"lines":[{"start":0.0,"pieces":[
                {"id":"s-1-0-0","kind":"sound","text":"","start":0.0,"end":0.3,"filler":"hesitation"},
                {"id":"p-1-2","kind":"pause","text":"","start":0.3,"end":1.5},
                {"id":"w-1-0-9","kind":"word","text":"лес","start":1.5,"end":2.0}]}],
                "pauses":{"count":1,"seconds":1.2},"pauseSpans":[[0.3,1.5]],
                "fillers":{"hesitation":{"count":1,"seconds":0.3},"repeat":{"count":0,"seconds":0.0},"phrase":{"count":0,"seconds":0.0}},
                "soundKnown":true,"unheard":0.0,"exact":false}""",
            ),
        )
        assertEquals(listOf(PieceKind.Sound, PieceKind.Pause, PieceKind.Word), read.pieces.map { it.kind })
        assertEquals(listOf("hesitation", null, null), read.pieces.map { it.filler })
        assertEquals(listOf(0.3 to 1.5), read.pauseSpans)
        assertEquals(1, read.fillers["hesitation"]?.count)
        assertTrue(read.hasWords)

        val caption = Caption("7", "3", 0.0, 1.0, "в лес", listOf(CaptionWord("в", false), CaptionWord("лес", false)), null)
        // Marked with no colour to wear, a word is given one in the same step.
        val marked = CaptionEdits.mark(caption, 1, true, "#ffe14d")
        assertEquals(listOf("setKeyword", "setKeywordColor"), marked.map { it.getString("op") })
        assertEquals("3", marked[1].getString("laneId"))
        assertEquals(1, CaptionEdits.mark(caption.copy(keywordColor = "#ff0000"), 1, true, "#ffe14d").size)
        assertEquals(1, CaptionEdits.mark(caption, 1, false, "#ffe14d").size)
    }
}
