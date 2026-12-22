// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.content.Context
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.SpeedPoint
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.Glow
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.pow
import kotlin.math.sqrt
import org.json.JSONArray

/** The speed graphs one tap away: Zakk's five, in the order he keeps them. */
object Ramps {
    /** Fast, then slow: the way out of a Reverse Remap. */
    val fastSlow = listOf(SpeedPoint(0.0, 2.6, 0.0), SpeedPoint(1.0, 0.16, 0.0))

    /** Slow, then fast: the way back. */
    val slowFast = listOf(SpeedPoint(0.0, 0.16, 0.0), SpeedPoint(1.0, 2.6, 0.0))

    /** Fast, slow, fast: an ordinary clip's. */
    val velocity = listOf(SpeedPoint(0.0, 2.6, 0.0), SpeedPoint(0.5, 0.18, 0.0), SpeedPoint(1.0, 2.6, 0.0))

    /** Slow, fast, slow. */
    val burst = listOf(SpeedPoint(0.0, 0.2, 0.0), SpeedPoint(0.5, 2.6, 0.0), SpeedPoint(1.0, 0.2, 0.0))

    /** One pace. */
    val flat = listOf(SpeedPoint(0.0, 1.0, 0.0), SpeedPoint(1.0, 1.0, 0.0))

    val all = listOf(fastSlow, slowFast, velocity, burst, flat)
    private const val PREFS = "ramps"
    private const val KEY = "own"
    private const val MOST = 12

    /** The person's own graphs, oldest first. */
    fun own(context: Context): List<List<SpeedPoint>> = try {
        val held = JSONArray(context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "[]"))
        (0 until held.length()).map { SpeedPoint.list(held.getJSONArray(it)) }.filter { it.size >= 2 }
    } catch (_: Exception) {
        emptyList()
    }

    fun keep(context: Context, graphs: List<List<SpeedPoint>>) {
        val held = JSONArray().apply { graphs.takeLast(MOST).forEach { put(SpeedPoint.array(it)) } }
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, held.toString()).apply()
    }
}

private const val SLOWEST = 1.0 / 16
private const val FASTEST = 16.0
/** The graph's top and bottom, in doublings about 1x. */
private const val SPAN = 4.0
/** How far a point's handle stands from it, as a share of the clip. */
private const val HANDLE = 0.11

private fun height(speed: Double): Float = (0.5 - ln(speed.coerceIn(SLOWEST, FASTEST)) / ln(2.0) / (2 * SPAN)).toFloat()
private fun speedAt(height: Float): Double = 2.0.pow((0.5 - height.toDouble()) * 2 * SPAN).coerceIn(SLOWEST, FASTEST)

/**
 * The speed at [at] on the graph as the engine plays it: between two points
 * a cubic by their slopes, held from overshooting; straight when a point has
 * no slope.
 */
internal fun List<SpeedPoint>.speed(at: Double): Double {
    if (isEmpty()) return 1.0
    val first = first()
    if (at <= first.at) return first.speed
    for (i in 0 until size - 1) {
        val a = this[i]
        val b = this[i + 1]
        if (at > b.at) continue
        val w = b.at - a.at
        if (w <= 1e-9) return b.speed
        val u = (at - a.at) / w
        if (any { it.slope == null }) return a.speed + (b.speed - a.speed) * u
        val r = (b.speed - a.speed) / w
        var m0 = 0.0
        var m1 = 0.0
        if (abs(r) > 1e-12) {
            val p = ((a.slope ?: 0.0) / r).coerceAtLeast(0.0)
            val q = ((b.slope ?: 0.0) / r).coerceAtLeast(0.0)
            val size = sqrt(p * p + q * q)
            val tau = if (size > 3) 3 / size else 1.0
            m0 = tau * p * r * w
            m1 = tau * q * r * w
        }
        val u2 = u * u
        val u3 = u2 * u
        return (2 * u3 - 3 * u2 + 1) * a.speed + (u3 - 2 * u2 + u) * m0 + (-2 * u3 + 3 * u2) * b.speed + (u3 - u2) * m1
    }
    return last().speed
}

