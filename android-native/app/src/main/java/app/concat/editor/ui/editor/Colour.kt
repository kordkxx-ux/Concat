// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.graphics.Bitmap
import android.os.SystemClock
import androidx.annotation.StringRes
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Glance
import app.concat.editor.api.ScopeKind
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs
import kotlin.math.sqrt
import kotlinx.coroutines.delay
import org.json.JSONObject

internal const val MATCH = "overflow.colour-match"
internal const val ADJUST = "concat.adjust"
private const val MIXER = "overflow.colour-mixer"
private const val CLARITY = "overflow.clarity"

/** The colour tools' own links, in the order they work in under everything else on a clip. */
internal val GRADE = listOf(MATCH, ADJUST, MIXER, CLARITY)

/** A picture's colour in five numbers, each of a hundred: its middle, how far its light spreads, and how colourful it is. */
class ColourStats(val red: Double, val green: Double, val blue: Double, val spread: Double, val colour: Double) {
    /** The knobs of [MATCH] that bring a picture of this colour to [wanted]. */
    fun to(wanted: ColourStats): JSONObject = JSONObject().put("amount", 85.0)
        .put("r_from", red).put("g_from", green).put("b_from", blue).put("spread_from", spread)
        .put("r_to", wanted.red).put("g_to", wanted.green).put("b_to", wanted.blue).put("spread_to", wanted.spread)
        .put("sat", (100.0 * wanted.colour / colour.coerceAtLeast(1.0)).coerceIn(40.0, 220.0))

    companion object {
        fun of(picture: Bitmap): ColourStats {
            val small = Bitmap.createScaledBitmap(picture.copy(Bitmap.Config.ARGB_8888, false), 64, 64, true)
            val pixels = IntArray(64 * 64)
            small.getPixels(pixels, 0, 64, 0, 0, 64, 64)
            // Black bars around a picture are not its colour.
            val seen = pixels.filter { (it shr 16 and 255) + (it shr 8 and 255) + (it and 255) > 6 }.ifEmpty { pixels.toList() }
            var r = 0.0
            var g = 0.0
            var b = 0.0
            var light = 0.0
            var square = 0.0
            var colour = 0.0
            for (pixel in seen) {
                val red = (pixel shr 16 and 255) / 255.0
                val green = (pixel shr 8 and 255) / 255.0
                val blue = (pixel and 255) / 255.0
                val y = 0.2126 * red + 0.7152 * green + 0.0722 * blue
                r += red
                g += green
                b += blue
                light += y
                square += y * y
                colour += maxOf(red, green, blue) - minOf(red, green, blue)
            }
            val n = seen.size.toDouble()
            val spread = sqrt((square / n - (light / n) * (light / n)).coerceAtLeast(0.0))
            return ColourStats(r / n * 100, g / n * 100, b / n * 100, (spread * 100).coerceIn(2.0, 60.0), colour / n * 100)
        }
    }
}

private class Dial(val key: String, val label: Int, val low: Float, val high: Float, val rest: Float, val of: String = ADJUST)

private const val TEMPERATURE = "temperature"

private fun toKnob(key: String, shown: Float): Double = if (key == TEMPERATURE) 6500.0 - shown * 45.0 else shown.toDouble()
private fun toShown(key: String, held: Double): Float = if (key == TEMPERATURE) ((6500.0 - held) / 45.0).toFloat() else held.toFloat()

