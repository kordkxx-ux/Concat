// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReframeTest {
    private fun clip(id: String, start: Double, kind: ClipKind = ClipKind.Video, scale: Double = 1.0, rotation: Double = 0.0, tracks: Map<String, List<ClipKey>> = emptyMap()) = Clip(
        id = id, trackId = "t", mediaId = "m", name = "", kind = kind, start = start, duration = 2.0,
        sourceStart = 0.0, volume = 1.0, speed = 1.0, text = null, scale = scale, rotation = rotation, tracks = tracks,
    )

    private val view = ProjectView(
        name = "", width = 1920, height = 1080, rateNum = 30, rateDen = 1, canUndo = false, canRedo = false, media = emptyList(), tracks = emptyList(),
        clips = listOf(clip("a", 0.0), clip("b", 2.0, scale = 3.16), clip("small", 2.0, scale = 0.4), clip("photo", 4.0, ClipKind.Image), clip("song", 0.0, ClipKind.Audio)),
        createdId = null,
    )

    private fun ids(selected: String?, position: Double, everywhere: Boolean) = Reframe.clips(view, selected, position, everywhere).map { it.id }

    @Test
    fun every_video_but_the_small_ones_laid_over() {
        assertEquals(listOf("a", "b"), ids(null, 0.0, everywhere = true))
        assertEquals(listOf("a", "b"), ids("small", 0.0, everywhere = true))
    }

    @Test
    fun the_chosen_one_or_the_one_at_the_playhead() {
        assertEquals(listOf("small"), ids("small", 0.0, everywhere = false))
        assertEquals(listOf("a"), ids(null, 1.0, everywhere = false))
        assertEquals(emptyList<String>(), ids("photo", 0.0, everywhere = false))
        assertEquals(emptyList<String>(), ids(null, 5.0, everywhere = false))
    }

    @Test
    fun a_turn_or_its_keys_leave_a_clip_out() {
        assertFalse(Reframe.turned(clip("a", 0.0)))
        assertTrue(Reframe.turned(clip("a", 0.0, rotation = 5.0)))
        assertTrue(Reframe.turned(clip("a", 0.0, tracks = mapOf("rotation" to listOf(ClipKey(0.0, 0.0))))))
    }

    @Test
    fun the_bar_goes_one_way_over_all_the_clips() {
        val bar = (0 until 3).flatMap { index -> listOf(0f, 0.5f, 1f).map { Reframe.along(index, 3, it) } }
        assertEquals(bar.sorted(), bar)
        assertEquals(0f, bar.first(), 0f)
        assertEquals(1f, bar.last(), 1e-6f)
    }

    @Test
    fun the_frame_and_every_clip_are_one_action() {
        val action = Reframe.action(listOf("a", "b"), 1080, 1920)
        assertEquals("reframe", action.getString("do"))
        assertEquals(2, action.getJSONArray("clips").length())
        assertEquals(1080, action.getInt("width"))
        assertEquals(1920, action.getInt("height"))
    }
}
