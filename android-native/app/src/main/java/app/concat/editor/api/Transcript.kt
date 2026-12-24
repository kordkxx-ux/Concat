// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONArray
import org.json.JSONObject

/** Who listens for the words: a downloaded model (none finds only the pauses), and the language told (none is told by ear). */
data class Hearing(val model: String? = null, val language: String? = null) {
    fun into(request: JSONObject): JSONObject = request.apply {
        if (model != null) put("model", model)
        if (model != null && language != null) put("language", language)
    }
}

/** What counts as a pause: [shortest] seconds of quiet, and the [keep] seconds of it left in. */
data class PauseLength(val shortest: Double = 0.6, val keep: Double = 0.12)

enum class PieceKind { Word, Sound, Pause }

/** A word, a sound that is no word, or a pause: what a finger picks in the text. */
data class Piece(val id: String, val kind: PieceKind, val text: String, val start: Double, val end: Double, val filler: String?)

data class ScriptLine(val start: Double, val pieces: List<Piece>)

data class Total(val count: Int = 0, val seconds: Double = 0.0)

/** What to cut: pieces by id, every pause, and every filler of the kinds named. */
data class ScriptCut(val ids: Set<String> = emptySet(), val pauses: Boolean = false, val fillers: Set<String> = emptySet()) {
    val empty get() = ids.isEmpty() && !pauses && fillers.isEmpty()

    fun takes(piece: Piece): Boolean = piece.id in ids || (pauses && piece.kind == PieceKind.Pause) || (piece.filler != null && piece.filler in fillers)
}

/** `transcript.get`: what is said on the timeline, with its pauses. The ids are of this reading only: any edit makes others. */
class Script(
    val lines: List<ScriptLine>,
    val pauses: Total,
    val pauseSpans: List<Pair<Double, Double>>,
    val fillers: Map<String, Total>,
    val soundKnown: Boolean,
    /** Seconds of speech nobody has listened to for words. */
    val unheard: Double,
    /** The words are timed well enough to cut by them without listening. */
    val exact: Boolean,
) {
    val pieces: List<Piece> = lines.flatMap { it.pieces }
    val hasWords = pieces.any { it.kind == PieceKind.Word }

    /** Every piece from one to the other, whichever comes first. */
    fun between(one: String, other: String): Set<String> {
        val a = pieces.indexOfFirst { it.id == one }
        val b = pieces.indexOfFirst { it.id == other }
        if (a < 0 || b < 0) return emptySet()
        return pieces.subList(minOf(a, b), maxOf(a, b) + 1).mapTo(LinkedHashSet()) { it.id }
    }

    /** The piece said at [seconds]; none in a gap. */
    fun at(seconds: Double): Piece? {
        val after = pieces.binarySearch { if (it.start <= seconds) -1 else 1 }.let { -it - 1 }
        return pieces.getOrNull(after - 1)?.takeIf { seconds < it.end }
    }

    /** The stretches [cut] takes out, one for each run of pieces next to each other, in order. */
    fun spans(cut: ScriptCut): List<Pair<Double, Double>> {
        // With no words there are no lines for the pauses to stand in.
        if (pieces.isEmpty()) return if (cut.pauses) pauseSpans else emptyList()
        val spans = ArrayList<Pair<Double, Double>>()
        var from = 0.0
        var to: Double? = null
        for (piece in pieces) {
            val end = to
            if (cut.takes(piece)) {
                if (end == null) from = piece.start
                to = maxOf(end ?: piece.end, piece.end)
            } else if (end != null) {
                spans += from to end
                to = null
            }
        }
        to?.let { spans += from to it }
        return spans
    }

    /** Where the two sides of each stretch meet once [cut] took [removed] seconds: what to listen to after it. */
    fun joins(cut: ScriptCut, removed: Double): List<Double> {
        val spans = spans(cut)
        val meant = spans.sumOf { it.second - it.first }
        // The engine moves each end to a quieter moment, so its own sum says how far the later ones slid.
        val share = if (meant > 0) removed / meant else 1.0
        var before = 0.0
        return spans.map { (from, to) -> (from - before * share).also { before += to - from } }
    }

    companion object {
        /** The kinds of filler, as the engine names them. */
        val FILLERS = listOf("hesitation", "repeat", "phrase")

        fun from(json: JSONObject): Script = Script(
            lines = json.optJSONArray("lines").each { line ->
                ScriptLine(
                    line.optDouble("start"),
                    line.optJSONArray("pieces").each { piece ->
                        Piece(
                            id = piece.getString("id"),
                            kind = when (piece.optString("kind")) {
                                "pause" -> PieceKind.Pause
                                "sound" -> PieceKind.Sound
                                else -> PieceKind.Word
                            },
                            text = piece.optString("text"),
                            start = piece.optDouble("start"),
                            end = piece.optDouble("end"),
                            filler = piece.optString("filler").ifEmpty { null },
                        )
                    },
                )
            },
            pauses = total(json.optJSONObject("pauses")),
            pauseSpans = json.optJSONArray("pauseSpans")?.let { all ->
                (0 until all.length()).mapNotNull { all.optJSONArray(it) }.map { it.optDouble(0) to it.optDouble(1) }
            }.orEmpty(),
            fillers = json.optJSONObject("fillers").let { all -> FILLERS.associateWith { total(all?.optJSONObject(it)) } },
            soundKnown = json.optBoolean("soundKnown"),
            unheard = json.optDouble("unheard", 0.0),
            exact = json.optBoolean("exact"),
        )

        fun total(json: JSONObject?) = Total(json?.optInt("count") ?: 0, json?.optDouble("seconds", 0.0) ?: 0.0)
    }
}

