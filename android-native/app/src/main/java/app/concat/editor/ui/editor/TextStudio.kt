// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyHorizontalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.api.FontCard
import app.concat.editor.api.Hex
import app.concat.editor.api.TitleLook
import app.concat.editor.api.TitlePreset
import app.concat.editor.api.with
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** What a card draws when its font cannot write the title's words. */
private const val SAMPLE = "Aa"

/** The text studio's pages. */
private enum class Page(@StringRes val title: Int) {
    Styles(R.string.phoneText_styles),
    Font(R.string.textPanel_font),
    Colour(R.string.common_color),
    Outline(R.string.phoneText_outline),
    Plate(R.string.phoneText_plate),
    Animation(R.string.phoneClipLook_animation),
}

/** Draws a title's look on a card. */
private typealias DrawCard = suspend (style: JSONObject, clear: Boolean) -> ImageBitmap?

/**
 * The text studio: a title's words, and all of its look by pages, on
 * [clip] or on a new title. What is touched is seen at once; the check
 * keeps it and the cross puts everything back.
 */
@Composable
fun TextStudioPanel(model: EditorViewModel, clip: String?, onStudio: (TitleStudio) -> Unit, onClose: () -> Unit) {
    val studio = remember { model.titleStudio(clip) }
    SideEffect { onStudio(studio) }
    DisposableEffect(studio) { onDispose { studio.finish() } }
    val look = studio.look
    val focus = remember { FocusRequester() }
    val focused = LocalFocusManager.current
    var page by remember { mutableStateOf(Page.Styles) }
    LaunchedEffect(studio) { if (clip == null && look.words.isEmpty()) focus.requestFocus() }

    // The cards show the title's own words, once the typing pauses.
    var sample by remember { mutableStateOf(look.words) }
    LaunchedEffect(look.words) {
        if (studio.fonts.isNotEmpty()) delay(500)
        sample = look.words.trim().lineSequence().firstOrNull().orEmpty()
        studio.load()
    }

    ToolPanel(
        stringResource(if (clip == null) R.string.phonePanels_addText else if (studio.caption) R.string.phonePanels_caption else R.string.common_text),
        onClose = {
            studio.takeBack()
            onClose()
        },
        onConfirm = {
            studio.finish()
            onClose()
        },
    ) {
        BasicTextField(
            value = look.words,
            onValueChange = { studio.change(look.saying(it)) },
            textStyle = ConcatType.title.copy(color = ConcatColors.fg),
            cursorBrush = SolidColor(ConcatColors.accent),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
            maxLines = 3,
            modifier = Modifier.fillMaxWidth().focusRequester(focus),
            decorationBox = { field ->
                Box(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.md)).background(ConcatColors.launchField)
                        .padding(horizontal = Spacing.md, vertical = 10.dp),
                ) {
                    if (look.words.isEmpty()) Text(stringResource(R.string.phonePanels_enterText), style = ConcatType.title, color = ConcatColors.fgDim)
                    field()
                }
            },
        )
        if (studio.caption) PanelLabel(stringResource(R.string.phonePanels_captionNote))
        GlassTabs(Page.entries.map { stringResource(it.title) }, page.ordinal, {
            focused.clearFocus()
            page = Page.entries[it]
        })
        when (page) {
            Page.Styles -> PresetGrid(studio.presets, sample, studio::card) { studio.change(look.dressed(it)) }
            Page.Font -> {
                FontGrid(studio.fonts, look.family, sample, studio::card, onImport = studio::importFont) { studio.change(look.setIn(it)) }
                TypePage(look, studio::change)
            }
            Page.Colour -> ColourPage(look, studio::change)
            Page.Outline -> OutlinePage(look, studio::change)
            Page.Plate -> PlatePage(look, studio::change)
            Page.Animation -> {
                if (!studio.caption) LandingPicker(look.by, studio.listening, studio.note) { studio.change(look.copy(by = it)) }
                val length = model.ui.value.view?.clip(studio.clipId)?.duration ?: 3.0
                MotionPicker(studio.clipId, look.motion, length, onChange = { studio.change(studio.look.copy(motion = it)) }, live = true)
            }
        }
    }
}

// -- pictures of looks --

private val cards = LruCache<String, ImageBitmap>(96)

