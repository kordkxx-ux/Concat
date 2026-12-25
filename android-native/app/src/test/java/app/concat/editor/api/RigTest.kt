// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The box of a tied or filmed clip, and the finger on it: the engine's own sums (`concat_core::rig`). */
class RigTest {
    private fun clip(id: String, track: String, kind: ClipKind = ClipKind.Video, start: Double = 0.0, duration: Double = 4.0, tracks: Map<String, List<ClipKey>> = emptyMap()) = Clip(
        id = id, trackId = track, mediaId = "m", name = id, kind = kind, start = start, duration = duration,
        sourceStart = 0.0, volume = 1.0, speed = 1.0, text = null, tracks = tracks,
    )

    private fun view(vararg clips: Clip) = ProjectView(
        name = "", width = 1080, height = 1920, rateNum = 30, rateDen = 1, canUndo = false, canRedo = false, media = emptyList(),
        tracks = listOf("a", "b", "c").map { Track(it, visible = true, muted = false) }, clips = clips.toList(), createdId = null,
    )

    private val parent = clip("parent", "a", tracks = mapOf("scale" to listOf(ClipKey(0.0, 1.0), ClipKey(1.0, 2.0))))
        .copy(offsetX = 0.1, rotation = 30.0, anchorX = 0.3, anchorY = -0.2)
    private val child = clip("child", "b").copy(parent = "parent", rest = Stand(0.05, -0.1, 0.8, 10.0), depth = 1.5)
    private val camera = clip("camera", "c", ClipKind.Camera, start = 1.0, duration = 2.0, tracks = mapOf("offsetX" to listOf(ClipKey(0.0, -0.1), ClipKey(1.0, 0.2))))
        .copy(scale = 1.5, rotation = -12.0)

    /** The numbers of `a_child_seen_through_a_camera_stands_where_the_phone_draws_its_box`. */
    @Test
    fun a_child_seen_through_a_camera_stands_where_the_engine_draws_it() {
        val aspect = 9.0 / 16.0
        val carry = Carry.of(view(parent, child, camera), child, 2.2) { 1.0 to 0.31640625 }
        val (x, y) = carry.there(0.2 * aspect, 0.1)
        assertEquals(-0.22786745335, x / aspect, 1e-9)
        assertEquals(0.33953067323, y, 1e-9)
        assertEquals(1.11778846154, 0.5 * carry.scale, 1e-9)
        assertEquals(37.0, 5.0 + carry.turn, 1e-9)
        val (backX, backY) = carry.back(x, y)
        assertEquals(0.2 * aspect, backX, 1e-9)
        assertEquals(0.1, backY, 1e-9)
    }

    @Test
    fun a_clip_on_its_own_is_left_alone_and_a_camera_films_only_beneath_it_while_it_runs() {
        val alone = clip("alone", "b")
        assertTrue(Carry.of(view(alone), alone, 1.0) { 1.0 to 1.0 }.still)
        val view = view(alone, camera, clip("over", "c", start = 3.0))
        assertEquals(1, view.camerasOver(alone, 1.5).size)
        assertEquals(0, view.camerasOver(alone, 3.5).size)
        assertEquals(0, view.camerasOver(view.clip("over")!!, 1.5).size)
    }

    @Test
    fun a_clip_is_never_offered_what_it_moves_itself() {
        val far = clip("far", "c", start = 10.0)
        val other = clip("other", "c")
        val view = view(parent, child, other, far, camera)
        assertEquals(listOf("other"), view.parentsFor(parent).map { it.id })
        assertEquals(listOf("parent", "other"), view.parentsFor(child).map { it.id })
    }
}
