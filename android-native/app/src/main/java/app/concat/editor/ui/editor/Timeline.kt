// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.editor

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FloatExponentialDecaySpec
import androidx.compose.animation.core.animateDecay
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.VectorPainter
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.DrumHit
import app.concat.editor.api.Drums
import app.concat.editor.api.Marker
import app.concat.editor.api.ProjectView
import app.concat.editor.api.React
import app.concat.editor.api.SoundPart
import app.concat.editor.api.shareAt
import app.concat.editor.media.MediaCache
import app.concat.editor.media.StripKey
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.secondsLabel
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.Dimens
import app.concat.editor.ui.theme.Inter
import app.concat.editor.ui.theme.KindColors
import app.concat.editor.ui.theme.Motion
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** Where a dragged clip lands: a lane that exists, or a new one above or below them all. */
sealed interface LaneTarget {
    data class Existing(val trackId: String) : LaneTarget
    data object NewTop : LaneTarget
    data object NewBottom : LaneTarget
}

/** What a finger is doing to a clip right now, drawn over the edit until it lifts. */
private data class DragPreview(
    val clipId: String,
    val start: Double,
    val duration: Double,
    /** Display row: -1 above the lanes (a new top lane), `rows` below them. */
    val row: Int,
    val snappedAt: Double?,
    /** How far the footage has slid under it, in seconds of its file. */
    val slipped: Double = 0.0,
)

/** The chosen clips under a finger, moved together. */
private data class GroupDrag(val shift: GroupShift, val snappedAt: Double?)

/** One lane on screen: which track, where, how tall, and whether it is the main one. */
private class LaneRow(val trackIndex: Int, val trackId: String, val top: Float, val height: Float, val main: Boolean) {
    val bottom get() = top + height
    val centre get() = top + height / 2f
}

/**
 * The lanes, top first, over the document's tracks, which are stored
 * bottom first. The main track is the lowest lane holding pictures (the
 * first when none does): 56dp and filmstripped; the lanes above it are
 * overlays at 32dp; an empty lane is a thin 20dp slot to drop into.
 */
private class LaneLayout(val rows: List<LaneRow>, val gap: Float) {
    val top get() = rows.firstOrNull()?.top ?: 0f
    val bottom get() = rows.lastOrNull()?.bottom ?: 0f
    val main get() = rows.firstOrNull { it.main }

    /** The row under [y]: -1 above them all, `rows.size` below. */
    fun rowAt(y: Float): Int {
        if (rows.isEmpty()) return 0
        if (y < top - gap) return -1
        rows.forEachIndexed { i, row -> if (y < row.bottom + gap / 2f) return i }
        return if (y > bottom + gap * 2 + 12f) rows.size else rows.size - 1
    }

    fun rowOfTrack(trackId: String) = rows.indexOfFirst { it.trackId == trackId }
}

/** The main track: the lowest lane with a picture on it, else the lowest lane. */
fun mainTrackIndex(view: ProjectView): Int {
    val picture = { clip: Clip -> clip.kind == ClipKind.Video || clip.kind == ClipKind.Image || clip.kind == ClipKind.Group }
    return view.tracks.indexOfFirst { view.onLane(it.id).any(picture) }.takeIf { it >= 0 } ?: 0
}

/** The glyphs the timeline paints, as painters it can draw in a DrawScope. */
private class TimelineGlyphs(
    val text: VectorPainter,
    val music: VectorPainter,
    val image: VectorPainter,
    val film: VectorPainter,
    val transition: VectorPainter,
    val sparkle: VectorPainter,
    val plus: VectorPainter,
    val volume: VectorPainter,
    val volumeOff: VectorPainter,
    val filter: VectorPainter,
    val shapes: VectorPainter,
    val eye: VectorPainter,
    val eyeOff: VectorPainter,
    val fold: VectorPainter,
    val unfold: VectorPainter,
    val check: VectorPainter,
    val group: VectorPainter,
    val camera: VectorPainter,
    val link: VectorPainter,
)

/**
 * The timeline: the playhead fixed at the centre and the edit sliding under
 * it. A drag scrubs and flings, a pinch zooms, a tap selects the clip under
 * the finger (or nothing). A long press on a clip picks it up to move it,
 * onto another lane or past the top or bottom one for a new lane; the
 * selected clip's handles trim its ends. Moves and trims snap to the
 * playhead, to the other clips' edges, to the beats drawn on the songs and
 * to the person's own marks, with a tick of haptics.
 *
 * While several clips are being chosen ([picking]) a tap adds one or lets
 * it go, and a long press moves them all. While [slipping], a drag on the
 * selected clip slides its footage under it.
 *
 * The lanes' switches (hidden, silent) stand at the left, over the lanes,
 * until they are folded away; the marks stand in the ruler, where a tap
 * opens one and a long press moves it.
 *
 * The main track is tiled with filmstrips (`media.filmstrip`), sound with
 * its waveform (`media.peaks`); a cover square and the track's sound switch
 * sit before it, a "+" after it, and a transition button on every cut.
 */
