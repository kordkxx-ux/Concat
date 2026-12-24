// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONArray
import org.json.JSONObject

/**
 * Motion tracking: what is asked of the engine and what it answers. Places
 * are shares of the timeline's frame, which is what the preview shows, and
 * times are the timeline's seconds.
 */
object Follow {
    /** How large a thing pointed at may be, a share of the frame's shorter side. */
    val SIZES = 0.04..0.8

    /** What is to be followed: a spot of some size, or a head; [placed] once a finger has shown where. */
    data class Aim(val head: Boolean = false, val x: Double = 0.5, val y: Double = 0.5, val size: Double = 0.18, val placed: Boolean = false) {
        fun movedBy(dx: Double, dy: Double, grown: Double = 1.0) = at(x + dx, y + dy).copy(size = (size * grown).coerceIn(SIZES))
        fun at(x: Double, y: Double) = copy(x = x.coerceIn(0.0, 1.0), y = y.coerceIn(0.0, 1.0), placed = true)

        /** The engine's `target`; a head nobody pointed at is the largest there is. */
        fun target(): JSONObject = when {
            !head -> JSONObject().put("kind", "point").put("x", x).put("y", y).put("size", size)
            placed -> JSONObject().put("kind", "head").put("x", x).put("y", y)
            else -> JSONObject().put("kind", "head")
        }
    }

    /** Where the thing is at a moment, shown by hand. */
    data class Fix(val time: Double, val x: Double, val y: Double) {
        fun json(): JSONObject = JSONObject().put("time", time).put("x", x).put("y", y)
    }

    data class Gap(val from: Double, val to: Double)

    /** Where the thing is at a frame, and how large. */
    data class Spot(val time: Double, val x: Double, val y: Double, val width: Double, val height: Double, val rotation: Double)

    /** What a following found, and what it was asked, so it can be asked again put right. */
    data class Found(val id: String, val seen: Double, val lost: List<Gap>, val path: List<Spot>, val aim: Aim, val at: Double, val fixes: List<Fix>, val shape: String) {
        /** Where it is at [time], between the frames known; none while it is not seen. */
        fun spotAt(time: Double): Spot? {
            if (path.isEmpty() || lost.any { time >= it.from - EDGE && time < it.to - EDGE }) return null
            val next = path.binarySearchBy(time) { it.time }.let { if (it >= 0) it else -it - 1 }
            val (a, b) = (path.getOrNull(next - 1) ?: path.first()) to (path.getOrNull(next) ?: path.last())
            val part = if (b.time > a.time) ((time - a.time) / (b.time - a.time)).coerceIn(0.0, 1.0) else 0.0
            fun mix(of: (Spot) -> Double) = of(a) + (of(b) - of(a)) * part
            return Spot(time, mix(Spot::x), mix(Spot::y), mix(Spot::width), mix(Spot::height), mix(Spot::rotation))
        }

        /** The place seen nearest to [time]: where to begin putting it right. */
        fun nearest(time: Double): Spot? = path.minByOrNull { kotlin.math.abs(it.time - time) }

        /** The places within [reach] seconds of [time], a line for each stretch it is seen in. */
        fun trail(time: Double, reach: Double): List<List<Spot>> {
            val lines = ArrayList<MutableList<Spot>>()
            var last: Spot? = null
            for (spot in path) {
                if (spot.time < time - reach || spot.time > time + reach) continue
                val before = last
                if (before == null || lost.any { it.from < spot.time && it.to > before.time }) lines += ArrayList<Spot>()
                lines.last() += spot
                last = spot
            }
            return lines
        }

        /** [fixes] with one more, which takes the place of any at the same moment. */
        fun fixed(fix: Fix): List<Fix> = (fixes.filter { kotlin.math.abs(it.time - fix.time) > EDGE } + fix).sortedBy { it.time }
    }

    fun found(json: JSONObject, aim: Aim, at: Double, fixes: List<Fix>, shape: String) = Found(
        id = json.optString("id"),
        seen = json.optDouble("seen", 0.0),
        lost = json.optJSONArray("lost")?.objects().orEmpty().map { Gap(it.optDouble("from"), it.optDouble("to")) },
        path = json.optJSONArray("path")?.objects().orEmpty()
            .map { Spot(it.optDouble("time"), it.optDouble("x"), it.optDouble("y"), it.optDouble("width"), it.optDouble("height"), it.optDouble("rotation", 0.0)) },
        aim = aim, at = at, fixes = fixes, shape = shape,
    )

