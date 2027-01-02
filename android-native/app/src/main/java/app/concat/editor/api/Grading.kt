// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.pow
import kotlin.math.sqrt

/** One point of a tone curve, both ways of the unit square. */
data class TonePoint(val x: Double, val y: Double)

/**
 * The tone curves of `concat.adjust` as its knobs hold them: `<key>.<n>.x`
 * and `.y`, at most eight points, none for the straight line. The line
 * between the points is the shader's own sum, so what is drawn here is what
 * is done to the picture.
 */
object Curves {
    val KEYS = listOf("luma", "red", "green", "blue")
    const val MOST = 8
    private val STRAIGHT = listOf(TonePoint(0.0, 0.0), TonePoint(1.0, 1.0))
    /** How near two points may come along the curve. */
    private const val APART = 0.02

    /** The curve's points from black to white; its two ends for a straight one. */
    fun points(params: Map<String, Double>, key: String): List<TonePoint> {
        val stored = (0 until MOST).mapNotNull { n ->
            val x = params["$key.$n.x"] ?: return@mapNotNull null
            val y = params["$key.$n.y"] ?: return@mapNotNull null
            TonePoint(x.coerceIn(0.0, 1.0), y.coerceIn(0.0, 1.0))
        }.sortedBy { it.x }
        return if (stored.size < 2) STRAIGHT else stored
    }

    /** The knobs with the curve through [points]; the straight line leaves none. */
    fun put(params: Map<String, Double>, key: String, points: List<TonePoint>): Map<String, Double> {
        val out = params.filterKeysNot { it.startsWith("$key.") }.toMutableMap()
        if (points.size >= 2 && points != STRAIGHT) {
            points.take(MOST).forEachIndexed { n, one ->
                out["$key.$n.x"] = one.x
                out["$key.$n.y"] = one.y
            }
        }
        return out
    }

    fun bent(params: Map<String, Double>, key: String): Boolean = points(params, key) != STRAIGHT

    /** A point more, on the line at [x]; null when there are enough or one is there. Its number with the points. */
    fun add(points: List<TonePoint>, x: Double): Pair<List<TonePoint>, Int>? {
        if (points.size >= MOST || points.any { abs(it.x - x) < APART }) return null
        val at = points.count { it.x < x }
        return points.toMutableList().apply { add(at, TonePoint(x, value(points, x).coerceIn(0.0, 1.0))) } to at
    }

    /** Point [at] moved, kept between its neighbours. */
    fun move(points: List<TonePoint>, at: Int, x: Double, y: Double): List<TonePoint> {
        val low = if (at == 0) 0.0 else points[at - 1].x + APART
        val high = if (at == points.lastIndex) 1.0 else points[at + 1].x - APART
        return points.toMutableList().apply { this[at] = TonePoint(x.coerceIn(low, maxOf(low, high)), y.coerceIn(0.0, 1.0)) }
    }

    /** Point [at] taken off; the two that are left at last stay. */
    fun remove(points: List<TonePoint>, at: Int): List<TonePoint> =
        if (points.size <= 2 || at !in points.indices) points else points.filterIndexed { i, _ -> i != at }

    /** The slope the curve leaves each point at: Fritsch and Carlson's, as `monotone_slopes` in the engine. */
    private fun slopes(points: List<TonePoint>): DoubleArray {
        val n = points.size
        val secants = DoubleArray(n - 1) { (points[it + 1].y - points[it].y) / (points[it + 1].x - points[it].x).coerceAtLeast(1e-9) }
        val out = DoubleArray(n)
        out[0] = secants[0]
        out[n - 1] = secants[n - 2]
        for (k in 1 until n - 1) out[k] = if (secants[k - 1] * secants[k] > 0) (secants[k - 1] + secants[k]) / 2 else 0.0
        for (k in 0 until n - 1) {
            if (secants[k] == 0.0) {
                out[k] = 0.0
                out[k + 1] = 0.0
                continue
            }
            val a = out[k] / secants[k]
            val b = out[k + 1] / secants[k]
            val length = hypot(a, b)
            if (length > 3) {
                out[k] = 3 / length * a * secants[k]
                out[k + 1] = 3 / length * b * secants[k]
            }
        }
        return out
    }

    /** What the curve makes of [level]. */
    fun value(points: List<TonePoint>, level: Double): Double = line(points)(level)