@Composable
fun Timeline(
    view: ProjectView,
    projectPath: String,
    media: MediaCache,
    /** Read only while drawing and under a finger, so playing redraws the canvas and nothing else. */
    position: () -> Double,
    selected: String?,
    onScrub: (Double) -> Unit,
    onSelect: (String?) -> Unit,
    onMove: (clipId: String, start: Double, target: LaneTarget) -> Unit,
    onTrim: (clipId: String, edge: String, delta: Double) -> Unit,
    onAddMedia: () -> Unit,
    onTransition: (nextClipId: String) -> Unit,
    onMuteTrack: (trackId: String, muted: Boolean) -> Unit,
    onCover: () -> Unit,
    modifier: Modifier = Modifier,
    cover: ImageBitmap? = null,
    /** How much of the foot floating glass lies over: the lanes keep above it, and scroll under it. */
    foot: Dp = 0.dp,
    picking: Boolean = false,
    picked: Set<String> = emptySet(),
    onPick: (clipId: String) -> Unit = {},
    onMovePicked: (GroupShift) -> Unit = {},
    /** The beats heard in each file, by its id. */
    beats: Map<String, List<Beat>> = emptyMap(),
    /** The kicks and snares heard in the files that show them, by the file's id. */
    drums: Map<String, Drums> = emptyMap(),
    /** A trimmed edge takes the rest of its lane along. */
    ripple: Boolean = false,
    slipping: Boolean = false,
    onSlip: (clipId: String, by: Double) -> Unit = { _, _ -> },
    heads: Boolean = true,
    onHeads: (Boolean) -> Unit = {},
    onShowTrack: (trackId: String, visible: Boolean) -> Unit = { _, _ -> },
    onMarker: (Marker) -> Unit = {},
    onMoveMarker: (markerId: String, time: Double) -> Unit = { _, _ -> },
) {
    var pxPerSecond by remember { mutableFloatStateOf(0f) }
    var drag by remember { mutableStateOf<DragPreview?>(null) }
    var group by remember { mutableStateOf<GroupDrag?>(null) }
    /** A mark under a finger: which, and where it would go. */
    var markerDrag by remember { mutableStateOf<Pair<String, Double>?>(null) }
    var fling by remember { mutableStateOf<Job?>(null) }
    /** Vertical scroll when the lanes overflow; null follows the main track. */
    var scrollY by remember { mutableStateOf<Float?>(null) }
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    // Room for every word on a screen: with fewer kept than are shown, each is laid out again for each frame.
    val measurer = rememberTextMeasurer(cacheSize = 128)
    val words = MainWords(
        cover = stringResource(R.string.phoneCover_title),
        muted = stringResource(R.string.phoneTimeline_muted),
        sound = stringResource(R.string.voice_sound),
        addMedia = stringResource(R.string.phoneTimeline_addMedia),
    )
    val currentFoot by rememberUpdatedState(foot)
    val currentView by rememberUpdatedState(view)
    val currentPosition by rememberUpdatedState(position)
    val currentSelected by rememberUpdatedState(selected)
    val scrub by rememberUpdatedState(onScrub)
    val choose by rememberUpdatedState(onSelect)
    val move by rememberUpdatedState(onMove)
    val trim by rememberUpdatedState(onTrim)
    val addMedia by rememberUpdatedState(onAddMedia)
    val transition by rememberUpdatedState(onTransition)
    val muteTrack by rememberUpdatedState(onMuteTrack)
    val openCover by rememberUpdatedState(onCover)
    val currentPicking by rememberUpdatedState(picking)
    val currentPicked by rememberUpdatedState(picked)
    val pick by rememberUpdatedState(onPick)
    val movePicked by rememberUpdatedState(onMovePicked)
    val currentRipple by rememberUpdatedState(ripple)
    val currentSlipping by rememberUpdatedState(slipping)
    val slip by rememberUpdatedState(onSlip)
    val currentHeads by rememberUpdatedState(heads)
    val foldHeads by rememberUpdatedState(onHeads)
    val showTrack by rememberUpdatedState(onShowTrack)
    val openMarker by rememberUpdatedState(onMarker)
    val moveMarker by rememberUpdatedState(onMoveMarker)
    val lines = remember(view, beats) { BeatLines(view, beats) }
    val currentLines by rememberUpdatedState(lines)
    val struck = remember(view, drums) { DrumLines(view, drums) }
    val currentStruck by rememberUpdatedState(struck)

    // The selection fades in; the playhead's knob springs while a finger is down.
    val selection = remember { Animatable(1f) }
    LaunchedEffect(selected) {
        if (selected != null) {
            selection.snapTo(0f)
            selection.animateTo(1f, Motion.tweenShort())
        }
    }
    val knob = remember { Animatable(0f) }

    val glyphs = TimelineGlyphs(
        text = rememberVectorPainter(ConcatIcons.TextMark),
        music = rememberVectorPainter(ConcatIcons.Music),
        image = rememberVectorPainter(ConcatIcons.Image),
        film = rememberVectorPainter(ConcatIcons.Film),
        transition = rememberVectorPainter(ConcatIcons.Transition),
        sparkle = rememberVectorPainter(ConcatIcons.Sparkle),
        plus = rememberVectorPainter(ConcatIcons.Plus),
        volume = rememberVectorPainter(ConcatIcons.Volume),
        volumeOff = rememberVectorPainter(ConcatIcons.VolumeOff),
        filter = rememberVectorPainter(ConcatIcons.Filter),
        shapes = rememberVectorPainter(ConcatIcons.Shapes),
        eye = rememberVectorPainter(ConcatIcons.Eye),
        eyeOff = rememberVectorPainter(ConcatIcons.EyeOff),
        fold = rememberVectorPainter(ConcatIcons.ChevronLeft),
        unfold = rememberVectorPainter(ConcatIcons.ChevronRight),
        check = rememberVectorPainter(ConcatIcons.Check),
        group = rememberVectorPainter(ConcatIcons.Group),
        camera = rememberVectorPainter(ConcatIcons.Camera),
        link = rememberVectorPainter(ConcatIcons.Link),
    )

    Canvas(
        modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                fun roomNow() = (size.height - currentFoot.toPx()).coerceAtLeast(1f)
                fun scaleNow() = if (pxPerSecond <= 0f) 64.dp.toPx() else pxPerSecond
                val snapPx = 10.dp.toPx()
                val handlePx = 16.dp.toPx()
                val handleWidth = HANDLE.toPx()

                val apart = LEAST_GAP.toPx().toDouble()

                /** What a drag that starts now can hold on to, but for the clips in [moving]. */
                fun holds(moving: Set<String>, scale: Float, playhead: Double, own: Boolean = false): List<Double> {
                    val view = currentView
                    val drawn = currentLines.at(scale.toDouble(), apart).filterKeys { own || it !in moving }.values.flatten().map { it.time }
                    val hits = currentStruck.at(scale.toDouble(), apart).filterKeys { own || it !in moving }.values.flatten().map { it.second.time }
                    return snapPoints(view, playhead, moving, drawn + hits + view.markers.map { it.time })
                }

                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    fling?.cancel()
                    scope.launch { knob.animateTo(1f, Motion.knob()) }
                    try {
                        val view = currentView
                        val scale = scaleNow()
                        val playhead = currentPosition()
                        val layout = layoutLanes(view, roomNow(), scrollY, this)
                        val centre = size.width / 2f
                        fun timeAt(x: Float) = playhead + (x - centre) / scale
                        fun xOf(t: Double) = centre + ((t - playhead) * scale).toFloat()
                        val downRowIndex = layout.rowAt(down.position.y)
                        val downRow = layout.rows.getOrNull(downRowIndex)
                        val downTime = timeAt(down.position.x)
                        val head = headAt(view, layout, down.position, currentHeads, this)
                        val marker = markerAt(view, down.position, ::xOf, this)
                        val hit = if (head != null || down.position.y < RULER.toPx()) null else view.clips.firstOrNull {
                            it.trackId == downRow?.trackId && downTime >= it.start && downTime < it.end &&
                                down.position.y >= downRow.top && down.position.y <= downRow.bottom
                        }

                        // A handle of the selected clip: trim that end.
                        val chosen = view.clip(currentSelected)
                        val edge = chosen?.takeIf { head == null && !currentSlipping }?.let { clip ->
                            val row = layout.rows.getOrNull(layout.rowOfTrack(clip.trackId)) ?: return@let null
                            val inLane = down.position.y >= row.top - 6f && down.position.y <= row.bottom + 6f
                            val left = xOf(clip.start)
                            val right = xOf(clip.end)
                            when {
                                !inLane -> null
                                down.position.x in (left - handleWidth - handlePx / 2)..(left + handlePx / 2) &&
                                    down.position.x < (left + right) / 2 -> "start"
                                down.position.x in (right - handlePx / 2)..(right + handleWidth + handlePx / 2) -> "end"
                                else -> null
                            }
                        }
                        if (chosen != null && edge != null) {
                            down.consume()
                            val row = layout.rowOfTrack(chosen.trackId)
                            val (low, high) = trimRange(view, chosen, edge, currentRipple)
                            // Its own beats stay where they are while an edge moves over them.
                            val points = holds(setOf(chosen.id), scale, playhead, own = true)
                            var delta = 0.0
                            var lastSnap: Double? = null
                            var atLimit = false
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                change.consume()
                                val wanted = ((change.position.x - down.position.x) / scale).toDouble()
                                val raw = wanted.coerceIn(low, high)
                                val limited = wanted != raw
                                if (limited && !atLimit) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                atLimit = limited
                                val moving = if (edge == "start") chosen.start + raw else chosen.end + raw
                                val snapped = snapTo(listOf(moving), points, snapPx / scale.toDouble())
                                if (snapped != null && snapped.first != lastSnap) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                lastSnap = snapped?.first
                                delta = snapped?.let { (point, _) -> (point - if (edge == "start") chosen.start else chosen.end).coerceIn(low, high) } ?: raw
                                drag = if (edge == "start") {
                                    DragPreview(chosen.id, chosen.start + delta, chosen.duration - delta, row, snapped?.first)
                                } else {
                                    DragPreview(chosen.id, chosen.start, chosen.duration + delta, row, snapped?.first)
                                }
                            }
                            drag = null
                            if (abs(delta) > 1e-4) trim(chosen.id, edge, delta)
                            return@awaitEachGesture
                        }

                        // The chosen clip's footage under the finger, the clip itself held still.
                        if (currentSlipping && chosen != null && hit?.id == chosen.id) {
                            val range = slipRange(view, chosen)
                            if (range != null) {
                                down.consume()
                                val row = layout.rowOfTrack(chosen.trackId)
                                var by = 0.0
                                var atLimit = false
                                while (true) {
                                    val event = awaitPointerEvent()
                                    val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                    if (!change.pressed) break
                                    change.consume()
                                    // Pulled to the right, what came before comes into sight.
                                    val wanted = -((change.position.x - down.position.x) / scale).toDouble() * chosen.speed
                                    by = wanted.coerceIn(range.first, range.second)
                                    val limited = wanted != by
                                    if (limited && !atLimit) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                    atLimit = limited
                                    drag = DragPreview(chosen.id, chosen.start, chosen.duration, row, null, by)
                                }
                                drag = null
                                if (abs(by) > 1e-3) slip(chosen.id, by)
                                return@awaitEachGesture
                            }
                        }

                        // Wait to see what this touch is: a tap, a drag, or a press held still.
                        val slop = viewConfiguration.touchSlop
                        var outcome = Outcome.LongPress
                        var vertical = false
                        withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
                            while (true) {
                                val event = awaitPointerEvent()
                                if (event.changes.count { it.pressed } > 1) {
                                    outcome = Outcome.Pan
                                    break
                                }
                                val change = event.changes.firstOrNull { it.id == down.id }
                                if (change == null || !change.pressed) {
                                    outcome = Outcome.Tap
                                    break
                                }
                                val moved = change.position - down.position
                                if (moved.getDistance() > slop) {
                                    outcome = Outcome.Pan
                                    vertical = abs(moved.y) > abs(moved.x) * 1.4f
                                    break
                                }
                            }
                        }

                        if (outcome == Outcome.Tap) {
                            when (head) {
                                HeadButton.Fold -> foldHeads(!currentHeads)
                                is HeadButton.Eye -> showTrack(head.trackId, head.show)
                                is HeadButton.Sound -> muteTrack(head.trackId, head.mute)
                                null -> Unit
                            }
                            if (head != null) return@awaitEachGesture
                            if (marker != null) {
                                openMarker(marker)
                                return@awaitEachGesture
                            }
                            if (currentPicking) {
                                if (hit != null) pick(hit.id)
                                return@awaitEachGesture
                            }
                            val tapped = buttonAt(view, layout, down.position, ::xOf, currentHeads, this)
                            when (tapped) {
                                is TimelineButton.Add -> addMedia()
                                is TimelineButton.Cut -> transition(tapped.nextClipId)
                                is TimelineButton.Mute -> muteTrack(tapped.trackId, tapped.mute)
                                TimelineButton.Cover -> openCover()
                                null -> choose(if (hit?.id == currentSelected) null else hit?.id)
                            }
                            return@awaitEachGesture
                        }

                        if (outcome == Outcome.LongPress && marker != null) {
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            val points = snapPoints(view, playhead, emptySet(), currentLines.at(scale.toDouble(), apart).values.flatten().map { it.time })
                            var at = marker.time
                            var lastSnap: Double? = null
                            markerDrag = marker.id to at
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                change.consume()
                                val wanted = max(0.0, marker.time + (change.position.x - down.position.x) / scale)
                                val snapped = snapTo(listOf(wanted), points, snapPx / scale.toDouble())?.first
                                if (snapped != null && snapped != lastSnap) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                lastSnap = snapped
                                at = snapped ?: wanted
                                markerDrag = marker.id to at
                            }
                            markerDrag = null
                            if (abs(at - marker.time) > 1e-4) moveMarker(marker.id, at)
                            return@awaitEachGesture
                        }

                        if (outcome == Outcome.LongPress && hit != null && currentPicking) {
                            // Everything chosen, and what is held with it, follows the finger.
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            if (hit.id !in currentPicked) pick(hit.id)
                            val ids = currentPicked + hit.id
                            val points = holds(ids, scale, playhead)
                            val moved = view.clips.filter { it.id in ids }
                            val first = moved.minOf { it.start }
                            val last = moved.maxOf { it.end }
                            val from = layout.rowOfTrack(hit.trackId)
                            var shift = GroupShift(0.0, 0)
                            var lastSnap: Double? = null
                            group = GroupDrag(shift, null)
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                change.consume()
                                // Rows go down as lanes go up.
                                val lanes = from - layout.rowAt(change.position.y).coerceIn(0, layout.rows.lastIndex)
                                val wanted = groupShift(view, ids, GroupShift(((change.position.x - down.position.x) / scale).toDouble(), lanes))
                                val edges = listOf(hit.start, hit.end, first, last)
                                val snapped = snapTo(edges.map { it + wanted.seconds }, points, snapPx / scale.toDouble())
                                if (snapped != null && snapped.first != lastSnap) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                lastSnap = snapped?.first
                                shift = if (snapped == null) wanted else groupShift(view, ids, wanted.copy(seconds = snapped.first - edges[snapped.second]))
                                group = GroupDrag(shift, snapped?.first)
                            }
                            group = null
                            if (shift.lanes != 0 || abs(shift.seconds) > 1e-4) movePicked(shift)
                            return@awaitEachGesture
                        }

                        if (outcome == Outcome.LongPress && hit != null) {
                            // Picked up: follow the finger, then drop.
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            choose(hit.id)
                            val grab = downTime - hit.start
                            val points = holds(setOf(hit.id), scale, playhead)
                            var start = hit.start
                            var row = layout.rowOfTrack(hit.trackId)
                            var lastSnap: Double? = null
                            drag = DragPreview(hit.id, start, hit.duration, row, null)
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                change.consume()
                                val wanted = max(0.0, timeAt(change.position.x) - grab)
                                val snapped = snapTo(listOf(wanted, wanted + hit.duration), points, snapPx / scale.toDouble())
                                if (snapped != null && snapped.first != lastSnap) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                lastSnap = snapped?.first
                                start = when {
                                    snapped == null -> wanted
                                    snapped.second == 0 -> snapped.first
                                    else -> snapped.first - hit.duration
                                }.coerceAtLeast(0.0)
                                row = layout.rowAt(change.position.y).coerceIn(-1, layout.rows.size)
                                drag = DragPreview(hit.id, start, hit.duration, row, snapped?.first)
                            }
                            drag = null
                            val target = when {
                                row < 0 -> LaneTarget.NewTop
                                row >= layout.rows.size -> LaneTarget.NewBottom
                                else -> LaneTarget.Existing(layout.rows[row].trackId)
                            }
                            val sameLane = target is LaneTarget.Existing && target.trackId == hit.trackId
                            if (!sameLane || abs(start - hit.start) > 1e-4) move(hit.id, start, target)
                            return@awaitEachGesture
                        }

                        if (vertical) {
                            // Lanes taller than the space: scroll them.
                            val overflow = max(0f, layout.bottom - layout.top - (roomNow() - RULER.toPx() - 16.dp.toPx()))
                            var offset = scrollY ?: autoScroll(layout, roomNow(), this)
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                offset = (offset - (change.position.y - change.previousPosition.y)).coerceIn(0f, overflow)
                                scrollY = offset
                                change.consume()
                            }
                            return@awaitEachGesture
                        }

                        // Scrub and zoom, then fling what is left of a one-finger drag.
                        val tracker = VelocityTracker()
                        tracker.addPosition(down.uptimeMillis, down.position)
                        var at = playhead
                        var pinched = false
                        while (true) {
                            val event = awaitPointerEvent()
                            if (event.changes.none { it.pressed }) break
                            if (event.changes.count { it.pressed } > 1) pinched = true
                            val zoom = event.calculateZoom()
                            if (zoom != 1f) pxPerSecond = (scaleNow() * zoom).coerceIn(8.dp.toPx(), 600.dp.toPx())
                            val pan = event.calculatePan()
                            if (pan.x != 0f) {
                                at = (at - pan.x / scaleNow()).coerceIn(0.0, currentView.duration)
                                scrub(at)
                            }
                            event.changes.firstOrNull { it.id == down.id }?.let { tracker.addPosition(it.uptimeMillis, it.position) }
                            event.changes.forEach { it.consume() }
                        }
                        if (!pinched) {
                            val velocity = tracker.calculateVelocity().x
                            if (abs(velocity) > 200f) {
                                val from = at
                                val flingScale = scaleNow()
                                val end = currentView.duration
                                fling = scope.launch {
                                    animateDecay(0f, -velocity, FloatExponentialDecaySpec()) { value, _ ->
                                        scrub((from + value / flingScale).coerceIn(0.0, end))
                                    }
                                }
                            }
                        }
                    } finally {
                        scope.launch { knob.animateTo(0f, Motion.knob()) }
                    }
                }
            },
    ) {
        val now = position()
        val scale = if (pxPerSecond <= 0f) 64.dp.toPx() else pxPerSecond
        val centre = size.width / 2f
        val layout = layoutLanes(view, (size.height - foot.toPx()).coerceAtLeast(1f), scrollY, this)
        fun x(seconds: Double) = centre + ((seconds - now) * scale).toFloat()
        // Read so a strip or an outline landing draws the timeline again.
        media.version

        // The page's lights come through: only the lanes are laid darker.
        val main = layout.main
        val moving = drag
        val together = group
        val drawn = lines.at(scale.toDouble(), LEAST_GAP.toPx().toDouble())
        val hits = struck.at(scale.toDouble(), LEAST_GAP.toPx().toDouble())

        clipRect(top = RULER.toPx()) {
            // Lanes, then their clips.
            for (row in layout.rows) {
                drawRoundRect(
                    if (row.main) ConcatColors.well else ConcatColors.panel.copy(alpha = 0.045f),
                    Offset(0f, row.top),
                    Size(size.width, row.height),
                    CornerRadius(0f),
                )
            }
            for (row in layout.rows) {
                val track = view.tracks[row.trackIndex]
                for (clip in view.onLane(row.trackId)) {
                    val beingMoved = moving?.clipId == clip.id || (together != null && clip.id in picked)
                    drawClip(
                        measurer, glyphs, media, projectPath, view, clip, x(clip.start), x(clip.end), row,
                        // What is hidden, or a sound switched off, is still there to work on.
                        alpha = if (beingMoved || !track.visible || (track.muted && clip.kind == ClipKind.Audio)) 0.3f else 1f,
                    )
                    if (!beingMoved) drawn[clip.id]?.let { drawBeats(it, row, ::x) }
                    if (!beingMoved) hits[clip.id]?.let { drawDrums(it, row, ::x) }
                    if (!beingMoved && clip.tracks.isNotEmpty()) {
                        drawKeys(clip, Rect(x(clip.start), row.top, x(clip.end), row.bottom), now, if (clip.id == selected) 1f else 0.55f)
                    }
                }
            }
            // The bars run faintly through every lane, for the cuts to be laid on.
            for (beat in drawn.values.flatten()) {
                val at = x(beat.time)
                if (beat.bar && at in 0f..size.width) drawLine(ConcatColors.fgHot.copy(alpha = 0.10f), Offset(at, layout.top), Offset(at, layout.bottom), strokeWidth = 1.dp.toPx())
            }
            for (marker in view.markers) {
                val at = x(markerDrag?.takeIf { it.first == marker.id }?.second ?: marker.time)
                if (at in 0f..size.width) drawLine(markerColour(marker).copy(alpha = 0.45f), Offset(at, RULER.toPx()), Offset(at, size.height), strokeWidth = 1.dp.toPx())
            }
            if (main != null) drawMainExtras(measurer, words, glyphs, media, view, main, selected, cover, switch = !heads, cuts = !picking, x = ::x)

            // Those chosen, framed and ticked; under a finger, where they would land.
            if (picking) {
                for (clip in view.clips) {
                    if (clip.id !in picked) continue
                    val own = layout.rowOfTrack(clip.trackId)
                    val row = layout.rows.getOrNull(own - (together?.shift?.lanes ?: 0)) ?: continue
                    val left = x(clip.start + (together?.shift?.seconds ?: 0.0))
                    val right = left + (clip.duration * scale).toFloat()
                    if (together != null) drawClip(measurer, glyphs, media, projectPath, view, clip, left, right, row, alpha = 0.92f)
                    drawPicked(glyphs, left, right, row)
                }
                together?.snappedAt?.let { at ->
                    drawLine(ConcatColors.accent, Offset(x(at), RULER.toPx()), Offset(x(at), size.height), strokeWidth = 1.dp.toPx())
                }
            }

            // The selection: a thick lime frame and chunky white handles.
            val chosen = view.clip(selected)
            if (chosen != null && moving?.clipId != chosen.id) {
                layout.rows.getOrNull(layout.rowOfTrack(chosen.trackId))?.let { row ->
                    drawSelection(measurer, chosen, x(chosen.start), x(chosen.end), row, selection.value)
                }
            }

            if (moving != null) {
                val clip = view.clip(moving.clipId)?.let { it.copy(sourceStart = max(0.0, it.sourceStart + moving.slipped)) }
                if (clip != null) {
                    val gap = layout.gap
                    val row = when {
                        moving.row < 0 -> LaneRow(-1, "", layout.top - gap - Dimens.overlayLane.toPx(), Dimens.overlayLane.toPx(), false)
                        moving.row >= layout.rows.size -> LaneRow(-1, "", layout.bottom + gap, Dimens.overlayLane.toPx(), false)
                        else -> layout.rows[moving.row]
                    }
                    if (moving.row < 0 || moving.row >= layout.rows.size) {
                        // A new lane is made where it drops.
                        val y = if (moving.row < 0) layout.top - gap / 2f else layout.bottom + gap / 2f
                        drawLine(
                            ConcatColors.accent, Offset(0f, y), Offset(size.width, y), strokeWidth = 2.dp.toPx(),
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(12f, 8f)),
                        )
                    }
                    val left = x(moving.start)
                    val right = x(moving.start + moving.duration)
                    drawClip(measurer, glyphs, media, projectPath, view, clip, left, right, row, alpha = 0.92f)
                    drawSelection(measurer, clip.copy(start = moving.start, duration = moving.duration), left, right, row, 1f)
                }
                moving.snappedAt?.let { at ->
                    drawLine(ConcatColors.accent, Offset(x(at), RULER.toPx()), Offset(x(at), size.height), strokeWidth = 1.dp.toPx())
                }
            }
        }

        drawRuler(measurer, now, scale, centre)
        drawMarkers(measurer, view, markerDrag, ::x)

        // The playhead: white, falling into the app's colour, with a knob that springs under a finger.
        val head = ConcatColors.fgHot
        val knobY = RULER.toPx() - 7.dp.toPx()
        drawLine(Brush.verticalGradient(listOf(head, ConcatColors.accent)), Offset(centre, knobY), Offset(centre, size.height), strokeWidth = 2.5.dp.toPx(), cap = StrokeCap.Round)
        val radius = (5 + 2.5f * knob.value).dp.toPx()
        drawCircle(ConcatColors.accent.copy(alpha = 0.35f), radius * 1.8f, Offset(centre, knobY))
        drawCircle(head, radius, Offset(centre, knobY))

        drawHeads(glyphs, view, layout, heads)
    }
}

