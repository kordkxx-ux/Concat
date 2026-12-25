// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.editor

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateRotation
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import app.concat.editor.api.Carry
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipBounds
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Placed
import app.concat.editor.api.Placement
import app.concat.editor.api.ProjectView
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.Motion
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * A clip's box on the frame, in pixels of it: centre, size, and turn.
 * [anchor] is the clip's own position, which a gesture moves and turns it
 * about; it is the box's centre but for a title aligned to an edge, whose
 * block the painter lays beside its position.
 */
internal class Box(val centre: Offset, val width: Float, val height: Float, val degrees: Float, val anchor: Offset = centre) {
    fun contains(point: Offset, slack: Float = 0f): Boolean {
        val local = unrotate(point)
        return abs(local.x) <= width / 2 + slack && abs(local.y) <= height / 2 + slack
    }

    /** [point] in the box's own frame, its centre the origin. */
    fun unrotate(point: Offset): Offset {
        val d = point - centre
        val r = -degrees * PI.toFloat() / 180f
        return Offset(d.x * cos(r) - d.y * sin(r), d.x * sin(r) + d.y * cos(r))
    }

    fun corner(sx: Float, sy: Float): Offset {
        val r = degrees * PI.toFloat() / 180f
        val x = sx * width / 2
        val y = sy * height / 2
        return centre + Offset(x * cos(r) - y * sin(r), x * sin(r) + y * cos(r))
    }

    val corners get() = listOf(corner(-1f, -1f), corner(1f, -1f), corner(1f, 1f), corner(-1f, 1f))
}

/** A video's or picture's size once fitted in a [width] by [height] frame, what is cropped off it left out. */
internal fun fittedSize(view: ProjectView, clip: Clip, width: Float, height: Float): Size {
    val media = view.mediaOf(clip)
    fun kept(a: String, b: String) = (1.0 - (clip.crop?.optDouble(a, 0.0) ?: 0.0) - (clip.crop?.optDouble(b, 0.0) ?: 0.0)).coerceAtLeast(0.1).toFloat()
    val aspect = if (media != null && media.width > 0 && media.height > 0) {
        media.width * kept("left", "right") / (media.height * kept("top", "bottom"))
    } else {
        width / height
    }
    return if (aspect > width / height) Size(width, width / aspect) else Size(height * aspect, height)
}

/** Whether [clip] is a picture with sides to pull and a point to turn about, rather than a title. */
internal fun Clip.anchored(): Boolean = kind == ClipKind.Video || kind == ClipKind.Image || kind == ClipKind.Group

/**
 * Where [clip] is drawn on a [frame]-sized picture at [placement]: a title's
 * or shape's block as the engine painted it ([bounds], from `clips.bounds`),
 * a reading of its style until that comes, and a picture fitted to the
 * frame (by its own aspect when the probe found one).
 */
internal fun boxOf(view: ProjectView, clip: Clip, placement: Placement, frame: Size, bounds: Map<String, ClipBounds>): Box {
    val centre = Offset(
        frame.width / 2f + (placement.offsetX * frame.width).toFloat(),
        frame.height / 2f + (placement.offsetY * frame.height).toFloat(),
    )
    val scale = placement.scale.toFloat()
    val turn = placement.rotation.toFloat()
    val painted = bounds[clip.id]?.takeIf { clip.kind == ClipKind.Text || clip.kind == ClipKind.Shape }
    if (painted != null) {
        // The block's offset is canvas pixels: it scales and turns with the clip.
        val px = (painted.offsetX * frame.width).toFloat() * scale
        val py = (painted.offsetY * frame.height).toFloat() * scale
        val r = turn * PI.toFloat() / 180f
        val shift = Offset(px * cos(r) - py * sin(r), px * sin(r) + py * cos(r))
        return Box(
            centre + shift,
            (painted.width * frame.width).toFloat() * scale,
            (painted.height * frame.height).toFloat() * scale,
            turn,
            anchor = centre,
        )
    }
    if (clip.kind == ClipKind.Text) {
        val style = clip.text
        val font = ((style?.optDouble("fontSize", 0.09) ?: 0.09).toFloat() * frame.height * scale).coerceAtLeast(6f)
        val lines = (style?.optString("content") ?: clip.name).lines().ifEmpty { listOf("") }
        val longest = lines.maxOf { it.length }.coerceAtLeast(1)
        val pad = font * 0.3f
        return Box(centre, longest * font * 0.5f + pad * 2, lines.size * font * 1.2f + pad * 2, turn)
    }
    if (clip.kind == ClipKind.Shape) {
        // Until it is painted: a figure's default size, a third of the frame's height.
        val side = 0.35f * frame.height * scale
        return Box(centre, side, side, turn)
    }
    val fitted = fittedSize(view, clip, frame.width, frame.height)
    val shift = placement.pivotShift(fitted.width.toDouble(), fitted.height.toDouble())
    return Box(
        centre + Offset(shift.first.toFloat(), shift.second.toFloat()),
        fitted.width * scale * placement.stretchX.toFloat(),
        fitted.height * scale * placement.stretchY.toFloat(),
        turn,
        // The one point of the picture its scale and its turn leave alone.
        anchor = centre + Offset((placement.anchorX * fitted.width).toFloat(), (placement.anchorY * fitted.height).toFloat()),
    )
}

