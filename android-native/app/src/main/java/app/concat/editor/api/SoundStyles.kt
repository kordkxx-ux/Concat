// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.pow
import org.json.JSONObject

const val EQUALIZER = "overflow.equalizer"

/** The equalizer's seven bands, low to high: their knobs and where each sits, in hertz. */
val BANDS = listOf("b60" to 60, "b150" to 150, "b400" to 400, "b1000" to 1000, "b2500" to 2500, "b6000" to 6000, "b12000" to 12000)

/** One sound effect as a style lays it. */
class Laid(val id: String, vararg val params: Pair<String, Double>) {
    fun link(): JSONObject = JSONObject().put("id", id).put("enabled", true).put("params", JSONObject().apply { params.forEach { (key, value) -> put(key, value) } })
}

/** One tap on a clip's sound: its effects, and how fast it plays; a [speed] that is not 1 takes the pitch with it, as a tape does. */
class SoundStyle(val id: String, val chain: List<Laid>, val speed: Double = 1.0)

object SoundStyles {
    val ALL = listOf(
        SoundStyle(
            "voice",
            listOf(
                Laid("concat.denoise", "strength" to 35.0),
                Laid(EQUALIZER, "low_cut" to 90.0, "b400" to -2.0, "b2500" to 3.0, "b6000" to 2.0),
                Laid("overflow.de-esser", "amount" to 35.0),
                Laid("overflow.compressor", "threshold" to -22.0, "ratio" to 3.0, "makeup" to 6.0),
            ),
        ),
        SoundStyle(
            "podcast",
            listOf(
                Laid(EQUALIZER, "low_cut" to 70.0, "b150" to 3.5, "b400" to -2.5, "b2500" to 2.0, "b12000" to 1.5),
                Laid("overflow.compressor", "threshold" to -24.0, "ratio" to 4.0, "makeup" to 8.0),
            ),
        ),
        SoundStyle("phonk", listOf(Laid(EQUALIZER, "b60" to 3.0, "b400" to -1.5), Laid("overflow.bass-drive", "bass" to 11.0, "drive" to 55.0))),
        SoundStyle("slowed", listOf(Laid("overflow.reverb", "amount" to 45.0, "size" to 60.0, "tail" to 60.0)), speed = 0.85),
        SoundStyle("sped", listOf(Laid(EQUALIZER, "b6000" to 2.0, "b12000" to 2.0)), speed = 1.25),
        SoundStyle("eightD", listOf(Laid("overflow.reverb", "amount" to 20.0, "size" to 40.0, "tail" to 30.0), Laid("overflow.orbit", "depth" to 85.0, "rate" to 0.12))),
        SoundStyle("nextRoom", listOf(Laid("overflow.next-room", "distance" to 60.0))),
        SoundStyle("loud", listOf(Laid("overflow.compressor", "threshold" to -26.0, "ratio" to 6.0, "attack" to 5.0, "release" to 100.0, "makeup" to 13.0))),
    )

    /** What a style may have laid, and so what another takes the place of. */
    private val OURS = ALL.flatMap { style -> style.chain.map { it.id } }.toSet()

    /** The style the clip wears, when it is exactly as it was laid. */
    fun worn(clip: Clip): SoundStyle? = ALL.firstOrNull { style ->
        val here = clip.filters.filter { it.enabled && it.id in OURS }
        abs(clip.speed - style.speed) < 1e-3 && here.size == style.chain.size && here.zip(style.chain).all { (link, laid) ->
            link.id == laid.id && laid.params.all { (key, value) -> abs((link.params[key] ?: Double.NaN) - value) < 1e-6 }
        }
    }

    /** The clip in [style], or out of the one it wears: the edits for it. What the person laid that no style has stays. */
    fun wear(clip: Clip, style: SoundStyle?): List<JSONObject> {
        val before = worn(clip)
        val rest = clip.filters.filter { it.id !in OURS }.map { it.raw }
        val speed = style?.speed ?: 1.0
        return buildList {
            // A style that leaves the speed alone leaves the person's own, but takes back another style's.
            if (speed != 1.0 || before != null && before.speed != 1.0) {
                if (abs(clip.speed - speed) > 1e-6) add(Commands.setClipSpeed(clip.id, speed))
            }
            val patch = JSONObject().put("filters", org.json.JSONArray().apply { (rest + style?.chain.orEmpty().map { it.link() }).forEach { put(it) } })
            if (speed != 1.0) patch.put("preservePitch", false) else if (before != null && before.speed != 1.0) patch.put("preservePitch", true)
            add(Commands.updateClip(clip.id, patch))
        }
    }
}

/** `clips.loudness`: how loud a clip is heard, none for silence, and its largest sample, 1 full scale. */
data class Loudness(val clipId: String, val lufs: Double?, val peak: Double) {
    /** What to multiply the volume by to be at [wanted]: never so much that the sound breaks up. */
    fun gainTo(wanted: Double): Double? {
        val now = lufs ?: return null
        val asked = 10.0.pow((wanted - now) / 20)
        return if (asked <= 1) asked else minOf(asked, (0.97 / peak.coerceAtLeast(1e-6)).coerceAtLeast(1.0))
    }

    companion object {
        /** What TikTok, YouTube and Spotify turn everything to. */
        const val PLATFORMS = -14.0
        /** As far up as a clip is turned. */
        const val MOST = 4.0

        fun from(json: JSONObject) = Loudness(json.optString("clipId"), if (json.isNull("lufs")) null else json.optDouble("lufs"), json.optDouble("peak", 0.0))

        /** The edits that turn [clip] to [wanted], its volume keys in the same proportion; none where it is there already. */
        fun turn(clip: Clip, heard: Loudness, wanted: Double): List<JSONObject> {
            val gain = heard.gainTo(wanted) ?: return emptyList()
            if (abs(20 * log10(gain)) < 0.1) return emptyList()
            fun turned(volume: Double) = (volume * gain).coerceIn(0.0, MOST)
            val keys = clip.volumeKeys
            if (keys.isEmpty()) return listOf(Commands.updateClip(clip.id, JSONObject().put("volume", turned(clip.volume))))
            return keys.map { Commands.setClipKey(clip.id, VOLUME, it.at, turned(it.value), it.ease) }
        }
    }
}

/** Shapes for the equalizer, by band. */
object EqShapes {
    class Shape(val id: String, val gains: List<Double>)

    val ALL = listOf(
        Shape("bass", listOf(7.0, 5.0, 0.0, 0.0, 0.0, 0.0, 0.0)),
        Shape("treble", listOf(0.0, 0.0, 0.0, 0.0, 2.0, 4.0, 6.0)),
        Shape("smile", listOf(6.0, 4.0, -1.0, -2.5, 0.0, 3.5, 5.0)),
        Shape("speech", listOf(-10.0, -3.0, -1.5, 1.0, 4.0, 2.0, 0.0)),
        Shape("warm", listOf(1.0, 3.5, 2.0, 0.0, -1.5, -3.0, -4.0)),
    )

    fun knobs(shape: Shape): Map<String, Double> = BANDS.mapIndexed { i, (key, _) -> key to shape.gains[i] }.toMap()
}
