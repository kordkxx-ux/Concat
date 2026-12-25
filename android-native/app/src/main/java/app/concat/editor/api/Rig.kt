// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.sin
import org.json.JSONObject

/**
 * Where a picture stands: its centre from the frame's in frame widths and
 * heights, its size over the fitted one, and its turn. The engine's own
 * `concat_core::rig::Stand`.
 */
data class Stand(val x: Double, val y: Double, val scale: Double, val rotation: Double) {
    companion object {
        val REST = Stand(0.0, 0.0, 1.0, 0.0)

        fun from(json: JSONObject?): Stand? = json?.let { Stand(it.optDouble("x", 0.0), it.optDouble("y", 0.0), it.optDouble("scale", 1.0), it.optDouble("rotation", 0.0)) }
    }
}

/**
 * What everything that moves a clip from outside it comes to at one moment:
 * a turn, one size both ways and a shift, about the frame's centre, in frame
 * heights both ways. The box on the preview is drawn through it, and a
 * finger's place is brought [back] through it to the clip's own numbers.
 */
class Carry(val scale: Double, val turn: Double, private val dx: Double, private val dy: Double) {
    /** Nothing moves the clip but itself. */
    val still: Boolean get() = abs(scale - 1) < 1e-9 && abs(turn) < 1e-9 && abs(dx) < 1e-9 && abs(dy) < 1e-9

    /** Where a point goes, [x] and [y] from the frame's centre in its heights. */
    fun there(x: Double, y: Double): Pair<Double, Double> {
        val r = Math.toRadians(turn)
        return Pair(scale * (x * cos(r) - y * sin(r)) + dx, scale * (x * sin(r) + y * cos(r)) + dy)
    }

    /** The point that goes to [x], [y]. */
    fun back(x: Double, y: Double): Pair<Double, Double> {
        val r = Math.toRadians(-turn)
        val (px, py) = Pair((x - dx) / scale, (y - dy) / scale)
        return Pair(px * cos(r) - py * sin(r), px * sin(r) + py * cos(r))
    }

    /** This one, and then [next]. */
    fun then(next: Carry): Carry {
        val (x, y) = next.there(dx, dy)
        return Carry(scale * next.scale, turn + next.turn, x, y)
    }

    companion object {
        val NONE = Carry(1.0, 0.0, 0.0, 0.0)
        private const val LEAST = 1e-4
        private const val MOST = 50.0

        /** What a parent does that stood at [from] when it was tied to and stands at [to] now: `Stand::carried`. */
        fun parent(from: Stand, to: Stand, aspect: Double): Carry {
            val scale = (to.scale / from.scale.coerceAtLeast(LEAST)).coerceIn(LEAST, MOST)
            val turn = to.rotation - from.rotation
            val (x, y) = Carry(scale, turn, 0.0, 0.0).there(from.x * aspect, from.y)
            return Carry(scale, turn, to.x * aspect - x, to.y - y)
        }

        /** What a camera at [camera] does to a clip [depth] behind the frame: `Stand::seen`. */
        fun camera(camera: Stand, depth: Double, aspect: Double): Carry {
            val away = (1 + depth).coerceAtLeast(0.05)
            val near = 1 / camera.scale.coerceAtLeast(LEAST) + away - 1
            val scale = if (near > away / MOST) (away / near).coerceAtLeast(LEAST) else MOST
            val (x, y) = Carry(scale, -camera.rotation, 0.0, 0.0).there(camera.x / away * aspect, camera.y / away)
            return Carry(scale, -camera.rotation, -x, -y)
        }

        /**
         * What moves [clip] from outside it with the playhead at [position]:
         * the clips it is tied to, nearest first, then the cameras on the
         * lanes over it. [fitted] is a clip's size in frames once fitted.
         */
        fun of(view: ProjectView, clip: Clip, position: Double, fitted: (Clip) -> Pair<Double, Double>): Carry {
            val aspect = view.width.toDouble() / view.height.coerceAtLeast(1)
            var carry = NONE
            var at = clip
            for (step in 0 until view.clips.size) {
                val parent = view.clip(at.parent) ?: break
                carry = carry.then(parent(at.rest ?: Stand.REST, parent.standAt(position, fitted(parent), aspect), aspect))
                at = parent
            }
            for (camera in view.camerasOver(clip, position)) {
                carry = carry.then(camera(camera.standAt(position, 1.0 to 1.0, aspect), clip.depth, aspect))
            }
            return carry
        }
    }
}

