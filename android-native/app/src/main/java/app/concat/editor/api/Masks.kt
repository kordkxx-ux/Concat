// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import org.json.JSONArray
import org.json.JSONObject

/** A number of a mask by the engine's name for it, how far it goes, and where it starts. */
enum class MaskNumber(val id: String, val least: Double, val most: Double, val rest: Double) {
    /** Across and down from the picture's centre, shares of its width and height. */
    X("x", -1.0, 1.0, 0.0),
    Y("y", -1.0, 1.0, 0.0),
    Scale("scale", 0.05, 8.0, 1.0),
    Turn("rotation", -3600.0, 3600.0, 0.0),

    /** Shares of the picture's shorter side; a band's height is how thick it is. */
    Width("width", 0.02, 4.0, 0.66),
    Height("height", 0.02, 4.0, 0.66),
    Round("roundness", 0.0, 1.0, 0.0),
    Feather("feather", 0.0, 1.0, 0.0),
    Expand("expand", -0.5, 0.5, 0.0),
    Opacity("opacity", 0.0, 1.0, 1.0),
    ;

    /** Whether it is the shape's own, written beside its name. */
    val ofShape get() = this == Width || this == Height || this == Round
}

/** One of a clip's masks, as `updateClip` takes it: [raw] keeps what the phone does not edit. */
class ClipMask(val raw: JSONObject) {
    val id: String get() = raw.optString("id")
    val shape: String get() = raw.optJSONObject("source")?.optString("shape").orEmpty().ifEmpty { "circle" }

    /** How it joins the masks above it: `add`, `subtract`, `intersect`, or `none` for one that cuts nothing. */
    val mode: String get() = raw.optString("mode").ifEmpty { "add" }
    val invert: Boolean get() = raw.optBoolean("invert")

    /** Whether it only says where effects work. */
    val area: Boolean get() = mode == "none"

    val hasWidth get() = shape != "linear" && shape != "mirror"
    val hasHeight get() = shape != "linear"

    fun keys(number: MaskNumber): List<ClipKey> {
        val held = raw.optJSONObject("keys")?.optJSONArray(number.id) ?: return emptyList()
        return (0 until held.length()).mapNotNull(held::optJSONObject).map { key ->
            val ease = key.optJSONArray("ease")?.takeIf { it.length() == 4 }?.let { KeyEase(it.optDouble(0), it.optDouble(1), it.optDouble(2), it.optDouble(3)) }
            ClipKey(key.optDouble("at"), key.optDouble("value"), ease ?: KeyEase.LINEAR)
        }
    }

    val keyed: Boolean get() = MaskNumber.entries.any { keys(it).isNotEmpty() }

    /** [number] with its keys left out. */
    private fun still(number: MaskNumber): Double {
        val from = if (number.ofShape) raw.optJSONObject("source") else raw
        return from?.optDouble(number.id, number.rest)?.takeIf { !it.isNaN() } ?: number.rest
    }

    /** [number] at a share of the clip. */
    fun value(number: MaskNumber, at: Double): Double = keys(number).valueAt(at, still(number))

    fun with(change: JSONObject.() -> Unit): ClipMask = ClipMask(JSONObject(raw.toString()).apply(change))

    /**
     * The mask with [values] at the share [at] of the clip. A number that
     * rides takes a key there, or moves the one within [near]. The rest
     * are changed for all of the clip.
     */
    fun set(values: Map<MaskNumber, Double>, at: Double, near: Double): ClipMask = with {
        for ((number, wanted) in values) {
            val value = wanted.coerceIn(number.least, number.most)
            val keys = keys(number)
            if (keys.isEmpty()) put(number, value) else putKeys(number, keys.keyed(at, value, near))
        }
    }

    /** Every number that says where and how big it is keyed at [at] as it shows there. */
    fun keyAt(at: Double, near: Double): ClipMask = with {
        for (number in placing()) putKeys(number, keys(number).keyed(at, value(number, at), near))
    }

    /** The keys at [at] taken off; a number that loses its last one stays as it showed. */
    fun unkeyAt(at: Double, near: Double): ClipMask = with {
        for (number in MaskNumber.entries) {
            val keys = keys(number)
            val left = keys.filter { abs(it.at - at) > near }
            if (left.size == keys.size) continue
            if (left.isEmpty()) put(number, value(number, at))
            putKeys(number, left)
        }
    }

    fun keyedAt(at: Double, near: Double): Boolean = MaskNumber.entries.any { number -> keys(number).any { abs(it.at - at) <= near } }