/** A word of a caption, as whitespace parts them. */
data class CaptionWord(val text: String, val keyword: Boolean)

/** One caption on its lane: `captions.list`. */
data class Caption(
    val id: String,
    val laneId: String,
    val start: Double,
    val end: Double,
    val text: String,
    val words: List<CaptionWord>,
    /** `#rrggbb`, with an alpha after it when it has one; none when keywords look like the other words. */
    val keywordColor: String?,
) {
    companion object {
        fun from(json: JSONObject) = Caption(
            id = json.getString("id"),
            laneId = json.optString("laneId"),
            start = json.optDouble("start"),
            end = json.optDouble("end"),
            text = json.optString("text"),
            words = json.optJSONArray("words").each { CaptionWord(it.optString("text"), it.optBoolean("keyword")) },
            keywordColor = json.optString("keywordColor").ifEmpty { null },
        )
    }
}

/** `captions.edit`'s edits: those of one request are one undo step. */
object CaptionEdits {
    private fun op(name: String) = JSONObject().put("op", name)

    fun setText(id: String, text: String) = op("setText").put("id", id).put("text", text)
    fun split(id: String, atWord: Int) = op("split").put("id", id).put("atWord", atWord)
    fun merge(id: String) = op("merge").put("id", id)
    fun shift(id: String, seconds: Double) = op("shift").put("ids", JSONArray().put(id)).put("seconds", seconds)
    fun setKeyword(id: String, word: Int, on: Boolean) = op("setKeyword").put("id", id).put("word", word).put("on", on)
    fun setKeywordColor(lane: String, color: String?) = op("setKeywordColor").put("laneId", lane).apply { if (color != null) put("color", color) }
    fun replace(find: String, with: String, matchCase: Boolean, wholeWord: Boolean) =
        op("replace").put("find", find).put("with", with).put("matchCase", matchCase).put("wholeWord", wholeWord)
    fun delete(id: String) = op("delete").put("ids", JSONArray().put(id))

    /** A word marked or not. One marked shows no difference until its lane has a colour for such words, so it is given [color] with the mark. */
    fun mark(caption: Caption, word: Int, on: Boolean, color: String): List<JSONObject> =
        listOfNotNull(setKeyword(caption.id, word, on), setKeywordColor(caption.laneId, color).takeIf { on && caption.keywordColor == null })
}

private fun <T> JSONArray?.each(make: (JSONObject) -> T): List<T> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }.map(make)

private fun ask(method: String, path: String) = JSONObject().put("method", method).put("path", path)

private fun JSONObject.pause(pause: PauseLength) = put("pause", JSONObject().put("shortest", pause.shortest).put("keep", pause.keep))

/** Starts listening to everything on the timeline nobody listened to yet; the job's name. Ends in `transcript.done`. */
suspend fun ConcatApi.transcriptFind(path: String, hearing: Hearing): String =
    (request(hearing.into(ask("transcript.find", path))) as JSONObject).getString("job")

suspend fun ConcatApi.transcriptCancel(job: String) = request(JSONObject().put("method", "transcript.cancel").put("job", job))

suspend fun ConcatApi.transcript(path: String, hearing: Hearing, pause: PauseLength): Script =
    Script.from(request(hearing.into(ask("transcript.get", path)).pause(pause)) as JSONObject)

/** Cuts out of the video what [cut] names, one undo step; the project after it, and how much went. */
suspend fun ConcatApi.transcriptCut(path: String, hearing: Hearing, pause: PauseLength, cut: ScriptCut): Pair<ProjectView, Total> {
    val what = JSONObject().put("ids", JSONArray(cut.ids)).put("pauses", cut.pauses).put("fillers", JSONArray(cut.fillers))
    val reply = request(hearing.into(ask("transcript.cut", path)).pause(pause).put("cut", what)) as JSONObject
    return ProjectView.from(reply) to Script.total(reply.optJSONObject("removed"))
}

suspend fun ConcatApi.captions(path: String): List<Caption> = (request(ask("captions.list", path)) as? JSONArray).each(Caption::from).sortedBy { it.start }

/** The [edits] as one undo step; the project after them, and how many places were replaced. */
suspend fun ConcatApi.captionsEdit(path: String, edits: List<JSONObject>): Pair<ProjectView, Int> {
    val reply = request(ask("captions.edit", path).put("edits", JSONArray(edits))) as JSONObject
    return ProjectView.from(reply) to reply.optInt("replaced")
}
