// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.api.Curves
import app.concat.editor.api.Glance
import app.concat.editor.api.ScopeKind
import app.concat.editor.api.Scopes
import app.concat.editor.api.TonePoint
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.Slider
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.hypot
import kotlin.math.min

/** The colours the picture's own channels are drawn in, in every scope and curve: brightness, red, green, blue. */
private val CHANNELS = listOf(Color(0xFFF4F5FF), Color(0xFFFF5A52), Color(0xFF45D66B), Color(0xFF5B9BFF))

/** Chips and buttons in one line, as far as they go. */
@Composable
internal fun SideRow(content: @Composable () -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) { content() }

// -- the scopes --

/** One scope over the panel; a tap on its name or its picture goes to the next. */
@Composable
internal fun ScopeView(frame: Glance?, kind: ScopeKind, onKind: (ScopeKind) -> Unit) {
    val names = mapOf(
        ScopeKind.Histogram to R.string.phoneColour_histogram, ScopeKind.Waveform to R.string.phoneColour_waveform,
        ScopeKind.Parade to R.string.phoneColour_parade, ScopeKind.Vector to R.string.phoneColour_vector,
    )
    val name = stringResource(names.getValue(kind))
    val shape = RoundedCornerShape(Radii.md)
    val bars = remember(frame, kind) { if (kind == ScopeKind.Histogram) frame?.let { Scopes.histogram(it) } else null }
    val grid = remember(frame, kind) {
        when (kind) {
            ScopeKind.Histogram -> null
            ScopeKind.Waveform -> frame?.let { Scopes.waveform(it) }
            ScopeKind.Parade -> frame?.let { Scopes.parade(it) }
            ScopeKind.Vector -> frame?.let { Scopes.vector(it) }
        }
    }
    Box(
        Modifier.fillMaxWidth().height(if (kind == ScopeKind.Vector) 132.dp else 96.dp).clip(shape).background(ConcatColors.well).border(1.dp, ConcatColors.line, shape)
            .clickable(onClickLabel = name) { onKind(ScopeKind.entries[(kind.ordinal + 1) % ScopeKind.entries.size]) }
            .semantics { contentDescription = name },
    ) {
        Canvas(Modifier.fillMaxWidth().height(if (kind == ScopeKind.Vector) 132.dp else 96.dp)) {
            when {
                kind == ScopeKind.Vector -> vector(grid)
                bars != null -> bars(bars, listOf(1, 2, 3, 0))
                grid != null -> waves(grid, kind == ScopeKind.Parade)
            }
        }
        Text(name, style = ConcatType.caption, color = ConcatColors.fgMuted, modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp))
    }
}

/** Bars of [levels] for the channels asked, each over the ones before. */
private fun DrawScope.bars(levels: List<FloatArray>, channels: List<Int>, strength: Float = 1f) {
    for (channel in channels) {
        val one = levels[channel]
        val shape = Path().apply {
            moveTo(0f, size.height)
            for (i in one.indices) lineTo(size.width * i / (one.size - 1), size.height * (1 - 0.94f * one[i]))
            lineTo(size.width, size.height)
            close()
        }
        drawPath(shape, CHANNELS[channel].copy(alpha = 0.26f * strength))
        drawPath(shape, CHANNELS[channel].copy(alpha = 0.7f * strength), style = Stroke(1.dp.toPx()))
    }
}

/** Every lit cell of a grid as [colour] has it for its place. */
private inline fun DrawScope.cells(grid: Scopes.Grid, place: Offset, area: Size, colour: (column: Int, row: Int) -> Color) {
    val cell = Size(area.width / grid.columns, area.height / grid.rows)
    // A hair over its size, so no lines show between two.
    val drawn = Size(cell.width + 0.6f, cell.height + 0.6f)
    for (row in 0 until grid.rows) for (column in 0 until grid.columns) {
        val level = grid.cells[row * grid.columns + column]
        if (level > 0.03f) drawRect(colour(column, row).copy(alpha = level), place + Offset(column * cell.width, row * cell.height), drawn)
    }
}

