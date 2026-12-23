// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin

/**
 * How a keyframe is approached from the one before it: a cubic from (0, 0)
 * to (1, 1) by two points, as the engine's `concat_core::animate::Ease`.
 */
data class KeyEase(val x1: Double, val y1: Double, val x2: Double, val y2: Double) {
    val linear: Boolean get() = abs(x1 - y1) < 1e-6 && abs(x2 - y2) < 1e-6

    /** The share of the way there at [t] of the time: the engine's own solver, step for step, so a box drawn here sits on the picture drawn there. */
    fun apply(t: Double): Double {
        val x = t.coerceIn(0.0, 1.0)
        if (linear) return x
        var at = x
        for (i in 0 until 8) {
            val error = axis(x1, x2, at) - x
            if (abs(error) < 1e-7) return axis(y1, y2, at)
            val slope = slope(x1, x2, at)
            if (abs(slope) < 1e-9) break
            at -= error / slope
        }
        var low = 0.0
        var high = 1.0
        at = x
        for (i in 0 until 32) {
            val here = axis(x1, x2, at)
            if (abs(here - x) < 1e-7) break
            if (here > x) high = at else low = at
            at = (low + high) / 2
        }
        return axis(y1, y2, at)
    }

    private fun axis(p1: Double, p2: Double, t: Double): Double {
        val u = 1 - t
        return 3 * u * u * t * p1 + 3 * u * t * t * p2 + t * t * t
    }

    private fun slope(p1: Double, p2: Double, t: Double): Double {
        val u = 1 - t
        return 3 * u * u * p1 + 6 * u * t * (p2 - p1) + 3 * t * t * (1 - p2)
    }

    /** One of the two points somewhere else: 0 leaves the keyframe before, 1 arrives at this one. The other stays. */
    fun with(point: Int, x: Double, y: Double): KeyEase = if (point == 0) copy(x1 = x, y1 = y) else copy(x2 = x, y2 = y)

    fun x(point: Int): Double = if (point == 0) x1 else x2
    fun y(point: Int): Double = if (point == 0) y1 else y2

    companion object {
        val LINEAR = KeyEase(0.0, 0.0, 1.0, 1.0)
        val IN = KeyEase(0.42, 0.0, 1.0, 1.0)
        val OUT = KeyEase(0.0, 0.0, 0.58, 1.0)
        val BOTH = KeyEase(0.42, 0.0, 0.58, 1.0)

        /** Nearly there at once, then settling: a velocity edit's own. */
        val SNAP = KeyEase(0.16, 1.0, 0.3, 1.0)

        /** Past the mark and back. */
        val OVERSHOOT = KeyEase(0.34, 1.56, 0.64, 1.0)
    }
}

/**
 * Where a [KeyEase] is on a drawing [width] by [height], [pad] in from its
 * sides, and what a finger there makes of it. Time goes across, the share
 * of the way up, with room under 0 and over 1 for a curve that goes past.
 */
class CurveBoard(width: Float, height: Float, private val pad: Float) {
    private val wide = (width - 2 * pad).coerceAtLeast(1f)
    private val high = (height - 2 * pad).coerceAtLeast(1f)

    fun x(share: Double): Float = pad + (share * wide).toFloat()
    fun y(share: Double): Float = pad + ((MOST - share.coerceIn(LEAST, MOST)) / (MOST - LEAST) * high).toFloat()

    /** The point of [ease] a finger at ([atX], [atY]) takes hold of: the nearer one, within [reach]; null for neither. */
    fun near(ease: KeyEase, atX: Float, atY: Float, reach: Float): Int? =
        (0..1).map { it to hypot(x(ease.x(it)) - atX, y(ease.y(it)) - atY) }.filter { it.second <= reach }.minByOrNull { it.second }?.first

    /**
     * [from] with its [point] moved as far as the finger has gone since it
     * came down, so the point does not jump under it. Time stays between
     * the two keyframes, or it would run backwards; the start and the end
     * are easy to come back to.
     */
    fun pulled(from: KeyEase, point: Int, goneX: Float, goneY: Float): KeyEase {
        val x = (from.x(point) + goneX / wide).coerceIn(0.0, 1.0)
        val y = (from.y(point).coerceIn(LEAST, MOST) - goneY / high * (MOST - LEAST)).coerceIn(LEAST, MOST)
        val held = listOf(0.0, 1.0).firstOrNull { abs(y - it) < CATCH } ?: y
        return from.with(point, thousandth(x), thousandth(held))
    }

    private fun thousandth(value: Double) = Math.round(value * 1000) / 1000.0

    companion object {
        const val LEAST = -0.6
        const val MOST = 1.6
        private const val CATCH = 0.03
    }
}

/** One keyframe: where in the clip (0..1), the value there, and how it is come to. */
data class ClipKey(val at: Double, val value: Double, val ease: KeyEase = KeyEase.LINEAR)

