// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.Spacing
import org.json.JSONObject

/** The brush in hand: what the panel sets and the preview paints with. */
@Stable
class BrushDesk {
    /** Takes away what it goes over, or gives it back. */
    var removes by mutableStateOf(false)

    /** Finds the edge of the thing it touches by itself, on every frame. */
    var smart by mutableStateOf(true)

    /** How wide, a share of the frame's width. */
    var size by mutableFloatStateOf(0.08f)

    /** What a cutout made by the first stroke keeps by itself. */
    var subject by mutableStateOf("person")

    val tool: String get() = if (smart) (if (removes) "smartEraser" else "smartBrush") else (if (removes) "eraser" else "brush")
}

/** What of a chain is the line round a cutout, so that another takes its place. */
private val LINES = setOf("overflow.outline", "overflow.sticker", "overflow.echo", "overflow.silhouette")

@Composable
private fun Chips(content: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, content = content)

/**
 * A cutout put right by hand: a finger on the preview gives back what was
 * cut off or takes away what was left ([BrushOverlay]), and a line is
 * drawn round what is kept. While it is open the clip is shown whole, what
 * is kept tinted.
 */
@Composable
fun BrushPanel(clip: Clip, position: Double, desk: BrushDesk, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val library = Library.of(LocalContext.current)
    var lining by remember { mutableStateOf(false) }
    // A line is judged on the edit as it will be, a stroke on the whole picture.
    LaunchedEffect(clip.id, clip.trackId, clip.start, lining) { editor.showPainting(if (lining) null else clip) }
    DisposableEffect(Unit) { onDispose { editor.showPainting(null) } }
    BrushBody(
        clip, position >= clip.start && position < clip.end, desk, ui.cutting, ui.busy, lining, { lining = it }, library.presets.filter { it.category == "Cutout" },
        BrushActions(
            cut = { editor.setCutout(it) },
            tune = { strokes, feather, subject -> editor.tuneCutout(clip.id, strokes, feather, subject) },
            stop = editor::cancelCutouts,
            line = { links -> editor.putLine(clip, clip.videoEffects.filter { it.id !in LINES }.map { it.raw } + links) },
        ),
        onClose,
    )
}

/** What the panel asks for. */
class BrushActions(
    val cut: (subject: String?) -> Unit,
    val tune: (strokes: Int?, feather: Double?, subject: String?) -> Unit,
    val stop: () -> Unit,
    val line: (List<JSONObject>) -> Unit,
)

/** The panel itself, on plain state. */
@Composable
fun BrushBody(clip: Clip, on: Boolean, desk: BrushDesk, cutting: Pair<Boolean, Float>?, busy: Boolean, lining: Boolean, onLining: (Boolean) -> Unit, looks: List<Preset>, act: BrushActions, onClose: () -> Unit) {
    val cut = clip.cut
    ToolPanel(stringResource(R.string.phoneBrush_title), onClose = onClose, onConfirm = onClose, actions = {
        if (cut != null && cut.strokes > 0) {
            IconAction(ConcatIcons.Undo, stringResource(R.string.phoneBrush_undo), { act.tune(cut.strokes - 1, null, null) }, enabled = !busy, box = 36.dp)
        }
    }) {
        if (cutting != null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                PanelLabel(stringResource(if (cutting.first) R.string.phoneCutout_fetching else R.string.phoneBrush_working, (cutting.second * 100).toInt()), Modifier.weight(1f))
                GhostButton(stringResource(R.string.common_cancel), act.stop, height = 30.dp)
            }
            LinearProgressIndicator(progress = { cutting.second }, modifier = Modifier.fillMaxWidth())
        }
        if (cut == null) {
            PanelLabel(stringResource(R.string.phoneBrush_first))
            Chips {
                ChoiceChip(stringResource(R.string.phoneCutout_person), desk.subject == "person", { desk.subject = "person" })
                ChoiceChip(stringResource(R.string.phoneCutout_object), desk.subject == "object", { desk.subject = "object" })
                AccentButton(stringResource(R.string.phoneCutout_go), { act.cut(desk.subject) }, enabled = !busy, icon = ConcatIcons.Razor, height = 34.dp)
            }
            return@ToolPanel
        }
        GlassTabs(listOf(stringResource(R.string.clipInspector_brush), stringResource(R.string.phoneBrush_line)), if (lining) 1 else 0, { onLining(it == 1) }, Modifier.fillMaxWidth())
        if (lining) {
            LineBody(clip, looks, act.line)
            return@ToolPanel
        }
        Chips {
            ChoiceChip(stringResource(R.string.phoneBrush_keep), !desk.removes, { desk.removes = false })
            ChoiceChip(stringResource(R.string.phoneBrush_remove), desk.removes, { desk.removes = true })
            ChoiceChip(stringResource(R.string.phoneBrush_smart), desk.smart, { desk.smart = !desk.smart })
        }
        PanelLabel(stringResource(if (!on) R.string.phoneBrush_away else if (desk.smart) R.string.phoneBrush_smartNote else R.string.phoneBrush_plainNote))
        ValueSlider(stringResource(R.string.common_size), desk.size, 0.01f..0.3f, { "${(it * 100).toInt()}%" }, onChange = { desk.size = it })
        var edge by remember(clip.id, cut.feather) { mutableFloatStateOf(cut.feather.toFloat()) }
        ValueSlider(stringResource(R.string.clipInspector_feather), edge, 0f..0.05f, { "%.1f%%".format(it * 100) }, onChange = { edge = it }, onDone = { act.tune(null, edge.toDouble(), null) })
        Chips {
            for ((subject, name) in listOf("person" to R.string.phoneCutout_person, "object" to R.string.phoneCutout_object)) {
                ChoiceChip(stringResource(name), cut.subject == subject, { if (cut.subject != subject) act.tune(null, null, subject) }, enabled = !busy)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            GhostButton(stringResource(R.string.phoneBrush_clear, cut.strokes), { act.tune(0, null, null) }, Modifier.weight(1f), enabled = cut.strokes > 0 && !busy, height = 34.dp)
            GhostButton(stringResource(R.string.phoneCutout_giveBack), { act.cut(null) }, Modifier.weight(1f), enabled = !busy, height = 34.dp)
        }
    }
}