private val LIGHT = listOf(
    Dial("exposure", R.string.phoneColour_exposure, -3f, 3f, 0f),
    Dial("contrast", R.string.phoneColour_contrast, -100f, 100f, 0f),
    Dial("highlights", R.string.phoneColour_highlights, -100f, 100f, 0f),
    Dial("shadows", R.string.phoneColour_shadows, -100f, 100f, 0f),
    Dial("whites", R.string.phoneColour_whites, -100f, 100f, 0f),
    Dial("blacks", R.string.phoneColour_blacks, -100f, 100f, 0f),
    Dial("brightness", R.string.phoneColour_brightness, -100f, 100f, 0f),
)
private val COLOUR = listOf(
    Dial("vibrance", R.string.phoneColour_vibrance, -100f, 100f, 0f, CLARITY),
    Dial("saturation", R.string.phoneColour_saturation, -100f, 100f, 0f),
    // Kelvins the other way round: warm to the right, as every phone's gallery has it.
    Dial(TEMPERATURE, R.string.phoneColour_warmth, -100f, 100f, 0f),
    Dial("tint", R.string.phoneColour_tint, -100f, 100f, 0f),
)
private val DETAIL = listOf(
    Dial("clarity", R.string.phoneColour_clarity, -100f, 100f, 0f, CLARITY),
    Dial("dehaze", R.string.phoneColour_dehaze, -100f, 100f, 0f, CLARITY),
    Dial("sharpen", R.string.phoneColour_sharpen, 0f, 100f, 0f),
    Dial("fade", R.string.phoneColour_fade, 0f, 100f, 0f),
    Dial("vignette", R.string.phoneColour_vignette, 0f, 100f, 0f),
    Dial("grain", R.string.phoneColour_grain, 0f, 100f, 0f, CLARITY),
)

/** The pages of the colour screen. */
enum class ColourPage(@StringRes val label: Int) {
    Ready(R.string.phoneColour_ready),
    Light(R.string.phoneColour_light),
    Colour(R.string.phoneLibrary_colour),
    Curves(R.string.phoneColour_curves),
    Wheels(R.string.phoneColour_wheels),
    Mixer(R.string.phoneColour_mixer),
    Detail(R.string.phoneColour_detail),
    Match(R.string.phoneColour_match),
}

/**
 * The knobs of package [id] on [clip] as a finger has them: ahead of the
 * clip while it moves, and the clip's own again once it rests, so an undo,
 * auto colour and another clip all show.
 */
private class Knobs(private val editor: EditorViewModel, private val clip: Clip, val id: String, private val held: MutableState<Map<String, Double>>, private val touched: LongArray) {
    val values: Map<String, Double> get() = held.value
    private val link = clip.videoEffects.firstOrNull { it.id == id }

    fun show(next: Map<String, Double>) {
        held.value = next
        touched[0] = SystemClock.uptimeMillis()
    }

    fun put(next: Map<String, Double>) {
        if (next.isEmpty() && held.value.isEmpty()) return
        show(next)
        val at = clip.videoEffects.indexOfFirst { it.id == id }
        // Nothing left of it: the clip is without the link, not with an idle one.
        if (next.isEmpty() && at >= 0 && link?.raw?.optJSONObject("keys") == null) return editor.removeLink(clip.id, "videoEffects", at)
        val params = JSONObject()
        next.forEach { (key, one) -> params.put(key, one) }
        editor.setOnly(clip.id, id, JSONObject((link?.raw ?: JSONObject()).toString()).put("id", id).put("params", params).put("enabled", true))
    }
}

@Composable
private fun knobsOf(editor: EditorViewModel, clip: Clip, id: String): Knobs {
    val told = clip.videoEffects.firstOrNull { it.id == id }?.params.orEmpty()
    val held = remember(clip.id, id) { mutableStateOf(told) }
    val touched = remember(clip.id, id) { LongArray(1) }
    LaunchedEffect(clip.id, id, told) {
        // What comes back while a finger moves is where it was, not where it is.
        val rest = touched[0] + 600 - SystemClock.uptimeMillis()
        if (rest > 0) delay(rest)
        held.value = told
    }
    return Knobs(editor, clip, id, held, touched)
}

