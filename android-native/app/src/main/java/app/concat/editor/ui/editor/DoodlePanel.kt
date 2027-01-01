// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import org.json.JSONArray
import org.json.JSONObject

/** One line a finger drew: shares of the frame, and what it was drawn with. */
class DoodleLine(val points: List<Pair<Double, Double>>, val color: String, val width: Float, val ink: String) {
    fun json(): JSONObject = JSONObject().put("points", JSONArray(points.map { (x, y) -> JSONArray().put(x).put(y) })).put("color", color).put("width", width.toDouble()).put("ink", ink)
}

/** The pen in hand and what it has drawn so far: what the panel sets and the preview draws with. */
@Stable
class DoodleDesk {
    var lines by mutableStateOf<List<DoodleLine>>(emptyList())
    var color by mutableStateOf(INKS.first())
    var ink by mutableStateOf("marker")

    /** How thick, a share of the frame's shorter side. */
    var width by mutableFloatStateOf(0.018f)

    companion object {
        val INKS = listOf("#ffd60a", "#ffffff", "#ff3b30", "#ff2bd6", "#bf5af2", "#0a84ff", "#32d7ff", "#30d158", "#000000")
        /** As many as the engine takes. */
        const val MOST = 200
    }
}

/** A drawing by finger over the picture that then draws itself: the pen, how it comes, and one button that lays it at the playhead. */
@Composable
fun DoodlePanel(desk: DoodleDesk, bridge: BridgeViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    DoodleBody(desk, ui.busy, now.error, onClose) { ask -> bridge.doodle(editor, ask) { desk.lines = emptyList() } }
}

/** The panel itself, on plain state; [onLay] takes the engine's `doodle` but for when it starts. */
@Composable
fun DoodleBody(desk: DoodleDesk, busy: Boolean, error: String?, onClose: () -> Unit, onLay: (JSONObject) -> Unit) {
    var seconds by rememberSaveable { mutableFloatStateOf(3f) }
    var draw by rememberSaveable { mutableFloatStateOf(1f) }
    var alive by rememberSaveable { mutableStateOf(true) }
    var wipe by rememberSaveable { mutableStateOf(false) }
    ToolPanel(stringResource(R.string.phoneDoodle_title), onClose = onClose, actions = {
        IconAction(ConcatIcons.Undo, stringResource(R.string.studio_undo), { desk.lines = desk.lines.dropLast(1) }, enabled = desk.lines.isNotEmpty() && !busy, box = 36.dp)
        AccentButton(
            stringResource(R.string.phoneDoodle_go),
            {
                val come = draw.coerceAtMost(seconds)
                onLay(
                    JSONObject().put("lines", JSONArray(desk.lines.map { it.json() })).put("seconds", seconds.toDouble()).put("draw", come.toDouble())
                        .put("wipe", if (wipe) minOf(0.5, (seconds - come).toDouble()) else 0.0).put("still", !alive),
                )
            },
            modifier = Modifier.padding(end = Spacing.sm), enabled = desk.lines.isNotEmpty() && !busy, icon = ConcatIcons.Check, height = 34.dp,
        )
    }) {
        error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        PanelLabel(stringResource(R.string.phoneDoodle_note))
        IdeaChips { for (hex in DoodleDesk.INKS) InkDot(hex, desk.color == hex) { desk.color = hex } }
        IdeaChips {
            for ((id, name) in listOf("marker" to R.string.phoneDoodle_marker, "neon" to R.string.phoneDoodle_neon, "sticker" to R.string.phoneDoodle_sticker)) ChoiceChip(stringResource(name), desk.ink == id, { desk.ink = id })
            ChoiceChip(stringResource(R.string.phoneDoodle_alive), alive, { alive = !alive })
            ChoiceChip(stringResource(R.string.phoneDoodle_wipe), wipe, { wipe = !wipe })
        }
        HeadRow("doodle.width", stringResource(R.string.common_width), desk.width * 1000.0, 4f, 80f, "") { desk.width = (it / 1000).toFloat() }
        HeadRow("doodle.draw", stringResource(R.string.phoneDoodle_draw), draw * 10.0, 0f, 50f, "") { draw = (it / 10).toFloat() }
        HeadRow("doodle.seconds", stringResource(R.string.phoneDoodle_seconds), seconds.toDouble(), 1f, 10f, "") { seconds = it.toFloat() }
    }
}

@Composable
private fun InkDot(hex: String, on: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.size(36.dp).clip(CircleShape).clickable(onClick = onClick).semantics {
            contentDescription = hex
            role = Role.RadioButton
            selected = on
        }.border(if (on) 2.dp else 1.dp, if (on) ConcatColors.accent else ConcatColors.line, CircleShape).padding(5.dp).background(colourOf(hex), CircleShape),
    )
}

/** The pen on the preview while its panel is open: each finger's way becomes a line. */
@Composable
fun DoodleCanvas(desk: DoodleDesk, onDown: () -> Unit, modifier: Modifier = Modifier) {
    var line by remember { mutableStateOf<List<Offset>>(emptyList()) }
    val down by rememberUpdatedState(onDown)
    Canvas(
        modifier.fillMaxSize().pointerInput(desk) {
            awaitEachGesture {
                val first = awaitFirstDown(requireUnconsumed = false)
                first.consume()
                down()
                line = listOf(first.position)
                while (true) {
                    val event = awaitPointerEvent()
                    val change = event.changes.firstOrNull { it.id == first.id }
                    if (change != null && change.pressed && (change.position - line.last()).getDistance() > 2.dp.toPx()) line = line + change.position
                    event.changes.forEach { it.consume() }
                    if (event.changes.none { it.pressed }) break
                }
                val points = line.map { Pair(it.x.toDouble() / size.width, it.y.toDouble() / size.height) }
                // Right off the picture is as far as the engine takes a point.
                val inside = points.map { (x, y) -> Pair(x.coerceIn(-1.0, 2.0), y.coerceIn(-1.0, 2.0)) }
                if (desk.lines.size < DoodleDesk.MOST) desk.lines = desk.lines + DoodleLine(inside, desk.color, desk.width, desk.ink)
                line = emptyList()
            }
        },
    ) {
        for (one in desk.lines) ink(one.points.map { (x, y) -> Offset((x * size.width).toFloat(), (y * size.height).toFloat()) }, colourOf(one.color), one.width * size.minDimension, one.ink)
        if (line.isNotEmpty()) ink(line, colourOf(desk.color), desk.width * size.minDimension, desk.ink)
    }
}

/** A line about as the engine draws it. */
private fun DrawScope.ink(points: List<Offset>, color: Color, wide: Float, ink: String) {
    val path = Path().apply {
        moveTo(points[0].x, points[0].y)
        if (points.size == 1) lineTo(points[0].x + 0.1f, points[0].y)
        // Through the middles, so the corners between a finger's points are round.
        for (i in 1 until points.size) {
            val middle = (points[i - 1] + points[i]) / 2f
            quadraticTo(points[i - 1].x, points[i - 1].y, middle.x, middle.y)
        }
        lineTo(points.last().x, points.last().y)
    }
    fun pen(times: Float, tint: Color) = drawPath(path, tint, style = Stroke(wide * times, cap = StrokeCap.Round, join = StrokeJoin.Round))
    when (ink) {
        "neon" -> {
            for (ring in 0..4) pen(4.2f - ring * 0.65f, color.copy(alpha = 0.1f))
            pen(1f, color)
            pen(0.45f, Color.White)
        }
        "sticker" -> {
            pen(1.9f, Color.White)
            pen(1f, color)
        }
        else -> pen(1f, color)
    }
}