/** The value at [at], as `Track::value_at` has it: the first key's before it, the last's after it, eased between. */
fun List<ClipKey>.valueAt(at: Double, rest: Double): Double {
    val first = firstOrNull() ?: return rest
    if (at <= first.at) return first.value
    for (i in 1 until size) {
        val a = this[i - 1]
        val b = this[i]
        if (at <= b.at) {
            if (b.at <= a.at) return b.value
            return a.value + (b.value - a.value) * b.ease.apply((at - a.at) / (b.at - a.at))
        }
    }
    return last().value
}

/** A number of the picture's placement, by the engine's name for it, and how far it goes. */
enum class Placed(val id: String, val least: Double, val most: Double, val rest: Double) {
    X("offsetX", -3.0, 3.0, 0.0),
    Y("offsetY", -3.0, 3.0, 0.0),
    Scale("scale", 0.05, 8.0, 1.0),
    Wide("stretchX", 0.1, 10.0, 1.0),
    Tall("stretchY", 0.1, 10.0, 1.0),
    Turn("rotation", -3600.0, 3600.0, 0.0),
    Opacity("opacity", 0.0, 1.0, 1.0),
}

/**
 * Where a picture is at one moment. [anchorX] and [anchorY] name the point
 * the scale and the turn leave where it is, from the centre, as shares of
 * the fitted picture; 0.5 is an edge.
 */
data class Placement(
    val scale: Double,
    val offsetX: Double,
    val offsetY: Double,
    val rotation: Double,
    val stretchX: Double = 1.0,
    val stretchY: Double = 1.0,
    val anchorX: Double = 0.0,
    val anchorY: Double = 0.0,
) {
    operator fun get(what: Placed): Double = when (what) {
        Placed.X -> offsetX
        Placed.Y -> offsetY
        Placed.Scale -> scale
        Placed.Wide -> stretchX
        Placed.Tall -> stretchY
        Placed.Turn -> rotation
        Placed.Opacity -> 1.0
    }

    /** What is different in [next], by name: what a gesture changed. */
    fun changesTo(next: Placement): Map<Placed, Double> =
        Placed.entries.filter { it != Placed.Opacity && abs(this[it] - next[it]) > 1e-9 }.associateWith { next[it] }

    /**
     * How far the centre goes from where the offset alone has it, for a
     * picture [width] by [height] once fitted: `Transform::pivot_shift`.
     */
    fun pivotShift(width: Double, height: Double): Pair<Double, Double> {
        val ax = anchorX * width
        val ay = anchorY * height
        val sx = ax * scale * stretchX
        val sy = ay * scale * stretchY
        val turn = Math.toRadians(rotation)
        return Pair(ax - (sx * cos(turn) - sy * sin(turn)), ay - (sx * sin(turn) + sy * cos(turn)))
    }

    /**
     * The same picture in the same place, turned and scaled about another
     * point from here on: the offset takes up what the move of the anchor
     * would have done. [width] and [height] are the fitted picture's, and
     * [frameWidth] and [frameHeight] the frame's, in one unit.
     */
    fun anchoredAt(x: Double, y: Double, width: Double, height: Double, frameWidth: Double, frameHeight: Double): Placement {
        val before = pivotShift(width, height)
        val moved = copy(anchorX = x.coerceIn(-1.0, 1.0), anchorY = y.coerceIn(-1.0, 1.0))
        val after = moved.pivotShift(width, height)
        return moved.copy(
            offsetX = offsetX + (before.first - after.first) / frameWidth,
            offsetY = offsetY + (before.second - after.second) / frameHeight,
        )
    }

    companion object {
        /** Where [clip] is with the playhead at [position]: its keyframes' own, where it has them. */
        fun of(clip: Clip, position: Double): Placement {
            val at = clip.shareAt(position)
            fun now(what: Placed) = clip.placed(what, at)
            return Placement(
                now(Placed.Scale), now(Placed.X), now(Placed.Y), now(Placed.Turn), now(Placed.Wide), now(Placed.Tall),
                clip.anchorX, clip.anchorY,
            )
        }
    }
}

/** How far into the clip [position] is, 0..1. */
fun Clip.shareAt(position: Double): Double = ((position - start) / duration.coerceAtLeast(1e-6)).coerceIn(0.0, 1.0)

/** One number of the placement at [at] of the clip: its keyframes' line, or the number it is set to. */
fun Clip.placed(what: Placed, at: Double): Double = tracks[what.id].orEmpty().valueAt(
    at,
    when (what) {
        Placed.X -> offsetX
        Placed.Y -> offsetY
        Placed.Scale -> scale
        Placed.Wide -> stretchX
        Placed.Tall -> stretchY
        Placed.Turn -> rotation
        Placed.Opacity -> opacity
    },
)
