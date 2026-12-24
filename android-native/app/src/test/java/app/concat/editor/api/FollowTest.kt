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

class FollowTest {
    private fun clip(id: String, track: String, kind: ClipKind, start: Double = 0.0, duration: Double = 4.0, offsetX: Double = 0.0) = Clip(
        id = id, trackId = track, mediaId = "m", name = id, kind = kind, start = start, duration = duration,
        sourceStart = 0.0, volume = 1.0, speed = 1.0, text = null, offsetX = offsetX,
    )

    private fun lane(id: String, captions: JSONObject? = null) = Track(id, visible = true, muted = false, captions = captions)

    private val view = ProjectView(
        name = "", width = 1080, height = 1920, rateNum = 30, rateDen = 1, canUndo = false, canRedo = false, media = emptyList(),
        tracks = listOf(lane("under"), lane("main"), lane("over"), lane("captions", JSONObject())),
        clips = listOf(
            clip("photo over", "over", ClipKind.Image), clip("film", "main", ClipKind.Video), clip("title", "over", ClipKind.Text, start = 3.0),
            clip("late", "over", ClipKind.Text, start = 4.0), clip("said", "captions", ClipKind.Text), clip("song", "over", ClipKind.Audio), clip("backdrop", "under", ClipKind.Image),
        ),
        createdId = null,
    )

    /** Seen for a second, lost for half of one, seen again. */
    private val found = Follow.found(
        JSONObject(
            """{"id":"t1","seen":0.8,"lost":[{"from":1.0,"to":1.5}],"path":[
            {"time":0.0,"x":0.2,"y":0.5,"width":0.1,"height":0.1,"rotation":0,"sure":1},
            {"time":0.9,"x":0.4,"y":0.5,"width":0.2,"height":0.1,"rotation":10,"sure":1},
            {"time":1.5,"x":0.8,"y":0.5,"width":0.2,"height":0.1,"rotation":10,"sure":1},
            {"time":2.0,"x":0.9,"y":0.5,"width":0.2,"height":0.1,"rotation":10,"sure":1}]}""",
        ),
        Follow.Aim(), 0.0, emptyList(), "",
    )

    @Test
    fun the_lowest_picture_is_looked_at_and_what_is_over_it_goes_along() {
        assertEquals(listOf("film"), Follow.films(view, 1.0).map { it.id })
        val stills = view.copy(clips = view.clips.filter { it.kind != ClipKind.Video })
        assertEquals(listOf("backdrop", "photo over"), Follow.films(stills, 1.0).map { it.id })
        assertEquals(emptyList<Clip>(), Follow.films(view, 9.0))
        // Not the captions, not a sound, nothing under it, nothing it never meets.
        assertEquals(listOf("photo over", "title"), Follow.riders(view, view.clip("film")!!).map { it.id })
    }

    @Test
    fun a_head_nobody_pointed_at_is_the_largest() {
        assertEquals("head", Follow.Aim(head = true).target().getString("kind"))
        assertFalse(Follow.Aim(head = true).target().has("x"))
        assertEquals(0.3, Follow.Aim(head = true).at(0.3, 0.4).target().getDouble("x"), 0.0)
        assertFalse(Follow.Aim(head = true).at(0.3, 0.4).target().has("size"))
    }

    @Test
    fun a_mark_stays_on_the_frame_and_within_its_sizes() {
        val far = Follow.Aim(size = 0.5).movedBy(3.0, -3.0, 10.0)
        assertEquals(1.0, far.x, 0.0)
        assertEquals(0.0, far.y, 0.0)
        assertEquals(Follow.SIZES.endInclusive, far.size, 0.0)
        assertTrue(far.placed)
    }

    @Test
    fun it_is_between_the_places_known_and_nowhere_while_lost() {
        assertEquals(0.3, found.spotAt(0.45)!!.x, 1e-9)
        assertEquals(5.0, found.spotAt(0.45)!!.rotation, 1e-9)
        assertNull(found.spotAt(1.2))
        assertEquals(0.8, found.spotAt(1.5)!!.x, 1e-9)
        assertEquals(0.9, found.spotAt(7.0)!!.x, 1e-9)
        assertEquals(0.4, found.nearest(1.1)!!.x, 0.0)
    }

    @Test
    fun its_way_is_broken_where_it_is_lost() {
        assertEquals(listOf(2, 2), found.trail(1.0, 5.0).map { it.size })
        assertEquals(listOf(1), found.trail(2.0, 0.2).map { it.size })
    }

    @Test
    fun a_place_put_right_twice_is_put_right_once() {
        val once = found.copy(fixes = found.fixed(Follow.Fix(1.2, 0.5, 0.5)))
        val twice = once.fixed(Follow.Fix(1.2, 0.6, 0.5))
        assertEquals(listOf(0.6), twice.map { it.x })
        assertEquals(listOf(0.7, 1.2), once.fixed(Follow.Fix(0.7, 0.1, 0.1)).map { it.time })
    }

    @Test
    fun a_clip_moved_shows_its_picture_elsewhere_and_an_effect_does_not() {
        val film = view.clip("film")!!
        assertNotEquals(Follow.shapeOf(film), Follow.shapeOf(film.copy(offsetX = 0.1)))
        assertEquals(Follow.shapeOf(film), Follow.shapeOf(film.copy(videoEffects = listOf(AppliedEffect("x", emptyMap(), true, JSONObject())), volume = 0.2, opacity = 0.5)))
    }
}