    /** The shares of the clip it has keys at, in order. */
    fun stops(): List<Double> = MaskNumber.entries.flatMap { keys(it) }.map { it.at }.distinct().sorted()

    /** Its place, size and turn: what the diamond keys, and any number that rides already. */
    private fun placing(): List<MaskNumber> = MaskNumber.entries.filter {
        when (it) {
            MaskNumber.X, MaskNumber.Y, MaskNumber.Turn -> true
            MaskNumber.Width -> hasWidth
            MaskNumber.Height -> hasHeight
            else -> keys(it).isNotEmpty()
        }
    }

    private fun JSONObject.put(number: MaskNumber, value: Double) {
        if (number.ofShape) (optJSONObject("source") ?: JSONObject().also { put("source", it) }).put(number.id, value) else put(number.id, value)
    }

    private fun JSONObject.putKeys(number: MaskNumber, keys: List<ClipKey>) {
        val all = optJSONObject("keys") ?: JSONObject().also { put("keys", it) }
        if (keys.isEmpty()) {
            all.remove(number.id)
            return
        }
        all.put(
            number.id,
            JSONArray().apply {
                for (key in keys) {
                    val ease = JSONArray().put(key.ease.x1).put(key.ease.y1).put(key.ease.x2).put(key.ease.y2)
                    put(JSONObject().put("at", key.at).put("value", key.value).put("ease", ease))
                }
            },
        )
    }

    companion object {
        val SHAPES = listOf("circle", "rectangle", "linear", "mirror", "heart", "star")

        /** Says that a mask that cuts nothing was drawn by the person: tracking makes ones like it, which are not theirs to move. */
        const val AREA = "area"

        fun of(shape: String): ClipMask = ClipMask(
            JSONObject().put("mode", "add").put(
                "source",
                JSONObject().put("kind", "shape").put("shape", shape).put("width", 0.66).put("height", if (shape == "mirror") 0.4 else 0.66)
                    .put("roundness", if (shape == "rectangle") 0.1 else 0.0),
            ),
        )
    }
}

/** These keys with one at [at], in place of the one within [near]. */
private fun List<ClipKey>.keyed(at: Double, value: Double, near: Double): List<ClipKey> {
    val held = firstOrNull { abs(it.at - at) <= near }
    return (filter { it !== held } + ClipKey(held?.at ?: at, value, held?.ease ?: KeyEase.LINEAR)).sortedBy { it.at }
}

/** A clip's masks as the person sees them, and the edits of the whole list. */
object Masks {
    /** The masks a person drew, top first, each with its place in the clip's own list. */
    fun drawn(clip: Clip): List<IndexedValue<ClipMask>> =
        clip.masks.map(::ClipMask).withIndex().filter { (_, mask) -> !mask.area || mask.raw.optString("name") == ClipMask.AREA }

    /** The clip's list with [mask] in place [index]. */
    fun put(clip: Clip, index: Int, mask: ClipMask): List<JSONObject> = clip.masks.mapIndexed { i, held -> if (i == index) mask.raw else held }

    /** A copy that is a mask of its own, a little aside. */
    fun copy(mask: ClipMask): ClipMask = mask.with {
        remove("id")
        put("x", optDouble("x", 0.0).let { if (it > 0.4) it - 0.08 else it + 0.08 })
        optJSONObject("keys")?.optJSONArray("x")?.let { keys ->
            for (i in 0 until keys.length()) keys.optJSONObject(i)?.let { it.put("value", it.optDouble("value") + 0.08) }
        }
    }

    /**
     * What takes effects off the masks in [gone] and puts those at [inside]
     * into the mask [into]: the clip's chain as it is to be. Every other
     * effect stays where it works.
     */
    fun chain(clip: Clip, gone: Set<String>, inside: Set<Int> = emptySet(), into: String = ""): List<JSONObject> = clip.videoEffects.mapIndexed { i, effect ->
        JSONObject(effect.raw.toString()).apply {
            if (optString("mask") in gone) remove("mask")
            if (i in inside && into.isNotEmpty()) put("mask", into)
        }
    }

    /** The places in the chain of the effects that work only inside [mask]. */
    fun inside(clip: Clip, mask: ClipMask): Set<Int> = clip.videoEffects.indices.filterTo(HashSet()) { mask.id.isNotEmpty() && clip.videoEffects[it].raw.optString("mask") == mask.id }