    /** What moves a clip's picture on the frame: a path found is right on the preview while this is the same. */
    fun shapeOf(clip: Clip): String = listOf(
        clip.mediaId, clip.start, clip.duration, clip.sourceStart, clip.speed, clip.speedCurve, clip.scale, clip.offsetX, clip.offsetY, clip.rotation,
        clip.stretchX, clip.stretchY, clip.anchorX, clip.anchorY, clip.flipH, clip.crop?.toString(), clip.tracks - "opacity",
    ).joinToString("|")

    private fun shows(clip: Clip) = clip.kind == ClipKind.Video || clip.kind == ClipKind.Image

    /** The videos and pictures on screen at [time] that can be looked at, the lowest first: that is what is filmed, and the rest lies over it. */
    fun films(view: ProjectView, time: Double): List<Clip> {
        val order = view.tracks.map { it.id }
        val here = view.clips.filter { shows(it) && time >= it.start && time < it.end }.sortedBy { order.indexOf(it.trackId) }
        // Nothing goes anywhere in a still picture, so one is offered only where there is no video.
        return here.filter { it.kind == ClipKind.Video }.ifEmpty { here }
    }

    /** What can go along with something in [film]: whatever is over it and on screen with it, but for captions, which are many and have a place of their own. */
    fun riders(view: ProjectView, film: Clip): List<Clip> {
        val order = view.tracks.map { it.id }
        val under = order.indexOf(film.trackId)
        val captions = view.tracks.filter { it.captions != null }.map { it.id }.toSet()
        return view.clips.filter {
            it.id != film.id && it.trackId !in captions && (shows(it) || it.kind == ClipKind.Text || it.kind == ClipKind.Shape) &&
                order.indexOf(it.trackId) > under && it.start < film.end && it.end > film.start
        }
    }

    enum class Lost(val word: String) { Glide("glide"), Hold("hold"), Hide("hide") }

    /** How a clip goes along. */
    data class Ride(val scale: Boolean = true, val rotation: Boolean = true, val snap: Boolean = false, val lost: Lost = Lost.Glide, val smooth: Double? = null) {
        fun action(clip: String, film: String, track: String, at: Double?, over: Boolean = false): JSONObject = JSONObject()
            .put("do", "attach").put("clip", clip).put("to", film).put("track", track)
            .put("scale", scale).put("rotation", rotation).put("snap", snap || over).put("lost", lost.word)
            .apply {
                if (over) put("dy", OVER)
                if (smooth != null) put("smooth", smooth)
                if (at != null) put("at", at)
            }
    }

    /** An effect of the catalogue offered for a place, and the knob its strength turns. */
    class Spell(val id: String, val name: String, val knob: String, val low: Double, val high: Double, val rest: Double)

    val SPELLS = listOf(
        Spell("concat.pixelate", "Pixelate", "size", 4.0, 64.0, 28.0),
        Spell("concat.gaussian-blur", "Gaussian Blur", "radius", 2.0, 50.0, 24.0),
        Spell("concat.glow", "Glow", "amount", 10.0, 100.0, 60.0),
        Spell("concat.exposure", "Exposure", "stops", -3.0, 3.0, 1.0),
        Spell("concat.sharpen", "Sharpen", "amount", 0.2, 3.0, 1.5),
    )

    /** How an effect works on the thing alone. */
    data class Cast(val spell: Spell, val strength: Double = spell.rest, val square: Boolean = false, val outside: Boolean = false, val grow: Double = 1.3, val lost: Lost = Lost.Glide) {
        fun action(film: String, track: String): JSONObject = JSONObject()
            .put("do", "attach_effect").put("clip", film).put("track", track).put("effect", spell.id)
            .put("params", JSONObject().put(spell.knob, strength))
            .put("shape", if (square) "rectangle" else "circle").put("outside", outside).put("grow", grow).put("lost", lost.word)
    }

    fun words(text: String, film: Clip): JSONObject = JSONObject().put("do", "add_text").put("text", text).put("start", film.start).put("end", film.end)

    fun request(path: String, clip: String, aim: Aim, at: Double, fixes: List<Fix>): JSONObject = JSONObject()
        .put("method", "clips.track").put("path", path).put("clipId", clip).put("target", aim.target()).put("at", at).put("space", "frame")
        .put("fixes", JSONArray().apply { fixes.forEach { put(it.json()) } })

    /** Over the thing: a height of it up from its middle. */
    private const val OVER = -1.0
    /** Two moments closer than this are the same frame's. */
    private const val EDGE = 1e-3
}