/** The beats drawn on each song, by the clip's id: worked out once for a project and a zoom. */
private class BeatLines(view: ProjectView, heard: Map<String, List<Beat>>) {
    private val placed: Map<String, List<Beat>> = view.clips.mapNotNull { clip ->
        val marks = BeatMarks.of(view.mediaOf(clip)?.beats) ?: return@mapNotNull null
        val beats = heard[clip.mediaId] ?: return@mapNotNull null
        clip.id to beatsOn(clip, beats, marks)
    }.toMap()
    private var scale = 0.0
    private var shown: Map<String, List<Beat>> = emptyMap()

    fun at(scale: Double, apart: Double): Map<String, List<Beat>> {
        if (scale != this.scale) {
            shown = placed.mapValues { (_, beats) -> thinned(beats, scale, apart) }
            this.scale = scale
        }
        return shown
    }
}

/** The kicks and snares drawn on each song, by the clip's id: worked out once for a project and a zoom. */
private class DrumLines(view: ProjectView, heard: Map<String, Drums>) {
    private val placed: Map<String, List<Pair<SoundPart, List<DrumHit>>>> = view.clips.mapNotNull { clip ->
        val drums = heard[clip.mediaId] ?: return@mapNotNull null
        clip.id to listOf(SoundPart.Kick, SoundPart.Snare).map { it to React.placed(clip, drums.hits(it)) }
    }.toMap()
    private var scale = 0.0
    private var shown: Map<String, List<Pair<SoundPart, DrumHit>>> = emptyMap()

