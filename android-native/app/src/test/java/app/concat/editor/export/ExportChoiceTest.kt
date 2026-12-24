// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.export

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the sheet's choices are sent to the engine as. */
class ExportChoiceTest {
    private val own = ExportChoice(720, null, ExportQuality.Smaller)

    private fun spec(choice: ExportChoice, span: ClosedFloatingPointRange<Double>? = null, at: Double = 0.0): JSONObject =
        choice.spec("/out", 1080, 1920, span, at)

    @Test
    fun a_video_of_ones_own_says_its_size_rate_and_quality() {
        val spec = spec(own)
        assertEquals(720 to 1280, spec.getInt("width") to spec.getInt("height"))
        assertEquals("h264", spec.getString("codec"))
        assertEquals(ExportQuality.Smaller.crf, spec.getInt("crf"))
        for (absent in listOf("rateNum", "bitrateKbps", "target", "from", "to")) assertFalse(absent, spec.has(absent))
        assertTrue(spec.getBoolean("queue") && spec.getBoolean("fallback"))
        assertFalse("no phone writes ten bits", spec.getBoolean("hdr"))
        assertEquals(24, spec(own.copy(fps = 24)).getInt("rateNum"))
    }

    @Test
    fun a_bitrate_goes_in_place_of_the_quality() {
        val spec = spec(own.copy(mbps = 8))
        assertEquals(8000, spec.getInt("bitrateKbps"))
        assertFalse("the engine refuses both", spec.has("crf"))
    }

    @Test
    fun a_place_to_post_leaves_the_rest_to_the_engine() {
        val spec = spec(own.copy(target = ExportTarget.Reels, codec = ExportCodec.Hevc, fps = 24, mbps = 8))
        assertEquals("reels", spec.getString("target"))
        assertEquals("hevc", spec.getString("codec"))
        for (absent in listOf("width", "height", "rateNum", "crf", "bitrateKbps")) assertFalse(absent, spec.has(absent))
    }

    @Test
    fun a_gif_and_a_frame_carry_nothing_of_the_videos() {
        val gif = spec(own.copy(kind = ExportKind.Gif, target = ExportTarget.TikTok, mbps = 8), 1.0..3.0)
        assertEquals("gif", gif.getString("codec"))
        assertEquals(480 to 854, gif.getInt("width") to gif.getInt("height"))
        assertEquals(1.0 to 3.0, gif.getDouble("from") to gif.getDouble("to"))
        val frame = spec(own.copy(kind = ExportKind.Frame, target = ExportTarget.TikTok, mbps = 8), 1.0..3.0, at = 2.5)
        assertEquals("png", frame.getString("codec"))
        assertEquals(2.5, frame.getDouble("from"), 0.0)
        assertFalse(frame.has("to") || frame.has("width"))
        for (spec in listOf(gif, frame)) for (absent in listOf("target", "bitrateKbps", "crf", "fallback")) assertFalse(absent, spec.has(absent))
    }

    @Test
    fun the_frame_keeps_the_timelines_shape_on_even_sides() {
        assertEquals(1080 to 1920, ExportChoice.sized(2160, 3840, 1080))
        assertEquals(854 to 480, ExportChoice.sized(1920, 1080, 480))
        assertEquals(1080 to 1080, ExportChoice.sized(500, 500, 1080))
    }
}