private fun DrawScope.waves(grid: Scopes.Grid, parade: Boolean) {
    for (quarter in 1..3) drawLine(ConcatColors.line, Offset(0f, size.height * quarter / 4), Offset(size.width, size.height * quarter / 4), 1f)
    val third = grid.columns / 3
    cells(grid, Offset.Zero, size) { column, _ -> if (parade) CHANNELS[1 + column / third] else CHANNELS[0] }
}

private fun DrawScope.vector(grid: Scopes.Grid?) {
    val side = size.height - 12.dp.toPx()
    val middle = Offset(size.width / 2, size.height / 2)
    drawCircle(ConcatColors.line, side / 2, middle, style = Stroke(1.dp.toPx()))
    drawCircle(ConcatColors.line, side / 4, middle, style = Stroke(1.dp.toPx()))
    drawLine(ConcatColors.line, middle - Offset(side / 2, 0f), middle + Offset(side / 2, 0f), 1f)
    drawLine(ConcatColors.line, middle - Offset(0f, side / 2), middle + Offset(0f, side / 2), 1f)
    fun spot(r: Int, g: Int, b: Int, reach: Float): Offset {
        val (across, up) = Scopes.chroma(r, g, b)
        return middle + Offset(across.toFloat(), -up.toFloat()) * (side / 2 * reach)
    }
    for ((r, g, b) in listOf(Triple(191, 0, 0), Triple(191, 191, 0), Triple(0, 191, 0), Triple(0, 191, 191), Triple(0, 0, 191), Triple(191, 0, 191))) {
        drawCircle(Color(r, g, b), 3.dp.toPx(), spot(r, g, b, 1f), style = Stroke(1.5.dp.toPx()))
    }
    // Where every skin lies, whoever's it is: the line to bring faces to.
    val skin = spot(224, 172, 140, 1f) - middle
    drawLine(Color(0xFFFFC9A3), middle, middle + skin * (side / 2 / hypot(skin.x, skin.y)), 1.5.dp.toPx())
    if (grid == null) return
    val half = grid.columns / 2f
    cells(grid, middle - Offset(side / 2, side / 2), Size(side, side)) { column, row ->
        val blue = (column - half) / half * 1.8556f
        val red = (half - row) / half * 1.5748f
        val green = -(0.2126f * red + 0.0722f * blue) / 0.7152f
        fun lit(by: Float) = (0.55f + by * 0.9f).coerceIn(0f, 1f)
        Color(lit(red), lit(green), lit(blue))
    }
}

// -- the curves --

/**
 * The tone curves of [params]. A touch on the line puts a point there and
 * takes it along; [onChange] has the knobs for each move.
 */
@Composable
internal fun CurvesPage(params: Map<String, Double>, frame: Glance?, onChange: (Map<String, Double>) -> Unit) {
    var channel by remember { mutableStateOf(0) }
    var picked by remember(channel) { mutableStateOf<Int?>(null) }
    val key = Curves.KEYS[channel]
    val points = Curves.points(params, key)
    val bars = remember(frame) { frame?.let { Scopes.histogram(it) } }
    fun put(next: List<TonePoint>) = onChange(Curves.put(params, key, next))

    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        for ((i, name) in listOf(R.string.phoneColour_all, R.string.phoneColour_red, R.string.phoneColour_green, R.string.phoneColour_blue).withIndex()) {
            ChoiceChip(stringResource(name) + if (Curves.bent(params, Curves.KEYS[i])) " •" else "", channel == i, { channel = i })
        }
    }
    CurvePad(points, channel, bars, picked, onPick = { picked = it }, onMove = ::put)
    Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
        GhostButton(stringResource(R.string.phoneColour_dropPoint), {
            picked?.let { put(Curves.remove(points, it)) }
            picked = null
        }, enabled = picked != null && points.size > 2, icon = ConcatIcons.Minus, height = 34.dp)
        GhostButton(stringResource(R.string.phoneColour_straight), {
            picked = null
            put(Curves.points(emptyMap(), key))
        }, enabled = Curves.bent(params, key), icon = ConcatIcons.Reset, height = 34.dp)
    }
    if (channel == 0) {
        SideRow {
            for ((name, shape) in listOf(R.string.phoneColour_soft to Curves.SOFT, R.string.phoneColour_strong to Curves.STRONG, R.string.phoneColour_matte to Curves.MATTE, R.string.phoneColour_bright to Curves.BRIGHT)) {
                ChoiceChip(stringResource(name), points == shape, {
                    picked = null
                    put(shape)
                })
            }
        }
    }
}