    fun at(scale: Double, apart: Double): Map<String, List<Pair<SoundPart, DrumHit>>> {
        if (scale != this.scale) {
            shown = placed.mapValues { (_, parts) -> parts.flatMap { (part, hits) -> React.roomy(hits, scale, apart).map { part to it } } }
            this.scale = scale
        }
        return shown
    }
}

private val RULER = Dimens.ruler
private val SOUND_LANE = 40.dp
private val HANDLE = 14.dp
private val LANE_GAP = 6.dp
/** The lanes' switches, over the lanes at the left. */
private val HEADS = 60.dp
/** The fewest pixels between two beats that still read as two. */
private val LEAST_GAP = 6.dp

private enum class Outcome { Tap, Pan, LongPress }

/** The lanes laid out in [height], following the main track unless scrolled. */
private fun layoutLanes(view: ProjectView, height: Float, scrollY: Float?, density: androidx.compose.ui.unit.Density): LaneLayout =
    with(density) {
        val mainIndex = mainTrackIndex(view)
        val gap = LANE_GAP.toPx()
        val heights = view.tracks.indices.reversed().map { index ->
            val track = view.tracks[index]
            val clips = view.onLane(track.id)
            val sound = clips.any { it.kind == ClipKind.Audio }
            index to when {
                index == mainIndex -> Dimens.mainTrack.toPx()
                sound -> SOUND_LANE.toPx()
                clips.isNotEmpty() -> Dimens.overlayLane.toPx()
                else -> Dimens.emptyLane.toPx()
            }
        }
        val total = heights.sumOf { it.second.toDouble() }.toFloat() + gap * max(0, heights.size - 1)
        val available = height - RULER.toPx() - 16.dp.toPx()
        var y = RULER.toPx() + 10.dp.toPx()
        if (total <= available) {
            // Room for all: the block sits a little above the middle.
            y += (available - total) * 0.3f
        } else {
            val probe = LaneLayout(rowsFrom(view, heights, y, gap, mainIndex), gap)
            y -= scrollY ?: autoScroll(probe, height, density)
        }
        LaneLayout(rowsFrom(view, heights, y, gap, mainIndex), gap)
    }