/** What moves [clip] from outside it at [position]: its parents and the cameras over it. */
internal fun carryOf(view: ProjectView, clip: Clip, position: Double): Carry = Carry.of(view, clip, position) {
    val fitted = fittedSize(view, it, view.width.toFloat(), view.height.toFloat())
    Pair((fitted.width / view.width).toDouble(), (fitted.height / view.height).toDouble())
}

private fun Carry.there(point: Offset, frame: Size): Offset = moved(point, frame, ::there)
private fun Carry.back(point: Offset, frame: Size): Offset = moved(point, frame, ::back)

private fun moved(point: Offset, frame: Size, by: (Double, Double) -> Pair<Double, Double>): Offset {
    val (x, y) = by(((point.x - frame.width / 2) / frame.height).toDouble(), ((point.y - frame.height / 2) / frame.height).toDouble())
    return Offset((x * frame.height).toFloat() + frame.width / 2, (y * frame.height).toFloat() + frame.height / 2)
}

/** The box where it is seen, once everything that moves its clip has. */
private fun Box.through(carry: Carry, frame: Size): Box = if (carry.still) this else Box(
    carry.there(centre, frame), width * carry.scale.toFloat(), height * carry.scale.toFloat(), degrees + carry.turn.toFloat(), carry.there(anchor, frame),
)

private enum class Grip { None, Body, Corner, Wide, Tall, Anchor }

/**
 * Editing on the preview: tap a title, picture or overlay to select it;
 * one finger drags it, two pinch and turn it, a corner handle scales and
 * turns it about its anchor, a side handle pulls it wider or taller. While
 * [anchoring], a finger moves the anchor instead. It snaps to the frame's centre lines (and to
 * square turns) with guides and a tick; the safe area shows while it moves.
 * The change is drawn here as it happens and written once, as the gesture
 * ends, through [onCommit]. A double tap on a title edits its words.
 */