/** The look's card, drawn by the engine once and kept while the app runs. */
private suspend fun TitleStudio.card(style: JSONObject, clear: Boolean): ImageBitmap? {
    val key = "$clear$style"
    cards.get(key)?.let { return it }
    return try {
        val file = cardFile(style, clear)
        withContext(Dispatchers.IO) { BitmapFactory.decodeFile(file) }?.asImageBitmap()?.also { cards.put(key, it) }
    } catch (error: CancellationException) {
        throw error
    } catch (_: Exception) {
        null
    }
}

/** One look to pick, drawn, with its name under it. */
@Composable
private fun LookTile(name: String, picked: Boolean, covers: Boolean, style: JSONObject, clear: Boolean, draw: DrawCard, onPick: () -> Unit) {
    val key = style.toString()
    val picture by produceState<ImageBitmap?>(null, key) { value = draw(style, clear) }
    val shape = RoundedCornerShape(Radii.md)
    Column(Modifier.width(116.dp).alpha(if (covers) 1f else 0.5f), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.fillMaxWidth().height(60.dp).clip(shape).background(if (clear) ConcatColors.launchField else Color(0xFF1C1C1E))
                .border(if (picked) 2.dp else 1.dp, if (picked) ConcatColors.accent else ConcatColors.line, shape)
                .clickable(onClickLabel = name, onClick = onPick),
            contentAlignment = Alignment.Center,
        ) { picture?.let { Image(it, contentDescription = null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) } }
        Text(
            name, style = ConcatType.caption, color = if (picked) ConcatColors.accent else ConcatColors.fgMuted,
            maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp),
        )
    }
}

private val GRID_HEIGHT = 168.dp

@Composable
private fun PresetGrid(presets: List<TitlePreset>, words: String, draw: DrawCard, onPick: (TitlePreset) -> Unit) {
    var picked by remember { mutableStateOf<String?>(null) }
    LazyHorizontalGrid(
        GridCells.Fixed(2), Modifier.fillMaxWidth().height(GRID_HEIGHT),
        horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalArrangement = Arrangement.spacedBy(Spacing.xs),
    ) {
        items(presets, key = { it.id }) { preset ->
            val style = remember(preset, words) {
                // Its own words, coloured by their places, stay whole or go.
                if (words.isEmpty() && preset.covers) preset.style else preset.style.with("content" to if (preset.covers) words else SAMPLE, "runs" to null)
            }
            LookTile(preset.name, preset.id == picked, preset.covers, style, clear = false, draw) {
                picked = preset.id
                onPick(preset)
            }
        }
    }
}

@Composable
private fun FontGrid(fonts: List<FontCard>, picked: String, words: String, draw: DrawCard, onImport: (android.net.Uri?) -> Unit, onPick: (FontCard) -> Unit) {
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), onImport)
    val state = rememberLazyGridState()
    LaunchedEffect(fonts.isNotEmpty()) {
        // The one in use in sight, past the import tile.
        val at = fonts.indexOfFirst { it.family == picked }
        if (at > 1) state.scrollToItem(at + 1)
    }
    LazyHorizontalGrid(
        GridCells.Fixed(2), Modifier.fillMaxWidth().height(GRID_HEIGHT), state,
        horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalArrangement = Arrangement.spacedBy(Spacing.xs),
    ) {
        item {
            // Any file: phones rarely know a font by its type.
            val label = stringResource(R.string.textPanel_importFont)
            Column(Modifier.width(116.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Box(
                    Modifier.fillMaxWidth().height(60.dp).clip(RoundedCornerShape(Radii.md)).background(ConcatColors.accentSoft)
                        .clickable(onClickLabel = label) { pick.launch(arrayOf("*/*")) },
                    contentAlignment = Alignment.Center,
                ) { ConcatIcon(ConcatIcons.Plus, tint = ConcatColors.accent, size = 24.dp) }
                Text(label, style = ConcatType.caption, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp))
            }
        }
        items(fonts, key = { it.family }) { font ->
            val style = remember(font, words) {
                JSONObject().put("content", if (font.covers && words.isNotEmpty()) words else SAMPLE).put("fontFamily", font.family).put("fontWeight", 500.0).put("shadow", false)
            }
            LookTile(font.family, font.family == picked, font.covers, style, clear = true, draw) { onPick(font) }
        }
    }
}

// -- the pages --

private fun JSONObject.number(name: String, usual: Double): Float = optDouble(name, usual).let { if (it.isNaN()) usual else it }.toFloat()

/** Chips in a row that scrolls. */
@Composable
private fun ChipRow(content: @Composable () -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.xs)) { content() }