private fun rowsFrom(view: ProjectView, heights: List<Pair<Int, Float>>, startY: Float, gap: Float, mainIndex: Int): List<LaneRow> {
    var y = startY
    return heights.map { (index, h) ->
        LaneRow(index, view.tracks[index].id, y, h, index == mainIndex).also { y += h + gap }
    }
}

/** How far to scroll overflowing lanes so the main track sits about halfway down. */
private fun autoScroll(layout: LaneLayout, height: Float, density: androidx.compose.ui.unit.Density): Float = with(density) {
    val main = layout.main ?: return 0f
    val overflow = max(0f, layout.bottom - layout.top - (height - RULER.toPx() - 16.dp.toPx()))
    (main.centre - height * 0.55f).coerceIn(0f, overflow)
}

/** A tappable mark on the timeline that is not a clip. */
private sealed interface TimelineButton {
    data object Add : TimelineButton
    data object Cover : TimelineButton
    data class Cut(val nextClipId: String) : TimelineButton
    data class Mute(val trackId: String, val mute: Boolean) : TimelineButton
}

private fun buttonAt(
    view: ProjectView,
    layout: LaneLayout,
    at: Offset,
    x: (Double) -> Float,
    /** The lanes' switches are out, the main lane's sound among them. */
    heads: Boolean,
    density: androidx.compose.ui.unit.Density,
): TimelineButton? = with(density) {
    val main = layout.main ?: return null
    val reach = 10.dp.toPx()
    val clips = view.onLane(main.trackId).sortedBy { it.start }
    // The transition buttons sit on the cuts, half over each clip.
    if (abs(at.y - main.centre) < CUT_BUTTON.toPx() / 2 + reach) {
        for (i in 0 until clips.size - 1) {
            val a = clips[i]
            val b = clips[i + 1]
            if (abs(a.end - b.start) > 1e-3) continue
            if (abs(at.x - x(b.start)) < CUT_BUTTON.toPx() / 2 + reach / 2) return TimelineButton.Cut(b.id)
        }
    }
    if (at.y < main.top - reach || at.y > main.bottom + reach) return null
    val end = clips.maxOfOrNull { it.end } ?: 0.0
    val plusLeft = x(end) + 12.dp.toPx()
    if (at.x in (plusLeft - reach)..(plusLeft + PLUS.toPx() + reach)) return TimelineButton.Add
    val coverRight = x(0.0) - 12.dp.toPx()
    val coverLeft = coverRight - main.height
    if (at.x in coverLeft..coverRight) return TimelineButton.Cover
    val muteRight = coverLeft - 10.dp.toPx()
    if (!heads && at.x in (muteRight - 40.dp.toPx())..muteRight) {
        val sound = laneSound(view, main.trackId)
        if (sound != LaneSound.None) return TimelineButton.Mute(main.trackId, mute = sound == LaneSound.On)
    }
    null
}

/** One of a lane's switches, or the one that folds them all away. */
private sealed interface HeadButton {
    data object Fold : HeadButton
    data class Eye(val trackId: String, val show: Boolean) : HeadButton
    data class Sound(val trackId: String, val mute: Boolean) : HeadButton
}

private fun headAt(view: ProjectView, layout: LaneLayout, at: Offset, heads: Boolean, density: androidx.compose.ui.unit.Density): HeadButton? = with(density) {
    if (at.y < RULER.toPx()) return if (at.x < 34.dp.toPx()) HeadButton.Fold else null
    if (!heads || at.x >= HEADS.toPx()) return null
    val row = layout.rows.firstOrNull { at.y >= it.top - layout.gap / 2 && at.y <= it.bottom + layout.gap / 2 } ?: return null
    val sound = laneSound(view, row.trackId)
    val hides = laneHides(view, row.trackId)
    val track = view.tracks[row.trackIndex]
    // A lane with one switch gives it the whole width.
    val onSound = sound != LaneSound.None && (!hides || at.x >= HEADS.toPx() / 2)
    when {
        onSound -> HeadButton.Sound(row.trackId, mute = sound == LaneSound.On)
        hides -> HeadButton.Eye(row.trackId, show = !track.visible)
        else -> null
    }
}

/** The mark whose flag in the ruler is under a finger, the nearest of them. */
private fun markerAt(view: ProjectView, at: Offset, x: (Double) -> Float, density: androidx.compose.ui.unit.Density): Marker? = with(density) {
    if (at.y > RULER.toPx() + 4.dp.toPx()) return null
    view.markers.minByOrNull { abs(x(it.time) - at.x) }?.takeIf { abs(x(it.time) - at.x) < 16.dp.toPx() }
}

private val CUT_BUTTON = 22.dp
private val PLUS = 40.dp

private fun ruleStyle() = TextStyle(color = ConcatColors.fgDim, fontSize = 11.sp, fontFamily = Inter, fontFeatureSettings = "tnum")

/** Time along the top: a labelled tick every so often and dots between. */
private fun DrawScope.drawRuler(measurer: TextMeasurer, position: Double, scale: Float, centre: Float) {
    val step = when {
        scale > 90.dp.toPx() -> 1.0
        scale > 40.dp.toPx() -> 2.0
        scale > 15.dp.toPx() -> 5.0
        else -> 10.0
    }
    val first = floor((position - centre / scale) / step) * step
    val last = ceil((position + centre / scale) / step) * step
    var tick = max(0.0, first)
    val label = ruleStyle()
    val mid = 8.dp.toPx()
    while (tick <= last) {
        val at = centre + ((tick - position) * scale).toFloat()
        val seconds = tick.toLong()
        // Measured first and drawn only where it fits: drawText given a place
        // past the right edge asks for a negative width and throws.
        val text = measurer.measure("%02d:%02d".format(seconds / 60, seconds % 60), label)
        val x = at - text.size.width / 2f
        if (x >= 0f && x + text.size.width <= size.width && abs(at - centre) > text.size.width / 2f + 2.dp.toPx()) {
            drawText(text, topLeft = Offset(x, mid - text.size.height / 2f))
        }
        val half = centre + ((tick + step / 2 - position) * scale).toFloat()
        if (half in 0f..size.width) drawCircle(ConcatColors.fgDim, 1.2.dp.toPx(), Offset(half, mid))
        tick += step
    }
}

/** `#rrggbbaa` as the document holds it, or the app's own colour. */
private fun markerColour(marker: Marker): Color = marker.color?.let { colourOf(it.take(7)) } ?: ConcatColors.accent

/** The person's own marks: a flag each at the ruler's foot, with its name where there is room before the next. */
private fun DrawScope.drawMarkers(measurer: TextMeasurer, view: ProjectView, moving: Pair<String, Double>?, x: (Double) -> Float) {
    val foot = RULER.toPx()
    val half = 5.dp.toPx()
    view.markers.forEachIndexed { i, marker ->
        val at = x(moving?.takeIf { it.first == marker.id }?.second ?: marker.time)
        if (at < -120.dp.toPx() || at > size.width + half) return@forEachIndexed
        val flag = Path().apply {
            moveTo(at - half, foot - 12.dp.toPx())
            lineTo(at + half, foot - 12.dp.toPx())
            lineTo(at + half, foot - 5.dp.toPx())
            lineTo(at, foot)
            lineTo(at - half, foot - 5.dp.toPx())
            close()
        }
        drawPath(flag, markerColour(marker))
        drawPath(flag, ConcatColors.page.copy(alpha = 0.6f), style = Stroke(1.dp.toPx()))
        if (marker.name.isBlank()) return@forEachIndexed
        val left = at + half + 3.dp.toPx()
        val until = view.markers.getOrNull(i + 1)?.let { x(it.time) - half } ?: size.width
        val room = min(min(until, size.width) - left - 2.dp.toPx(), 90.dp.toPx()).toInt()
        if (room < 14.dp.toPx() || left < 0f) return@forEachIndexed
        val name = measurer.measure(
            marker.name, TextStyle(color = markerColour(marker), fontSize = 8.sp, fontFamily = Inter),
            maxLines = 1, overflow = TextOverflow.Ellipsis, constraints = Constraints(maxWidth = room),
        )
        drawText(name, topLeft = Offset(left, foot - 1.dp.toPx() - name.size.height))
    }
}

