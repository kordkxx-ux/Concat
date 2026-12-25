// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import app.concat.editor.api.Piece
import app.concat.editor.api.PieceKind
import app.concat.editor.api.Script
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

/** The video's text as a service is told it: every piece by a number, which is what it cuts by. */
object Spoken {
    /** [words] false tells how much there is and nothing of what is said. */
    fun told(script: Script, words: Boolean): String {
        val out = JSONObject()
            .put("pauses", JSONObject().put("count", script.pauses.count).put("seconds", script.pauses.seconds))
            .put("fillers", JSONObject().apply { for ((kind, total) in script.fillers) put(kind, total.count) })
        if (!script.hasWords) return out.put("text", "No words are known: there is no speech, or no speech model on the phone. Only the pauses can be cut.").toString()
        if (!words) return out.put("text", "The person has not allowed what is said to be sent. Pauses and fillers can still be cut.").toString()
        var number = 0
        val text = script.lines.joinToString("\n") { line ->
            seconds(line.start) + " " + line.pieces.joinToString(" ") { piece ->
                "${number++}:" + when (piece.kind) {
                    PieceKind.Pause -> "(pause ${seconds(piece.end - piece.start)})"
                    PieceKind.Sound -> "(sound)"
                    PieceKind.Word -> piece.text
                }
            }
        }
        return out.put("text", text).toString()
    }

    /** `[[3, 7], [12, 12]]` as the numbers of the pieces: what is no range of this text is left out. */
    fun ranges(given: JSONArray?, script: Script): List<IntRange> = (0 until (given?.length() ?: 0)).mapNotNull { i ->
        val pair = given?.optJSONArray(i) ?: return@mapNotNull null
        val from = pair.optInt(0, -1)
        val to = pair.optInt(1, from)
        if (from < 0 || to < from || to >= script.pieces.size) null else from..to
    }

    /**
     * The pieces of [now] that were [ranges] of [then]: any edit gives every
     * piece another id, so each is found again as the same word said the
     * same time over. None when the text is no longer the same there.
     */
    fun again(then: Script, now: Script, ranges: List<IntRange>): Set<String>? {
        val wanted = ranges.flatten().toSet()
        val before = HashMap<Pair<PieceKind, String>, Int>()
        val picked = HashSet<Triple<PieceKind, String, Int>>()
        then.pieces.forEachIndexed { index, piece ->
            val nth = before.merge(piece.key(), 1, Int::plus) ?: 1
            if (index in wanted) picked += Triple(piece.kind, piece.text, nth)
        }
        val after = HashMap<Pair<PieceKind, String>, Int>()
        val found = now.pieces.filter { piece -> Triple(piece.kind, piece.text, after.merge(piece.key(), 1, Int::plus) ?: 1) in picked }.mapTo(LinkedHashSet()) { it.id }
        // As many of each as there were, or the count says nothing about which one it is.
        val same = picked.all { (kind, text, _) -> before[kind to text] == after[kind to text] }
        return found.takeIf { same && it.size == picked.size }
    }

    private fun Piece.key() = kind to text
    private fun seconds(value: Double) = String.format(Locale.ROOT, "%.1fs", value)
}