private fun percent(value: Float) = "${Math.round(value * 100)}%"

@Composable
private fun TypePage(look: TitleLook, onChange: (TitleLook) -> Unit) {
    val style = look.style
    val weight = style.number("fontWeight", 700.0)
    ChipRow {
        ChoiceChip(stringResource(R.string.textPanel_regular), weight < 600, { onChange(look.with("fontWeight" to 400.0)) })
        ChoiceChip(stringResource(R.string.textPanel_bold), weight >= 600 && weight < 800, { onChange(look.with("fontWeight" to 700.0)) })
        ChoiceChip(stringResource(R.string.phonePanels_black), weight >= 800, { onChange(look.with("fontWeight" to 900.0)) })
        for ((name, label) in listOf("italic" to R.string.textPanel_italic, "underline" to R.string.textPanel_underline, "strikethrough" to R.string.textPanel_strikethrough)) {
            val on = style.optBoolean(name)
            ChoiceChip(stringResource(label), on, { onChange(look.with(name to !on)) })
        }
    }
    ValueSlider(stringResource(R.string.common_size), style.number("fontSize", 0.09), 0.02f..0.3f, { "${Math.round(it * 100)}" }, onChange = { onChange(look.with("fontSize" to it.toDouble())) })
    val case = style.optString("textCase").ifEmpty { "original" }
    ChipRow {
        for ((name, label) in listOf("original" to R.string.phoneText_asTyped, "upper" to R.string.textPanel_uppercase, "lower" to R.string.textPanel_lowercase, "sentence" to R.string.textPanel_sentenceCase)) {
            ChoiceChip(stringResource(label), case == name, { onChange(look.with("textCase" to name)) })
        }
    }
    val align = style.optString("align").ifEmpty { "center" }
    ChipRow {
        for ((name, label) in listOf("left" to R.string.common_left, "center" to R.string.textPanel_center, "right" to R.string.common_right)) {
            ChoiceChip(stringResource(label), align == name, { onChange(look.with("align" to name)) })
        }
    }
    ValueSlider(stringResource(R.string.textPanel_tracking), style.number("tracking", 0.0), -0.05f..0.3f, ::percent, onChange = { onChange(look.with("tracking" to it.toDouble())) })
    ValueSlider(stringResource(R.string.textPanel_lineHeight), style.number("lineHeight", 1.2), 0.7f..2.5f, { "%.2f".format(it) }, onChange = { onChange(look.with("lineHeight" to it.toDouble())) })
}

@Composable
private fun ColourPage(look: TitleLook, onChange: (TitleLook) -> Unit) {
    // Words coloured apart (a ready look, the desktop) take the colour too: it is the title's.
    ColourPicker(look.style.optString("color").ifEmpty { "#ffffff" }, { onChange(look.with("color" to it, "runs" to null)) })
    ValueSlider(stringResource(R.string.common_opacity), look.style.number("opacity", 1.0), 0f..1f, ::percent, onChange = { onChange(look.with("opacity" to it.toDouble())) })
}

@Composable
private fun OutlinePage(look: TitleLook, onChange: (TitleLook) -> Unit) {
    val width = look.style.number("strokeWidth", 0.0)
    ValueSlider(stringResource(R.string.textPanel_stroke), width, 0f..0.03f, { "%.1f".format(it * 100) }, onChange = { onChange(look.with("strokeWidth" to it.toDouble())) })
    ColourPicker(look.style.optString("strokeColor").ifEmpty { "#000000" }, { colour ->
        // A colour picked for an outline there is none of asks for one.
        onChange(look.with("strokeColor" to colour, "strokeWidth" to (if (width > 0) width else 0.006f).toDouble()))
    })
    val shadow = look.style.optBoolean("shadow", true)
    ChipRow { ChoiceChip(stringResource(R.string.textPanel_dropShadow), shadow, { onChange(look.with("shadow" to !shadow)) }) }
}