    /**
     * The commands that set a clip's masks and its chain together. A chain
     * that says nothing of masks is taken to know nothing of them and the
     * effects would keep theirs, so it is laid anew.
     */
    fun commands(clip: Clip, masks: List<JSONObject>, chain: List<JSONObject>?): List<JSONObject> {
        val list = JSONArray().apply { masks.forEach { put(it) } }
        if (chain == null) return listOf(Commands.updateClip(clip.id, JSONObject().put("masks", list)))
        val anew = if (chain.none { it.optString("mask").isNotEmpty() }) listOf(Commands.setChain(clip.id, "videoEffects", emptyList())) else emptyList()
        return anew + Commands.updateClip(clip.id, JSONObject().put("videoEffects", JSONArray().apply { chain.forEach { put(it) } }).put("masks", list))
    }
}

/** What of a mask a finger has hold of. */
enum class MaskGrip { Move, Width, Height, Turn, Feather }

/**
 * A mask on the screen: the picture it lies on, [width] by [height] pixels
 * about ([centreX], [centreY]) and turned by [turn] degrees, and the
 * mask's numbers at one moment. [short] is the picture's shorter side
 * without its stretch, which a mask's lengths are shares of, as the
 * desktop's `MaskFrame` has it.
 */
class MaskFrame(
    val mask: ClipMask,
    private val at: Double,
    private val centreX: Double,
    private val centreY: Double,
    private val width: Double,
    private val height: Double,
    private val turn: Double,
    private val short: Double,
) {
    private fun now(number: MaskNumber) = mask.value(number, at)
    private val halfWide = if (mask.hasWidth) now(MaskNumber.Width) * now(MaskNumber.Scale) * short / 2 else 0.0
    private val halfHigh = if (mask.hasHeight) now(MaskNumber.Height) * now(MaskNumber.Scale) * short / 2 else 0.0

    val centre: Pair<Double, Double> = spun(now(MaskNumber.X) * width, now(MaskNumber.Y) * height, turn).let { (x, y) -> Pair(centreX + x, centreY + y) }
    private val whole = turn + now(MaskNumber.Turn)

    /** A place in the mask's own frame, pixels from its centre, on the screen. */
    private fun out(x: Double, y: Double): Pair<Double, Double> = spun(x, y, whole).let { Pair(centre.first + it.first, centre.second + it.second) }

    /** A place on the screen in the mask's own frame. */
    fun into(x: Double, y: Double): Pair<Double, Double> = spun(x - centre.first, y - centre.second, -whole)

    /** Where each grip stands, [stem] pixels off the edge for those that are not on it. */
    fun grips(stem: Double): Map<MaskGrip, Pair<Double, Double>> = buildMap {
        put(MaskGrip.Move, centre)
        if (mask.hasWidth) put(MaskGrip.Width, out(halfWide, 0.0))
        if (mask.hasHeight) put(MaskGrip.Height, out(0.0, halfHigh))
        put(MaskGrip.Turn, out(0.0, halfHigh + stem))
        put(MaskGrip.Feather, out(0.0, -(halfHigh + now(MaskNumber.Feather) * short / 4 + stem)))
    }

    /** Whether ([x], [y]) is on what the mask is drawn round, with [slack] pixels about it. */
    fun holds(x: Double, y: Double, slack: Double): Boolean {
        val (across, down) = into(x, y)
        return when (mask.shape) {
            "linear" -> abs(down) <= slack * 2
            "mirror" -> abs(down) <= halfHigh + slack
            else -> abs(across) <= halfWide + slack && abs(down) <= halfHigh + slack
        }
    }

    /** The mask's numbers after [grip] went from one place on the screen to another. */
    fun dragged(grip: MaskGrip, fromX: Double, fromY: Double, toX: Double, toY: Double): Map<MaskNumber, Double> {
        val from = into(fromX, fromY)
        val to = into(toX, toY)
        return when (grip) {
            MaskGrip.Move -> moved(toX - fromX, toY - fromY)
            MaskGrip.Width -> mapOf(MaskNumber.Width to sized(MaskNumber.Width, halfWide, to.first - from.first))
            MaskGrip.Height -> mapOf(MaskNumber.Height to sized(MaskNumber.Height, halfHigh, to.second - from.second))
            MaskGrip.Turn -> mapOf(MaskNumber.Turn to turned(Math.toDegrees(kotlin.math.atan2(toY - centre.second, toX - centre.first) - kotlin.math.atan2(fromY - centre.second, fromX - centre.first))))
            // Away from the mask is softer.
            MaskGrip.Feather -> mapOf(MaskNumber.Feather to now(MaskNumber.Feather) + (from.second - to.second) / (short / 4))
        }
    }

    /** Two fingers: moved, [zoom] times as big and turned by [degrees]. */
    fun pinched(goneX: Double, goneY: Double, zoom: Double, degrees: Double): Map<MaskNumber, Double> = moved(goneX, goneY) + buildMap {
        if (mask.hasWidth) put(MaskNumber.Width, now(MaskNumber.Width) * zoom)
        if (mask.hasHeight) put(MaskNumber.Height, now(MaskNumber.Height) * zoom)
        put(MaskNumber.Turn, turned(degrees))
    }

    private fun moved(goneX: Double, goneY: Double): Map<MaskNumber, Double> {
        val (across, down) = spun(goneX, goneY, -turn)
        // The picture's middle is easy to come back to.
        fun caught(place: Double) = if (abs(place) < 0.012) 0.0 else place
        return mapOf(MaskNumber.X to caught(now(MaskNumber.X) + across / max(width, 1.0)), MaskNumber.Y to caught(now(MaskNumber.Y) + down / max(height, 1.0)))
    }

    private fun sized(number: MaskNumber, half: Double, gone: Double): Double = now(number) * max(half + gone, 1.0) / max(half, 1.0)

    /** The turn with [by] more, the short way round and easy to set straight. */
    private fun turned(by: Double): Double {
        val way = ((by + 180) % 360 + 360) % 360 - 180
        val next = now(MaskNumber.Turn) + way
        val square = Math.round(next / 90) * 90.0
        return if (abs(next - square) < 2.5) square else next
    }

    /**
     * The mask's edge on the screen: one closed line, or for a line and a
     * band the open ones across the picture. [grown] pixels further out.
     */
    fun edges(grown: Double = 0.0): List<List<Pair<Double, Double>>> {
        val reach = hypot(width, height) * 1.5
        fun across(y: Double) = listOf(out(-reach, y), out(reach, y))
        val wide = halfWide + grown
        val high = halfHigh + grown
        return when (mask.shape) {
            "linear" -> listOf(across(-grown))
            "mirror" -> listOf(across(-high), across(high))
            else -> listOf(if (mask.shape == "rectangle") corners(wide, high) else outline(mask.shape).map { (x, y) -> out(x * wide, y * high) })
        }
    }

    private fun corners(wide: Double, high: Double): List<Pair<Double, Double>> {
        val radius = now(MaskNumber.Round).coerceIn(0.0, 1.0) * min(wide, high)
        return listOf(Triple(1, 1, 0), Triple(-1, 1, 90), Triple(-1, -1, 180), Triple(1, -1, 270)).flatMap { (sx, sy, from) ->
            (0..ROUND).map { step ->
                val angle = (from + 90.0 * step / ROUND) * PI / 180
                out(sx * (wide - radius) + radius * cos(angle), sy * (high - radius) + radius * sin(angle))
            }
        }
    }

    /** How far the soft band reaches past the edge. */
    val band: Double get() = now(MaskNumber.Feather) * short / 4

    companion object {
        private const val ROUND = 8

        private fun spun(x: Double, y: Double, degrees: Double): Pair<Double, Double> {
            val angle = degrees * PI / 180
            return Pair(x * cos(angle) - y * sin(angle), x * sin(angle) + y * cos(angle))
        }

        /** A shape's edge in a box from -1 to 1 each way, down being up in number: `concat_core::mask::distance` at nought. */
        fun outline(shape: String): List<Pair<Double, Double>> = when (shape) {
            "heart" -> {
                // Two straight sides from the point to the lobes, each a circle about (0.25, 0.75).
                val radius = Math.sqrt(2.0) / 4
                val right = (0..LOBE).map { step ->
                    val angle = (-45.0 + 180.0 * step / LOBE) * PI / 180
                    Pair(0.25 + radius * cos(angle), 0.75 + radius * sin(angle))
                }
                val whole = listOf(Pair(0.0, 0.0)) + right + right.dropLast(1).reversed().map { (x, y) -> Pair(-x, y) }
                whole.map { (x, y) -> Pair(x / 0.6035534, (0.5517767 - y) / 0.5517767) }
            }
            "star" -> (0 until 10).map { k ->
                val radius = if (k % 2 == 0) 1.0 else 0.45
                val angle = k * 36.0 * PI / 180
                Pair(radius * sin(angle), -radius * cos(angle))
            }
            else -> (0 until 72).map { k -> (k * 5.0 * PI / 180).let { Pair(cos(it), sin(it)) } }
        }

        private const val LOBE = 24
    }
}
