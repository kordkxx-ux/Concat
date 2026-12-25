// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReactTest {
    private fun clip(
        id: String, kind: ClipKind, start: Double, duration: Double, media: String = id, from: Double = 0.0, speed: Double = 1.0,
        scale: Double = 1.0, effects: List<JSONObject> = emptyList(), curve: List<SpeedPoint> = emptyList(),
    ) = Clip(
        id, "main", media, id, kind, start, duration, from, 1.0, speed, null,
        videoEffects = effects.map(AppliedEffect::from), scale = scale, speedCurve = curve,
    )

    private fun view(vararg clips: Clip) = ProjectView("", 1080, 1920, 30, 1, false, false, emptyList(), emptyList(), clips.toList(), null)

    private fun effect(id: String, vararg params: Pair<String, Double>, keys: JSONObject? = null): JSONObject =
        JSONObject().put("id", id).put("params", JSONObject(params.toMap())).put("enabled", true).apply { if (keys != null) put("keys", keys) }

    private fun JSONArray.told() = objects().map { "${it.getString("do")} ${it.opt("index") ?: it.opt("property")}" }

    private val drums = Drums(
        listOf(DrumHit(1.0, 1.0), DrumHit(2.0, 0.2), DrumHit(3.0, 0.8)), listOf(DrumHit(1.5, 0.9)),
        rate = 1.0, levels = mapOf(SoundPart.Low to listOf(0f, 0.9f, 0f, 0f)),
    )

    @Test
    fun what_was_heard_is_read_out_of_the_event() {
        val heard = Drums.from(
            JSONObject(
                """{"kicks":[{"time":0.5,"force":1.0}],"snares":[],"levels":{"rate":25.0,"low":[0,255],"mid":[],"high":[51]}}""",
            ),
        )
        assertEquals(listOf(DrumHit(0.5, 1.0)), heard.hits(SoundPart.Kick))
        assertEquals(1.0, heard.level(SoundPart.Low, 0.05), 1e-6)
        assertEquals(0.2, heard.level(SoundPart.High, 0.0), 1e-6)
        assertEquals(0.0, heard.level(SoundPart.Mid, 3.0), 1e-6)
    }

    @Test
    fun hits_fall_where_the_song_plays_them_over_the_clip() {
        val picture = clip("p", ClipKind.Video, 10.0, 2.0)
        val song = clip("s", ClipKind.Audio, 9.0, 4.0, from = 1.0, speed = 0.5)
        val project = view(picture, song)
        // Two seconds of the file over four: its first hit at once, its second two seconds on.
        assertEquals(listOf(9.0, 11.0), React.placed(song, drums.kicks).map { it.time })
        assertEquals(listOf(11.0), React.over(project, picture, "s", drums.kicks).map { it.time })
        assertTrue(React.moves(project, picture, "s", drums, ReactAsk(threshold = 20.0)))
        assertFalse(React.moves(project, picture, "s", drums, ReactAsk(threshold = 30.0)))
        assertTrue(React.placed(clip("b", ClipKind.Audio, 0.0, 4.0, curve = listOf(SpeedPoint(0.0, 1.0))), drums.kicks).isEmpty())
    }

    @Test
    fun a_loudness_moves_a_clip_only_where_it_is_over_the_threshold() {
        val song = clip("s", ClipKind.Audio, 0.0, 4.0)
        val loud = clip("a", ClipKind.Video, 0.5, 1.0)
        val quiet = clip("b", ClipKind.Video, 2.5, 1.0)
        val project = view(song, loud, quiet)
        val ask = ReactAsk(SoundPart.Low, threshold = 50.0)
        assertTrue(React.moves(project, loud, "s", drums, ask))
        assertFalse(React.moves(project, quiet, "s", drums, ask))
    }

    @Test
    fun songs_come_before_the_clips_own_sound() {
        val picture = clip("p", ClipKind.Video, 0.0, 9.0).copy(hasSound = true)
        val project = view(picture, clip("late", ClipKind.Audio, 20.0, 9.0), clip("short", ClipKind.Audio, 0.0, 1.0), clip("long", ClipKind.Audio, 0.0, 5.0))
        assertEquals(listOf("long", "short", "p"), React.songs(project, picture).map { it.id })
    }

    @Test
    fun an_effect_is_put_on_at_rest_under_the_motion_blur_and_only_where_it_is_missing() {
        val shake = Tied("overflow.edit-shake", "amount")
        val bare = clip("a", ClipKind.Video, 0.0, 1.0, effects = listOf(effect("x"), effect("overflow.live-blur")))
        val worn = clip("b", ClipKind.Video, 1.0, 1.0, effects = listOf(effect("overflow.edit-shake", "amount" to 5.0)))
        val actions = React.actions(listOf(bare, worn), shake, "s", ReactAsk(from = 0.0, to = 90.0), mapOf("settle" to 0.0))
        assertEquals(listOf("add_effect 1", "react 1", "react 0"), actions.told())
        val added = actions.getJSONObject(0).getJSONObject("params")
        assertEquals(0.0, added.getDouble("amount"), 0.0)
        assertEquals(0.0, added.getDouble("settle"), 0.0)
        assertEquals("amount", actions.getJSONObject(1).getString("param"))
    }

    @Test
    fun each_clip_grows_from_its_own_size() {
        val lead = clip("a", ClipKind.Video, 0.0, 1.0)
        val large = clip("b", ClipKind.Video, 1.0, 1.0, scale = 2.0)
        val actions = React.actions(listOf(lead, large), Tied(null, "scale"), "s", ReactAsk(from = 1.0, to = 1.5))
        assertEquals(listOf("react scale", "react scale"), actions.told())
        assertEquals(2.0, actions.getJSONObject(1).getDouble("from"), 1e-9)
        assertEquals(3.0, actions.getJSONObject(1).getDouble("to"), 1e-9)
    }

    @Test
    fun of_two_alike_the_one_meant_is_tied_and_untied() {
        val keys = JSONObject().put("amount", JSONArray().put(JSONObject().put("at", 0.5).put("value", 9.0).put("ease", JSONArray(listOf(0.0, 0.0, 1.0, 1.0)))))
        val both = clip("a", ClipKind.Video, 0.0, 1.0, effects = listOf(effect("x", "amount" to 5.0, keys = keys), effect("y"), effect("x", "amount" to 7.0)))
        val first = Tied.at(both, 0, "amount")
        val last = Tied.at(both, 2, "amount")
        assertEquals(Tied("x", "amount"), last)
        assertTrue(React.rides(both, first) && !React.rides(both, last))
        assertEquals(listOf(ClipKey(0.5, 9.0)), React.keysOf(both, first))
        assertEquals(listOf("set_effect 0"), React.untie(listOf(both), first, whole = false).told())
        assertEquals(listOf("remove_effect 2"), React.untie(listOf(both), last, whole = true).told())
    }

    @Test
    fun of_two_hits_too_close_to_draw_the_harder_stays() {
        val hits = listOf(DrumHit(0.0, 0.5), DrumHit(0.1, 0.9), DrumHit(1.0, 0.4))
        assertEquals(hits, React.roomy(hits, scale = 100.0, apart = 6.0))
        assertEquals(listOf(DrumHit(0.1, 0.9), DrumHit(1.0, 0.4)), React.roomy(hits, scale = 20.0, apart = 6.0))
    }
}
