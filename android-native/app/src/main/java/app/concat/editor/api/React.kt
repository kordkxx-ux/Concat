// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONArray
import org.json.JSONObject

/*
 * A number that follows a sound: what `hits.find` heard, what is tied to
 * it, and the `react` actions that lay the keys. Nothing here knows about
 * the screen or the engine, so it is tested on its own.
 */

/** What in a sound a number follows, as the engine's `SoundPart`. */
enum class SoundPart(val wire: String) {
    Kick("kick"), Snare("snare"), Low("low"), Mid("mid"), High("high");

    /** Hits, a jump each; the others are a loudness, up and down. */
    val drum get() = this == Kick || this == Snare
}

/** One hit of a drum: when, and how hard against the sound's own hardest (0..1). */
data class DrumHit(val time: Double, val force: Double)

/** What a file's drums and bands do, in its own seconds; the levels are 0..1, [rate] a second. */
class Drums(val kicks: List<DrumHit>, val snares: List<DrumHit>, val rate: Double, private val levels: Map<SoundPart, List<Float>>) {
    fun hits(part: SoundPart): List<DrumHit> = when (part) {
        SoundPart.Kick -> kicks
        SoundPart.Snare -> snares
        else -> emptyList()
    }

    fun level(part: SoundPart, at: Double): Double = levels[part]?.getOrNull((at * rate).toInt().coerceAtLeast(0))?.toDouble() ?: 0.0

    companion object {
        /** Out of a `hits.done` event. */
        fun from(event: JSONObject): Drums {
            fun hits(name: String) = event.optJSONArray(name)?.objects().orEmpty().map { DrumHit(it.optDouble("time", 0.0), it.optDouble("force", 0.0)) }
            val levels = event.optJSONObject("levels") ?: JSONObject()
            fun band(name: String) = levels.optJSONArray(name)?.let { all -> List(all.length()) { all.optInt(it) / 255f } }.orEmpty()
            return Drums(
                hits("kicks"), hits("snares"), levels.optDouble("rate", 25.0),
                mapOf(SoundPart.Low to band("low"), SoundPart.Mid to band("mid"), SoundPart.High to band("high")),
            )
        }
    }
}

/**
 * What is tied: a knob of an effect ([effect] its package), or with no effect
 * one of the clip's own numbers, as the clip's `keys` name it. [nth] is which
 * of several of one package, 0 the first; none for the last.
 */
data class Tied(val effect: String?, val key: String, val nth: Int? = null) {
    /** Its effect's place in [clip]'s chain, or -1. */
    fun entry(clip: Clip): Int {
        val of = clip.videoEffects.indices.filter { clip.videoEffects[it].id == effect }
        return (if (nth == null) of.lastOrNull() else of.getOrNull(nth)) ?: -1
    }

    companion object {
        /** The knob [key] of the effect at [index]. */
        fun at(clip: Clip, index: Int, key: String): Tied {
            val id = clip.videoEffects[index].id
            val of = clip.videoEffects.indices.filter { clip.videoEffects[it].id == id }
            return Tied(id, key, of.indexOf(index).takeIf { index != of.last() })
        }
    }
}

/** How a number follows a sound: shares are 0..100, times seconds, [from] and [to] the number at rest and on the hardest hit. */
data class ReactAsk(
    val part: SoundPart = SoundPart.Kick,
    val strength: Double = 70.0,
    val threshold: Double = 15.0,
    val attack: Double = 0.0,
    val release: Double = 0.3,
    val from: Double = 0.0,
    val to: Double = 100.0,
)

/** One tap: an effect, or the clip's own size, already set to follow a part of the sound. [from] and [to] are of [tied]; a clip's own are factors on what it has. */
class Trick(val name: String, val card: String, val tied: Tied, val ask: ReactAsk, val with: Map<String, Double> = emptyMap())

val TRICKS: List<Trick> = listOf(
    Trick("Zoom", "concat.zoom-pulse", Tied(null, "scale"), ReactAsk(SoundPart.Kick, release = 0.3, from = 1.0, to = 1.3)),
    Trick("Shake", "overflow.edit-shake", Tied("overflow.edit-shake", "amount"), ReactAsk(SoundPart.Kick, release = 0.35)),
    Trick("Lens", "overflow.bulge", Tied("overflow.bulge", "amount"), ReactAsk(SoundPart.Kick, release = 0.35, to = 60.0), mapOf("radius" to 100.0)),
    Trick("Rush", "concat.zoom-blur", Tied("concat.zoom-blur", "amount"), ReactAsk(SoundPart.Kick, release = 0.25, to = 60.0)),
    Trick("Flash", "concat.exposure", Tied("concat.exposure", "stops"), ReactAsk(SoundPart.Snare, release = 0.2, to = 3.0)),
    Trick("RGB", "overflow.colour-hit", Tied("overflow.colour-hit", "amount"), ReactAsk(SoundPart.Snare, release = 0.25), mapOf("settle" to 0.0)),
    Trick("Glitch", "overflow.block-glitch", Tied("overflow.block-glitch", "amount"), ReactAsk(SoundPart.Snare, release = 0.2), mapOf("settle" to 0.0)),
    Trick("Glow", "overflow.deep-glow", Tied("overflow.deep-glow", "amount"), ReactAsk(SoundPart.Low, threshold = 25.0, release = 0.3)),
)