/** Colour: ready looks, light, colour, curves, wheels, each hue and detail by hand, scopes to see them by, and the colour of a picture somebody liked. */
@Composable
fun ColourPanel(
    editor: EditorViewModel, onPickPicture: () -> Unit, onPickLut: () -> Unit, onMore: () -> Unit, onClose: () -> Unit, start: ColourPage = ColourPage.Ready, scopes: Boolean = false,
) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val library = Library.of(LocalContext.current)
    val clip = ui.view?.clip(ui.selected)?.takeIf { it.kind != ClipKind.Audio && it.kind != ClipKind.Transition }
    var page by rememberSaveable { mutableStateOf(start) }
    var scoped by rememberSaveable { mutableStateOf(scopes) }
    var kind by rememberSaveable { mutableStateOf(ScopeKind.Parade) }
    var frame by remember { mutableStateOf<Glance?>(null) }
    LaunchedEffect(ui.view != null) { editor.chooseVideo() }
    // Measured once the picture rests: not while it plays, nor for every move of a finger.
    if (scoped || page == ColourPage.Curves) {
        AtPlayhead(editor) { at ->
            LaunchedEffect(ui.view, ui.playing, if (ui.playing) -1.0 else at) {
                if (ui.playing) return@LaunchedEffect
                delay(250)
                editor.glance(at)?.let { frame = it }
            }
        }
    }

    ToolPanel(stringResource(R.string.phoneLibrary_colour), onClose = onClose, onConfirm = onClose, actions = {
        IconAction(ConcatIcons.Meter, stringResource(R.string.phoneColour_scopes), { scoped = !scoped }, tint = if (scoped) ConcatColors.accentHover else ConcatColors.fg, size = 20.dp)
        GhostButton(stringResource(R.string.phoneHits_allClips), { clip?.let { c -> editor.copyChainToAll(c.id) { it in GRADE || it in LOOKS_BY_ID } } }, enabled = clip != null, height = 30.dp)
    }) {
        GlassTabs(ColourPage.entries.map { stringResource(it.label) }, page.ordinal, { page = ColourPage.entries[it] }, Modifier.fillMaxWidth())
        if (clip == null) {
            PanelLabel(stringResource(R.string.phoneEditor_selectClipFirst))
            return@ToolPanel
        }
        if (scoped) ScopeView(frame, kind) { kind = it }
        val adjust = knobsOf(editor, clip, ADJUST)
        val mixer = knobsOf(editor, clip, MIXER)
        val clarity = knobsOf(editor, clip, CLARITY)
        when (page) {
            ColourPage.Ready -> {
                ReelClock()
                LazyRow(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    items(library.presets.filter { it.category == "Colour" }, key = { it.id }) { preset ->
                        SmallTile(preset.card, preset.name, on = false) {
                            library.used(preset.card)
                            editor.putLook(preset.name, preset.links())
                        }
                    }
                }
                AutoRow(editor, ui.busy)
                SideRow {
                    GhostButton(stringResource(R.string.phoneColour_moreLooks), onMore, icon = ConcatIcons.Filter, height = 34.dp)
                    GhostButton(stringResource(R.string.phoneColour_lut), onPickLut, icon = ConcatIcons.Import, height = 34.dp)
                }
            }
            ColourPage.Match -> {
                PanelLabel(stringResource(R.string.phoneColour_matchNote))
                GhostButton(stringResource(R.string.phoneColour_pick), onPickPicture, enabled = !ui.busy, icon = ConcatIcons.Image, modifier = Modifier.fillMaxWidth())
                GhostButton(stringResource(R.string.phoneColour_matchOthers), editor::matchOthers, enabled = !ui.busy, icon = ConcatIcons.Film, modifier = Modifier.fillMaxWidth())
                PanelLabel(stringResource(R.string.phoneColour_matchOthersNote))
                val at = clip.videoEffects.indexOfFirst { it.id == MATCH }
                if (at >= 0) {
                    val match = clip.videoEffects[at]
                    var strength by remember(clip.id) { mutableStateOf((match.params["amount"] ?: 80.0).toFloat()) }
                    ValueSlider(stringResource(R.string.phoneHits_strength), strength, 0f..100f, { "%.0f%%".format(it) }, onChange = {
                        strength = it
                        editor.setLink(clip.id, "videoEffects", at, match.withParam("amount", it.toDouble()))
                    })
                    GhostButton(stringResource(R.string.common_remove), { editor.removeLink(clip.id, "videoEffects", at) }, icon = ConcatIcons.Trash, height = 34.dp)
                }
            }
            ColourPage.Curves -> CurvesPage(adjust.values, frame, adjust::put)
            ColourPage.Wheels -> {
                WheelsPage(adjust.values, adjust::put)
                ResetButton(editor, clip, adjust) { key -> WHEELS.any { key.startsWith("$it.") } }
            }
            ColourPage.Mixer -> {
                MixerPage(mixer.values, mixer::put)
                ResetButton(editor, clip, mixer) { true }
            }
            else -> {
                val dials = when (page) {
                    ColourPage.Light -> LIGHT
                    ColourPage.Colour -> COLOUR
                    else -> DETAIL
                }
                if (page != ColourPage.Detail) AutoRow(editor, ui.busy)
                for (dial in dials) {
                    val knobs = if (dial.of == CLARITY) clarity else adjust
                    val value = knobs.values[dial.key]?.let { toShown(dial.key, it) } ?: dial.rest
                    ValueSlider(
                        stringResource(dial.label),
                        value,
                        dial.low..dial.high,
                        { if (dial.key == "exposure") "%+.2f".format(it) else "%.0f".format(it) },
                        onChange = { raw ->
                            // The middle holds on to the thumb a little.
                            val next = if (abs(raw - dial.rest) < (dial.high - dial.low) * 0.012f) dial.rest else raw
                            knobs.put(if (next == dial.rest) knobs.values - dial.key else knobs.values + (dial.key to toKnob(dial.key, next)))
                        },
                    )
                }
                val keys = dials.map { it.key }.toSet()
                ResetButton(editor, clip, adjust, clarity) { it in keys }
            }
        }
    }
}