/** The square a curve is drawn and pulled in: dark to bright across, what it becomes up. */
@Composable
private fun CurvePad(points: List<TonePoint>, channel: Int, bars: List<FloatArray>?, picked: Int?, onPick: (Int?) -> Unit, onMove: (List<TonePoint>) -> Unit) {
    val now by rememberUpdatedState(points)
    val move by rememberUpdatedState(onMove)
    val pick by rememberUpdatedState(onPick)
    val haptics = LocalHapticFeedback.current
    val shape = RoundedCornerShape(Radii.md)
    val name = stringResource(R.string.phoneColour_curves)
    Canvas(
        Modifier.fillMaxWidth().height(200.dp).systemGestureExclusion()
            .clip(shape).background(ConcatColors.well).border(1.dp, ConcatColors.line, shape).semantics { contentDescription = name }
            .pointerInput(channel) {
                val pad = PAD.toPx()
                fun x(value: Double) = (pad + value * (size.width - 2 * pad)).toFloat()
                fun y(value: Double) = (size.height - pad - value * (size.height - 2 * pad)).toFloat()
                awaitEachGesture {
                    val down = awaitFirstDown()
                    val start = now
                    val near = start.indices.minByOrNull { hypot(x(start[it].x) - down.position.x, y(start[it].y) - down.position.y) }!!
                    var board = start
                    var at = near
                    if (hypot(x(start[near].x) - down.position.x, y(start[near].y) - down.position.y) > REACH.toPx()) {
                        // Away from every point: one is put on the line, where a finger is near it.
                        val share = ((down.position.x - pad) / (size.width - 2 * pad)).toDouble()
                        if (share !in 0.0..1.0 || kotlin.math.abs(y(Curves.value(start, share)) - down.position.y) > REACH.toPx() * 1.3f) return@awaitEachGesture pick(null)
                        val (more, its) = Curves.add(start, share) ?: return@awaitEachGesture
                        board = more
                        at = its
                        move(board)
                    }
                    down.consume()
                    pick(at)
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    val from = board[at]
                    var gone = false
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) break
                        change.consume()
                        val by = change.position - down.position
                        if (!gone && hypot(by.x, by.y) < SLOP.toPx()) continue
                        gone = true
                        val next = Curves.move(board, at, from.x + by.x / (size.width - 2 * pad), from.y - by.y / (size.height - 2 * pad))
                        if (next != board) {
                            board = next
                            move(next)
                        }
                    }
                }
            },
    ) {
        val pad = PAD.toPx()
        fun place(x: Double, y: Double) = Offset((pad + x * (size.width - 2 * pad)).toFloat(), (size.height - pad - y * (size.height - 2 * pad)).toFloat())
        if (bars != null) bars(bars, listOf(channel), 0.55f)
        for (quarter in 0..4) {
            drawLine(ConcatColors.line, place(quarter / 4.0, 0.0), place(quarter / 4.0, 1.0), 1f)
            drawLine(ConcatColors.line, place(0.0, quarter / 4.0), place(1.0, quarter / 4.0), 1f)
        }
        drawLine(ConcatColors.lineStrong, place(0.0, 0.0), place(1.0, 1.0), 1f)
        val line = Curves.line(points)
        val path = Path()
        for (i in 0..96) place(i / 96.0, line(i / 96.0).coerceIn(-0.05, 1.05)).let { if (i == 0) path.moveTo(it.x, it.y) else path.lineTo(it.x, it.y) }
        drawPath(path, if (channel == 0) ConcatColors.accentHover else CHANNELS[channel], style = Stroke(3.dp.toPx(), cap = StrokeCap.Round))
        points.forEachIndexed { i, one ->
            val spot = place(one.x, one.y)
            if (i == picked) drawCircle(ConcatColors.accentSoft, 20.dp.toPx(), spot)
            drawCircle(CHANNELS[channel], 8.dp.toPx(), spot)
            drawCircle(ConcatColors.well.copy(alpha = 1f), 3.5.dp.toPx(), spot)
        }
    }
}