/** A song's beats along its floor, the first of each bar taller. */
private fun DrawScope.drawBeats(beats: List<Beat>, row: LaneRow, x: (Double) -> Float) {
    val floor = row.bottom - 1.dp.toPx()
    for (beat in beats) {
        val at = x(beat.time)
        if (at < 0f || at > size.width) continue
        val tall = (if (beat.bar) 14 else 7).dp.toPx()
        drawLine(
            if (beat.bar) ConcatColors.accentHover else Color.White.copy(alpha = 0.85f),
            Offset(at, floor - tall), Offset(at, floor), strokeWidth = (if (beat.bar) 2f else 1.5f).dp.toPx(), cap = StrokeCap.Round,
        )
    }
}

/** A song's drums hanging from its top edge, each in its colour and as long as it is hard. */
private fun DrawScope.drawDrums(hits: List<Pair<SoundPart, DrumHit>>, row: LaneRow, x: (Double) -> Float) {
    val top = row.top + 2.dp.toPx()
    for ((part, hit) in hits) {
        val at = x(hit.time)
        if (at < 0f || at > size.width) continue
        drawLine(partColour(part), Offset(at, top), Offset(at, top + (4 + 9 * hit.force.toFloat()).dp.toPx()), strokeWidth = 2.5.dp.toPx(), cap = StrokeCap.Round)
    }
}

/** A clip chosen among several: framed, with a tick at its start. */
private fun DrawScope.drawPicked(glyphs: TimelineGlyphs, left: Float, right: Float, row: LaneRow) {
    if (right < 0f || left > size.width) return
    val stroke = 2.5.dp.toPx()
    drawRoundRect(
        ConcatColors.accentHover, Offset(left + stroke / 2, row.top + stroke / 2),
        Size(max(2f, right - left - stroke), row.height - stroke), CornerRadius((if (row.main) 12 else 10).dp.toPx()), style = Stroke(stroke),
    )
    val r = 8.dp.toPx()
    if (right - left < r * 3) return
    val at = Offset(max(left, 0f) + r + 4.dp.toPx(), row.centre)
    drawCircle(ConcatColors.accent, r, at)
    val g = 11.dp.toPx()
    glyph(glyphs.check, Offset(at.x - g / 2, at.y - g / 2), g, ConcatColors.onAccent)
}

/** Each lane's switches at the left - its picture shown, its sound on - and the one that folds them away. */
private fun DrawScope.drawHeads(glyphs: TimelineGlyphs, view: ProjectView, layout: LaneLayout, open: Boolean) {
    val top = RULER.toPx()
    val wide = HEADS.toPx()
    val arrow = 14.dp.toPx()
    // Behind the arrow the ruler's numbers would run through it.
    drawRoundRect(ConcatColors.page.copy(alpha = 0.85f), Offset(4.dp.toPx(), 3.dp.toPx()), Size(24.dp.toPx(), top - 8.dp.toPx()), CornerRadius(7.dp.toPx()))
    glyph(if (open) glyphs.fold else glyphs.unfold, Offset(9.dp.toPx(), 3.dp.toPx() + (top - 8.dp.toPx() - arrow) / 2), arrow, ConcatColors.fgMuted)
    if (!open) return
    clipRect(top = top) {
        for (row in layout.rows) {
            val track = view.tracks[row.trackIndex]
            val sound = laneSound(view, row.trackId)
            val hides = laneHides(view, row.trackId)
            if (sound == LaneSound.None && !hides) continue
            drawRect(ConcatColors.page.copy(alpha = 0.88f), Offset(0f, row.top), Size(wide, row.height))
            drawLine(ConcatColors.line, Offset(wide, row.top), Offset(wide, row.bottom), strokeWidth = 1.dp.toPx())
            val g = min(18.dp.toPx(), row.height * 0.7f)
            val both = hides && sound != LaneSound.None
            if (hides) {
                val cx = if (both) wide * 0.27f else wide / 2
                glyph(if (track.visible) glyphs.eye else glyphs.eyeOff, Offset(cx - g / 2, row.centre - g / 2), g, if (track.visible) ConcatColors.fgMuted else ConcatColors.warn)
            }
            if (sound != LaneSound.None) {
                val cx = if (both) wide * 0.73f else wide / 2
                val on = sound == LaneSound.On
                glyph(if (on) glyphs.volume else glyphs.volumeOff, Offset(cx - g / 2, row.centre - g / 2), g, if (on) ConcatColors.fgMuted else ConcatColors.warn)
            }
        }
    }
}

private fun DrawScope.glyph(painter: VectorPainter, topLeft: Offset, size: Float, tint: Color) {
    translate(topLeft.x, topLeft.y) {
        with(painter) { draw(Size(size, size), colorFilter = ColorFilter.tint(tint)) }
    }
}

private fun kindGlyph(glyphs: TimelineGlyphs, clip: Clip): VectorPainter = when (clip.kind) {
    ClipKind.Text -> glyphs.text
    ClipKind.Shape -> glyphs.shapes
    ClipKind.Audio, ClipKind.SoundLayer -> glyphs.music
    ClipKind.Image -> glyphs.image
    ClipKind.Video -> glyphs.film
    ClipKind.Transition -> glyphs.transition
    ClipKind.Layer -> glyphs.filter
    ClipKind.Group -> glyphs.group
    ClipKind.Camera -> glyphs.camera
    ClipKind.Other -> glyphs.shapes
}

/** The clip's keyframes, a diamond at each moment, lit where the playhead is. */
private fun DrawScope.drawKeys(clip: Clip, box: Rect, position: Double, alpha: Float) {
    val at = clip.shareAt(position)
    val half = 4.5.dp.toPx()
    val y = box.bottom - half - 3.dp.toPx()
    for (share in clip.tracks.values.flatten().map { it.at }.distinct()) {
        val x = box.left + (box.width * share).toFloat()
        if (x < -half || x > size.width + half) continue
        val diamond = Path().apply {
            moveTo(x, y - half)
            lineTo(x + half, y)
            lineTo(x, y + half)
            lineTo(x - half, y)
            close()
        }
        val lit = abs(share - at) * clip.duration < 0.02
        drawPath(diamond, if (lit) ConcatColors.accent.copy(alpha = alpha) else Color.White.copy(alpha = alpha))
        drawPath(diamond, Color.Black.copy(alpha = 0.6f * alpha), style = Stroke(1.dp.toPx()))
    }
}

