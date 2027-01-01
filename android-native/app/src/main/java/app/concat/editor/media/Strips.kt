// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.media

import kotlin.math.max
import kotlin.math.min

/** One strip as asked for: the file, the stretch of it, how many pictures and how tall. */
data class StripKey(val file: String, val from: Double, val to: Double, val count: Int, val height: Int) {
    /** Which of the strip's pictures is nearest [at], a moment of the file. */
    fun pictureAt(at: Double): Int = if (to <= from) 0 else ((at - from) / (to - from) * count).toInt().coerceIn(0, count - 1)
}

/**
 * Of the strips [held], the one to show for [wanted] until its own is read:
 * one of the same file that covers the most of its stretch, and of those the
 * one with its pictures closest together. A clip just cut or trimmed so keeps
 * the pictures it had. None when no strip shows any of the stretch.
 */
fun standIn(wanted: StripKey, held: Iterable<StripKey>): StripKey? {
    var best: StripKey? = null
    var covers = 0.0
    for (strip in held) {
        if (strip.file != wanted.file || strip.height != wanted.height) continue
        val share = when {
            strip.from == wanted.from && strip.to == wanted.to -> 1.0
            wanted.to <= wanted.from -> 0.0
            else -> max(0.0, min(strip.to, wanted.to) - max(strip.from, wanted.from)) / (wanted.to - wanted.from)
        }
        if (share <= 0.0) continue
        val now = best
        if (now == null || share > covers + 1e-6 || (share > covers - 1e-6 && closeness(strip) > closeness(now))) {
            best = strip
            covers = share
        }
    }
    return best
}

/** Pictures to a second of the file. */
private fun closeness(strip: StripKey) = strip.count / (strip.to - strip.from).coerceAtLeast(1e-3)

/**
 * What waits to be read, the last asked for first: what was scrolled past
 * waits behind what is on the screen now. Past [most] the oldest is let go,
 * to be asked for again when it is next drawn.
 */
class Newest<K : Any>(private val most: Int) {
    private val waiting = LinkedHashSet<K>()

    /** Puts [key] at the front. */
    fun ask(key: K) {
        waiting.remove(key)
        waiting.add(key)
        if (waiting.size > most) waiting.remove(waiting.first())
    }

    /** Takes the one to read now; none when nothing waits. */
    fun next(): K? = waiting.lastOrNull()?.also { waiting.remove(it) }
}

/**
 * Files that would not read, and when one may be tried again: a phone short
 * of memory or a card being mounted refuses once and not for ever, and a
 * broken file is not read again at every frame drawn.
 */
class Refusals(private val now: () -> Long) {
    private class Refusal(val times: Int, val at: Long)

    private val all = HashMap<Any, Refusal>()

    fun add(key: Any) {
        all[key] = Refusal((all[key]?.times ?: 0) + 1, now())
    }

    /** Whether [key] is to be left alone for now: longer after each refusal, and after the fourth for good. */
    fun holds(key: Any): Boolean {
        val refusal = all[key] ?: return false
        return refusal.times >= 4 || now() - refusal.at < 4_000L * refusal.times * refusal.times
    }

    fun forget(key: Any) {
        all.remove(key)
    }
}
