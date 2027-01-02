// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundStylesTest {
    private fun clip(filters: List<AppliedEffect> = emptyList(), speed: Double = 1.0, volume: Double = 1.0, keys: List<ClipKey> = emptyList()) = Clip(
        id = "c", trackId = "a", mediaId = "m", name = "song", kind = ClipKind.Audio, start = 0.0, duration = 4.0, sourceStart = 0.0, volume = volume,
        speed = speed, text = null, filters = filters, tracks = if (keys.isEmpty()) emptyMap() else mapOf(VOLUME to keys), hasSound = true,
    )

    private val own = AppliedEffect.from(AppliedEffect.fresh("concat.radio"))

    /** The clip as the edits leave it. */
    private fun after(clip: Clip, commands: List<JSONObject>): Clip {
        var out = clip
        for (one in commands) {
            if (one.has("speed")) out = out.copy(speed = one.getDouble("speed"))
            one.optJSONObject("patch")?.optJSONArray("filters")?.let { out = out.copy(filters = AppliedEffect.list(it)) }
        }
        return out
    }

    @Test
    fun every_style_is_known_again_and_taken_off_whole() {
        for (style in SoundStyles.ALL) {
            val worn = after(clip(listOf(own)), SoundStyles.wear(clip(listOf(own)), style))
            assertEquals(style, SoundStyles.worn(worn))
            assertEquals("concat.radio", worn.filters.first().id)
            val off = after(worn, SoundStyles.wear(worn, null))
            assertEquals(listOf("concat.radio"), off.filters.map { it.id })
            assertEquals(1.0, off.speed, 1e-9)
        }
        assertNull(SoundStyles.worn(clip()))
    }

    @Test
    fun a_style_takes_back_the_tape_speed_of_another_but_not_the_persons_own() {
        val slowed = SoundStyles.ALL.first { it.speed < 1 }
        val phonk = SoundStyles.ALL.first { it.id == "phonk" }
        val worn = after(clip(), SoundStyles.wear(clip(), slowed))
        val commands = SoundStyles.wear(worn, phonk)
        assertEquals(1.0, after(worn, commands).speed, 1e-9)
        assertTrue(commands.last().getJSONObject("patch").getBoolean("preservePitch"))
        val fast = clip(speed = 2.0)
        val kept = SoundStyles.wear(fast, phonk)
        assertEquals(1, kept.size)
        assertFalse(kept[0].getJSONObject("patch").has("preservePitch"))
    }

    @Test
    fun a_clip_is_turned_up_only_as_far_as_its_peaks_let_it() {
        assertEquals(2.0, Loudness("c", -20.02, 0.2).gainTo(-14.0)!!, 0.01)
        assertEquals(0.97 / 0.8, Loudness("c", -20.0, 0.8).gainTo(-14.0)!!, 1e-9)
        assertEquals(0.5, Loudness("c", -7.98, 1.0).gainTo(-14.0)!!, 0.01)
        assertNull(Loudness.from(JSONObject().put("clipId", "c").put("peak", 0.0)).gainTo(-14.0))
        assertTrue(Loudness.turn(clip(), Loudness("c", -14.05, 0.5), -14.0).isEmpty())
    }

    @Test
    fun volume_keys_are_turned_in_proportion() {
        val keys = listOf(ClipKey(0.0, 1.0, KeyEase.LINEAR), ClipKey(0.5, 0.25, KeyEase.LINEAR))
        val turned = Loudness.turn(clip(keys = keys), Loudness("c", -8.0, 1.0), -14.0206)
        assertEquals(listOf(0.5, 0.125), turned.map { Math.round(it.getDouble("value") * 1000) / 1000.0 })
        assertEquals(JSONArray("[0.0, 0.5]").toString(), JSONArray(turned.map { it.getDouble("at") }).toString())
    }
}