/** The cameras that film [clip] at [position], lowest first. */
fun ProjectView.camerasOver(clip: Clip, position: Double): List<Clip> {
    val lane = tracks.indexOfFirst { it.id == clip.trackId }
    return tracks.withIndex().filter { (index, track) -> index > lane && track.visible }.flatMap { (_, track) ->
        clips.filter { it.kind == ClipKind.Camera && it.trackId == track.id && position >= it.start && position < it.end }
    }
}

/** Where the clip stands by its own numbers, its keyframes read past its ends as what is tied to it reads them: `Mover::stand_at`. */
fun Clip.standAt(position: Double, fitted: Pair<Double, Double>, aspect: Double): Stand {
    val at = (position - start) / duration.coerceAtLeast(1e-6)
    val placement = Placement(
        placed(Placed.Scale, at), placed(Placed.X, at), placed(Placed.Y, at), placed(Placed.Turn, at), stretchX, stretchY, anchorX, anchorY,
    )
    val (dx, dy) = placement.pivotShift(fitted.first * aspect, fitted.second)
    return Stand(placement.offsetX + dx / aspect, placement.offsetY + dy, placement.scale, placement.rotation)
}

/** The clips [clip] can be tied to: those with a picture on screen while it is, but for the ones it moves itself. */
fun ProjectView.parentsFor(clip: Clip): List<Clip> = clips.filter { other ->
    other.id != clip.id && other.placeable && other.start < clip.end && other.end > clip.start && !moves(clip.id, other)
}

private fun ProjectView.moves(id: String, other: Clip): Boolean {
    var at: Clip? = other
    for (step in 0..clips.size) {
        val now = at ?: return false
        if (now.id == id) return true
        at = clip(now.parent)
    }
    return true
}

/** A camera move put on in one tap: what the camera's numbers are at its start and at its end. */
enum class CameraMove(val from: Stand, val to: Stand) {
    In(Stand.REST, Stand(0.0, 0.0, 1.35, 0.0)),
    Out(Stand(0.0, 0.0, 1.35, 0.0), Stand.REST),
    Right(Stand(-0.1, 0.0, 1.25, 0.0), Stand(0.1, 0.0, 1.25, 0.0)),
    Left(Stand(0.1, 0.0, 1.25, 0.0), Stand(-0.1, 0.0, 1.25, 0.0)),
    Up(Stand(0.0, 0.1, 1.25, 0.0), Stand(0.0, -0.1, 1.25, 0.0)),
    Down(Stand(0.0, -0.1, 1.25, 0.0), Stand(0.0, 0.1, 1.25, 0.0)),
    Roll(Stand(0.0, 0.0, 1.35, -6.0), Stand(0.0, 0.0, 1.35, 6.0));

    /** The edits that make [camera] move so, in place of what it did. */
    fun commands(camera: Clip): List<JSONObject> = still(camera) + listOf(
        Triple(Placed.X, from.x, to.x), Triple(Placed.Y, from.y, to.y), Triple(Placed.Scale, from.scale, to.scale), Triple(Placed.Turn, from.rotation, to.rotation),
    ).flatMap { (what, first, last) ->
        when {
            first != last -> listOf(
                Commands.setClipKey(camera.id, what.id, 0.0, first),
                Commands.setClipKey(camera.id, what.id, 1.0, last, KeyEase.BOTH),
            )
            first != what.rest -> listOf(Commands.setClipTransform(camera.id, mapOf(what.id to first)))
            else -> emptyList()
        }
    }

    /** Whether [camera] moves so now. */
    fun on(camera: Clip): Boolean = listOf(0.0 to from, 1.0 to to).all { (at, stand) ->
        listOf(Placed.X to stand.x, Placed.Y to stand.y, Placed.Scale to stand.scale, Placed.Turn to stand.rotation).all { (what, value) -> abs(camera.placed(what, at) - value) < 1e-3 }
    }

    companion object {
        private val NUMBERS = listOf(Placed.X, Placed.Y, Placed.Scale, Placed.Turn)

        /** The camera back at rest, its keyframes gone. */
        fun still(camera: Clip): List<JSONObject> =
            NUMBERS.filter { !camera.tracks[it.id].isNullOrEmpty() }.map { Commands.clearClipKeys(camera.id, it.id) } +
                Commands.setClipTransform(camera.id, NUMBERS.associate { it.id to it.rest })
    }
}