@Composable
private fun PlatePage(look: TitleLook, onChange: (TitleLook) -> Unit) {
    val style = look.style
    val plate = style.optString("background")
    ColourPicker(plate, { colour -> onChange(look.with("background" to if (colour.isEmpty()) "" else Hex.of(colour, if (plate.isEmpty()) 1.0 else Hex.opacity(plate)))) }, none = true)
    if (plate.isEmpty()) return
    ValueSlider(stringResource(R.string.common_opacity), Hex.opacity(plate).toFloat(), 0.05f..1f, ::percent, onChange = { onChange(look.with("background" to Hex.of(plate, it.toDouble()))) })
    ValueSlider(stringResource(R.string.textPanel_cornerRadius), style.number("backgroundRadius", 0.0135), 0f..0.1f, ::percent, onChange = { onChange(look.with("backgroundRadius" to it.toDouble())) })
    val across = style.number("backgroundPaddingX", 0.0315)
    val down = style.number("backgroundPaddingY", 0.018)
    ValueSlider(stringResource(R.string.textPanel_padding), across, 0f..0.1f, ::percent, onChange = {
        // The sides keep their proportion.
        val ratio = if (across > 0.001f) down / across else 0.57f
        onChange(look.with("backgroundPaddingX" to it.toDouble(), "backgroundPaddingY" to (it * ratio).toDouble()))
    })
}

@Composable
private fun LandingPicker(by: String?, listening: Boolean, note: String?, onPick: (String?) -> Unit) {
    PanelLabel(stringResource(R.string.phoneText_landing))
    ChipRow {
        for ((name, label) in listOf(null to R.string.phoneCommon_none, "letter" to R.string.phoneText_byLetter, "word" to R.string.phoneText_byWord)) {
            ChoiceChip(stringResource(label), by == name, { onPick(name) })
        }
    }
    Text(
        if (listening) stringResource(R.string.beats_listening) else note ?: stringResource(R.string.phoneText_landingNote),
        style = ConcatType.caption, color = if (note != null && !listening) ConcatColors.accent else ConcatColors.fgDim,
    )
}

private val RAINBOW = Brush.sweepGradient((0..6).map { Color.hsv(it * 60f % 360f, 0.85f, 1f) })

/**
 * A colour: the usual ones a tap away, and any other by its hue, how much
 * of it and how bright. With [none], no colour is one of the choices, an
 * empty string. The opacity is not touched.
 */
@Composable
fun ColourPicker(hex: String, onPick: (String) -> Unit, none: Boolean = false) {
    val solid = Hex.solid(hex)
    var open by remember { mutableStateOf(false) }
    // Kept apart from the colour, which forgets its hue as it nears grey.
    var hue by remember { mutableIntStateOf(Hex.hsv(hex).first.toInt()) }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (none) {
            Swatch(SolidColor(ConcatColors.launchField), hex.isEmpty(), stringResource(R.string.phoneCommon_none), ConcatIcons.Close) { onPick("") }
        }
        Swatch(RAINBOW, open, stringResource(R.string.common_custom)) {
            open = !open
            if (solid != null) hue = Hex.hsv(solid).first.toInt()
            if (open && solid == null) onPick(Hex.ofHsv(hue.toFloat(), 0.8f, 1f))
        }
        for (colour in TEXT_COLOURS) Swatch(SolidColor(colourOf(colour)), colour == solid, colour) { onPick(colour) }
    }
    if (open && solid != null) {
        val (_, saturation, value) = Hex.hsv(solid)
        ValueSlider(stringResource(R.string.phoneText_hue), hue.toFloat(), 0f..360f, { "${it.toInt()}°" }, onChange = {
            hue = it.toInt()
            // A grey has no hue to turn: it takes one.
            onPick(Hex.ofHsv(it, if (saturation < 0.05f) 0.8f else saturation, if (value < 0.05f) 1f else value))
        })
        ValueSlider(stringResource(R.string.phoneColour_saturation), saturation, 0f..1f, ::percent, onChange = { onPick(Hex.ofHsv(hue.toFloat(), it, value)) })
        ValueSlider(stringResource(R.string.phoneColour_brightness), value, 0f..1f, ::percent, onChange = { onPick(Hex.ofHsv(hue.toFloat(), saturation, it)) })
    }
}

@Composable
private fun Swatch(fill: Brush, picked: Boolean, label: String, icon: androidx.compose.ui.graphics.vector.ImageVector? = null, onClick: () -> Unit) {
    Box(
        Modifier.size(34.dp).clip(CircleShape)
            .border(if (picked) 2.dp else 1.dp, if (picked) ConcatColors.accent else ConcatColors.lineStrong, CircleShape)
            .padding(if (picked) 4.dp else 0.dp).clip(CircleShape).background(fill)
            .clickable(onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { if (icon != null) ConcatIcon(icon, tint = ConcatColors.fgMuted, size = 16.dp) }
}