/** The clip's own numbers that can be tied, by the name in its `keys` and the one the engine's actions take, with the least and the most a slider offers. */
enum class OwnNumber(val key: String, val action: String, val least: Double, val most: Double, val reach: Double) {
    Scale("scale", "scale", 0.2, 3.0, 0.3),
    Turn("rotation", "rotation", -45.0, 45.0, 6.0),
    Across("offsetX", "x", -0.5, 0.5, 0.06),
    Down("offsetY", "y", -0.5, 0.5, 0.06),
    Opacity("opacity", "opacity", 0.0, 1.0, -1.0);

    fun of(clip: Clip): Double = when (this) {
        Scale -> clip.scale
        Turn -> clip.rotation
        Across -> clip.offsetX
        Down -> clip.offsetY
        Opacity -> clip.opacity
    }

    companion object {
        fun of(key: String): OwnNumber? = entries.firstOrNull { it.key == key }
    }
}

object React {
    /** Motion blur is drawn last, over what the others did. */
    private const val LAST = "overflow.live-blur"

    /** The keys a tied number has on [clip], in order. */
    fun keysOf(clip: Clip, tied: Tied): List<ClipKey> {
        if (tied.effect == null) return clip.tracks[tied.key].orEmpty()
        val held = clip.videoEffects.getOrNull(tied.entry(clip))?.raw?.optJSONObject("keys")?.optJSONArray(tied.key) ?: return emptyList()
        return held.objects().map { key ->
            val ease = key.optJSONArray("ease")?.takeIf { it.length() == 4 }?.let { KeyEase(it.optDouble(0), it.optDouble(1), it.optDouble(2), it.optDouble(3)) }
            ClipKey(key.optDouble("at", 0.0), key.optDouble("value", 0.0), ease ?: KeyEase.LINEAR)
        }.sortedBy { it.at }
    }

    /** Whether [tied] has keys on [clip]: told without reading them. */
    fun rides(clip: Clip, tied: Tied): Boolean =
        if (tied.effect == null) !clip.tracks[tied.key].isNullOrEmpty()
        else (clip.videoEffects.getOrNull(tied.entry(clip))?.raw?.optJSONObject("keys")?.optJSONArray(tied.key)?.length() ?: 0) > 0

    /** Whether a clip can have [tied]: a layer over the others has no place or size of its own. */
    fun takes(clip: Clip, tied: Tied): Boolean = when (clip.kind) {
        ClipKind.Audio, ClipKind.SoundLayer, ClipKind.Transition -> false
        ClipKind.Layer -> tied.effect != null
        else -> true
    }

    /** What can be listened to under [clip]: songs before videos, the longest first, and one clip for each file. */
    fun songs(view: ProjectView, clip: Clip): List<Clip> = view.clips
        .filter { (it.kind == ClipKind.Audio || (it.kind == ClipKind.Video && it.hasSound)) && it.start < clip.end && it.end > clip.start }
        .sortedWith(compareBy<Clip> { it.kind != ClipKind.Audio }.thenByDescending { it.duration })
        .distinctBy { it.mediaId }

    /** The hits of its file that [song] plays, in timeline seconds; none where a speed graph would put them in the wrong place. */
    fun placed(song: Clip, hits: List<DrumHit>): List<DrumHit> {
        if (!song.kind.hasSound || song.speedCurve.isNotEmpty() || song.speed <= 0) return emptyList()
        val until = song.sourceStart + song.duration * song.speed
        return hits.filter { it.time >= song.sourceStart && it.time < until }.map { DrumHit(song.start + (it.time - song.sourceStart) / song.speed, it.force) }
    }

    /** The hits heard over [clip] from the file [mediaId], in timeline seconds and in order. */
    fun over(view: ProjectView, clip: Clip, mediaId: String, hits: List<DrumHit>): List<DrumHit> =
        view.clips.filter { it.mediaId == mediaId }.flatMap { placed(it, hits) }.filter { it.time >= clip.start && it.time < clip.end }.sortedBy { it.time }

