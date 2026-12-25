// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.MediaItem
import app.concat.editor.api.ProjectView
import app.concat.editor.api.SpeedPoint
import app.concat.editor.api.Track
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TimelineLogicTest {
    private fun clip(id: String, start: Double, duration: Double, track: String = "main", kind: ClipKind = ClipKind.Video, from: Double = 0.0, speed: Double = 1.0, muted: Boolean = false) = Clip(
        id = id, trackId = track, mediaId = "file", name = "", kind = kind, start = start, duration = duration,
        sourceStart = from, volume = 1.0, speed = speed, text = null, muted = muted,
    )

    private fun view(vararg clips: Clip, tracks: List<Track> = listOf(Track("songs", true, false), Track("main", true, false), Track("over", true, false))) = ProjectView(
        name = "", width = 1080, height = 1920, rateNum = 30, rateDen = 1, canUndo = false, canRedo = false,
        media = listOf(MediaItem("file", "/file", "file", "video", 10.0)), tracks = tracks, clips = clips.toList(), createdId = null,
    )

    /** A beat every half second for ten seconds, a bar every fourth. */
    private val beats = (0 until 20).map { Beat(it * 0.5, it % 4 == 0) }

    @Test
    fun a_song_shows_the_beats_it_plays_where_it_plays_them() {
        val song = clip("s", start = 3.0, duration = 2.0, kind = ClipKind.Audio, from = 1.0, speed = 2.0)
        val placed = beatsOn(song, beats, BeatMarks.Every)
        assertEquals(8, placed.size)
        assertEquals(3.0, placed.first().time, 1e-9)
        assertEquals(3.25, placed[1].time, 1e-9)
        // The file's third beat, at two seconds, starts a bar.
        assertEquals(listOf(3.5, 4.5), placed.filter { it.bar }.map { it.time })
    }

    @Test
    fun a_speed_graph_gives_no_marks() {
        val bent = clip("s", 0.0, 4.0, kind = ClipKind.Audio).copy(speedCurve = listOf(SpeedPoint(0.0, 1.0), SpeedPoint(1.0, 3.0)))
        assertTrue(beatsOn(bent, beats, BeatMarks.Every).isEmpty())
    }

    @Test
    fun marks_pick_the_beats() {
        val song = clip("s", 0.0, 10.0, kind = ClipKind.Audio)
        assertEquals(20, beatsOn(song, beats, BeatMarks.Zoom).size)
        assertEquals(10, beatsOn(song, beats, BeatMarks.Second).size)
        assertEquals(5, beatsOn(song, beats, BeatMarks.Bar).size)
        assertEquals(null, BeatMarks.of(null))
        assertEquals(BeatMarks.Zoom, BeatMarks.of("something newer"))
    }

    @Test
    fun the_marks_thin_out_with_the_zoom() {
        assertEquals(20, thinned(beats, scale = 20.0, apart = 6.0).size)
        assertEquals(5, thinned(beats, scale = 5.0, apart = 6.0).size)
        assertEquals(2, thinned(beats, scale = 1.0, apart = 6.0).size)
        assertTrue(thinned(emptyList(), 1.0, 6.0).isEmpty())
    }

    @Test
    fun the_nearest_point_within_reach_wins() {
        val project = view(clip("a", 0.0, 2.0), clip("b", 2.0, 2.0))
        val points = snapPoints(project, playhead = 9.0, moving = setOf("b"), marks = listOf(4.5))
        assertEquals(2.0 to 0, snapTo(listOf(2.05, 4.05), points, reach = 0.1))
        assertEquals(4.5 to 1, snapTo(listOf(2.5, 4.52), points, reach = 0.1))
        // Its own edges are no place to stay.
        assertNull(snapTo(listOf(4.0), points, reach = 0.1))
    }

    @Test
    fun an_edge_stops_at_the_neighbour_unless_the_lane_follows() {
        val middle = clip("b", 2.0, 2.0, from = 3.0)
        val project = view(clip("a", 0.0, 2.0), middle, clip("c", 4.0, 2.0))
        assertEquals(0.0, trimRange(project, middle, "end", ripple = false).second, 1e-9)
        assertEquals(5.0, trimRange(project, middle, "end", ripple = true).second, 1e-9)
        assertEquals(0.0, trimRange(project, middle, "start", ripple = false).first, 1e-9)
        assertEquals(-2.0, trimRange(project, middle, "start", ripple = true).first, 1e-9)
    }

    @Test
    fun footage_slides_no_further_than_the_file() {
        val fast = clip("a", 0.0, 2.0, from = 3.0, speed = 2.0)
        assertEquals(-3.0 to 3.0, slipRange(view(fast), fast))
        val whole = clip("a", 0.0, 10.0)
        assertNull(slipRange(view(whole), whole))
        val still = clip("a", 0.0, 2.0, kind = ClipKind.Image)
        assertNull(slipRange(view(still), still))
    }

    @Test
    fun a_cut_takes_the_side_away_from_the_playhead() {
        val shot = clip("a", 2.0, 4.0)
        assertEquals("start" to 1.0, cutAt(shot, 3.0, left = true))
        assertEquals("end" to -3.0, cutAt(shot, 3.0, left = false))
        assertNull(cutAt(shot, 2.0, left = true))
        assertNull(cutAt(shot, 7.0, left = false))
    }

    @Test
    fun clips_move_together_and_stay_on_the_lanes() {
        val project = view(clip("a", 1.0, 1.0), clip("b", 3.0, 1.0, track = "over"))
        val ids = setOf("a", "b")
        assertEquals(GroupShift(-1.0, 0), groupShift(project, ids, GroupShift(-5.0, 1)))
        val down = groupShift(project, ids, GroupShift(0.5, -4))
        assertEquals(GroupShift(0.5, -1), down)
        assertEquals(listOf(Triple("a", 1.5, "songs"), Triple("b", 3.5, "main")), groupMoves(project, ids, down))
    }

    @Test
    fun a_lane_is_silent_by_its_switch_or_by_its_clips() {
        assertEquals(LaneSound.On, laneSound(view(clip("a", 0.0, 1.0), clip("b", 1.0, 1.0, muted = true)), "main"))
        assertEquals(LaneSound.Off, laneSound(view(clip("a", 0.0, 1.0, muted = true)), "main"))
        assertEquals(LaneSound.Off, laneSound(view(clip("a", 0.0, 1.0), tracks = listOf(Track("main", true, true))), "main"))
        assertEquals(LaneSound.None, laneSound(view(clip("a", 0.0, 1.0, kind = ClipKind.Text)), "main"))
    }

    @Test
    fun a_lane_of_sounds_has_no_picture_to_hide() {
        assertTrue(!laneHides(view(clip("a", 0.0, 1.0, kind = ClipKind.Audio)), "main"))
        assertTrue(laneHides(view(clip("a", 0.0, 1.0)), "main"))
        assertTrue(laneHides(view(tracks = listOf(Track("main", false, false))), "main"))
    }

    @Test
    fun the_clips_are_stepped_through_as_they_start() {
        val view = view(clip("c", 4.0, 1.0), clip("a", 0.0, 2.0), clip("b", 0.0, 1.0, track = "over"))
        assertEquals("a", neighbour(view, null, 1)?.id)
        assertEquals("c", neighbour(view, null, -1)?.id)
        assertEquals("b", neighbour(view, "a", 1)?.id)
        assertEquals("c", neighbour(view, "b", 1)?.id)
        assertNull(neighbour(view, "c", 1))
        assertNull(neighbour(view, "a", -1))
    }
}
