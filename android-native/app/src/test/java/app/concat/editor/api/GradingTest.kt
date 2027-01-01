// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GradingTest {
    private fun frame(at: (Int, Int) -> Triple<Int, Int, Int>) = Glance(
        IntArray(80 * 40) { i -> at(i % 80, i / 80).let { (r, g, b) -> (255 shl 24) or (r shl 16) or (g shl 8) or b } }, 80, 40,
    )

    /** Greys from [low] to [high] across, each channel times its own share. */
    private fun ramp(low: Int, high: Int, red: Double = 1.0, blue: Double = 1.0) = frame { x, _ ->
        val level = low + (high - low) * x / 79
        Triple((level * red).toInt().coerceAtMost(255), level, (level * blue).toInt().coerceAtMost(255))
    }

    @Test
    fun a_straight_curve_keeps_nothing_and_a_bent_one_comes_back_as_it_was_put() {
        val other = mapOf("exposure" to 1.0, "red.0.x" to 0.0, "red.0.y" to 0.1, "red.1.x" to 1.0, "red.1.y" to 1.0)
        assertEquals(other, Curves.put(other, "luma", Curves.points(other, "luma")))
        val bent = Curves.put(other, "luma", Curves.SOFT)
        assertEquals(Curves.SOFT, Curves.points(bent, "luma"))
        assertEquals(other, Curves.put(bent, "luma", Curves.points(emptyMap(), "luma")))
        assertTrue(Curves.bent(other, "red") && !Curves.bent(other, "luma"))
    }

    @Test
    fun a_point_is_put_on_the_line_and_stays_between_its_neighbours() {
        val straight = Curves.points(emptyMap(), "luma")
        val (three, at) = Curves.add(straight, 0.4)!!
        assertEquals(1, at)
        assertEquals(0.4, three[1].y, 1e-9)
        val pushed = Curves.move(three, 1, 2.0, -1.0)
        assertTrue(pushed[1].x < 1.0 && pushed[1].y == 0.0)
        assertEquals(straight, Curves.remove(pushed, 1))
        assertEquals(straight, Curves.remove(straight, 0))
        assertNull(Curves.add(three, 0.405))
        var many = straight
        for (i in 1..6) many = Curves.add(many, i / 7.0)!!.first
        assertNull(Curves.add(many, 0.5))
    }

    @Test
    fun a_climbing_curve_never_turns_back_and_goes_through_its_points() {
        for (shape in listOf(Curves.SOFT, Curves.STRONG, Curves.MATTE, Curves.BRIGHT)) {
            val line = Curves.line(shape)
            for (point in shape) assertEquals(point.y, line(point.x), 1e-9)
            for (i in 1..200) assertTrue(line(i / 200.0) >= line((i - 1) / 200.0) - 1e-9)
        }
    }

    @Test
    fun scopes_show_where_the_light_is() {
        val ramp = ramp(0, 255)
        val wave = Scopes.waveform(ramp, 80, 64)
        // Dark at the left is at the bottom, bright at the right at the top.
        assertTrue(wave.cells[63 * 80] > 0 && wave.cells[79] > 0)
        assertEquals(0f, wave.cells[0])
        val red = frame { _, _ -> Triple(200, 20, 20) }
        val vector = Scopes.vector(red, 72)
        val spot = vector.cells.indices.maxByOrNull { vector.cells[it] }!!
        assertTrue("red is up and a little left", spot / 72 < 20 && spot % 72 < 36)
        val bars = Scopes.histogram(red, 64)
        assertEquals(1f, bars[1][50])
        assertEquals(1f, bars[3][5])
        val parade = Scopes.parade(red, 96, 64)
        assertTrue(parade.cells[(63 - 50) * 96] > 0 && parade.cells[(63 - 5) * 96 + 40] > 0)
    }

    @Test
    fun a_dark_picture_is_lifted_and_a_good_one_left_nearly_alone() {
        val dark = AutoColour.of(ramp(5, 120))
        assertTrue("$dark", dark.getValue("exposure") > 0.4)
        assertTrue("$dark", dark.getValue("whites") > 0)
        val good = AutoColour.of(ramp(4, 250))
        assertTrue("$good", abs(good["exposure"] ?: 0.0) < 0.2 && abs(good["tint"] ?: 0.0) < 3)
        assertTrue(AutoColour.of(frame { _, _ -> Triple(0, 0, 0) }).isEmpty())
        assertTrue(AutoColour.of(frame { _, _ -> Triple(90, 90, 90) }).isEmpty())
    }

    @Test
    fun a_yellow_light_is_cooled_and_a_blue_one_warmed_in_the_engines_own_numbers() {
        val yellow = AutoColour.of(ramp(4, 240, red = 1.06, blue = 0.8))
        val blue = AutoColour.of(ramp(4, 240, red = 0.85, blue = 1.06))
        val k1 = yellow.getValue("temperature")
        val k2 = blue.getValue("temperature")
        val warm = doubleArrayOf(0.5, 0.45, 0.3)
        val before = warm[0] - warm[2]
        val after = Whites.balance(warm, k1, yellow["tint"] ?: 0.0).let { it[0] - it[2] }
        assertTrue("$k1 $k2 $before $after", after < before)
        assertTrue((k1 - 6500) * (k2 - 6500) < 0)
        // At daylight the balance does nothing.
        Whites.balance(warm, 6500.0, 0.0).forEachIndexed { i, one -> assertEquals(warm[i], one, 1e-4) }
    }
}