/** A small drawing of a graph, as the presets show theirs. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun RampTile(points: List<SpeedPoint>?, onClick: () -> Unit, onHold: (() -> Unit)? = null) {
    val shape = RoundedCornerShape(Radii.md)
    Box(
        Modifier.size(54.dp).clip(shape).background(ConcatColors.well).border(1.dp, ConcatColors.lineStrong, shape)
            .combinedClickable(onClick = onClick, onLongClick = onHold),
        contentAlignment = Alignment.Center,
    ) {
        if (points == null) {
            ConcatIcon(ConcatIcons.Plus, tint = ConcatColors.accent, size = 20.dp)
        } else {
            Canvas(Modifier.size(38.dp, 30.dp)) {
                val top = points.maxOf { it.speed }
                val low = points.minOf { it.speed }
                val flat = top - low < 1e-6
                val path = Path()
                for (i in 0..28) {
                    val u = i / 28.0
                    val y = if (flat) 0.5 else 1 - (points.speed(u) - low) / (top - low)
                    if (i == 0) path.moveTo(0f, (y * size.height).toFloat()) else path.lineTo((u * size.width).toFloat(), (y * size.height).toFloat())
                }
                drawPath(path, Brush.linearGradient(listOf(ConcatColors.accentHover, Glow.magenta)), style = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round))
            }
        }
    }
}

/**
 * The graph: speed up, time across, 1x on the middle line. A point is
 * dragged; a tap on the line adds one; the picked one shows its handle, and
 * a second tap on it takes it away. [onDone] when a finger lifts.
 */
