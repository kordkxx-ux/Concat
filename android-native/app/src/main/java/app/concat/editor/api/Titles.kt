// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONArray
import org.json.JSONObject

/** A family a title can be set in (`fonts.list`). */
data class FontCard(
    val family: String,
    /** "bundled", "own" or "system". */
    val source: String,
    /** Whether it has every letter of the words asked about. */
    val covers: Boolean,
    /** The person's own font's file, which a project is given before a title in it is set in the font. */
    val file: String?,
) {
    companion object {
        fun from(json: JSONObject) = FontCard(
            json.getString("family"),
            json.optString("source"),
            json.optBoolean("covers", true),
            json.optString("file").ifEmpty { null },
        )
    }
}

/** A ready look for a title (`titles.presets`). */
data class TitlePreset(val id: String, val name: String, val covers: Boolean, val style: JSONObject, val fontFile: String?) {
    companion object {
        fun from(json: JSONObject) = TitlePreset(
            json.getString("id"),
            json.optString("name"),
            json.optBoolean("covers", true),
            json.getJSONObject("style"),
            json.optString("fontFile").ifEmpty { null },
        )
    }
}

/** A title's letters or words timed to the beats over it (`titles.beats`). */
class Landing(val words: JSONArray, val looks: JSONObject)

/** A copy with these fields set; `null` takes one out. */
fun JSONObject.with(vararg fields: Pair<String, Any?>): JSONObject =
    JSONObject(toString()).apply { for ((name, value) in fields) if (value == null) remove(name) else put(name, value) }

/**
 * All that the text studio changes of a title: its style as the document
 * holds it, how it comes and goes ([motion], null for not at all) and what
 * of it lands on the beats ([by]: "letter", "word" or null). The document
 * keeps the last as timed words; here they are apart, since words that
 * change are timed anew.
 */
data class TitleLook(
    val style: JSONObject,
    val motion: JSONObject? = null,
    val by: String? = null,
    /** The files of the person's fonts used so far, by family. */
    val fonts: Map<String, String> = emptyMap(),
) {
    val words: String get() = style.optString("content")
    val family: String get() = style.optString("fontFamily").ifEmpty { DEFAULT_FAMILY }

    fun with(vararg fields: Pair<String, Any?>) = copy(style = style.with(*fields))

    /** Other words. The looks some of them had and the times they are said are by their place among the letters, so they go; the engine keeps the times of those left. */
    fun saying(words: String) = if (words == this.words) this else copy(style = style.with("content" to words, "runs" to null, "words" to null))

    fun setIn(font: FontCard) = with("fontFamily" to font.family).using(font.family, font.file)

    /** Dressed as [preset]: every field of its look, over the same words. */
    fun dressed(preset: TitlePreset) = copy(
        style = JSONObject(preset.style.toString()).apply {
            put("content", words)
            for (own in listOf("runs", "words", "wordLooks")) {
                remove(own)
                if (own != "runs") style.opt(own)?.let { put(own, it) }
            }
        },
    ).using(preset.style.optString("fontFamily"), preset.fontFile)

    private fun using(family: String, file: String?) = if (file == null) this else copy(fonts = fonts + (family to file))

    companion object {
        /** What a title that names no font is set in. */
        const val DEFAULT_FAMILY = "Hanken Grotesk"

        /** A new title's look: a font that has Russian letters too. */
        val fresh get() = TitleLook(JSONObject().put("content", "").put("fontFamily", "Inter").put("fontSize", 0.07).put("fontWeight", 700.0))

        /** The look of a title there is; a caption's timed words are its speech and stay in the style. */
        fun of(clip: Clip, caption: Boolean): TitleLook {
            val style = clip.text ?: return fresh
            val by = if (caption) null else landingOf(style)
            return TitleLook(if (by == null) style.with() else style.with("words" to null, "wordLooks" to null), clip.motion, by)
        }

        /** What of a title lands on beats, told by its timed words: letters where two of them share a word. */
        fun landingOf(style: JSONObject): String? {
            val words = style.optJSONArray("words")?.objects().orEmpty()
            val unseen = style.optJSONObject("wordLooks")?.optJSONObject("upcoming")?.optDouble("opacity", 1.0) == 0.0
            if (words.isEmpty() || !unseen) return null
            // The engine counts characters, not UTF-16 units.
            val letters = style.optString("content").codePoints().toArray()
            val apart = words.zipWithNext().all { (one, next) ->
                (one.optInt("to") until next.optInt("from")).any { it in letters.indices && Character.isWhitespace(letters[it]) }
            }
            return if (apart) "word" else "letter"
        }
    }
}

