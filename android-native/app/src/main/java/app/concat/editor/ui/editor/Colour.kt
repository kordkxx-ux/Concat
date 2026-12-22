// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.graphics.Bitmap
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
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
import app.concat.editor.api.ClipKind
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs
import kotlin.math.sqrt
import org.json.JSONObject

internal const val MATCH = "overflow.colour-match"
private const val ADJUST = "concat.adjust"

/** A picture's colour in five numbers, each of a hundred: its middle, how far its light spreads, and how colourful it is. */
class ColourStats(val red: Double, val green: Double, val blue: Double, val spread: Double, val colour: Double) {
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

private class Dial(val key: String, val label: Int, val low: Float, val high: Float, val rest: Float)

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
    Dial("saturation", R.string.phoneColour_saturation, -100f, 100f, 0f),
    // Kelvins the other way round: warm to the right, as every phone's gallery has it.
    Dial(TEMPERATURE, R.string.phoneColour_warmth, -100f, 100f, 0f),
    Dial("tint", R.string.phoneColour_tint, -100f, 100f, 0f),
)
private val DETAIL = listOf(
    Dial("sharpen", R.string.phoneColour_sharpen, 0f, 100f, 0f),
    Dial("fade", R.string.phoneColour_fade, 0f, 100f, 0f),
    Dial("vignette", R.string.phoneColour_vignette, 0f, 100f, 0f),
)

/** Colour: ready looks, light, colour and detail by hand, and the colour of a picture somebody liked. */
@Composable
fun ColourPanel(editor: EditorViewModel, onPickPicture: () -> Unit, onPickLut: () -> Unit, onMore: () -> Unit, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val library = Library.of(LocalContext.current)
    val clip = ui.view?.clip(ui.selected)?.takeIf { it.kind != ClipKind.Audio && it.kind != ClipKind.Transition }
    var page by rememberSaveable { mutableStateOf(0) }
    val link = clip?.videoEffects?.firstOrNull { it.id == ADJUST }
    val held = remember(clip?.id) { mutableStateMapOf<String, Double>() }
    // What an undo or another clip says, unless a finger is ahead of it.
    LaunchedEffect(clip?.id, link == null) {
        held.clear()
        link?.params?.let(held::putAll)
    }
    LaunchedEffect(ui.view != null) { editor.chooseVideo() }

    ToolPanel(stringResource(R.string.phoneLibrary_colour), onClose = onClose, onConfirm = onClose, actions = {
        GhostButton(stringResource(R.string.phoneHits_allClips), { clip?.let { c -> editor.copyChainToAll(c.id) { it == ADJUST || it == MATCH || it in LOOKS_BY_ID } } }, enabled = clip != null, height = 30.dp)
    }) {
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((i, name) in listOf(R.string.phoneColour_ready, R.string.phoneColour_light, R.string.phoneLibrary_colour, R.string.phoneColour_detail, R.string.phoneColour_match).withIndex()) {
                ChoiceChip(stringResource(name), page == i, { page = i })
            }
        }
        if (clip == null) {
            PanelLabel(stringResource(R.string.phoneEditor_selectClipFirst))
            return@ToolPanel
        }
        when (page) {
            0 -> {
                ReelClock()
                LazyRow(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    items(library.presets.filter { it.category == "Colour" }, key = { it.id }) { preset ->
                        SmallTile(preset.card, preset.name, on = false) {
                            library.used(preset.card)
                            editor.putLook(preset.name, preset.links())
                        }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    GhostButton(stringResource(R.string.phoneColour_moreLooks), onMore, icon = ConcatIcons.Filter, height = 34.dp)
                    GhostButton(stringResource(R.string.phoneColour_lut), onPickLut, icon = ConcatIcons.Import, height = 34.dp)
                }
            }
            4 -> {
                PanelLabel(stringResource(R.string.phoneColour_matchNote))
                GhostButton(stringResource(R.string.phoneColour_pick), onPickPicture, enabled = !ui.busy, icon = ConcatIcons.Image, modifier = Modifier.fillMaxWidth())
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
            else -> {
                val dials = when (page) {
                    1 -> LIGHT
                    2 -> COLOUR
                    else -> DETAIL
                }
                for (dial in dials) {
                    val value = held[dial.key]?.let { toShown(dial.key, it) } ?: dial.rest
                    ValueSlider(
                        stringResource(dial.label),
                        value,
                        dial.low..dial.high,
                        { if (dial.key == "exposure") "%+.2f".format(it) else "%.0f".format(it) },
                        onChange = { raw ->
                            // The middle holds on to the thumb a little.
                            val next = if (abs(raw - dial.rest) < (dial.high - dial.low) * 0.012f) dial.rest else raw
                            held[dial.key] = toKnob(dial.key, next)
                            val params = JSONObject()
                            held.forEach { (key, one) -> params.put(key, one) }
                            val out = JSONObject((link?.raw ?: JSONObject()).toString()).put("id", ADJUST).put("params", params).put("enabled", true)
                            editor.setOnly(clip.id, ADJUST, out)
                        },
                    )
                }
                GhostButton(stringResource(R.string.phoneCommon_reset), {
                    held.clear()
                    val at = clip.videoEffects.indexOfFirst { it.id == ADJUST }
                    if (at >= 0) editor.removeLink(clip.id, "videoEffects", at)
                }, enabled = link != null, icon = ConcatIcons.Reset, height = 34.dp)
            }
        }
    }
}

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