/** The line round what is kept: a ready one, and its width, glow and colour. */
@Composable
private fun LineBody(clip: Clip, looks: List<Preset>, onLine: (List<JSONObject>) -> Unit) {
    val worn = clip.videoEffects.filter { it.id in LINES }
    fun same(look: Preset) = look.chain.map { it.optString("id") } == worn.map { it.id } &&
        look.chain.zip(worn).all { (link, held) ->
            val params = link.optJSONObject("params") ?: JSONObject()
            // What the sliders below set is the person's own; the rest is what makes one look or another.
            (params.keys().asSequence().toSet() + held.params.keys - setOf("width", "glow", "hue")).all { params.optDouble(it, 0.0) == (held.params[it] ?: 0.0) }
        }
    LazyRow(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        item(key = "plain") { SmallTile("plain", stringResource(R.string.phoneCutout_plain), worn.isEmpty()) { onLine(emptyList()) } }
        items(looks, key = { it.id }) { look -> SmallTile(look.card, look.name, worn.isNotEmpty() && same(look)) { onLine(look.links()) } }
    }
    val line = worn.firstOrNull { it.id == "overflow.outline" } ?: return
    val place = worn.indexOf(line)
    fun put(vararg params: Pair<String, Double>) = onLine(worn.mapIndexed { i, held -> if (i != place) held.raw else params.fold(held) { link, (key, value) -> app.concat.editor.api.AppliedEffect.from(link.withParam(key, value)) }.raw })
    LineKnob(R.string.common_width, line.params["width"] ?: 35.0, 100f, "%") { put("width" to it) }
    LineKnob(R.string.phoneBrush_glow, line.params["glow"] ?: 45.0, 100f, "%") { put("glow" to it) }
    // A colour picked is a colour wanted: the tint that shows it comes with it.
    LineKnob(R.string.common_color, line.params["hue"] ?: 0.0, 360f, "°") { put("hue" to it, "tint" to (line.params["tint"]?.takeIf { tint -> tint > 0 } ?: 100.0)) }
}

@Composable
private fun LineKnob(label: Int, told: Double, most: Float, unit: String, onDone: (Double) -> Unit) {
    var value by remember(told) { mutableFloatStateOf(told.toFloat()) }
    ValueSlider(stringResource(label), value, 0f..most, { "${it.toInt()}$unit" }, { value = it }, onDone = { onDone(value.toInt().toDouble()) })
}

/** The brush on the preview while its panel is open: one finger paints, and the stroke is sent as it lifts. */
@Composable
fun BrushOverlay(clip: Clip, position: Double, desk: BrushDesk, editor: EditorViewModel, modifier: Modifier = Modifier) {
    if (clip.cut == null) return
    BrushCanvas(position >= clip.start && position < clip.end, desk, editor::pause, { points -> editor.paintCutout(clip.id, desk.tool, desk.size.toDouble(), points, position, desk.subject) }, modifier)
}

/** The overlay itself, on plain state; [onStroke] takes shares of the frame. */
@Composable
fun BrushCanvas(on: Boolean, desk: BrushDesk, onDown: () -> Unit, onStroke: (List<Pair<Double, Double>>) -> Unit, modifier: Modifier = Modifier) {
    var line by remember { mutableStateOf<List<Offset>>(emptyList()) }
    val may by rememberUpdatedState(on)
    val down by rememberUpdatedState(onDown)
    val done by rememberUpdatedState(onStroke)
    Canvas(
        modifier.fillMaxSize().pointerInput(Unit) {
            awaitEachGesture {
                val first = awaitFirstDown(requireUnconsumed = false)
                first.consume()
                if (!may) return@awaitEachGesture
                down()
                line = listOf(first.position)
                var spoilt = false
                while (true) {
                    val event = awaitPointerEvent()
                    // A second finger is no stroke: what was drawn so far is let go.
                    if (event.changes.count { it.pressed } > 1) spoilt = true
                    val change = event.changes.firstOrNull { it.id == first.id }
                    if (!spoilt && change != null && change.pressed && (change.position - line.last()).getDistance() > 2.dp.toPx()) line = line + change.position
                    if (spoilt) line = emptyList()
                    event.changes.forEach { it.consume() }
                    if (event.changes.none { it.pressed }) break
                }
                val drawn = line
                line = emptyList()
                if (drawn.isNotEmpty()) done(drawn.map { Pair(it.x.toDouble() / size.width, it.y.toDouble() / size.height) })
            }
        },
    ) {
        if (line.isEmpty()) return@Canvas
        val wide = desk.size * size.width
        val ink = if (desk.removes) ConcatColors.warn else ConcatColors.accent
        if (line.size == 1) drawCircle(ink.copy(alpha = 0.5f), wide / 2, line[0])
        else drawPath(
            Path().apply { line.forEachIndexed { i, point -> if (i == 0) moveTo(point.x, point.y) else lineTo(point.x, point.y) } },
            ink.copy(alpha = 0.5f), style = Stroke(wide, cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
        drawCircle(Color.White, wide / 2, line.last(), style = Stroke(1.5.dp.toPx()))
    }
}
