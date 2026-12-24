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

    /** The same table as `the_curve_is_the_one_the_phone_draws` in the engine's animate.rs: what is drawn here is what is rendered there. */
    @Test
    fun the_curve_drawn_is_the_one_the_engine_plays() {
        val engine = listOf(
            Triple(KeyEase(0.0, 0.0, 1.0, 1.0), 0.5, 0.5),
            Triple(KeyEase(0.42, 0.0, 0.58, 1.0), 0.25, 0.12916193),
            Triple(KeyEase(0.42, 0.0, 0.58, 1.0), 0.8, 0.91834014),
            Triple(KeyEase(0.16, 1.0, 0.3, 1.0), 0.1, 0.49439062),
            Triple(KeyEase(0.16, 1.0, 0.3, 1.0), 0.5, 0.97177911),
            Triple(KeyEase(0.34, 1.56, 0.64, 1.0), 0.2, 0.70304000),
            Triple(KeyEase(0.34, 1.56, 0.64, 1.0), 0.6, 1.09657485),
            Triple(KeyEase(1.0, 0.0, 0.0, 1.0), 0.3, 0.04739528),
            Triple(KeyEase(1.0, 0.0, 0.0, 1.0), 0.9, 0.99623833),
            Triple(KeyEase(0.0, 1.6, 1.0, -0.6), 0.05, 0.45968174),
            Triple(KeyEase(0.0, 1.6, 1.0, -0.6), 0.5, 0.50000000),
            Triple(KeyEase(0.0, 1.6, 1.0, -0.6), 0.95, 0.54031826),
            Triple(KeyEase(0.0, -0.6, 0.0, 1.6), 0.01, -0.05390478),
            Triple(KeyEase(0.0, -0.6, 0.0, 1.6), 0.5, 1.06300746),
            Triple(KeyEase(1.0, 0.2, 1.0, 0.4), 0.5, 0.12729168),
            Triple(KeyEase(1.0, 0.2, 1.0, 0.4), 0.99, 0.66390082),
        )
        for ((ease, at, value) in engine) assertEquals("$ease at $at", value, ease.apply(at), 1e-5)
    }

    private val board = CurveBoard(336f, 200f, 18f)

    @Test
    fun a_finger_takes_the_nearer_point_and_only_a_near_one() {
        val ease = KeyEase.BOTH
        assertEquals(0, board.near(ease, board.x(0.42) + 20, board.y(0.0) - 10, 44f))
        assertEquals(1, board.near(ease, board.x(0.58) + 20, board.y(1.0) + 10, 44f))
        assertEquals(null, board.near(ease, board.x(0.0), board.y(1.0), 44f))
        // The straight line's points stand on the keyframes themselves.
        assertEquals(0, board.near(KeyEase.LINEAR, board.x(0.0), board.y(0.0), 44f))
        assertEquals(1, board.near(KeyEase.LINEAR, board.x(1.0), board.y(1.0), 44f))
    }

    @Test
    fun a_pulled_point_goes_as_far_as_the_finger() {
        val across = board.x(0.3) - board.x(0.0)
        val up = board.y(0.5) - board.y(0.0)
        assertEquals(KeyEase(0.72, 0.5, 0.58, 1.0), board.pulled(KeyEase.BOTH, 0, across, up))
        assertEquals(KeyEase(0.42, 0.0, 0.88, 1.5), board.pulled(KeyEase.BOTH, 1, across, up))
        assertEquals(KeyEase.BOTH, board.pulled(KeyEase.BOTH, 0, 0f, 0f))
    }

    @Test
    fun a_pulled_point_stays_where_the_engine_takes_it() {
        for (point in 0..1) for (x in listOf(-9999f, 9999f)) for (y in listOf(-9999f, 9999f)) {
            val ease = board.pulled(KeyEase.OVERSHOOT, point, x, y)
            assertTrue("$ease", ease.x(point) in 0.0..1.0 && ease.y(point) in CurveBoard.LEAST..CurveBoard.MOST)
            assertEquals("the other point stays", KeyEase.OVERSHOOT.y(1 - point), ease.y(1 - point), 0.0)
        }
        // The two values themselves are easy to come back to.
        assertEquals(1.0, board.pulled(KeyEase.BOTH, 1, 0f, 2f).y2, 0.0)
        // Every curve it can make starts at one keyframe and ends at the other.
        for (a in 0..4) for (b in 0..4) {
            val ease = KeyEase(a / 4.0, CurveBoard.MOST, b / 4.0, CurveBoard.LEAST)
            assertEquals(0.0, ease.apply(0.0), 1e-4)
            assertEquals(1.0, ease.apply(1.0), 1e-4)
        }
    }

    @Test
    fun a_curve_goes_to_every_number_keyed_there_as_one_edit() {
        val scale = "scale" to ClipKey(0.5, 2.0)
        val turn = "rotation" to ClipKey(0.75, 90.0)
        val both = Commands.setEase("1", listOf(scale, turn), KeyEase.SNAP)
        assertEquals("batch", both.getString("op"))
        val second = both.getJSONArray("commands").getJSONObject(1)
        assertEquals("rotation", second.getString("property"))
        assertEquals(90.0, second.getDouble("value"), 0.0)
        assertEquals(0.75, second.getDouble("at"), 0.0)
        assertEquals("[0.16,1,0.3,1]", second.getJSONArray("ease").toString().replace(".0", ""))
        assertEquals("setClipKey", Commands.setEase("1", listOf(scale), KeyEase.SNAP).getString("op"))
    }
}