    /** The curve as a sum to ask many levels of. */
    fun line(points: List<TonePoint>): (Double) -> Double {
        val slope = slopes(points)
        return { level ->
            val x = level.coerceIn(0.0, 1.0)
            when {
                x <= points.first().x -> points.first().y
                x >= points.last().x -> points.last().y
                else -> {
                    val i = (1 until points.size).first { x < points[it].x } - 1
                    val a = points[i]
                    val b = points[i + 1]
                    val h = (b.x - a.x).coerceAtLeast(1e-6)
                    val s = (x - a.x) / h
                    val s2 = s * s
                    val s3 = s2 * s
                    (2 * s3 - 3 * s2 + 1) * a.y + (s3 - 2 * s2 + s) * h * slope[i] + (3 * s2 - 2 * s3) * b.y + (s3 - s2) * h * slope[i + 1]
                }
            }
        }
    }

    private fun tone(vararg at: Pair<Double, Double>) = at.map { TonePoint(it.first, it.second) }

    /** Shapes to start from, for the curve of brightness. */
    val SOFT = tone(0.0 to 0.0, 0.25 to 0.21, 0.75 to 0.79, 1.0 to 1.0)
    val STRONG = tone(0.0 to 0.0, 0.25 to 0.16, 0.75 to 0.85, 1.0 to 1.0)
    val MATTE = tone(0.0 to 0.09, 0.25 to 0.24, 0.75 to 0.77, 1.0 to 0.94)
    val BRIGHT = tone(0.0 to 0.0, 0.5 to 0.6, 1.0 to 1.0)
}

private fun Map<String, Double>.filterKeysNot(gone: (String) -> Boolean) = filterKeys { !gone(it) }

/** A small frame's pixels, `0xAARRGGBB` in rows, for everything that measures a picture. */
class Glance(val pixels: IntArray, val width: Int, val height: Int) {
    inline fun each(see: (x: Int, y: Int, r: Int, g: Int, b: Int) -> Unit) {
        for (i in pixels.indices) {
            val one = pixels[i]
            see(i % width, i / width, one shr 16 and 255, one shr 8 and 255, one and 255)
        }
    }

