// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import kotlin.math.cos
import kotlin.math.sin
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The box on the preview is worked out here and the picture under it by the engine: these are the engine's own rules. */
class KeysTest {
    private fun clip(tracks: Map<String, List<ClipKey>> = emptyMap()) = Clip(
        id = "1", trackId = "t", mediaId = "m", name = "", kind = ClipKind.Video, start = 2.0, duration = 4.0,
        sourceStart = 0.0, volume = 1.0, speed = 1.0, text = null, scale = 1.5, tracks = tracks,
    )

    @Test
    fun a_clip_without_keys_is_where_it_was_put() {
        val placed = Placement.of(clip(), 3.0)
        assertEquals(1.5, placed.scale, 0.0)
        assertEquals(0.0, placed.offsetX, 0.0)
    }

    @Test
    fun keys_win_over_the_number_under_them() {
        val keyed = clip(mapOf("scale" to listOf(ClipKey(0.25, 1.0), ClipKey(0.75, 3.0))))
        assertEquals(1.0, Placement.of(keyed, 0.0).scale, 0.0)
        assertEquals(1.0, Placement.of(keyed, 3.0).scale, 1e-9)
        assertEquals(2.0, Placement.of(keyed, 4.0).scale, 1e-9)
        assertEquals(3.0, Placement.of(keyed, 6.0).scale, 0.0)
    }

    @Test
    fun easing_is_the_curve_of_its_two_points() {
        assertEquals(0.5, KeyEase.BOTH.apply(0.5), 1e-6)
        assertTrue(KeyEase.IN.apply(0.5) < 0.4)
        assertTrue(KeyEase.OUT.apply(0.5) > 0.6)
        assertTrue(KeyEase.SNAP.apply(0.3) > 0.8)
        assertTrue((1..9).any { KeyEase.OVERSHOOT.apply(it / 10.0) > 1.0 })
        for (ease in listOf(KeyEase.LINEAR, KeyEase.IN, KeyEase.OUT, KeyEase.BOTH, KeyEase.SNAP, KeyEase.OVERSHOOT)) {
            assertEquals(0.0, ease.apply(0.0), 1e-6)
            assertEquals(1.0, ease.apply(1.0), 1e-6)
        }
    }

    @Test
    fun moving_the_anchor_leaves_the_picture_where_it_is() {
        val from = Placement(1.7, 0.1, -0.2, 40.0, 1.3, 0.8, 0.2, 0.0)
        val to = from.anchoredAt(-0.5, 0.5, 1080.0, 607.5, 1080.0, 1920.0)
        fun centre(p: Placement) = p.pivotShift(1080.0, 607.5).let { Pair(p.offsetX * 1080 + it.first, p.offsetY * 1920 + it.second) }
        assertEquals(centre(from).first, centre(to).first, 1e-6)
        assertEquals(centre(from).second, centre(to).second, 1e-6)
        assertEquals(-0.5, to.anchorX, 0.0)
    }

    @Test
    fun the_anchor_stays_put_as_the_picture_turns() {
        val placed = Placement(2.0, 0.0, 0.0, 90.0, anchorX = 0.5, anchorY = -0.5)
        val (dx, dy) = placed.pivotShift(100.0, 60.0)
        val x = 0.5 * 100 * 2.0
        val y = -0.5 * 60 * 2.0
        val turn = Math.toRadians(90.0)
        assertEquals(50.0, dx + x * cos(turn) - y * sin(turn), 1e-9)
        assertEquals(-30.0, dy + x * sin(turn) + y * cos(turn), 1e-9)
    }

    @Test
    fun a_gesture_writes_only_what_it_changed() {
        val from = Placement(1.0, 0.0, 0.0, 0.0)
        assertEquals(mapOf(Placed.X to 0.2), from.changesTo(from.copy(offsetX = 0.2)))
        assertTrue(from.changesTo(from).isEmpty())
    }
}
