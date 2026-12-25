// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MasksTest {
    private fun mask(json: String) = ClipMask(JSONObject(json))

    private fun clip(masks: List<JSONObject>, effects: List<String> = emptyList()) = Clip(
        id = "c1", trackId = "t", mediaId = "m", name = "", kind = ClipKind.Video, start = 1.0, duration = 4.0,
        sourceStart = 0.0, volume = 1.0, speed = 1.0, text = null, masks = masks, videoEffects = effects.map { AppliedEffect.from(JSONObject(it)) },
    )

    /** A picture 400 by 200 about (300, 200), unturned. */
    private fun framed(mask: ClipMask, turn: Double = 0.0, at: Double = 0.0) = MaskFrame(mask, at, 300.0, 200.0, 400.0, 200.0, turn, 200.0)

    private fun near(expected: Pair<Double, Double>, got: Pair<Double, Double>?) {
        assertEquals(expected.first, got!!.first, 1e-6)
        assertEquals(expected.second, got.second, 1e-6)
    }

    @Test
    fun a_number_that_rides_takes_a_key_and_the_rest_change_for_all_of_the_clip() {
        val still = mask("""{"id":"k1","source":{"shape":"circle","width":0.5,"height":0.5},"x":0.1}""")
        val riding = still.keyAt(0.0, 0.01).set(mapOf(MaskNumber.X to 0.5, MaskNumber.Feather to 0.3), 1.0, 0.01)
        assertEquals(listOf(0.1, 0.5), riding.keys(MaskNumber.X).map { it.value })
        assertEquals(0.3, riding.value(MaskNumber.X, 0.5), 1e-9)
        assertTrue(riding.keys(MaskNumber.Feather).isEmpty())
        assertEquals(0.3, riding.value(MaskNumber.Feather, 0.0), 1e-9)
        // On the key that is there it is moved, not joined by another.
        assertEquals(listOf(-0.2, 0.5), riding.set(mapOf(MaskNumber.X to -0.2), 0.005, 0.01).keys(MaskNumber.X).map { it.value })
        // The width is the shape's own number, keyed or not.
        assertEquals(1.2, still.set(mapOf(MaskNumber.Width to 1.2), 0.0, 0.01).raw.getJSONObject("source").getDouble("width"), 1e-9)
        assertEquals("k1", riding.id)
        assertFalse(still.keyed)
    }

    @Test
    fun the_last_key_taken_off_leaves_the_mask_as_it_showed() {
        val one = mask("""{"source":{"shape":"mirror","height":0.4},"x":0.1}""").keyAt(0.5, 0.01).set(mapOf(MaskNumber.Height to 0.8), 0.5, 0.01)
        assertTrue(one.keyedAt(0.5, 0.01))
        assertEquals(listOf(0.5), one.stops())
        val off = one.unkeyAt(0.5, 0.01)
        assertFalse(off.keyed)
        assertEquals(0.8, off.value(MaskNumber.Height, 0.0), 1e-9)
        // A band has no width to key.
        assertTrue(one.keys(MaskNumber.Width).isEmpty())
    }

    @Test
    fun a_drag_moves_the_mask_along_the_picture_it_lies_on() {
        val round = mask("""{"source":{"shape":"circle","width":0.5,"height":0.5}}""")
        near(300.0 to 200.0, framed(round).centre)
        val moved = framed(round).dragged(MaskGrip.Move, 0.0, 0.0, 40.0, -20.0)
        assertEquals(0.1, moved[MaskNumber.X]!!, 1e-9)
        assertEquals(-0.1, moved[MaskNumber.Y]!!, 1e-9)
        // On a picture on its side, right on the screen is up the picture.
        val turned = framed(round, turn = 90.0).dragged(MaskGrip.Move, 0.0, 0.0, 40.0, 0.0)
        assertEquals(0.0, turned[MaskNumber.X]!!, 1e-9)
        assertEquals(-0.2, turned[MaskNumber.Y]!!, 1e-9)
    }

    @Test
    fun each_handle_changes_its_own_number() {
        val box = mask("""{"source":{"shape":"rectangle","width":1.0,"height":0.5},"feather":0.2}""")
        val frame = framed(box)
        val grips = frame.grips(30.0)
        near(400.0 to 200.0, grips[MaskGrip.Width])
        near(300.0 to 250.0, grips[MaskGrip.Height])
        near(300.0 to 280.0, grips[MaskGrip.Turn])
        near(300.0 to 110.0, grips[MaskGrip.Feather])
        assertEquals(mapOf(MaskNumber.Width to 1.5), frame.dragged(MaskGrip.Width, 400.0, 200.0, 450.0, 220.0))
        assertEquals(1.0, frame.dragged(MaskGrip.Height, 300.0, 250.0, 300.0, 300.0)[MaskNumber.Height]!!, 1e-9)
        assertEquals(90.0, frame.dragged(MaskGrip.Turn, 300.0, 280.0, 221.0, 200.0)[MaskNumber.Turn]!!, 1e-9)
        assertEquals(0.7, frame.dragged(MaskGrip.Feather, 300.0, 110.0, 300.0, 85.0)[MaskNumber.Feather]!!, 1e-9)
        val pinched = frame.pinched(0.0, 0.0, 2.0, 30.0)
        assertEquals(2.0, pinched[MaskNumber.Width]!!, 1e-9)
        assertEquals(30.0, pinched[MaskNumber.Turn]!!, 1e-9)
        assertEquals(setOf(MaskGrip.Move, MaskGrip.Turn, MaskGrip.Feather), framed(ClipMask.of("linear")).grips(30.0).keys)
    }

    @Test
    fun the_outlines_reach_the_box_they_fill() {
        for (shape in listOf("circle", "heart")) {
            val points = MaskFrame.outline(shape)
            assertEquals(shape, 1.0, points.maxOf { it.first }, 0.01)
            assertEquals(shape, -1.0, points.minOf { it.first }, 0.01)
            assertEquals(shape, 1.0, points.maxOf { it.second }, 0.01)
            assertEquals(shape, -1.0, points.minOf { it.second }, 0.01)
        }
        assertEquals(-1.0, MaskFrame.outline("star").minOf { it.second }, 1e-9)
        val corners = framed(mask("""{"source":{"shape":"rectangle","width":1.0,"height":0.5}}""")).edges().single()
        assertEquals(400.0, corners.maxOf { it.first }, 1e-6)
        assertEquals(150.0, corners.minOf { it.second }, 1e-6)
        assertEquals(2, framed(ClipMask.of("mirror")).edges().size)
    }

    @Test
    fun a_mask_that_tracking_made_is_not_the_persons_to_move() {
        val own = ClipMask.of("star").raw
        val tracked = JSONObject("""{"id":"k2","mode":"none","name":""}""")
        val area = JSONObject("""{"id":"k3","mode":"none","name":"area"}""")
        assertEquals(listOf(0, 2), Masks.drawn(clip(listOf(own, tracked, area))).map { it.index })
    }

    @Test
    fun effects_go_into_a_mask_and_come_out_of_it() {
        val held = clip(listOf(JSONObject("""{"id":"k1"}""")), listOf("""{"id":"a.blur","params":{"x":1}}""", """{"id":"a.glow","mask":"k9"}"""))
        val mask = Masks.drawn(held).single().value
        val into = Masks.chain(held, emptySet(), setOf(0), "k1")
        assertEquals(listOf("k1", "k9"), into.map { it.optString("mask") })
        assertEquals(1, into[0].getJSONObject("params").getInt("x"))
        val inside = held.copy(videoEffects = into.map(AppliedEffect::from))
        assertEquals(setOf(0), Masks.inside(inside, mask))
        assertEquals(listOf("", "k9"), Masks.chain(inside, setOf("k1")).map { it.optString("mask") })
        // With no mask named at all the engine would leave each effect in the one it had.
        val alone = clip(held.masks, listOf("""{"id":"a.blur","mask":"k1"}"""))
        assertEquals(2, Masks.commands(alone, alone.masks, Masks.chain(alone, setOf("k1"))).size)
        assertEquals(1, Masks.commands(inside, inside.masks, into).size)
        assertEquals(1, Masks.commands(inside, inside.masks, null).size)
    }

    @Test
    fun a_copy_is_a_mask_of_its_own() {
        val copy = Masks.copy(mask("""{"id":"k1","source":{"shape":"star"},"x":0.1,"keys":{"x":[{"at":0,"value":0.1}]}}"""))
        assertEquals("", copy.id)
        assertEquals("star", copy.shape)
        assertEquals(0.18, copy.value(MaskNumber.X, 0.0), 1e-9)
    }
}
