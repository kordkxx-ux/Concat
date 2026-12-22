// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.content.Context
import android.util.Base64
import app.concat.editor.api.SpeedPoint
import app.concat.editor.api.objects
import org.json.JSONArray
import org.json.JSONObject

/** An effect or a transition of a style, with the knobs it sets. */
data class StylePick(val id: String, val params: Map<String, Double> = emptyMap()) {
    /** As `beats.lay` takes it, the strength scaled: 1 as the style has it. */
    fun toJson(strength: Double = 1.0): JSONObject {
        val set = JSONObject()
        params.forEach { (key, value) -> set.put(key, if (key == "amount" && id in GRADED) (value * strength).coerceIn(0.0, 100.0) else value) }
        return JSONObject().put("package", id).put("params", set)
    }

    companion object {
        /** Those a lighter hand makes lighter; a 3D card at half strength is a double picture. */
        private val GRADED = setOf(
            "overflow.shake-in", "overflow.edit-shake", "overflow.cut-hit", "overflow.colour-hit", "overflow.block-glitch", "overflow.slice-shift",
            "overflow.swing", "overflow.twitch", "overflow.stretch-frame", "overflow.deep-glow", "overflow.dream-glow", "overflow.edge-glow",
        )

        fun list(array: JSONArray?): List<StylePick> = array?.objects()?.mapNotNull { json ->
            val id = json.optString("package").ifEmpty { return@mapNotNull null }
            val set = json.optJSONObject("params")
            val params = LinkedHashMap<String, Double>()
            set?.keys()?.forEach { key -> set.optDouble(key).takeIf { !it.isNaN() }?.let { params[key] = it } }
            StylePick(id, params)
        } ?: emptyList()
    }
}

/** How a whole edit is made: its pace, its velocity, and what goes on which beat. */
data class EditStyle(
    val name: String,
    /** The package whose picture stands for it. */
    val card: String,
    val pace: String = "beat",
    val velocity: Double = 75.0,
    val curve: List<SpeedPoint> = Ramps.velocity,
    /** How many of the ordinary beats get a hit. */
    val density: Double = 100.0,
    val hits: List<StylePick> = emptyList(),
    val strong: List<StylePick> = emptyList(),
    val transitions: List<StylePick> = emptyList(),
    val look: List<StylePick> = emptyList(),
    val dropHit: StylePick? = null,
    val buildUp: Boolean = true,
    val own: Boolean = false,
) {
    fun toJson(strength: Double = 1.0): JSONObject {
        fun all(picks: List<StylePick>) = JSONArray().apply { picks.forEach { put(it.toJson(strength)) } }
        return JSONObject().put("name", name).put("card", card).put("pace", pace).put("velocity", velocity)
            .put("curve", SpeedPoint.array(curve)).put("density", density)
            .put("hits", all(hits)).put("strong", all(strong)).put("transitions", all(transitions)).put("look", all(look))
            .put("dropHit", dropHit?.toJson(strength) ?: JSONObject.NULL).put("buildUp", buildUp)
    }

    companion object {
        fun from(json: JSONObject): EditStyle? {
            val name = json.optString("name").trim().take(40)
            if (name.isEmpty()) return null
            return EditStyle(
                name = name,
                card = json.optString("card").ifEmpty { "overflow.cut-hit" },
                pace = json.optString("pace").takeIf { it in setOf("auto", "bar", "second", "beat", "half") } ?: "beat",
                velocity = json.optDouble("velocity", 75.0).coerceIn(0.0, 100.0),
                curve = SpeedPoint.list(json.optJSONArray("curve")),
                density = json.optDouble("density", 100.0).coerceIn(0.0, 100.0),
                hits = StylePick.list(json.optJSONArray("hits")),
                strong = StylePick.list(json.optJSONArray("strong")),
                transitions = StylePick.list(json.optJSONArray("transitions")),
                look = StylePick.list(json.optJSONArray("look")),
                dropHit = json.optJSONObject("dropHit")?.let { StylePick.list(JSONArray().put(it)).firstOrNull() },
                buildUp = json.optBoolean("buildUp", true),
                own = true,
            )
        }
    }
}

private fun pick(id: String, vararg params: Pair<String, Double>) = StylePick("overflow.$id", params.toMap())
private fun pick(id: String, amount: Double, vararg params: Pair<String, Double>) = StylePick("overflow.$id", mapOf("amount" to amount) + params)

