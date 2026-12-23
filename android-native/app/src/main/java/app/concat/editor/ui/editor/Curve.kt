// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKey
import app.concat.editor.api.CurveBoard
import app.concat.editor.api.KeyEase
import app.concat.editor.api.shareAt
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.Glow
import app.concat.editor.ui.theme.Radii
import java.util.Locale
import java.util.UUID
import kotlin.math.hypot
import kotlinx.coroutines.delay

/** The stretch of a clip one easing covers: from the keyframe at [from] (a share of the clip) to [key], which holds it. */
internal class Way(val from: Double, val key: ClipKey) {
    /** How far along the stretch a share of the clip is; null outside it. */
    fun along(share: Double): Double? = ((share - from) / (key.at - from).coerceAtLeast(1e-9)).takeIf { it in 0.0..1.0 }

    companion object {
        /** The one an easing chosen now would change, as the first of the clip's keyed numbers has it. */
        fun at(clip: Clip, editor: EditorViewModel): Way? {
            val (property, key) = editor.easedKeys(clip).firstOrNull() ?: return null
            return Way(clip.tracks[property].orEmpty().last { it.at < key.at }.at, key)
        }
    }
}

/** One pull of a point: the keyframes it bends, its name for the history, and where the playhead goes back to. */
private class Pull(val keys: List<Pair<String, ClipKey>>, val gesture: String, val back: Double?)

/**
 * The curve between two keyframes, pulled about by its two points. The
 * picture above follows every move, drawn by the engine as an export would
 * have it, and one pull is one undo step.
 */
@Composable
internal fun CurveEditor(clip: Clip, way: Way, position: Double, editor: EditorViewModel) {
    val told = way.key.ease
    // The curve under the finger; the clip's own again once the engine has it.
    var mine by remember(clip.id) { mutableStateOf<KeyEase?>(null) }
    var pull by remember(clip.id) { mutableStateOf<Pull?>(null) }
    LaunchedEffect(told, pull) {
        if (pull != null || mine == null) return@LaunchedEffect
        // A refused edit never comes back as it was sent.
        if (told != mine) delay(600)
        mine = null
    }
    val shown = mine ?: told
    CurveGraph(
        shown,
        playhead = way.along(clip.shareAt(position)),
        onTake = {
            editor.pause()
            // On the keyframe itself every curve looks the same: the middle
            // of the way shows what this one does, for as long as it is held.
            val along = way.along(clip.shareAt(position)) ?: 1.0
            val back = position.takeIf { along < 0.02 || along > 0.98 }
            pull = Pull(editor.easedKeys(clip), "ease-${UUID.randomUUID()}", back)
            if (back != null) editor.scrubTo(clip.start + (way.from.coerceAtLeast(0.0) + way.key.at.coerceAtMost(1.0)) / 2 * clip.duration)
        },
        onPull = { ease ->
            mine = ease
            pull?.let { editor.pullEase(clip.id, it.keys, ease, it.gesture) }
        },
        onDone = {
            pull?.back?.let(editor::scrubTo)
            pull = null
        },
    )
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        IconAction(ConcatIcons.Play, stringResource(R.string.previewPane_play), { editor.playWay(clip, way.from, way.key.at) }, size = 18.dp, box = 36.dp)
        PanelLabel(String.format(Locale.ROOT, "%.2f, %.2f, %.2f, %.2f", shown.x1, shown.y1, shown.x2, shown.y2))
    }
}

/**
 * The drawing: time across, the way from one value to the next up, the two
 * lines the values themselves. [onTake] when a finger takes a point,
 * [onPull] for each move of it, [onDone] when it lifts.
 */
@Composable
private fun CurveGraph(ease: KeyEase, playhead: Double?, onTake: () -> Unit, onPull: (KeyEase) -> Unit, onDone: () -> Unit) {
    var held by remember { mutableStateOf<Int?>(null) }
    val now by rememberUpdatedState(ease)
    val take by rememberUpdatedState(onTake)
    val pull by rememberUpdatedState(onPull)
    val done by rememberUpdatedState(onDone)
    val haptics = LocalHapticFeedback.current
    val shape = RoundedCornerShape(Radii.md)
    Canvas(
        Modifier.fillMaxWidth().height(200.dp)
            // A point at the very side is not the system's back gesture.
            .systemGestureExclusion()
            .clip(shape).background(ConcatColors.well).border(1.dp, ConcatColors.line, shape)
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown()
                    val board = CurveBoard(size.width.toFloat(), size.height.toFloat(), PAD.toPx())
                    val from = now
                    // A finger away from both points is left to scroll the panel.
                    val point = board.near(from, down.position.x, down.position.y, REACH.toPx()) ?: return@awaitEachGesture
                    down.consume()
                    held = point
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    var last = from
                    var pulling = false
                    try {
                        while (true) {
                            val move = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                            if (!move.pressed) break
                            move.consume()
                            val gone = move.position - down.position
                            // A tap changes nothing.
                            if (!pulling && hypot(gone.x, gone.y) < SLOP.toPx()) continue
                            if (!pulling) take()
                            pulling = true
                            val next = board.pulled(from, point, gone.x, gone.y)
                            if (next == last) continue
                            last = next
                            pull(next)
                        }
                    } finally {
                        held = null
                        if (pulling) done()
                    }
                }
            },
    ) {
        val board = CurveBoard(size.width, size.height, PAD.toPx())
        fun place(x: Double, y: Double) = Offset(board.x(x), board.y(y))
        for (value in listOf(0.0, 1.0)) drawLine(ConcatColors.lineStrong, Offset(0f, board.y(value)), Offset(size.width, board.y(value)), 1f)
        for (quarter in 0..4) drawLine(ConcatColors.line, Offset(board.x(quarter / 4.0), 0f), Offset(board.x(quarter / 4.0), size.height), 1f)
        val line = Path()
        for (i in 0..STEPS) {
            // The same sum that places the picture, not the canvas's own curve.
            val at = i.toDouble() / STEPS
            val spot = place(at, ease.apply(at))
            if (i == 0) line.moveTo(spot.x, spot.y) else line.lineTo(spot.x, spot.y)
        }
        drawPath(line, Brush.horizontalGradient(listOf(ConcatColors.accentHover, Glow.magenta)), style = Stroke(3.dp.toPx(), cap = StrokeCap.Round))
        if (playhead != null) drawCircle(ConcatColors.fgHot, 4.dp.toPx(), place(playhead, ease.apply(playhead)))
        for (point in 0..1) {
            val end = place(point.toDouble(), point.toDouble())
            val spot = place(ease.x(point), ease.y(point))
            drawLine(ConcatColors.accent.copy(alpha = 0.7f), end, spot, 1.5.dp.toPx())
            drawCircle(ConcatColors.accent, 3.dp.toPx(), end)
            if (held == point) drawCircle(ConcatColors.accentSoft, 22.dp.toPx(), spot)
            drawCircle(ConcatColors.accent, 10.dp.toPx(), spot)
            drawCircle(ConcatColors.well, 4.dp.toPx(), spot)
        }
    }
}

private val PAD = 18.dp
/** How near a point a finger takes it: wider than the point is drawn, as a finger covers it. */
private val REACH = 44.dp
private val SLOP = 3.dp
private const val STEPS = 96