    companion object {
        fun luma(r: Int, g: Int, b: Int): Double = 0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

/** Which of the scopes is up. */
enum class ScopeKind { Histogram, Waveform, Parade, Vector }

/** A picture's numbers as a colourist reads them, worked out on a [Glance]. */
object Scopes {
    /** How many of the picture's pixels are at each of [bins] levels: brightness, red, green, blue. The tallest bar inside the ends is 1. */
    fun histogram(from: Glance, bins: Int = 64): List<FloatArray> {
        val out = List(4) { FloatArray(bins) }
        fun at(level: Double) = (level / 256 * bins).toInt().coerceIn(0, bins - 1)
        from.each { _, _, r, g, b ->
            out[0][at(Glance.luma(r, g, b))]++
            out[1][at(r.toDouble())]++
            out[2][at(g.toDouble())]++
            out[3][at(b.toDouble())]++
        }
        // A black bar or a blown sky is one bar over everything: it is cut off at the top, not let flatten the rest.
        val top = out.maxOf { one -> one.slice(1 until bins - 1).max() }.coerceAtLeast(1f)
        for (one in out) for (i in one.indices) one[i] = sqrt((one[i] / top).coerceAtMost(1f))
        return out
    }

    /** A grid of how much of the picture falls on each cell, 0 none to 1 the most; row 0 is the top. */
    class Grid(val columns: Int, val rows: Int) {
        val cells = FloatArray(columns * rows)

        fun hit(column: Int, row: Int) {
            cells[row.coerceIn(0, rows - 1) * columns + column.coerceIn(0, columns - 1)]++
        }

        fun levelled(full: Float): Grid {
            for (i in cells.indices) cells[i] = sqrt((cells[i] / full).coerceAtMost(1f))
            return this
        }
    }

    /** Brightness up, the picture's own width across. */
    fun waveform(from: Glance, columns: Int = 96, rows: Int = 64): Grid {
        val out = Grid(columns, rows)
        from.each { x, _, r, g, b -> out.hit(x * columns / from.width, rows - 1 - (Glance.luma(r, g, b) / 256 * rows).toInt()) }
        return out.levelled(from.pixels.size / columns / 8f)
    }

    /** The same for red, green and blue side by side, a third of the width each. */
    fun parade(from: Glance, columns: Int = 96, rows: Int = 64): Grid {
        val third = columns / 3
        val out = Grid(third * 3, rows)
        from.each { x, _, r, g, b ->
            val at = x * third / from.width
            out.hit(at, rows - 1 - r * rows / 256)
            out.hit(third + at, rows - 1 - g * rows / 256)
            out.hit(2 * third + at, rows - 1 - b * rows / 256)
        }
        return out.levelled(from.pixels.size / third / 8f)
    }

    /** Where a colour falls on the vectorscope: across blue, up red, each -1 to 1, Rec. 709's. */
    fun chroma(r: Int, g: Int, b: Int): Pair<Double, Double> {
        val y = Glance.luma(r, g, b)
        return (b - y) / 1.8556 / 127.5 to (r - y) / 1.5748 / 127.5
    }

    /** The picture's colours on a round of hues, greys in the middle. */
    fun vector(from: Glance, side: Int = 72): Grid {
        val out = Grid(side, side)
        from.each { _, _, r, g, b ->
            val (across, up) = chroma(r, g, b)
            out.hit(((across + 1) / 2 * side).toInt(), ((1 - up) / 2 * side).toInt())
        }
        return out.levelled(from.pixels.size / 300f)
    }
}

/** What a picture needs, worked out from its frame: the knobs of `concat.adjust` for it. */
object AutoColour {
    private const val GAMMA = 2.4

    /** [amount] of what was found, 1 all of it. Nothing at all for a frame that is black or flat. */
    fun of(frame: Glance, amount: Double = 1.0): Map<String, Double> {
        val levels = ArrayList<Double>(frame.pixels.size)
        val neutral = DoubleArray(3)
        var greys = 0
        var colour = 0.0
        frame.each { _, _, r, g, b ->
            // Black bars around a picture are not its light.
            if (r + g + b <= 9) return@each
            val y = Glance.luma(r, g, b) / 255
            levels += y
            val top = maxOf(r, g, b)
            val chroma = (top - minOf(r, g, b)) / top.coerceAtLeast(1).toDouble()
            colour += chroma
            // What is nearly grey tells the light it stood in; what is vivid is its own colour.
            if (chroma < 0.4 && y in 0.12..0.97) {
                neutral[0] += light(r)
                neutral[1] += light(g)
                neutral[2] += light(b)
                greys++
            }
        }
        if (levels.size < frame.pixels.size / 20) return emptyMap()
        levels.sort()
        fun part(share: Double) = levels[((levels.size - 1) * share).toInt()]
        if (part(0.99) - part(0.01) < 0.03) return emptyMap()

        val out = LinkedHashMap<String, Double>()
        // Halfway to where a well exposed picture's middle sits, and no further than its bright end can go.
        val middle = part(0.5).coerceAtLeast(0.02)
        val room = GAMMA * log2(1 / part(0.98).coerceIn(0.2, 1.0)) + 0.35
        // A bright picture is meant bright, mostly: it is taken down a little, and only when it is blown.
        // A picture with nothing bright in it was shot too dark, whatever its middle is.
        val unlit = GAMMA * log2(0.92 / part(0.98).coerceIn(0.2, 1.0)) * 0.75
        val stops = maxOf(GAMMA * log2(0.45 / middle) * 0.45, unlit).coerceIn(if (part(0.9) > 0.97) -0.35 else 0.0, 1.6).coerceAtMost(room.coerceAtLeast(0.0)) * amount
        out["exposure"] = stops
        val brighter = 2.0.pow(stops / GAMMA)
        val low = part(0.01) * brighter
        val high = part(0.99) * brighter
        out["blacks"] = ((0.03 - low) / 0.1 * 100).coerceIn(-45.0, 30.0) * amount
        out["whites"] = ((0.97 - high) / 0.1 * 100).coerceIn(-50.0, 45.0) * amount
        val spread = (part(0.9) - part(0.1)) * brighter
        out["contrast"] = ((0.52 - spread) * 60).coerceIn(0.0, 18.0) * amount
        out["saturation"] = ((0.34 - colour / levels.size) * 60).coerceIn(0.0, 14.0) * amount
        if (greys > levels.size / 25) {
            val (kelvin, tint) = whiteFor(DoubleArray(3) { neutral[it] / greys })
            // Three quarters of the way: an evening stays an evening.
            out["temperature"] = 6500 + (kelvin - 6500) * 0.75 * amount
            out["tint"] = tint * 0.75 * amount
        }
        return out.mapValues { (key, value) -> if (key == "exposure") Math.round(value * 100) / 100.0 else Math.round(value).toDouble() }
            .filter { (key, value) -> value != if (key == "temperature") 6500.0 else 0.0 }
    }

    private fun light(level: Int) = (level / 255.0).pow(GAMMA)
    private fun log2(value: Double) = ln(value) / ln(2.0)

    /** The white balance that leaves [light] the least colour: kelvins and tint, found by trying. */
    private fun whiteFor(light: DoubleArray): Pair<Double, Double> {
        var best = 6500.0 to 0.0
        var least = Double.MAX_VALUE
        for (kelvin in 4000..9500 step 125) for (tint in -40..40 step 2) {
            val (r, g, b) = Whites.balance(light, kelvin.toDouble(), tint.toDouble()).map { it.coerceAtLeast(0.0).pow(1 / GAMMA) }
            val off = abs(r - g) + abs(b - g) + abs(r - b)
            if (off < least) {
                least = off
                best = kelvin.toDouble() to tint.toDouble()
            }
        }
        return best
    }
}

/** The engine's white balance, number for number (`white_balance` in its shader library), to try one without drawing it. */
object Whites {
    private fun planckian(kelvin: Double): Pair<Double, Double> {
        val t = kelvin.coerceIn(1667.0, 25000.0)
        val k = 1000 / t
        val x = if (t <= 4000) ((-0.2661239 * k - 0.2343589) * k + 0.8776956) * k + 0.179910 else ((-3.0258469 * k + 2.1070379) * k + 0.2226347) * k + 0.240390
        val y = when {
            t <= 2222 -> ((-1.1063814 * x - 1.34811020) * x + 2.18555832) * x - 0.20219683
            t <= 4000 -> ((-0.9549476 * x - 1.37418593) * x + 2.09137015) * x - 0.16748867
            else -> ((3.0817580 * x - 5.87338670) * x + 3.75112997) * x - 0.37001483
        }
        val under = -2 * x + 12 * y + 3
        return 4 * x / under to 6 * y / under
    }

    private fun cones(kelvin: Double, tint: Double): DoubleArray {
        val (u, v) = planckian(kelvin)
        val (u1, v1) = planckian(kelvin * 1.01)
        val long = hypot(u1 - u, v1 - v)
        // Across the line of lamps, towards magenta: down in v.
        var across = (v1 - v) / long to -(u1 - u) / long
        if (across.second > 0) across = -across.first to -across.second
        val mu = u + across.first * tint * 0.0007
        val mv = v + across.second * tint * 0.0007
        val d = 2 * mu - 8 * mv + 4
        val x = 3 * mu / d
        val y = 2 * mv / d
        val w = doubleArrayOf(x / y, 1.0, (1 - x - y) / y)
        return doubleArrayOf(
            0.8951 * w[0] + 0.2664 * w[1] - 0.1614 * w[2],
            -0.7502 * w[0] + 1.7135 * w[1] + 0.0367 * w[2],
            0.0389 * w[0] - 0.0685 * w[1] + 1.0296 * w[2],
        )
    }

    private val DAY = cones(6500.0, 0.0)

    /** Light [rgb] under the white at [kelvin] and [tint]. */
    fun balance(rgb: DoubleArray, kelvin: Double, tint: Double): List<Double> {
        val white = cones(kelvin, tint)
        fun adapted(r: Double, g: Double, b: Double): DoubleArray {
            val l = (0.4227252927 * r + 0.4913453244 * g + 0.0273579445 * b) * white[0] / DAY[0]
            val m = (0.0556997770 * r + 0.9615340509 * g + 0.0231838105 * b) * white[1] / DAY[1]
            val s = (0.0213826437 * r + 0.0876418678 * g + 0.9805081326 * b) * white[2] / DAY[2]
            return doubleArrayOf(
                2.5380445168 * l - 1.2932769979 * m - 0.0402368843 * s,
                -0.1460040576 * l + 1.1166483055 * m - 0.0223290262 * s,
                -0.0422985104 * l - 0.0716072203 * m + 1.0227526883 * s,
            )
        }
        val one = adapted(1.0, 1.0, 1.0)
        val grey = 0.2126 * one[0] + 0.7152 * one[1] + 0.0722 * one[2]
        return adapted(rgb[0], rgb[1], rgb[2]).map { it / grey }
    }
}