@Composable
private fun RampGraph(points: List<SpeedPoint>, playhead: Double?, onChange: (List<SpeedPoint>) -> Unit, onDone: (List<SpeedPoint>) -> Unit, modifier: Modifier = Modifier) {
    var picked by remember { mutableIntStateOf(-1) }
    val now by rememberUpdatedState(points)
    val change by rememberUpdatedState(onChange)
    val done by rememberUpdatedState(onDone)
    val measurer = rememberTextMeasurer()
    val shape = RoundedCornerShape(Radii.md)
    Canvas(
        modifier.fillMaxWidth().height(172.dp).clip(shape).background(ConcatColors.well).border(1.dp, ConcatColors.line, shape)
            .pointerInput(Unit) {
                val pad = 16.dp.toPx()
                val reach = 30.dp.toPx()
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume()
                    val wide = size.width - 2 * pad
                    val high = size.height - 2 * pad
                    fun place(p: SpeedPoint) = Offset(pad + (p.at * wide).toFloat(), pad + height(p.speed) * high)
                    var held = now
                    fun handle(p: SpeedPoint, side: Int) = place(SpeedPoint(p.at + side * HANDLE, p.speed + side * HANDLE * (p.slope ?: 0.0)))
                    var grip = 0
                    var index = -1
                    // The picked point's handles first: they may stand over another point.
                    held.getOrNull(picked)?.let { p ->
                        for (side in listOf(-1, 1)) {
                            if (p.at + side * HANDLE !in 0.0..1.0) continue
                            if ((handle(p, side) - down.position).getDistance() < reach * 0.75f) {
                                grip = side
                                index = picked
                            }
                        }
                    }
                    if (index < 0) {
                        index = held.indices.minByOrNull { (place(held[it]) - down.position).getDistance() } ?: -1
                        if (index >= 0 && (place(held[index]) - down.position).getDistance() > reach) index = -1
                    }
                    val again = index >= 0 && index == picked && grip == 0
                    var added = false
                    if (index < 0) {
                        val at = ((down.position.x - pad) / wide).toDouble().coerceIn(0.0, 1.0)
                        if (at > 0.03 && at < 0.97 && held.size < 9) {
                            val point = SpeedPoint(at, speedAt((down.position.y - pad) / high), 0.0)
                            held = (held + point).sortedBy { it.at }
                            index = held.indexOf(point)
                            added = true
                            change(held)
                        }
                    }
                    if (index < 0) {
                        picked = -1
                        return@awaitEachGesture
                    }
                    picked = index
                    var travelled = 0f
                    while (true) {
                        val event = awaitPointerEvent()
                        val move = event.changes.firstOrNull { it.id == down.id } ?: break
                        if (!move.pressed) break
                        val step = move.positionChange()
                        travelled += hypot(step.x, step.y)
                        move.consume()
                        if (travelled < 4.dp.toPx()) continue
                        val p = held[index]
                        val speed = speedAt((move.position.y - pad) / high)
                        val next = if (grip != 0) {
                            p.copy(slope = (speed - p.speed) / (grip * HANDLE))
                        } else {
                            val at = when (index) {
                                0 -> 0.0
                                held.lastIndex -> 1.0
                                else -> ((move.position.x - pad) / wide).toDouble().coerceIn(held[index - 1].at + 0.02, held[index + 1].at - 0.02)
                            }
                            p.copy(at = at, speed = speed)
                        }
                        held = held.toMutableList().also { it[index] = next }
                        change(held)
                    }
                    val tapped = travelled < 4.dp.toPx()
                    if (tapped && again && index > 0 && index < held.lastIndex) {
                        held = held.toMutableList().also { it.removeAt(index) }
                        picked = -1
                        change(held)
                        done(held)
                    } else if (!tapped || added) {
                        done(held)
                    }
                }
            },
    ) {
        val pad = 16.dp.toPx()
        val wide = size.width - 2 * pad
        val high = size.height - 2 * pad
        fun place(at: Double, speed: Double) = Offset(pad + (at * wide).toFloat(), pad + height(speed) * high)
        for ((speed, name) in listOf(8.0 to "8x", 4.0 to "4x", 2.0 to "2x", 1.0 to "1x", 0.5 to "0.5x", 0.25 to "0.25x", 0.125 to "0.12x")) {
            val y = place(0.0, speed).y
            drawLine(if (speed == 1.0) ConcatColors.lineStrong else ConcatColors.line, Offset(pad, y), Offset(size.width - pad, y), 1f)
            if (speed == 4.0 || speed == 1.0 || speed == 0.25) {
                drawText(measurer, name, Offset(pad + 2f, y - 14.sp.toPx()), TextStyle(color = ConcatColors.fgDim, fontSize = 9.sp))
            }
        }
        for (i in 1..3) {
            val x = pad + wide * i / 4
            drawLine(ConcatColors.line, Offset(x, pad), Offset(x, size.height - pad), 1f)
        }
        val line = Path()
        val under = Path()
        for (i in 0..96) {
            val u = i / 96.0
            val spot = place(u, points.speed(u))
            if (i == 0) {
                line.moveTo(spot.x, spot.y)
                under.moveTo(spot.x, size.height - pad)
                under.lineTo(spot.x, spot.y)
            } else {
                line.lineTo(spot.x, spot.y)
                under.lineTo(spot.x, spot.y)
            }
        }
        under.lineTo(size.width - pad, size.height - pad)
        under.close()
        drawPath(under, Brush.verticalGradient(listOf(Glow.violet.copy(alpha = 0.42f), Color.Transparent)))
        drawPath(line, Brush.horizontalGradient(listOf(ConcatColors.accentHover, Glow.magenta)), style = Stroke(3.dp.toPx(), cap = StrokeCap.Round))
        if (playhead != null) {
            val x = pad + (playhead * wide).toFloat()
            drawLine(ConcatColors.fgHot.copy(alpha = 0.7f), Offset(x, pad / 2), Offset(x, size.height - pad / 2), 1.5.dp.toPx())
        }
        points.forEachIndexed { index, p ->
            val spot = place(p.at, p.speed)
            if (index == picked) drawHandles(p, spot, ::place)
            drawCircle(if (index == picked) ConcatColors.accent else ConcatColors.fgHot, 7.dp.toPx(), spot)
            drawCircle(ConcatColors.well, 3.dp.toPx(), spot)
        }
    }
}

private fun DrawScope.drawHandles(p: SpeedPoint, spot: Offset, place: (Double, Double) -> Offset) {
    for (side in listOf(-1, 1)) {
        val at = p.at + side * HANDLE
        if (at !in 0.0..1.0) continue
        val end = place(at, p.speed + side * HANDLE * (p.slope ?: 0.0))
        drawLine(ConcatColors.accent.copy(alpha = 0.7f), spot, end, 1.5.dp.toPx())
        drawRect(ConcatColors.accent, end - Offset(4.dp.toPx(), 4.dp.toPx()), Size(8.dp.toPx(), 8.dp.toPx()))
    }
}

