// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import app.concat.editor.api.Piece
import app.concat.editor.api.PieceKind
import app.concat.editor.api.Script
import app.concat.editor.api.ScriptLine
import app.concat.editor.api.Total
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SpokenTest {
    /** "_" is a pause; every reading gives its pieces ids of its own. */
    private fun script(reading: String, said: String): Script {
        val pieces = said.split(' ').filter { it.isNotEmpty() }.mapIndexed { index, word ->
            Piece("$reading$index", if (word == "_") PieceKind.Pause else PieceKind.Word, if (word == "_") "" else word, index.toDouble(), index + 1.0, null)
        }
        return Script(listOf(ScriptLine(0.0, pieces)), Total(1, 1.0), emptyList(), emptyMap(), soundKnown = true, unheard = 0.0, exact = true)
    }

    @Test
    fun wordsAreToldOnlyWithLeave() {
        val script = script("a", "one two _ three")
        assertTrue("0:one 1:two 2:(pause 1.0s) 3:three" in Spoken.told(script, words = true))
        val quiet = Spoken.told(script, words = false)
        assertFalse("one" in quiet || "three" in quiet)
        assertTrue("\"count\":1" in quiet)
    }

    @Test
    fun rangesOfNoTextAreLeftOut() {
        val script = script("a", "one two _ three")
        assertEquals(listOf(1..2, 3..3), Spoken.ranges(JSONArray("[[1,2],[3],[2,9],[-1,2],[2,1],7]"), script))
        assertEquals(emptyList<IntRange>(), Spoken.ranges(null, script))
    }

    @Test
    fun theSameWordsAreFoundInAnotherReading() {
        val then = script("a", "go now go _ stop")
        // The second "go", in a reading whose pauses came out otherwise.
        assertEquals(setOf("b3"), Spoken.again(then, script("b", "go _ now go _ stop"), listOf(2..2)))
        assertNull(Spoken.again(then, script("c", "now go _ stop"), listOf(2..2)))
        assertNull(Spoken.again(then, script("d", "go now go _"), listOf(4..4)))
    }
}
