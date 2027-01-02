// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import org.json.JSONArray
import org.json.JSONObject

/** One thing a plan would do. */
class PlanStep(
    /** Its place in the plan. */
    val id: Int,
    val action: JSONObject,
    /** Done by the engine's bridge, which tried it already; the rest are the app's own actions. */
    val engine: Boolean,
    /** The ids the clips it makes had when it was tried. */
    val makes: List<String> = emptyList(),
    /** Steps it cannot do without: they make the clip it is about, or the effect it turns. */
    val needs: Set<Int> = emptySet(),
) {
    val what: String get() = action.optString("do")
}

/** What a service proposes: nothing of it is done until the person says so, and they may leave some out. */
class Plan(val say: String, val steps: List<PlanStep>) {
    /** The steps as the card shows them: the same thing done over and over is one line. */
    val rows: List<List<PlanStep>> = buildList<MutableList<PlanStep>> {
        for (step in steps) {
            val last = lastOrNull()
            if (last != null && last.first().what == step.what && last.first().engine == step.engine && step.what in REPEATED) last += step else add(mutableListOf(step))
        }
    }

    /**
     * The steps left out once [ids] are switched: without a step go those
     * that need it, and with one come those it needs.
     */
    fun switched(off: Set<Int>, ids: Collection<Int>, on: Boolean): Set<Int> {
        val moved = ids.toMutableSet()
        // Needs only point back, so one pass in the right direction meets them all.
        if (on) for (step in steps.asReversed()) { if (step.id in moved) moved += step.needs }
        else for (step in steps) { if (step.needs.any { it in moved }) moved += step.id }
        return if (on) off - moved else off + moved
    }

    /** The chosen steps in the order they are done: the engine's in a row go together, being one step to undo; a whole edit goes alone. */
    fun chunks(off: Set<Int>): List<List<PlanStep>> = buildList<MutableList<PlanStep>> {
        for (step in steps) {
            if (step.id in off) continue
            val last = lastOrNull()?.last()
            if (last != null && last.engine && step.engine && last.what !in WHOLE && step.what !in WHOLE) this[lastIndex] += step else add(mutableListOf(step))
        }
    }

    /** What is chosen, for a service that is asked to change it. */
    fun told(off: Set<Int>): JSONObject {
        // Without the words the card shows: some are of what is said in the video.
        fun of(engine: Boolean) = JSONArray(steps.filter { it.id !in off && it.engine == engine }.map { step -> JSONObject(step.action.toString()).apply { SHOWN.forEach(::remove) } })
        return JSONObject().put("run_actions", of(true)).put("edit", of(false))
    }

    companion object {
        /** The styles that lay a whole edit out of what is there. */
        val WHOLE = setOf("mixtape", "football", "repeat_edit")
        /** Fields of the app's own actions that are only for the card. */
        val SHOWN = listOf("name", "words")
        private val REPEATED = setOf("move_clip", "trim_clip", "split_clip", "set_speed", "set_transform", "set_keys", "move_key", "remove_keys", "set_effect", "remove_effect", "move_effect", "set_effect_keys")
    }
}

/** A plan as it is put together: the engine's actions are tried as they come, and those that would work are kept. */
class PlanMaker {
    private class Kept(val action: JSONObject, val makes: List<String>)

    private val kept = ArrayList<Kept>()

    /** What to try: [more], after all that was kept, since one sees what those before it did. */
    fun trial(more: JSONArray): JSONArray {
        if (kept.size + more.length() > MOST) throw IllegalArgumentException("a plan holds at most $MOST of these actions, and ${kept.size} are in it")
        return JSONArray(kept.map { EditTools.engine(it.action) }).apply { for (i in 0 until more.length()) put(more.optJSONObject(i)?.let(EditTools::engine) ?: more.get(i)) }
    }

    /** Keeps those of [more] that worked in the [report] of their trial, or of doing them when [done]; the part of it that is about them. */
    fun tried(more: JSONArray, report: JSONObject, done: Boolean = false): JSONObject {
        val results = report.optJSONArray("actions") ?: JSONArray()
        val before = if (done) 0 else kept.size
        val about = JSONArray()
        for (i in 0 until more.length()) {
            val result = results.optJSONObject(before + i) ?: continue
            about.put(result)
            val action = more.optJSONObject(i) ?: continue
            if (result.optBoolean("ok")) kept += Kept(action, result.optJSONArray("clips").strings())
        }
        return if (done) report else JSONObject().put("planned", true).put("actions", about)
    }

    /** The clips that would be there by now, besides those that are. */
    val made: Set<String> get() = kept.flatMapTo(HashSet()) { it.makes }

    fun plan(say: String, own: List<JSONObject>): Plan {
        val steps = ArrayList<PlanStep>()
        val makers = HashMap<String, Int>()
        for (one in kept) {
            val needs = named(one.action).mapNotNull(makers::get).toMutableSet()
            // An effect is named by its place in the chain, which these change.
            if (one.action.has("index")) steps.filter { it.engine && it.what in CHAIN && named(it.action).any { id -> id in named(one.action) } }.mapTo(needs) { it.id }
            val step = PlanStep(steps.size, one.action, true, one.makes, needs)
            one.makes.forEach { makers[it] = step.id }
            steps += step
        }
        for (action in own) steps += PlanStep(steps.size, action, false, emptyList(), named(action).mapNotNull(makers::get).toSet())
        return Plan(say, steps)
    }

    companion object {
        /** What the engine takes at once. */
        const val MOST = 64
        private val CHAIN = setOf("add_effect", "remove_effect", "move_effect", "shake", "head_bump", "remove_head_bump", "motion_blur", "attach_effect")

        /** The clips an action is about. */
        fun named(action: JSONObject): Set<String> = buildSet {
            for (key in listOf("clip", "film", "pattern")) (action.opt(key) as? String)?.let(::add)
            addAll(action.optJSONArray("clips").strings())
        }
    }
}

/**
 * What the clips a plan makes are really called. The engine counts its ids
 * up, so with a step left out, or an edit made meanwhile, a clip gets
 * another id than it had when the plan was tried.
 */
class PlanNames {
    private val real = HashMap<String, String>()

    /** Takes in how [step] went; whether anything is called otherwise than was thought. */
    fun learn(step: PlanStep, result: JSONObject?): Boolean {
        val made = if (result?.optBoolean("ok") == true) result.optJSONArray("clips").strings() else emptyList()
        var news = false
        step.makes.forEachIndexed { index, planned ->
            // One that was not made is nobody: its old name may be another clip's by now.
            val now = if (made.size == step.makes.size) made[index] else GONE
            if ((real[planned] ?: planned) != now) news = true
            real[planned] = now
        }
        return news
    }

    /** [action] with the clips as they are really called. */
    fun of(action: JSONObject): JSONObject {
        val out = JSONObject(action.toString())
        for (key in listOf("clip", "film", "pattern")) (out.opt(key) as? String)?.let { id -> real[id]?.let { out.put(key, it) } }
        out.optJSONArray("clips")?.let { ids -> out.put("clips", JSONArray(ids.strings().map { real[it] ?: it })) }
        return out
    }

    private companion object {
        const val GONE = "a clip that was not made"
    }
}

private fun JSONArray?.strings(): List<String> = if (this == null) emptyList() else (0 until length()).mapNotNull { opt(it) as? String }