/** One clip on its lane: filmstrip, waveform or kind colour, with its badges. */
private fun DrawScope.drawClip(
    measurer: TextMeasurer,
    glyphs: TimelineGlyphs,
    media: MediaCache,
    projectPath: String,
    view: ProjectView,
    clip: Clip,
    left: Float,
    right: Float,
    row: LaneRow,
    alpha: Float,
) {
    if (right < 0 || left > size.width) return
    val kind = KindColors.of(clip.kind)
    val inset = if (row.main) 0f else 1.dp.toPx()
    val box = Rect(left + 1f, row.top + inset, max(left + 3f, right - 1f), row.bottom - inset)
    val corner = CornerRadius((if (row.main) 12 else 10).dp.toPx())
    val shape = Path().apply { addRoundRect(RoundRect(box, corner)) }
    val file = view.mediaOf(clip)?.path
    clipPath(shape) {
        when {
            (clip.kind == ClipKind.Video || clip.kind == ClipKind.Image) && file != null -> {
                drawRect(kind.well.copy(alpha = alpha), box.topLeft, box.size)
                drawFilmstrip(media, file, clip, box, alpha)
                if (!row.main) {
                    // An overlay's strip is darkened under its label.
                    drawRect(Color.Black.copy(alpha = 0.25f * alpha), box.topLeft, box.size)
                }
            }
            clip.kind == ClipKind.Audio && file != null -> {
                drawRect(kind.well.copy(alpha = alpha), box.topLeft, box.size)
                val wave = Rect(box.left, box.top + 13.dp.toPx(), box.right, box.bottom - 1.dp.toPx())
                drawWaveform(media, projectPath, file, clip, wave, kind.color.copy(alpha = alpha))
            }
            else -> {
                drawRect(kind.color.copy(alpha = 0.92f * alpha), box.topLeft, box.size)
            }
        }
    }

    val width = box.width
    val glyphSize = 14.dp.toPx()
    var labelLeft = box.left + 6.dp.toPx()
    val clipLeftOnScreen = max(box.left, 0f)
    if ((!row.main || clip.kind == ClipKind.Group) && width > 22.dp.toPx()) {
        // A sound's name sits small above its waveform; the rest are centred.
        val sound = clip.kind == ClipKind.Audio
        val size = if (sound) 10.dp.toPx() else glyphSize
        val lineY = if (sound) box.top + 7.dp.toPx() else row.centre
        labelLeft = clipLeftOnScreen + 6.dp.toPx()
        glyph(kindGlyph(glyphs, clip), Offset(labelLeft, lineY - size / 2f), size, Color.White.copy(alpha = alpha))
        labelLeft += size + 4.dp.toPx()
        // In steps, so that a name is not laid out anew for each pixel scrolled.
        val grain = 8.dp.roundToPx()
        val room = (box.right - labelLeft - 6.dp.toPx()).toInt() / grain * grain
        if (room > 12.dp.toPx()) {
            val laid = measurer.measure(
                clip.name.ifBlank { clip.kind.name },
                TextStyle(color = Color.White.copy(alpha = if (sound) 0.85f * alpha else alpha), fontSize = if (sound) 10.sp else 12.sp, fontFamily = Inter),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                constraints = Constraints(maxWidth = room),
            )
            drawText(laid, topLeft = Offset(labelLeft, lineY - laid.size.height / 2f))
        }
    }

    // Badges along the top: speed when it is not 1x, muted, and the effects dot.
    var badgeX = box.left + 8.dp.toPx()
    val badgeY = box.top + 6.dp.toPx()
    if (row.main && abs(clip.speed - 1.0) > 1e-3 && width > 36.dp.toPx()) {
        badgeX += drawBadge(measurer, "%.1fx".format(clip.speed), Offset(max(badgeX, 4.dp.toPx()), badgeY)) + 4.dp.toPx()
    }
    if (row.main && clip.muted && width > 28.dp.toPx()) {
        val s = 12.dp.toPx()
        drawRoundRect(Color.Black.copy(alpha = 0.55f), Offset(max(badgeX, 4.dp.toPx()), badgeY), Size(s + 6.dp.toPx(), s + 4.dp.toPx()), CornerRadius(7.dp.toPx()))
        glyph(glyphs.volumeOff, Offset(max(badgeX, 4.dp.toPx()) + 3.dp.toPx(), badgeY + 2.dp.toPx()), s, Color.White)
    }
    if (clip.parent != null && width > 48.dp.toPx()) {
        val s = 10.dp.toPx()
        glyph(glyphs.link, Offset(box.right - s - 5.dp.toPx(), box.bottom - s - 4.dp.toPx()), s, Color.White.copy(alpha = alpha))
    }
    if (clip.videoEffects.isNotEmpty() && clip.kind != ClipKind.Transition && width > 18.dp.toPx()) {
        drawCircle(ConcatColors.accent, 3.dp.toPx(), Offset(box.right - 9.dp.toPx(), box.top + 9.dp.toPx()))
    }
}

/** A small dark pill with white text; its width. */
private fun DrawScope.drawBadge(measurer: TextMeasurer, text: String, at: Offset, background: Color = Color.Black.copy(alpha = 0.6f)): Float {
    val laid = measurer.measure(text, TextStyle(color = Color.White, fontSize = 11.sp, fontFamily = Inter, fontFeatureSettings = "tnum"))
    val pad = 4.dp.toPx()
    val w = laid.size.width + pad * 2
    drawRoundRect(background, at, Size(w, laid.size.height + 2.dp.toPx()), CornerRadius(7.dp.toPx()))
    drawText(laid, topLeft = Offset(at.x + pad, at.y + 1.dp.toPx()))
    return w
}

/**
 * Square tiles of the clip's own frames, left to right at the lane's height,
 * each sampled from the strip where it falls in time.
 */
private fun DrawScope.drawFilmstrip(media: MediaCache, file: String, clip: Clip, box: Rect, alpha: Float) {
    val tile = box.height
    val tilesWanted = ceil(box.width / tile).toInt().coerceAtLeast(1)
    val count = MediaCache.bucket(tilesWanted).coerceAtMost(60)
    val from = if (clip.kind == ClipKind.Image) 0.0 else clip.sourceStart
    val to = if (clip.kind == ClipKind.Image) 0.0 else clip.sourceStart + clip.duration * clip.speed
    val key = StripKey(file, round2(from), round2(to), count, tile.roundToInt().coerceIn(16, 240))
    val held = media.strip(key) ?: return
    val strip = held.image
    // As many pictures as it was asked for; an engine that made fewer is read by their shape.
    val stripCount = held.of.count.takeIf { strip.width % it == 0 && strip.width / it > 0 }
        ?: max(1, (strip.width.toFloat() / max(1, strip.height) + 0.5f).toInt())
    val shown = held.of.copy(count = stripCount)
    val srcTileWidth = strip.width / stripCount
    val srcSide = min(srcTileWidth, strip.height)
    val first = max(0, floor((0f - box.left) / tile).toInt())
    val last = min(tilesWanted - 1, ceil((size.width - box.left) / tile).toInt())
    for (i in first..last) {
        val dstLeft = box.left + i * tile
        val centreAt = ((i * tile + tile / 2f) / box.width).coerceIn(0f, 0.9999f)
        val j = shown.pictureAt(key.from + (key.to - key.from) * centreAt)
        val srcX = j * srcTileWidth + (srcTileWidth - srcSide) / 2
        val srcY = (strip.height - srcSide) / 2
        drawImage(
            strip,
            srcOffset = IntOffset(srcX, srcY),
            srcSize = IntSize(srcSide, srcSide),
            dstOffset = IntOffset(dstLeft.roundToInt(), box.top.roundToInt()),
            dstSize = IntSize(ceil(tile).toInt() + 1, box.height.roundToInt()),
            alpha = alpha,
        )
    }
}

private fun round2(value: Double) = (value * 100).roundToInt() / 100.0

/** The clip's stretch of its file's loudness outline, mirrored about the lane's middle. */
private fun DrawScope.drawWaveform(media: MediaCache, projectPath: String, file: String, clip: Clip, box: Rect, colour: Color) {
    val peaks = media.peaks(projectPath, file) ?: return
    if (peaks.max.isEmpty()) return
    val mid = box.center.y
    val half = box.height * 0.42f
    val step = 2.dp.toPx()
    val scale = box.width / clip.duration.coerceAtLeast(1e-6)
    // The lines stand on the clip, not on the screen, and each is as tall as
    // the loudest of what it stands for: the outline does not shimmer as it scrolls.
    val each = step / scale * clip.speed * peaks.perSecond
    var line = if (box.left < 0f) (-box.left / step).toInt() else 0
    var x = box.left + line * step
    val end = min(box.right, size.width)
    while (x < end) {
        val first = (clip.sourceStart * peaks.perSecond + line * each).toInt()
        val last = (clip.sourceStart * peaks.perSecond + (line + 1) * each).toInt().coerceAtMost(peaks.max.size).coerceAtLeast(first + 1)
        if (first in peaks.max.indices) {
            var high = 0f
            var low = 0f
            for (i in first until last) {
                high = max(high, peaks.max[i])
                low = min(low, peaks.min.getOrElse(i) { -peaks.max[i] })
            }
            val top = mid - high.coerceAtMost(1f) * half
            val bottom = mid - low.coerceAtLeast(-1f) * half
            drawLine(colour, Offset(x, top), Offset(x, max(bottom, top + 1f)), strokeWidth = step * 0.6f)
        }
        line++
        x = box.left + line * step
    }
}

