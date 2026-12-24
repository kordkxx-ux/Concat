// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SteadyTest {
    private fun view(vararg clips: String) = ProjectView.from(JSONObject("""{"project": {"timelines": [{"clips": [${clips.joinToString()}]}]}}"""))
    private val shaky = """{"id": "a", "kind": "video", "mediaId": "m", "start": 0, "duration": 2"""

    @Test
    fun a_clip_says_how_it_is_steadied() {
        val asked = Steady(0.8, 1.35, tripod = true)
        val read = view("""$shaky, "stabilize": ${asked.json()}}""", """{"id": "b", "kind": "video", "stabilize": null}""")
        assertEquals(asked, read.clip("a")?.steady)
        assertNull(read.clip("b")?.steady)
    }

    @Test
    fun turned_off_it_is_none_in_the_command() {
        assertTrue(Commands.setClipStabilize("a", null).isNull("stabilize"))
        assertEquals(0.5, Commands.setClipStabilize("a", Steady()).getJSONObject("stabilize").getDouble("smoothness"), 0.0)
    }

    @Test
    fun only_what_changes_the_shake_is_looked_at_again() {
        val steady = """"stabilize": {"smoothness": 0.5, "maxZoom": 1.2}}"""
        val before = Steadies.asked(view("$shaky, $steady"))
        assertEquals(1, before.size)
        assertEquals(emptyList<Any>(), Steadies.asked(view("$shaky}")))
        assertEquals(before, Steadies.asked(view("$shaky, \"opacity\": 0.5, $steady")))
        assertNotEquals(before, Steadies.asked(view("$shaky, \"sourceStart\": 1, $steady")))
    }

    @Test
    fun a_clip_the_app_closed_on_waits_to_be_asked_for() {
        val clips = SteadyClip.list(
            JSONObject("""{"measuring": false, "clips": [
                {"clipId": "a", "measured": true, "skipped": false, "zoom": 1.2, "needed": 1.31, "shake": 0.02},
                {"clipId": "b", "measured": false, "skipped": false},
                {"clipId": "c", "measured": false, "skipped": true}]}"""),
        )
        assertEquals(setOf("b"), Steadies.wanted(clips, retry = false))
        assertEquals(setOf("b", "c"), Steadies.wanted(clips, retry = true))
        assertTrue(clips[0].eased)
        assertNull(clips[1].zoom)
        assertFalse(clips[1].eased)
    }

    @Test
    fun a_zoom_that_reads_the_same_is_enough() {
        assertFalse(SteadyClip("a", measured = true, zoom = 1.2, needed = 1.2004).eased)
    }
}
