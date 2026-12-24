// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundingTest {
    private fun clip(
        id: String, start: Double, duration: Double = 2.0, kind: ClipKind = ClipKind.Video, media: String = id, track: String = "v", sound: Boolean = true,
        muted: Boolean = false, soundOf: String? = null, tracks: Map<String, List<ClipKey>> = emptyMap(),
    ) = Clip(
        id = id, trackId = track, mediaId = media, name = id, kind = kind, start = start, duration = duration,
        sourceStart = 0.0, volume = 1.0, speed = 1.0, text = null, muted = muted, tracks = tracks, hasSound = sound, soundOf = soundOf,
    )

    private fun view(vararg clips: Clip) = ProjectView(
        name = "", width = 1920, height = 1080, rateNum = 30, rateDen = 1, canUndo = false, canRedo = false, media = emptyList(), tracks = emptyList(),
        clips = clips.toList(), createdId = null,
    )

    @Test
    fun the_chosen_clip_is_worked_on_only_when_it_has_sound() {
        val all = view(clip("silent", 0.0, sound = false), clip("song", 0.0, 9.0, ClipKind.Audio), clip("talk", 0.0, track = "w"), clip("later", 4.0))
        assertEquals("later", Sounding.clip(all, "later", 0.0)?.id)
        assertEquals("talk", Sounding.clip(all, "silent", 0.5)?.id)
        assertEquals("song", Sounding.clip(all, null, 3.0)?.id)
        assertEquals("song", Sounding.clip(all, null, 20.0)?.id)
        assertNull(Sounding.clip(view(clip("silent", 0.0, sound = false)), null, 0.0))
    }

    @Test
    fun a_muted_picture_gives_way_to_what_is_heard() {
        val all = view(clip("video", 0.0, muted = true), clip("taken", 0.0, kind = ClipKind.Audio, soundOf = "video"))
        assertEquals("taken", Sounding.clip(all, null, 1.0)?.id)
    }

    @Test
    fun a_song_is_all_its_pieces_and_a_taken_off_sound_comes_last() {
        val all = view(
            clip("voice", 0.0, 60.0, ClipKind.Audio, media = "video", soundOf = "clip"),
            clip("short", 0.0, 3.0, ClipKind.Audio), clip("one", 0.0, 2.0, ClipKind.Audio, media = "song"), clip("two", 2.0, 2.0, ClipKind.Audio, media = "song"),
        )
        val songs = Sounding.songs(all)
        assertEquals(listOf("song", "short", "video"), songs.map { it.first().mediaId })
        assertEquals(listOf("one", "two"), songs.first().map { it.id })
        assertEquals("song", Sounding.first(songs, null))
        assertEquals("short", Sounding.first(songs, "short"))
        assertEquals("song", Sounding.first(songs, "voice"))
        assertNull(Sounding.first(emptyList(), null))
    }

    @Test
    fun volume_keys_are_heard_and_are_none_of_the_pictures() {
        val keyed = clip("a", 0.0, tracks = mapOf(VOLUME to listOf(ClipKey(0.0, 0.0), ClipKey(1.0, 1.0))))
        assertEquals(0.5, keyed.volumeAt(0.5), 1e-9)
        assertEquals(1.0, clip("b", 0.0).volumeAt(0.5), 1e-9)
        assertTrue(keyed.seenTracks.isEmpty())
        assertFalse(keyed.volumeKeys.isEmpty())
    }

    @Test
    fun the_shelf_is_read_with_its_kinds() {
        val shelf = Shelf.from(JSONObject("""{"listed":true,"sounds":[{"id":"x","name":"Hit","category":"impact","duration":1.5,"own":false},{"id":"y","name":"Mine","category":"","duration":2,"own":true,"file":"/y.wav"}]}"""))
        assertTrue(shelf.listed)
        assertEquals(listOf("impact"), shelf.categories)
        assertNull(shelf.sounds[0].file)
        assertEquals("/y.wav", shelf.sounds[1].file)
    }

    @Test
    fun a_voice_mix_goes_out_as_it_came() {
        val mix = VoiceMix(VoiceMix.VOCALS, 0.0, 1.0)
        assertEquals(mix, VoiceMix.from(mix.toJson()))
        assertNull(VoiceMix.from(null))
    }
}