/** Colours as the document writes them: `#rrggbb`, or `#rrggbbaa` when some shows through. */
object Hex {
    private fun digits(hex: String) = hex.removePrefix("#").takeIf { (it.length == 6 || it.length == 8) && it.all { c -> c.digitToIntOrNull(16) != null } }

    /** The colour without its opacity, or null for what is no colour. */
    fun solid(hex: String): String? = digits(hex)?.let { "#" + it.take(6).lowercase() }

    fun opacity(hex: String): Double = digits(hex)?.takeIf { it.length == 8 }?.substring(6)?.toInt(16)?.div(255.0) ?: 1.0

    fun of(solid: String, opacity: Double): String {
        val alpha = Math.round(opacity.coerceIn(0.0, 1.0) * 255).toInt()
        val rgb = solid(solid) ?: "#000000"
        return if (alpha >= 255) rgb else rgb + "%02x".format(alpha)
    }

    /** Hue 0..360, saturation and brightness 0..1. */
    fun hsv(hex: String): Triple<Float, Float, Float> {
        val value = (solid(hex) ?: "#ffffff").drop(1).toInt(16)
        val (r, g, b) = listOf(value shr 16 and 255, value shr 8 and 255, value and 255).map { it / 255f }
        val most = maxOf(r, g, b)
        val span = most - minOf(r, g, b)
        val hue = when {
            span == 0f -> 0f
            most == r -> 60 * (((g - b) / span + 6) % 6)
            most == g -> 60 * ((b - r) / span + 2)
            else -> 60 * ((r - g) / span + 4)
        }
        return Triple(hue, if (most == 0f) 0f else span / most, most)
    }

    fun ofHsv(hue: Float, saturation: Float, value: Float): String {
        fun channel(n: Int): Int {
            val k = (n + hue / 60f) % 6
            return Math.round((value - value * saturation * minOf(k, 4 - k, 1f).coerceAtLeast(0f)) * 255)
        }
        return "#%02x%02x%02x".format(channel(5), channel(3), channel(1))
    }
}

/**
 * The edit that makes a title look as [look]. Always the whole of it, for
 * a run of edits that is one step to undo. On a caption lane ([captions]
 * is the lane's look) the words are the caption's own and the rest is
 * every caption's.
 */
fun Commands.dressTitle(clip: Clip, look: TitleLook, landing: Landing?, captions: JSONObject?): JSONObject {
    val commands = mutableListOf<JSONObject>()
    look.fonts[look.family]?.let { commands += addFont(look.family, it) }
    var style = look.style.with("content" to look.words.trimEnd())
    if (landing != null) style = style.with("words" to landing.words, "wordLooks" to landing.looks)
    commands += updateClip(clip.id, JSONObject().put("text", style).put("motion", look.motion ?: JSONObject.NULL))
    if (captions != null) {
        val lane = JSONObject(captions.optJSONObject("style")?.toString() ?: "{}")
        for (name in style.keys()) if (name !in OWN) lane.put(name, style.get(name))
        commands += setCaptionLook(clip.trackId, captions.with("style" to lane))
    }
    return commands.singleOrNull() ?: batch(commands)
}

/** What of a caption's style is its own and not its lane's. */
private val OWN = setOf("content", "runs", "words", "wordLooks")