private val PAD = 16.dp
private val REACH = 32.dp
private val SLOP = 3.dp

// -- the wheels --

/** Every hue round, from three o'clock on: red is at the top and yellow follows clockwise, as the engine has it. */
private val ROUND = List(25) { Color.hsv((90f + it * 15f) % 360f, 0.85f, 1f) }

/** Shadows, middles and highlights, each pushed towards a colour and up or down. */
@Composable
internal fun WheelsPage(params: Map<String, Double>, onChange: (Map<String, Double>) -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        for ((key, name) in listOf("lift" to R.string.phoneColour_shadows, "gamma" to R.string.phoneColour_middles, "gain" to R.string.phoneColour_highlights)) {
            Column(Modifier.weight(1f).widthIn(max = 180.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(stringResource(name), style = ConcatType.caption, color = ConcatColors.fg, maxLines = 1, textAlign = TextAlign.Center, modifier = Modifier.padding(bottom = 6.dp))
                Wheel(stringResource(name), (params["$key.x"] ?: 0.0).toFloat(), (params["$key.y"] ?: 0.0).toFloat()) { x, y ->
                    val next = params - "$key.x" - "$key.y"
                    onChange(if (x == 0f && y == 0f) next else next + mapOf("$key.x" to x.toDouble(), "$key.y" to y.toDouble()))
                }
                val master = (params["$key.m"] ?: 0.0).toFloat()
                Slider(master, {
                    val held = if (kotlin.math.abs(it) < 0.03f) 0.0 else it.toDouble()
                    onChange(if (held == 0.0) params - "$key.m" else params + ("$key.m" to held))
                }, Modifier.height(40.dp), valueRange = -1f..1f)
                Text("%+.0f".format(master * 100).let { if (it == "+0" || it == "-0") "0" else it }, style = ConcatType.timecode, color = ConcatColors.fgMuted)
            }
        }
    }
    PanelLabel(stringResource(R.string.phoneColour_wheelsNote))
}

