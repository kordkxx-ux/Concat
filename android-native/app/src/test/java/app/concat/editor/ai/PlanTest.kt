// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class PlanTest {
    private fun act(what: String, clip: String? = null) = JSONObject().put("do", what).apply { if (clip != null) put("clip", clip) }
    private fun went(ok: Boolean, vararg made: String) = JSONObject().put("ok", ok).put("clips", JSONArray(made.toList()))
    private fun report(vararg results: JSONObject) = JSONObject().put("actions", JSONArray(results.toList()))

    /** A clip split, its second half shaken, and another copied and coloured. */
    private fun plan(): Plan {
        val maker = PlanMaker()
        maker.tried(JSONArray(listOf(act("split_clip", "a"), act("shake", "a2"))), report(went(true, "a2"), went(true)))
        maker.tried(JSONArray(listOf(act("duplicate_over", "b"))), report(went(true, "a2"), went(true), went(true, "b2")))
        return maker.plan("", listOf(act("colour", "b2"), act("duck")))
    }

    @Test
    fun onlyWhatWorkedIsKept() {
        val maker = PlanMaker()
        val first = JSONArray(listOf(act("shake", "a"), act("shake", "nobody")))
        assertEquals(2, maker.trial(first).length())
        val said = maker.tried(first, report(went(true), went(false)))
        assertTrue(said.getBoolean("planned"))
        assertFalse(said.getJSONArray("actions").getJSONObject(1).getBoolean("ok"))
        // The next are tried after the one kept, and hear only of themselves.
        val next = JSONArray(listOf(act("split_clip", "a")))
        val trial = maker.trial(next)
        assertEquals(listOf("shake", "split_clip"), (0 until trial.length()).map { trial.getJSONObject(it).getString("do") })
        assertEquals(1, maker.tried(next, report(went(true), went(true, "a2"))).getJSONArray("actions").length())
        assertEquals(setOf("a2"), maker.made)
        assertEquals(2, maker.plan("", emptyList()).steps.size)
    }

    @Test
    fun whatWasDoneOnTheWayIsKeptByItsOwnReport() {
        val maker = PlanMaker()
        maker.tried(JSONArray(listOf(act("shake", "a"))), report(went(true)), done = true)
        maker.tried(JSONArray(listOf(act("split_clip", "a"))), report(went(true, "a2")), done = true)
        assertEquals(listOf("shake", "split_clip"), maker.plan("", emptyList()).steps.map { it.what })
    }

    @Test
    fun aPlanHasAnEnd() {
        val maker = PlanMaker()
        assertThrows(IllegalArgumentException::class.java) { maker.trial(JSONArray(List(PlanMaker.MOST + 1) { act("shake", "a") })) }
    }

    @Test
    fun stepsGoWithThoseTheyNeed() {
        val plan = plan()
        assertEquals(setOf(0), plan.steps[1].needs)
        assertEquals(setOf(2), plan.steps[3].needs)
        assertEquals(setOf(0, 1), plan.switched(emptySet(), listOf(0), on = false))
        assertEquals(setOf(1), plan.switched(emptySet(), listOf(1), on = false))
        assertEquals(emptySet<Int>(), plan.switched(setOf(0, 1), listOf(1), on = true))
        assertEquals(setOf(1), plan.switched(setOf(0, 1), listOf(0), on = true))
    }

    @Test
    fun theEnginesStepsGoTogetherAndAWholeEditAlone() {
        assertEquals(listOf(listOf(0, 1, 2), listOf(3), listOf(4)), plan().chunks(emptySet()).map { chunk -> chunk.map { it.id } })
        assertEquals(listOf(listOf(2), listOf(4)), plan().chunks(setOf(0, 1, 3)).map { chunk -> chunk.map { it.id } })
        val maker = PlanMaker()
        maker.tried(JSONArray(listOf(act("reframe"), act("mixtape"), act("add_text"))), report(went(true), went(true), went(true)))
        assertEquals(3, maker.plan("", emptyList()).chunks(emptySet()).size)
    }

    @Test
    fun theSameThingOverAndOverIsOneLine() {
        val maker = PlanMaker()
        maker.tried(JSONArray(listOf(act("set_keys", "a"), act("set_keys", "a"), act("shake", "a"), act("shake", "b"))), report(went(true), went(true), went(true), went(true)))
        assertEquals(listOf(2, 1, 1), maker.plan("", emptyList()).rows.map { it.size })
    }

    @Test
    fun whatIsSaidInTheVideoIsNotSentBack() {
        val plan = PlanMaker().plan("", listOf(act("cut_speech").put("cuts", JSONArray("[[1,2]]")).put("words", "a secret"), act("duck")))
        val told = plan.told(setOf(1))
        assertFalse("secret" in told.toString())
        assertEquals(1, told.getJSONArray("edit").length())
        assertEquals("a secret", plan.steps[0].action.getString("words"))
    }

    @Test
    fun clipsAreCalledAsTheyReallyAre() {
        val names = PlanNames()
        val plan = plan()
        // With the split left out the copy gets the name the split's half had.
        assertTrue(names.learn(plan.steps[0], null))
        assertTrue(names.learn(plan.steps[2], went(true, "a2")))
        assertFalse(names.learn(plan.steps[2], went(true, "a2")))
        assertEquals("a2", names.of(plan.steps[3].action).getString("clip"))
        assertEquals("a clip that was not made", names.of(plan.steps[1].action).getString("clip"))
        assertEquals("[\"a2\",\"c\"]", names.of(JSONObject().put("clips", JSONArray(listOf("b2", "c")))).getJSONArray("clips").toString())
    }
}