/** The styles that come with the app. */
val STYLES: List<EditStyle> = listOf(
    EditStyle(
        "Velocity", "overflow.shake-in",
        velocity = 85.0, density = 40.0,
        hits = listOf(pick("shake-in", 35.0, "vary" to 60.0)),
        strong = listOf(pick("shake-in", 65.0, "vary" to 100.0), pick("cut-hit", 60.0)),
        transitions = listOf(pick("smash-cut")),
        look = listOf(pick("edit-sharp", 35.0)),
        dropHit = pick("spin-in", 100.0),
    ),
    EditStyle(
        "Strips", "overflow.strips-cut",
        velocity = 80.0, density = 60.0,
        hits = listOf(pick("stretch-frame", 45.0), pick("shake-in", 45.0, "vary" to 100.0)),
        strong = listOf(pick("grid", 100.0, "count" to 3.0), pick("spin-in", 90.0)),
        transitions = listOf(pick("strips-cut"), pick("lens-cut"), pick("spin-cut")),
        dropHit = pick("blink", 100.0, "times" to 2.0),
    ),
    EditStyle(
        "Glitch", "overflow.block-glitch",
        velocity = 70.0, density = 80.0,
        hits = listOf(pick("slice-shift", 60.0), pick("colour-hit", 60.0), pick("twitch", 60.0), pick("stretch-frame", 40.0)),
        strong = listOf(pick("block-glitch", 65.0, "settle" to 8.0), pick("negative-flash", 80.0), pick("grid", 100.0)),
        transitions = listOf(pick("strips-cut"), pick("smash-cut")),
        dropHit = pick("blink", 100.0, "times" to 3.0),
    ),
    EditStyle(
        "Dream", "overflow.dream-glow",
        velocity = 85.0, density = 50.0,
        hits = listOf(pick("shake-in", 40.0, "vary" to 100.0)),
        strong = listOf(pick("shake-in", 75.0, "vary" to 100.0), pick("spin-in", 60.0)),
        transitions = listOf(pick("spin-cut"), pick("lens-cut")),
        look = listOf(pick("dream-glow", 60.0)),
        dropHit = pick("spin-in", 100.0),
    ),
    EditStyle(
        "Manga", "overflow.manga-ink",
        velocity = 70.0, density = 60.0,
        hits = listOf(pick("twitch", 55.0), pick("shake-in", 50.0, "vary" to 100.0)),
        strong = listOf(pick("negative-flash", 100.0), pick("grid", 100.0, "count" to 2.0)),
        transitions = listOf(pick("strips-cut"), pick("smash-cut")),
        look = listOf(pick("manga-ink", 90.0)),
        dropHit = pick("blink", 100.0, "times" to 2.0, "look" to 1.0),
    ),
    EditStyle(
        "3D", "overflow.cube",
        pace = "second", velocity = 65.0, density = 40.0,
        hits = listOf(pick("shake-in", 45.0, "vary" to 100.0)),
        strong = listOf(pick("card", 100.0), pick("cube", 100.0)),
        transitions = listOf(pick("flip-cut"), pick("lens-cut")),
        dropHit = pick("cube", 100.0, "spin" to 160.0),
    ),
    EditStyle(
        "Chaos", "overflow.grid",
        pace = "half", velocity = 90.0, density = 100.0,
        hits = listOf(
            pick("shake-in", 80.0, "vary" to 100.0), pick("slice-shift", 75.0), pick("colour-hit", 80.0), pick("twitch", 80.0), pick("swing", 70.0),
            pick("stretch-frame", 60.0),
        ),
        strong = listOf(pick("block-glitch", 85.0, "settle" to 8.0), pick("grid", 100.0, "count" to 4.0), pick("spin-in", 150.0), pick("negative-flash", 100.0)),
        transitions = listOf(pick("strips-cut"), pick("spin-cut"), pick("smash-cut"), pick("flip-cut"), pick("lens-cut")),
        dropHit = pick("blink", 100.0, "times" to 4.0),
    ),
    EditStyle("Clean", "overflow.edit-sharp", velocity = 60.0, look = listOf(pick("edit-sharp", 35.0)), buildUp = false),
)

/** Everything a style may put on an ordinary beat, a strong one, a cut, and the whole edit. */
val STYLE_HITS = listOf("shake-in", "cut-hit", "edit-shake", "colour-hit", "slice-shift", "block-glitch", "stretch-frame", "twitch", "swing", "negative-flash", "spin-in", "grid", "blink", "card", "cube")
val STYLE_TRANSITIONS = listOf("strips-cut", "lens-cut", "spin-cut", "smash-cut", "flip-cut")
val STYLE_LOOKS = listOf("dream-glow", "deep-glow", "edge-glow", "manga-ink", "edit-sharp")

/** What a style's package is called on a chip. */
fun styleName(id: String): String = id.removePrefix("overflow.").split('-').joinToString(" ") { part -> part.replaceFirstChar { it.uppercase() } }

/** The person's own styles on this phone, and a style as text to send to somebody. */
object StyleStore {
    private const val PREFS = "styles"
    private const val KEY = "own"
    private const val MARK = "OVERFLOW-STYLE:"

    fun own(context: Context): List<EditStyle> = try {
        JSONArray(context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "[]")).objects().mapNotNull(EditStyle::from)
    } catch (_: Exception) {
        emptyList()
    }

    fun keep(context: Context, styles: List<EditStyle>) {
        val held = JSONArray().apply { styles.forEach { put(it.toJson()) } }
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, held.toString()).apply()
    }

    fun asText(style: EditStyle): String = MARK + Base64.encodeToString(style.toJson().toString().toByteArray(), Base64.NO_WRAP or Base64.URL_SAFE)

    /** The style in [text] somebody sent, or nothing. */
    fun fromText(text: String): EditStyle? = try {
        val code = text.substringAfter(MARK, "").trim().takeWhile { !it.isWhitespace() }
        if (code.isEmpty()) null else EditStyle.from(JSONObject(String(Base64.decode(code, Base64.NO_WRAP or Base64.URL_SAFE))))
    } catch (_: Exception) {
        null
    }
}