/** One colour wheel, its puck within the unit disc, up being plus; two taps put it back in the middle. */
@Composable
private fun Wheel(name: String, x: Float, y: Float, onMove: (Float, Float) -> Unit) {
    val move by rememberUpdatedState(onMove)
    val at by rememberUpdatedState(Offset(x, y))
    var tapped by remember { mutableLongStateOf(0L) }
    val haptics = LocalHapticFeedback.current
    Canvas(
        Modifier.fillMaxWidth().aspectRatio(1f).semantics { contentDescription = name }.pointerInput(Unit) {
            awaitEachGesture {
                val down = awaitFirstDown()
                down.consume()
                val round = min(size.width, size.height) / 2f - RIM.toPx()
                val from = at
                var moved = false
                while (true) {
                    val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                    if (!change.pressed) break
                    change.consume()
                    val by = change.position - down.position
                    if (!moved && hypot(by.x, by.y) < SLOP.toPx()) continue
                    moved = true
                    // Half the finger's way: a grade is a small push.
                    var next = Offset(from.x + by.x / round / 2, from.y - by.y / round / 2)
                    val far = hypot(next.x, next.y)
                    if (far > 1) next /= far
                    if (far < 0.025f) next = Offset.Zero
                    move(next.x, next.y)
                }
                if (moved) return@awaitEachGesture
                if (down.uptimeMillis - tapped < 350) {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    move(0f, 0f)
                }
                tapped = down.uptimeMillis
            }
        },
    ) {
        val rim = RIM.toPx()
        val round = min(size.width, size.height) / 2 - rim
        drawCircle(Brush.sweepGradient(ROUND, center), round + rim / 2, style = Stroke(rim * 0.8f))
        drawCircle(Brush.sweepGradient(ROUND, center), round, alpha = 0.35f)
        drawCircle(Brush.radialGradient(listOf(Color(0xFF1A1D2E), Color(0x801A1D2E), Color.Transparent), center, round), round)
        drawLine(ConcatColors.line, center - Offset(round, 0f), center + Offset(round, 0f), 1f)
        drawLine(ConcatColors.line, center - Offset(0f, round), center + Offset(0f, round), 1f)
        val spot = center + Offset(x, -y) * round
        drawLine(ConcatColors.fgHot.copy(alpha = 0.6f), center, spot, 1.5.dp.toPx())
        drawCircle(Color(0x80000000), 9.dp.toPx(), spot)
        drawCircle(ConcatColors.fgHot, 7.5.dp.toPx(), spot, style = Stroke(2.5.dp.toPx()))
    }
}

private val RIM = 8.dp

// -- the mixer --

private val HUES = listOf(
    Triple("red", 0f, R.string.phoneColour_red), Triple("orange", 30f, R.string.phoneColour_orange), Triple("yellow", 60f, R.string.phoneColour_yellow),
    Triple("green", 120f, R.string.phoneColour_green), Triple("aqua", 180f, R.string.phoneColour_aqua), Triple("blue", 225f, R.string.phoneColour_blue),
    Triple("purple", 270f, R.string.phoneColour_purple), Triple("magenta", 315f, R.string.phoneColour_magenta),
)

/** Eight colours of the picture, each turned, enriched and lit apart from the rest. */
@Composable
internal fun MixerPage(params: Map<String, Double>, onChange: (Map<String, Double>) -> Unit) {
    var picked by remember { mutableStateOf(0) }
    val (key, hue, name) = HUES[picked]
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        HUES.forEachIndexed { i, (its, at, label) ->
            val title = stringResource(label)
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Box(
                    Modifier.size(36.dp).border(2.dp, if (i == picked) ConcatColors.fgHot else Color.Transparent, CircleShape).padding(4.dp).clip(CircleShape)
                        .background(Color.hsv(at, 0.82f, 0.98f)).clickable(role = Role.RadioButton, onClickLabel = title) { picked = i }
                        .semantics {
                            contentDescription = title
                            selected = i == picked
                        },
                )
                // Which colours have been touched, without trying each.
                val touched = listOf("h", "s", "l").any { (params["${its}_$it"] ?: 0.0) != 0.0 }
                Box(Modifier.size(4.dp).clip(CircleShape).background(if (touched) ConcatColors.accent else Color.Transparent))
            }
        }
    }
    PanelLabel(stringResource(name))
    for ((part, label) in listOf("h" to R.string.phoneColour_hue, "s" to R.string.phoneColour_saturation, "l" to R.string.phoneColour_brightness)) {
        val value = (params["${key}_$part"] ?: 0.0).toFloat()
        ValueSlider(stringResource(label), value, -100f..100f, { "%.0f".format(it) }, onChange = { raw ->
            val next = if (kotlin.math.abs(raw) < 3f) 0.0 else raw.toDouble()
            onChange(if (next == 0.0) params - "${key}_$part" else params + ("${key}_$part" to next))
        })
        if (part == "h") {
            // What the slider above turns the colour into, left to right.
            Box(Modifier.fillMaxWidth().height(4.dp).clip(CircleShape).background(Brush.horizontalGradient(List(7) { Color.hsv((hue - 45f + it * 15f + 360f) % 360f, 0.82f, 0.98f) })))
        }
    }
}