    /** Whether anything of [ask]'s part over its threshold is heard over [clip]: told ahead, so an effect is not put where nothing moves it. */
    fun moves(view: ProjectView, clip: Clip, mediaId: String, drums: Drums, ask: ReactAsk): Boolean {
        val songs = view.clips.filter { it.mediaId == mediaId && it.start < clip.end && it.end > clip.start }
        // Where a bent song's hits fall only the engine knows.
        if (songs.any { it.speedCurve.isNotEmpty() }) return true
        val least = ask.threshold / 100
        if (ask.part.drum) return over(view, clip, mediaId, drums.hits(ask.part)).any { it.force > 0 && it.force >= least }
        return songs.any { song ->
            var at = maxOf(song.start, clip.start)
            val end = minOf(song.end, clip.end)
            while (at < end) {
                if (drums.level(ask.part, song.sourceStart + (at - song.start) * song.speed) > least + 0.02) return@any true
                at += 0.04
            }
            false
        }
    }

    /** The `react` actions for [clips], the effect put on first where it is missing, with [with] and at rest. */
    fun actions(clips: List<Clip>, tied: Tied, songId: String, ask: ReactAsk, with: Map<String, Double> = emptyMap()): JSONArray {
        val out = JSONArray()
        for (clip in clips) {
            val (from, to) = shared(clips.first(), clip, tied, ask)
            val react = JSONObject().put("do", "react").put("clip", clip.id).put("song", songId).put("part", ask.part.wire)
                .put("strength", ask.strength).put("threshold", ask.threshold).put("attack", ask.attack).put("release", ask.release)
                .put("from", from).put("to", to)
            val own = OwnNumber.of(tied.key).takeIf { tied.effect == null }
            if (own != null) {
                out.put(react.put("property", own.action))
                continue
            }
            var index = tied.entry(clip)
            if (index < 0) {
                index = clip.videoEffects.indexOfFirst { it.id == LAST }.takeIf { it >= 0 } ?: clip.videoEffects.size
                val params = JSONObject().put(tied.key, from)
                with.forEach { (key, value) -> params.put(key, value) }
                out.put(JSONObject().put("do", "add_effect").put("clip", clip.id).put("effect", tied.effect).put("params", params).put("index", index))
            }
            out.put(react.put("index", index).put("param", tied.key))
        }
        return out
    }

    /** The two ends for [clip] when they were set on [lead]: every clip moves as far, from where it is itself. */
    private fun shared(lead: Clip, clip: Clip, tied: Tied, ask: ReactAsk): Pair<Double, Double> {
        val own = OwnNumber.of(tied.key).takeIf { tied.effect == null } ?: return ask.from to ask.to
        return when (own) {
            OwnNumber.Opacity -> ask.from to ask.to
            OwnNumber.Scale -> (clip.scale / lead.scale.coerceAtLeast(1e-3)).let { ask.from * it to ask.to * it }
            else -> (own.of(clip) - own.of(lead)).let { ask.from + it to ask.to + it }
        }
    }

    /** What takes a tie off [clips] again: the keys, and with [whole] the effect they were on. */
    fun untie(clips: List<Clip>, tied: Tied, whole: Boolean): JSONArray {
        val out = JSONArray()
        for (clip in clips) {
            val own = OwnNumber.of(tied.key).takeIf { tied.effect == null }
            if (own != null) {
                if (rides(clip, tied)) out.put(JSONObject().put("do", "remove_keys").put("clip", clip.id).put("property", own.action))
                continue
            }
            val index = tied.entry(clip)
            if (index < 0) continue
            if (whole) {
                out.put(JSONObject().put("do", "remove_effect").put("clip", clip.id).put("index", index))
            } else {
                // Setting a knob takes its keys off.
                val rest = clip.videoEffects[index].params[tied.key] ?: continue
                out.put(JSONObject().put("do", "set_effect").put("clip", clip.id).put("index", index).put("params", JSONObject().put(tied.key, rest)))
            }
        }
        return out
    }

    /** Those of [hits] there is room to draw [apart] pixels from each other at [scale] pixels a second: of two too close, the harder. */
    fun roomy(hits: List<DrumHit>, scale: Double, apart: Double): List<DrumHit> {
        val out = ArrayList<DrumHit>()
        for (hit in hits) {
            val last = out.lastOrNull()
            if (last != null && (hit.time - last.time) * scale < apart) {
                if (hit.force > last.force) out[out.lastIndex] = hit
            } else {
                out += hit
            }
        }
        return out
    }
}