/** Time Remap: the clip's speed graph, there and back, and smooth slow motion. */
@Composable
fun RemapPanel(clip: Clip, ui: EditorUi, editor: EditorViewModel, onClose: () -> Unit) {
    val context = LocalContext.current
    val shown = clip.speedCurve.ifEmpty { listOf(SpeedPoint(0.0, clip.speed, 0.0), SpeedPoint(1.0, clip.speed, 0.0)) }
    var points by remember(clip.id) { mutableStateOf(shown) }
    var dragging by remember(clip.id) { mutableStateOf(false) }
    var own by remember { mutableStateOf(Ramps.own(context)) }
    var keepLength by rememberSaveable { mutableStateOf(true) }
    var everywhere by rememberSaveable { mutableStateOf(false) }
    // What the engine made of it, once no finger is on the graph.
    LaunchedEffect(clip.id, clip.speedCurve, clip.speed) { if (!dragging) points = shown }
    val video = clip.kind == ClipKind.Video
    val at = ((ui.position - clip.start) / clip.duration.coerceAtLeast(1e-6)).takeIf { it in 0.0..1.0 }

    fun set(graph: List<SpeedPoint>) {
        dragging = false
        editor.setSpeedGraph(graph, keepLength, everywhere)
    }

    ToolPanel("Time Remap", onClose = onClose, onConfirm = onClose) {
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            for (ramp in Ramps.all) {
                RampTile(ramp, onClick = {
                    points = ramp
                    set(ramp)
                })
            }
            own.forEachIndexed { index, ramp ->
                RampTile(ramp, onClick = {
                    points = ramp
                    set(ramp)
                }, onHold = {
                    own = own.filterIndexed { i, _ -> i != index }
                    Ramps.keep(context, own)
                })
            }
            RampTile(null, onClick = {
                own = own + listOf(points)
                Ramps.keep(context, own)
            })
        }
        RampGraph(points, at, onChange = {
            dragging = true
            points = it
        }, onDone = ::set)
        PanelLabel(stringResource(R.string.phoneRemap_note))
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            ChoiceChip(stringResource(R.string.phoneRemap_keepLength), selected = keepLength, onClick = { keepLength = !keepLength })
            ChoiceChip(stringResource(R.string.phoneHits_allClips), selected = everywhere, onClick = { everywhere = !everywhere })
        }
        if (video) {
            val turning = ui.reversing
            if (turning != null) {
                PanelLabel(stringResource(R.string.phoneEditor_reversing, (turning.second * 100).toInt()))
                LinearProgressIndicator(progress = { turning.second }, modifier = Modifier.fillMaxWidth(), color = ConcatColors.accent, trackColor = ConcatColors.fieldActive)
                GhostButton(stringResource(R.string.common_cancel), editor::cancelReverse, modifier = Modifier.fillMaxWidth())
            } else {
                AccentButton("Reverse Remap", { editor.reverse(thereAndBack = true) }, enabled = !ui.busy, icon = ConcatIcons.Reverse, modifier = Modifier.fillMaxWidth())
            }
            val smoothing = ui.smoothing
            if (smoothing != null) {
                PanelLabel(stringResource(R.string.phoneRemap_smoothing, (smoothing.second * 100).toInt()))
                LinearProgressIndicator(progress = { smoothing.second }, modifier = Modifier.fillMaxWidth(), color = ConcatColors.accent, trackColor = ConcatColors.fieldActive)
                GhostButton(stringResource(R.string.common_cancel), editor::cancelSmooth, modifier = Modifier.fillMaxWidth())
            } else {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    ChoiceChip(stringResource(R.string.phoneRemap_smooth), selected = clip.smooth, enabled = !ui.busy, onClick = editor::toggleSmooth)
                    PanelLabel(stringResource(R.string.phoneRemap_smoothNote), Modifier.weight(1f).padding(start = Spacing.sm))
                }
            }
        }
    }
}