/** The selected clip's frame: a glowing 3dp line, a white grip across each end, and its length. */
private fun DrawScope.drawSelection(measurer: TextMeasurer, clip: Clip, left: Float, right: Float, row: LaneRow, alpha: Float) {
    if (right < -HANDLE.toPx() || left > size.width + HANDLE.toPx()) return
    val stroke = 3.dp.toPx()
    val box = Rect(left - stroke / 2f, row.top - stroke / 2f, max(left + 2f, right) + stroke / 2f, row.bottom + stroke / 2f)
    val round = CornerRadius((if (row.main) 13 else 11).dp.toPx())
    // Two wider, fainter lines are the glow: no blur, on every phone.
    for ((wide, faint) in listOf(5f to 0.10f, 3f to 0.18f)) {
        drawRoundRect(ConcatColors.accent.copy(alpha = faint * alpha), box.topLeft, box.size, round, style = Stroke(stroke * wide))
    }
    drawRoundRect(ConcatColors.accentHover.copy(alpha = alpha), box.topLeft, box.size, round, style = Stroke(stroke))
    val grip = Size(8.dp.toPx(), min(30.dp.toPx(), box.height * 0.62f))
    for (x in listOf(box.left, box.right)) {
        val at = Offset(x - grip.width / 2f, row.centre - grip.height / 2f)
        drawRoundRect(ConcatColors.page.copy(alpha = 0.35f * alpha), Offset(at.x - 1.dp.toPx(), at.y - 1.dp.toPx()), Size(grip.width + 2.dp.toPx(), grip.height + 2.dp.toPx()), CornerRadius(grip.width))
        drawRoundRect(Color.White.copy(alpha = alpha), at, grip, CornerRadius(grip.width / 2f))
    }

    // The duration badge, at the bottom left inside the clip (on screen).
    if (right - left > 34.dp.toPx()) {
        val laid = measurer.measure(secondsLabel(clip.duration), TextStyle(color = Color.White, fontSize = 11.sp, fontFamily = Inter, fontFeatureSettings = "tnum"))
        val pad = 4.dp.toPx()
        val bx = max(left + 9.dp.toPx(), 4.dp.toPx()).coerceAtMost(right - laid.size.width - pad * 2 - 4.dp.toPx())
        val by = row.bottom - laid.size.height - 7.dp.toPx()
        if (row.height >= 40.dp.toPx()) {
            drawRoundRect(Color.Black.copy(alpha = 0.65f * alpha), Offset(bx, by), Size(laid.size.width + pad * 2, laid.size.height + 2.dp.toPx()), CornerRadius(7.dp.toPx()))
            drawText(laid, topLeft = Offset(bx + pad, by + 1.dp.toPx()), alpha = alpha)
        }
    }
}

/** Before the main track, its cover and its sound switch; after it, "+"; on each cut, a transition button. */
/** The words the main track draws on the canvas, looked up in composition. */
private class MainWords(val cover: String, val muted: String, val sound: String, val addMedia: String)

private fun DrawScope.drawMainExtras(
    measurer: TextMeasurer,
    words: MainWords,
    glyphs: TimelineGlyphs,
    media: MediaCache,
    view: ProjectView,
    main: LaneRow,
    selected: String?,
    cover: ImageBitmap?,
    /** Its sound switch stands here, the lanes' own being folded away. */
    switch: Boolean,
    /** The transition buttons can be tapped. */
    cuts: Boolean,
    x: (Double) -> Float,
) {
    val clips = view.onLane(main.trackId).sortedBy { it.start }

    // The cover: the one the project names, or a square of the first frame; labelled.
    val coverRight = x(0.0) - 12.dp.toPx()
    val side = main.height
    val coverLeft = coverRight - side
    if (coverRight > 0) {
        val rect = Rect(coverLeft, main.top, coverRight, main.bottom)
        val shape = Path().apply { addRoundRect(RoundRect(rect, CornerRadius(12.dp.toPx()))) }
        clipPath(shape) {
            drawRect(ConcatColors.raised, rect.topLeft, rect.size)
            val first = clips.firstOrNull { it.kind == ClipKind.Video || it.kind == ClipKind.Image }
            val file = first?.let { view.mediaOf(it)?.path }
            if (cover != null) {
                drawImage(
                    cover,
                    dstOffset = IntOffset(rect.left.roundToInt(), rect.top.roundToInt()),
                    dstSize = IntSize(rect.width.roundToInt(), rect.height.roundToInt()),
                )
            } else if (first != null && file != null) {
                drawFilmstrip(media, file, first.copy(duration = first.duration.coerceAtMost(0.5)), rect, 1f)
            }
            drawRect(Color.Black.copy(alpha = 0.72f), Offset(rect.left, rect.bottom - 16.dp.toPx()), Size(rect.width, 16.dp.toPx()))
        }
        drawRoundRect(ConcatColors.lineStrong, rect.topLeft, rect.size, CornerRadius(12.dp.toPx()), style = Stroke(1.dp.toPx()))
        val laid = measurer.measure(words.cover, TextStyle(color = Color.White, fontSize = 11.sp, fontFamily = Inter))
        drawText(laid, topLeft = Offset(rect.center.x - laid.size.width / 2f, rect.bottom - 8.dp.toPx() - laid.size.height / 2f))

        // The main track's own sound: on or off.
        val sound = laneSound(view, main.trackId)
        if (switch && sound != LaneSound.None) {
            val muted = sound == LaneSound.Off
            val r = 15.dp.toPx()
            val cx = coverLeft - 10.dp.toPx() - r
            if (cx + r > 0) {
                drawCircle(ConcatColors.raised, r, Offset(cx, main.centre - 6.dp.toPx()))
                val g = 16.dp.toPx()
                glyph(if (muted) glyphs.volumeOff else glyphs.volume, Offset(cx - g / 2, main.centre - 6.dp.toPx() - g / 2), g, if (muted) ConcatColors.fgMuted else ConcatColors.fg)
                val label = measurer.measure(if (muted) words.muted else words.sound, TextStyle(color = ConcatColors.fgMuted, fontSize = 8.sp, fontFamily = Inter))
                drawText(label, topLeft = Offset(cx - label.size.width / 2f, main.centre + r - 4.dp.toPx()))
            }
        }
    }

    // A transition button on every cut between two clips that touch.
    val transitions = view.clips.filter { it.kind == ClipKind.Transition }
    for (i in 0 until if (cuts) clips.size - 1 else 0) {
        val a = clips[i]
        val b = clips[i + 1]
        if (abs(a.end - b.start) > 1e-3) continue
        if (a.id == selected || b.id == selected) continue
        val cx = x(b.start)
        if (cx < -20 || cx > size.width + 20) continue
        val s = CUT_BUTTON.toPx()
        val has = transitions.any { it.start <= b.start + 1e-3 && it.end >= b.start - 1e-3 }
        drawRoundRect(
            if (has) ConcatColors.accent else Color.White,
            Offset(cx - s / 2, main.centre - s / 2),
            Size(s, s),
            CornerRadius(s / 2),
        )
        drawRoundRect(ConcatColors.page.copy(alpha = 0.5f), Offset(cx - s / 2, main.centre - s / 2), Size(s, s), CornerRadius(s / 2), style = Stroke(1.dp.toPx()))
        val g = 14.dp.toPx()
        glyph(glyphs.transition, Offset(cx - g / 2, main.centre - g / 2), g, ConcatColors.onAccent)
    }

    // "+" after the last clip: more media.
    val end = clips.maxOfOrNull { it.end } ?: 0.0
    val plusLeft = x(end) + 12.dp.toPx()
    if (plusLeft < size.width) {
        val s = PLUS.toPx()
        drawCircle(Color.White, s / 2, Offset(plusLeft + s / 2, main.centre))
        val g = 22.dp.toPx()
        glyph(glyphs.plus, Offset(plusLeft + (s - g) / 2, main.centre - g / 2), g, ConcatColors.page)
        if (clips.isEmpty()) {
            val hint = measurer.measure(words.addMedia, TextStyle(color = ConcatColors.fgMuted, fontSize = 13.sp, fontFamily = Inter))
            val hx = plusLeft + s + 10.dp.toPx()
            if (hx + hint.size.width <= size.width) drawText(hint, topLeft = Offset(hx, main.centre - hint.size.height / 2f))
        }
    }
}