private val WHEELS = listOf("lift", "gamma", "gain")

/** Colour put right by itself, for the clip or for every one on its track. */
@Composable
private fun AutoRow(editor: EditorViewModel, busy: Boolean) = SideRow {
    AccentButton(stringResource(R.string.phoneColour_auto), { editor.autoColour(false) }, enabled = !busy, icon = ConcatIcons.Wand, height = 36.dp)
    GhostButton(stringResource(R.string.phoneColour_autoAll), { editor.autoColour(true) }, enabled = !busy, height = 36.dp)
}

/** Only what its page sets goes back, not the other pages' work. */
@Composable
private fun ResetButton(editor: EditorViewModel, clip: Clip, vararg of: Knobs, mine: (String) -> Boolean) =
    GhostButton(stringResource(R.string.phoneCommon_reset), {
        val left = of.filter { it.values.keys.any(mine) }.associate { knobs -> knobs.id to knobs.values.filterKeys { !mine(it) } }
        for (knobs in of) left[knobs.id]?.let(knobs::show)
        editor.setKnobs(clip.id, left)
    }, enabled = of.any { it.values.keys.any(mine) }, icon = ConcatIcons.Reset, height = 34.dp)

/** What a colour preset may be made of: one look takes the place of another. */
internal val LOOKS_BY_ID = setOf("overflow.cc-punch", "overflow.split-tone", "overflow.gradient-map")

/** A small moving picture with its name, for a panel's row. */
@Composable
fun SmallTile(card: String, name: String, on: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(Radii.md)
    Column(Modifier.width(72.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(72.dp).clip(shape).border(if (on) 2.dp else 1.dp, if (on) ConcatColors.accent else ConcatColors.line, shape).clickable(onClick = onClick)) {
            PackagePicture(card, name, Modifier.fillMaxSize())
        }
        Text(
            name, style = ConcatType.caption, color = if (on) ConcatColors.accent else ConcatColors.fg,
            maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp),
        )
    }
}
