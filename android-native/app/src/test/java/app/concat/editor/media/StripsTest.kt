// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.media

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class StripsTest {
    private fun strip(from: Double, to: Double, count: Int = 10, file: String = "a") = StripKey(file, from, to, count, 100)

    @Test
    fun aClipJustCutKeepsThePicturesItHad() {
        val whole = strip(0.0, 10.0)
        val half = strip(5.0, 10.0, 4)
        assertEquals(whole, standIn(half, listOf(whole)))
        // Its first picture is from the middle of the strip, not from the start.
        assertEquals(5, whole.pictureAt(5.0))
        assertEquals(9, whole.pictureAt(10.0))
        assertEquals(0, whole.pictureAt(-1.0))
    }

    @Test
    fun theStripThatShowsMostStandsInAndTheFinerOfTwo() {
        val wanted = strip(4.0, 8.0)
        val part = strip(0.0, 5.0, 40)
        val rough = strip(0.0, 10.0, 4)
        val fine = strip(0.0, 10.0, 24)
        assertEquals(fine, standIn(wanted, listOf(part, rough, fine)))
        assertEquals(part, standIn(wanted, listOf(part)))
        assertNull(standIn(wanted, listOf(strip(9.0, 12.0), strip(0.0, 10.0, file = "b"))))
    }

    @Test
    fun aStillHasOneMomentAndShowsIt() {
        val still = strip(0.0, 0.0, 1)
        assertEquals(still, standIn(strip(0.0, 0.0, 6), listOf(still)))
        assertEquals(0, strip(0.0, 0.0, 6).pictureAt(0.0))
    }

    @Test
    fun whatWasAskedForLastIsReadFirst() {
        val queue = Newest<String>(3)
        listOf("a", "b", "c", "a", "d").forEach(queue::ask)
        assertEquals(listOf("d", "a", "c", null), List(4) { queue.next() })
    }

    @Test
    fun aRefusedFileIsTriedAgainLaterAndNotForEver() {
        var now = 0L
        val refusals = Refusals { now }
        assertFalse(refusals.holds("a"))
        refusals.add("a")
        assertTrue(refusals.holds("a"))
        now += 4_000
        assertFalse(refusals.holds("a"))
        repeat(3) { refusals.add("a") }
        now += 10_000_000
        assertTrue(refusals.holds("a"))
        refusals.forget("a")
        assertFalse(refusals.holds("a"))
    }
}