@Composable
fun PreviewOverlay(
    view: ProjectView,
    position: Double,
    selected: String?,
    mainTrackId: String?,
    bounds: Map<String, ClipBounds>,
    onSelect: (String?) -> Unit,
    onCommit: (clipId: String, changes: Map<Placed, Double>) -> Unit,
    onAnchor: (clipId: String, x: Double, y: Double) -> Unit,
    onEditText: (clipId: String) -> Unit,
    modifier: Modifier = Modifier,
    anchoring: Boolean = false,
) {
    val haptics = LocalHapticFeedback.current
    var live by remember { mutableStateOf<Pair<String, Placement>?>(null) }
    var guides by remember { mutableStateOf(Pair(false, false)) }
    var moving by remember { mutableStateOf(false) }
    val currentView by rememberUpdatedState(view)
    val currentBounds by rememberUpdatedState(bounds)
    val currentPosition by rememberUpdatedState(position)
    val currentSelected by rememberUpdatedState(selected)
    val select by rememberUpdatedState(onSelect)
    val commit by rememberUpdatedState(onCommit)
    val editText by rememberUpdatedState(onEditText)
    val putAnchor by rememberUpdatedState(onAnchor)
    val anchorOnly by rememberUpdatedState(anchoring)
    val rotateGlyph = rememberVectorPainter(ConcatIcons.Rotate)
    val appear = remember { Animatable(0f) }
    LaunchedEffect(selected) {
        appear.snapTo(0f)
        if (selected != null) appear.animateTo(1f, Motion.tweenShort())
    }
    // The document caught up with what was drawn: let the live copy go.
    val committed = view.clip(live?.first)?.let { Placement.of(it, position) }
    LaunchedEffect(committed) { if (!moving) live = null }

    fun visible(clips: List<Clip>, at: Double) = clips.filter { it.placeable && at >= it.start && at < it.end }

    /** What a tap at [point] lands on: titles and overlays first, the main track's picture last. */
    fun hitTest(point: Offset, frame: Size): Clip? {
        val v = currentView
        val order = v.tracks.map { it.id }
        return visible(v.clips, currentPosition)
            .sortedWith(
                compareByDescending<Clip> { it.trackId != mainTrackId }
                    .thenByDescending { it.kind == ClipKind.Text }
                    .thenByDescending { order.indexOf(it.trackId) },
            )
            .firstOrNull { boxOf(v, it, Placement.of(it, currentPosition), frame, currentBounds).through(carryOf(v, it, currentPosition), frame).contains(point, 8f) }
    }

    var lastTap by remember { mutableStateOf(Pair("", 0L)) }

    Canvas(
        modifier.fillMaxSize().pointerInput(Unit) {
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false)
                val frame = Size(size.width.toFloat(), size.height.toFloat())
                val v = currentView
                val chosen = v.clip(currentSelected)?.takeIf { it.placeable && currentPosition >= it.start && currentPosition < it.end }
                val handleReach = 24.dp.toPx()
                var grip = Grip.None
                var target: Clip? = null
                // A title or overlay under the finger wins over the main
                // picture behind it, even while that picture is selected.
                val hit = hitTest(down.position, frame)
                val over = hit?.takeIf { it.id != chosen?.id && it.trackId != mainTrackId }
                if (chosen != null) {
                    val box = boxOf(v, chosen, live?.takeIf { it.first == chosen.id }?.second ?: Placement.of(chosen, currentPosition), frame, currentBounds).through(carryOf(v, chosen, currentPosition), frame)
                    when {
                        anchorOnly && chosen.anchored() -> grip = Grip.Anchor
                        box.corners.any { (it - down.position).getDistance() < handleReach } -> grip = Grip.Corner
                        chosen.anchored() && listOf(box.corner(-1f, 0f), box.corner(1f, 0f)).any { (it - down.position).getDistance() < handleReach * 0.8f } -> grip = Grip.Wide
                        chosen.anchored() && listOf(box.corner(0f, -1f), box.corner(0f, 1f)).any { (it - down.position).getDistance() < handleReach * 0.8f } -> grip = Grip.Tall
                        over == null && box.contains(down.position, 6f) -> grip = Grip.Body
                    }
                    if (grip != Grip.None) target = chosen
                }
                if (target == null) {
                    target = hit
                    if (target != null) grip = Grip.Body
                }
                val clip = target
                if (clip == null) {
                    // Nothing here: a tap clears the selection.
                    var tapped = true
                    while (true) {
                        val event = awaitPointerEvent()
                        val change = event.changes.firstOrNull { it.id == down.id } ?: break
                        if ((change.position - down.position).getDistance() > viewConfiguration.touchSlop) tapped = false
                        if (!change.pressed) break
                    }
                    if (tapped) select(null)
                    return@awaitEachGesture
                }
                down.consume()
                if (clip.id != currentSelected) select(clip.id)

                val start = live?.takeIf { it.first == clip.id }?.second ?: Placement.of(clip, currentPosition)
                var now = start
                // The clip is moved by its own numbers: the finger's place is
                // read as if nothing else moved it.
                val carry = carryOf(v, clip, currentPosition)
                val landed = carry.back(down.position, frame)
                val startBox = boxOf(v, clip, start, frame, currentBounds)
                val grabbed = landed - startBox.anchor
                // Where the centre would be with no scale and no turn: the offset alone.
                val restCentre = Offset(frame.width / 2 + (start.offsetX * frame.width).toFloat(), frame.height / 2 + (start.offsetY * frame.height).toFloat())
                var travelled = 0f
                var twoFingers = false
                // The guides are the frame's, which a moved clip does not keep to.
                val snapPx = if (carry.still) 8.dp.toPx() else 0f
                var snapped = Pair(false, false)
                moving = true
                while (true) {
                    val event = awaitPointerEvent()
                    val pressed = event.changes.filter { it.pressed }
                    if (pressed.isEmpty()) break
                    if (pressed.size > 1) twoFingers = true
                    var scale = now.scale
                    var rotation = now.rotation
                    var stretchX = now.stretchX
                    var stretchY = now.stretchY
                    var centre: Offset
                    if (grip == Grip.Corner && !twoFingers) {
                        val change = event.changes.firstOrNull { it.id == down.id } ?: break
                        val from = landed - startBox.anchor
                        val to = carry.back(change.position, frame) - startBox.anchor
                        scale = (start.scale * to.getDistance() / max(1f, from.getDistance())).coerceIn(0.05, 8.0)
                        rotation = start.rotation + (atan2(to.y, to.x) - atan2(from.y, from.x)) * 180.0 / PI
                        centre = startBox.anchor
                        travelled = max(travelled, (change.position - down.position).getDistance())
                    } else if ((grip == Grip.Wide || grip == Grip.Tall) && !twoFingers) {
                        // How far along the picture's own side the finger is from the anchor, against where it started.
                        val change = event.changes.firstOrNull { it.id == down.id } ?: break
                        val from = startBox.unrotate(landed) - startBox.unrotate(startBox.anchor)
                        val to = startBox.unrotate(carry.back(change.position, frame)) - startBox.unrotate(startBox.anchor)
                        val part = if (grip == Grip.Wide) to.x / from.x.awayFromZero() else to.y / from.y.awayFromZero()
                        if (grip == Grip.Wide) stretchX = (start.stretchX * part).coerceIn(0.1, 10.0) else stretchY = (start.stretchY * part).coerceIn(0.1, 10.0)
                        centre = startBox.anchor
                        travelled = max(travelled, (change.position - down.position).getDistance())
                    } else if (grip == Grip.Anchor) {
                        val change = event.changes.firstOrNull { it.id == down.id } ?: pressed.first()
                        travelled = max(travelled, (change.position - down.position).getDistance())
                        val fitted = fittedSize(v, clip, frame.width, frame.height)
                        val local = startBox.unrotate(carry.back(change.position, frame))
                        fun settle(share: Float): Double = listOf(-0.5, 0.0, 0.5).firstOrNull { abs(it - share) < 0.04 } ?: share.toDouble()
                        now = start.anchoredAt(
                            settle(local.x / max(1f, startBox.width)), settle(local.y / max(1f, startBox.height)),
                            fitted.width.toDouble(), fitted.height.toDouble(), frame.width.toDouble(), frame.height.toDouble(),
                        )
                        if (travelled > viewConfiguration.touchSlop) live = clip.id to now
                        event.changes.forEach { it.consume() }
                        continue
                    } else if (pressed.size > 1) {
                        scale = (now.scale * event.calculateZoom()).coerceIn(0.05, 8.0)
                        rotation = now.rotation + event.calculateRotation()
                        val pan = event.calculatePan()
                        centre = carry.back(carry.there(boxOf(v, clip, now, frame, currentBounds).anchor, frame) + pan, frame)
                        travelled += pan.getDistance() + 20f
                    } else {
                        val change = event.changes.firstOrNull { it.id == down.id } ?: pressed.first()
                        centre = carry.back(change.position, frame) - grabbed
                        travelled = max(travelled, (change.position - down.position).getDistance())
                    }
                    // The anchor is where the finger's work turns about; the offset is the centre's.
                    centre -= startBox.anchor - restCentre
                    // Snap the centre to the frame's middle lines, and square turns.
                    val snapX = abs(centre.x - frame.width / 2) < snapPx
                    val snapY = abs(centre.y - frame.height / 2) < snapPx
                    if (snapX) centre = Offset(frame.width / 2, centre.y)
                    if (snapY) centre = Offset(centre.x, frame.height / 2)
                    val square = (rotation / 90.0).roundToInt() * 90.0
                    if (abs(rotation - square) < 4.0 && (grip == Grip.Corner || twoFingers)) rotation = square
                    if ((snapX && !snapped.first) || (snapY && !snapped.second)) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    snapped = Pair(snapX, snapY)
                    now = now.copy(
                        scale = scale,
                        offsetX = ((centre.x - frame.width / 2) / frame.width).toDouble(),
                        offsetY = ((centre.y - frame.height / 2) / frame.height).toDouble(),
                        rotation = rotation,
                        stretchX = stretchX,
                        stretchY = stretchY,
                    )
                    if (travelled > viewConfiguration.touchSlop) {
                        live = clip.id to now
                        guides = snapped
                    }
                    event.changes.forEach { it.consume() }
                }
                moving = false
                guides = Pair(false, false)
                if (travelled > viewConfiguration.touchSlop) {
                    live = clip.id to now
                    if (grip == Grip.Anchor) putAnchor(clip.id, now.anchorX, now.anchorY) else commit(clip.id, start.changesTo(now))
                } else {
                    // A tap; two on one title edit its words.
                    val time = down.uptimeMillis
                    if (clip.kind == ClipKind.Text && lastTap.first == clip.id && time - lastTap.second < viewConfiguration.doubleTapTimeoutMillis + 100) {
                        editText(clip.id)
                        lastTap = Pair("", 0L)
                    } else {
                        lastTap = Pair(clip.id, time)
                    }
                }
            }
        },
    ) {
        val frame = size
        val stroke = 1.5.dp.toPx()
        if (moving) {
            // The safe area, and the centre guides when snapped.
            val insetX = frame.width * 0.06f
            val insetY = frame.height * 0.08f
            drawRect(
                Color.White.copy(alpha = 0.35f),
                Offset(insetX, insetY),
                Size(frame.width - insetX * 2, frame.height - insetY * 2),
                style = Stroke(1.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(10f, 8f))),
            )
            if (guides.first) drawLine(ConcatColors.accent, Offset(frame.width / 2, 0f), Offset(frame.width / 2, frame.height), 1.5.dp.toPx())
            if (guides.second) drawLine(ConcatColors.accent, Offset(0f, frame.height / 2), Offset(frame.width, frame.height / 2), 1.5.dp.toPx())
        }
        val clip = view.clip(selected)?.takeIf { it.placeable && position >= it.start && position < it.end } ?: return@Canvas
        val placement = live?.takeIf { it.first == clip.id }?.second ?: Placement.of(clip, position)
        val box = boxOf(view, clip, placement, frame, bounds).through(carryOf(view, clip, position), frame)
        val alpha = appear.value
        val outline = Path().apply {
            val c = box.corners
            moveTo(c[0].x, c[0].y)
            for (i in 1..3) lineTo(c[i].x, c[i].y)
            close()
        }
        drawPath(outline, Color.Black.copy(alpha = 0.35f * alpha), style = Stroke(stroke + 2.dp.toPx()))
        drawPath(outline, Color.White.copy(alpha = alpha), style = Stroke(stroke))
        val corners = box.corners
        for ((i, corner) in corners.withIndex()) {
            if (i == 2) continue
            drawCircle(Color.Black.copy(alpha = 0.3f * alpha), 7.dp.toPx(), corner)
            drawCircle(Color.White.copy(alpha = alpha), 6.dp.toPx(), corner)
        }
        if (clip.anchored() && !anchoring) {
            // The sides pull one way only: short bars along them.
            for ((sx, sy) in listOf(-1f to 0f, 1f to 0f, 0f to -1f, 0f to 1f)) {
                val at = box.corner(sx, sy)
                val long = 9.dp.toPx()
                rotate(box.degrees + if (sy == 0f) 90f else 0f, at) {
                    drawLine(Color.Black.copy(alpha = 0.3f * alpha), at - Offset(long + 1.dp.toPx(), 0f), at + Offset(long + 1.dp.toPx(), 0f), 7.dp.toPx(), StrokeCap.Round)
                    drawLine(Color.White.copy(alpha = alpha), at - Offset(long, 0f), at + Offset(long, 0f), 5.dp.toPx(), StrokeCap.Round)
                }
            }
        }
        // The bottom-right handle scales and turns: lime, with the turn mark.
        val handle = corners[2]
        val r = 12.dp.toPx()
        drawCircle(Color.Black.copy(alpha = 0.3f * alpha), r + 1.dp.toPx(), handle)
        drawCircle(ConcatColors.accent.copy(alpha = alpha), r, handle)
        val g = 14.dp.toPx()
        translate(handle.x - g / 2, handle.y - g / 2) {
            rotate(box.degrees, Offset(g / 2, g / 2)) {
                with(rotateGlyph) { draw(Size(g, g), alpha = alpha, colorFilter = ColorFilter.tint(ConcatColors.onAccent)) }
            }
        }
        if (clip.anchored() && (anchoring || placement.anchorX != 0.0 || placement.anchorY != 0.0)) {
            // The anchor: a ring with a cross through it.
            val ring = (if (anchoring) 11 else 7).dp.toPx()
            for ((colour, wide) in listOf(Color.Black.copy(alpha = 0.45f * alpha) to 4.dp.toPx(), ConcatColors.accent.copy(alpha = alpha) to 2.dp.toPx())) {
                drawCircle(colour, ring, box.anchor, style = Stroke(wide))
                drawLine(colour, box.anchor - Offset(ring * 1.6f, 0f), box.anchor + Offset(ring * 1.6f, 0f), wide)
                drawLine(colour, box.anchor - Offset(0f, ring * 1.6f), box.anchor + Offset(0f, ring * 1.6f), wide)
            }
        }
    }
}

/** A distance to divide by, never nothing. */
private fun Float.awayFromZero(): Float = if (abs(this) < 1f) (if (this < 0) -1f else 1f) else this
