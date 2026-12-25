// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateRotation
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipMask
import app.concat.editor.api.MaskFrame
import app.concat.editor.api.MaskGrip
import app.concat.editor.api.MaskNumber
import app.concat.editor.api.Masks
import app.concat.editor.api.Placement
import app.concat.editor.api.ProjectView
import app.concat.editor.api.shareAt
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.glass.Slider
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs
import kotlin.math.min
import kotlin.math.roundToInt

private val SHAPES: List<Triple<String, ImageVector, Int>> = listOf(
    Triple("circle", ConcatIcons.MaskCircle, R.string.mask_circle),
    Triple("rectangle", ConcatIcons.MaskRectangle, R.string.mask_rectangle),
    Triple("linear", ConcatIcons.MaskLinear, R.string.mask_linear),
    Triple("mirror", ConcatIcons.MaskMirror, R.string.mask_mirror),
    Triple("heart", ConcatIcons.MaskHeart, R.string.mask_heart),
    Triple("star", ConcatIcons.MaskStar, R.string.mask_star),
)

/** Which mask the panel and the preview are both about, and how it is while a finger changes it. */
@Stable
class MaskDesk {
    /** Its place in the clip's own list; none when there is no mask. */
    var index by mutableIntStateOf(-1)

    /** The mask as the finger has it, until the project says the same. */
    var live by mutableStateOf<ClipMask?>(null)
    var moving = false
    private var gestures = 0

    /** A name for the next drag, all of which is one undo step. */
    fun gesture(): String = "mask-${System.identityHashCode(this)}-${++gestures}"

    /** The masks to show, the one under the finger as it is now. */
    fun shown(clip: Clip): List<IndexedValue<ClipMask>> = Masks.drawn(clip).map { if (it.index == index) IndexedValue(index, live ?: it.value) else it }

    fun chosen(clip: Clip): ClipMask? = shown(clip).firstOrNull { it.index == index }?.value
}

/** What the panel asks for: a mask changed as a finger moves (and once more as it lifts), or the list as it is to be. */
class MaskActions(
    val change: (ClipMask) -> Unit,
    val put: (masks: List<org.json.JSONObject>, chain: List<org.json.JSONObject>?, chosen: Int) -> Unit,
    val seek: (share: Double) -> Unit,
)

/** Half a frame, as a share of [clip]: how near the playhead a keyframe is the one it is on. */
private fun near(clip: Clip, fps: Double) = 0.5 / (fps * clip.duration.coerceAtLeast(1e-6))

/**
 * The clip's masks: any number of them, each a shape that keeps, takes
 * away or keeps only what the ones above it do, or that cuts nothing and
 * says where effects work. The chosen one is moved, sized and turned on
 * the preview ([MaskOverlay]) and can ride from keyframe to keyframe.
 */
@Composable
fun MaskPanel(clip: Clip, position: Double, desk: MaskDesk, editor: EditorViewModel, catalogue: CatalogueViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val packages by catalogue.ui.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { catalogue.load() }
    val names = remember(packages) { packages.packages.associate { it.id to it.name } }
    var gesture by remember { mutableStateOf<String?>(null) }
    MaskBody(
        clip, clip.shareAt(position), ui.view?.fps ?: 30.0, desk, names,
        MaskActions(
            change = { mask ->
                val name = gesture ?: desk.gesture().also { gesture = it }
                desk.live = mask
                editor.setMasks(clip, Masks.put(clip, desk.index, mask), gesture = name)
                if (!desk.moving) gesture = null
            },
            put = { masks, chain, chosen ->
                desk.live = null
                desk.index = chosen
                editor.setMasks(clip, masks, chain)
            },
            seek = { share ->
                editor.pause()
                editor.scrubTo((clip.start + share * clip.duration).coerceAtMost(clip.end - 1e-3))
            },
        ),
        onClose,
    )
}

@Composable
private fun Chips(content: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, content = content)

/** The panel itself, on plain state. */
@Composable
fun MaskBody(clip: Clip, at: Double, fps: Double, desk: MaskDesk, names: Map<String, String>, act: MaskActions, onClose: () -> Unit) {
    val drawn = Masks.drawn(clip)
    LaunchedEffect(clip.id, clip.masks) {
        if (!desk.moving) desk.live = null
        // Counted anew: another clip, or a step undone. One just added is not here yet.
        if (drawn.none { it.index == desk.index } && desk.index < clip.masks.size) desk.index = drawn.firstOrNull()?.index ?: -1
    }
    val mask = desk.chosen(clip)
    val near = near(clip, fps)
    val on = mask?.keyedAt(at, near) == true
    fun swap(next: ClipMask, chain: List<org.json.JSONObject>? = null) = act.put(Masks.put(clip, desk.index, next), chain, desk.index)
    fun add(next: ClipMask) = act.put(clip.masks + next.raw, null, clip.masks.size)

    ToolPanel(stringResource(R.string.mask_title), onClose = onClose, onConfirm = onClose, actions = {
        if (mask == null) return@ToolPanel
        val stops = mask.stops()
        if (stops.isNotEmpty()) {
            IconAction(ConcatIcons.ChevronLeft, stringResource(R.string.keyframesPane_previousKey), { stops.lastOrNull { it < at - near }?.let(act.seek) }, box = 34.dp)
        }
        IconAction(
            if (on) ConcatIcons.KeyframeFilled else ConcatIcons.Keyframe, stringResource(R.string.phoneEditor_keyframe),
            { swap(if (on) mask.unkeyAt(at, near) else mask.keyAt(at, near)) },
            tint = if (stops.isNotEmpty()) ConcatColors.accent else ConcatColors.fg, size = 19.dp, box = 36.dp,
        )
        if (stops.isNotEmpty()) {
            IconAction(ConcatIcons.ChevronRight, stringResource(R.string.keyframesPane_nextKey), { stops.firstOrNull { it > at + near }?.let(act.seek) }, box = 34.dp)
        }
    }) {
        if (mask == null) {
            PanelLabel(stringResource(R.string.phoneMask_none))
            ShapeRow(null) { add(ClipMask.of(it)) }
            return@ToolPanel
        }
        Chips {
            drawn.forEachIndexed { number, (index, _) ->
                ChoiceChip(stringResource(R.string.mask_numbered, number + 1), index == desk.index, {
                    desk.live = null
                    desk.index = index
                })
            }
            IconAction(ConcatIcons.Plus, stringResource(R.string.phoneMask_another), { add(ClipMask.of("circle")) }, box = 34.dp)
            IconAction(ConcatIcons.Copy, stringResource(R.string.studio_duplicate), { add(Masks.copy(mask)) }, size = 19.dp, box = 34.dp)
            IconAction(ConcatIcons.Trash, stringResource(R.string.common_delete), {
                val left = clip.masks.filterIndexed { i, _ -> i != desk.index }
                val chain = if (Masks.inside(clip, mask).isEmpty()) null else Masks.chain(clip, setOf(mask.id))
                val place = drawn.indexOfFirst { it.index == desk.index }
                val next = (drawn.getOrNull(place - 1)?.index ?: drawn.getOrNull(place + 1)?.index?.minus(1)) ?: -1
                act.put(left, chain, next)
            }, size = 19.dp, box = 34.dp)
        }
        ShapeRow(mask.shape) { shape -> swap(mask.with { getJSONObject("source").put("shape", shape) }) }
        GlassTabs(listOf(stringResource(R.string.phoneMask_picture), stringResource(R.string.phoneMask_effects)), if (mask.area) 1 else 0, { tab ->
            if ((tab == 1) == mask.area) return@GlassTabs
            if (tab == 1) {
                val inside = Masks.inside(clip, mask).ifEmpty { clip.videoEffects.indices.toSet() }
                swap(
                    mask.with { put("mode", "none").put("name", ClipMask.AREA) },
                    if (inside.isEmpty() || mask.id.isEmpty()) null else Masks.chain(clip, emptySet(), inside, mask.id),
                )
            } else {
                swap(mask.with { put("mode", "add").put("name", "") }, if (Masks.inside(clip, mask).isEmpty()) null else Masks.chain(clip, setOf(mask.id)))
            }
        }, Modifier.fillMaxWidth())
        if (mask.area) {
            PanelLabel(stringResource(if (clip.videoEffects.isEmpty()) R.string.phoneMask_noEffects else R.string.phoneMask_effectsNote))
            val inside = Masks.inside(clip, mask)
            Chips {
                clip.videoEffects.forEachIndexed { i, effect ->
                    ChoiceChip(names[effect.id] ?: effect.id.substringAfter('.').replace('-', ' '), i in inside, {
                        val chain = if (i in inside) Masks.chain(clip, setOf(mask.id), inside - i, mask.id) else Masks.chain(clip, emptySet(), setOf(i), mask.id)
                        swap(mask, chain)
                    })
                }
                ChoiceChip(stringResource(R.string.mask_invert), mask.invert, { swap(mask.with { put("invert", !mask.invert) }) })
            }
        } else {
            // The first of several has nothing above it to join.
            val first = drawn.firstOrNull { !it.value.area }?.index == desk.index
            Chips {
                if (!first) {
                    for ((mode, name) in listOf("add" to R.string.mask_add, "subtract" to R.string.mask_subtract, "intersect" to R.string.mask_intersect)) {
                        ChoiceChip(stringResource(name), mask.mode == mode, { swap(mask.with { put("mode", mode) }) })
                    }
                }
                ChoiceChip(stringResource(R.string.mask_invert), mask.invert, { swap(mask.with { put("invert", !mask.invert) }) })
            }
        }
        for (dial in DIALS) if (dial.fits(mask)) MaskDialRow(dial, mask, at, near, desk, act)
        PanelLabel(stringResource(R.string.phoneMask_note))
    }
}

@Composable
private fun ShapeRow(chosen: String?, onPick: (String) -> Unit) = Chips {
    for ((shape, icon, name) in SHAPES) {
        IconAction(icon, stringResource(name), { if (shape != chosen) onPick(shape) }, tint = if (shape == chosen) ConcatColors.accent else ConcatColors.fg, box = 42.dp)
    }
}

/** A number of the mask as a slider shows it: [per] of what is shown to one of the engine's. */
private class MaskDial(val what: MaskNumber, val label: Int, val low: Float, val high: Float, val per: Float = 100f, val unit: String = "%", val fits: (ClipMask) -> Boolean = { true })

private val DIALS = listOf(
    MaskDial(MaskNumber.Feather, R.string.clipInspector_feather, 0f, 100f),
    MaskDial(MaskNumber.Expand, R.string.mask_expand, -50f, 50f),
    MaskDial(MaskNumber.Opacity, R.string.common_opacity, 0f, 100f),
    MaskDial(MaskNumber.Round, R.string.mask_roundness, 0f, 100f) { it.shape == "rectangle" },
    MaskDial(MaskNumber.Width, R.string.common_width, 2f, 300f) { it.hasWidth },
    MaskDial(MaskNumber.Height, R.string.common_height, 2f, 300f) { it.hasWidth },
    MaskDial(MaskNumber.Height, R.string.mask_thickness, 2f, 300f) { it.hasHeight && !it.hasWidth },
    MaskDial(MaskNumber.Turn, R.string.common_rotation, -180f, 180f, 1f, "°"),
)

@Composable
private fun MaskDialRow(dial: MaskDial, mask: ClipMask, at: Double, near: Double, desk: MaskDesk, act: MaskActions) {
    val told = (mask.value(dial.what, at) * dial.per).toFloat()
    var value by remember(desk.index, dial) { mutableFloatStateOf(told) }
    var moving by remember(desk.index, dial) { mutableStateOf(false) }
    LaunchedEffect(told) { if (!moving) value = told }
    fun send() = act.change(mask.set(mapOf(dial.what to (value / dial.per).toDouble()), at, near))
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(dial.label), style = ConcatType.label, color = ConcatColors.fgMuted, modifier = Modifier.width(104.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Slider(
            value = value.coerceIn(dial.low, dial.high),
            onValueChange = {
                moving = true
                desk.moving = true
                val rest = (dial.what.rest * dial.per).toFloat()
                value = if (abs(it - rest) < (dial.high - dial.low) * 0.01f) rest else it
                send()
            },
            onValueChangeFinished = {
                moving = false
                desk.moving = false
                send()
            },
            valueRange = dial.low..dial.high,
            modifier = Modifier.weight(1f).height(34.dp),
        )
        Text(
            "${value.roundToInt()}${dial.unit}", style = ConcatType.timecode, maxLines = 1, modifier = Modifier.width(48.dp).padding(start = Spacing.xs),
            color = if (mask.keys(dial.what).isNotEmpty()) ConcatColors.accent else ConcatColors.fgMuted,
        )
    }
}

/** [mask] of [clip] on a [frame]-sized picture with the playhead at [position]. */
private fun frameOf(view: ProjectView, clip: Clip, mask: ClipMask, position: Double, frame: Size): MaskFrame {
    val place = Placement.of(clip, position)
    val box = boxOf(view, clip, place, frame, emptyMap())
    val short = min(box.width / abs(place.stretchX).coerceAtLeast(1e-6), box.height / abs(place.stretchY).coerceAtLeast(1e-6)).coerceAtLeast(1.0)
    return MaskFrame(mask, clip.shareAt(position), box.centre.x.toDouble(), box.centre.y.toDouble(), box.width.toDouble(), box.height.toDouble(), box.degrees.toDouble(), short)
}

/**
 * The masks drawn round on the preview while their panel is open: a finger
 * moves the chosen one, two size and turn it, and its handles pull it
 * wider, higher, round and softer. A tap on another chooses that one.
 */
@Composable
fun MaskOverlay(view: ProjectView, clip: Clip, position: Double, desk: MaskDesk, editor: EditorViewModel, modifier: Modifier = Modifier) = MaskHandles(
    view, clip, position, desk, onDown = editor::pause,
    onChange = { of, mask, gesture -> editor.setMasks(of, Masks.put(of, desk.index, mask), gesture = gesture) }, modifier,
)

/** The overlay itself, on plain state. */
@Composable
fun MaskHandles(view: ProjectView, clip: Clip, position: Double, desk: MaskDesk, onDown: () -> Unit, onChange: (Clip, ClipMask, String) -> Unit, modifier: Modifier = Modifier) {
    if (position < clip.start || position >= clip.end || desk.chosen(clip) == null) return
    val nowView by rememberUpdatedState(view)
    val nowClip by rememberUpdatedState(clip)
    val nowAt by rememberUpdatedState(position)
    val down by rememberUpdatedState(onDown)
    val change by rememberUpdatedState(onChange)
    Canvas(
        modifier.fillMaxSize().pointerInput(clip.id) {
            awaitEachGesture {
                val first = awaitFirstDown(requireUnconsumed = false)
                first.consume()
                down()
                val of = nowClip
                val at = of.shareAt(nowAt)
                val near = near(of, nowView.fps)
                val screen = Size(size.width.toFloat(), size.height.toFloat())
                fun framed(mask: ClipMask) = frameOf(nowView, of, mask, nowAt, screen)
                var base = desk.chosen(of) ?: return@awaitEachGesture
                var frame = framed(base)
                val x = first.position.x.toDouble()
                val y = first.position.y.toDouble()
                val grip = gripsOn(frame, screen, density).filterKeys { it != MaskGrip.Move }
                    .mapValues { (_, place) -> (place - first.position).getDistance() }.filterValues { it <= 24.dp.toPx() }.minByOrNull { it.value }?.key ?: MaskGrip.Move
                val gesture = desk.gesture()
                var held = base
                var pinching = false
                var going = false
                var gone = Offset.Zero
                var zoom = 1f
                var turn = 0f
                var travelled = 0f
                while (true) {
                    val event = awaitPointerEvent()
                    val fingers = event.changes.count { it.pressed }
                    if (fingers == 0) break
                    if (fingers > 1 && !pinching) {
                        pinching = true
                        base = held
                        frame = framed(base)
                        gone = Offset.Zero
                    }
                    val pan = event.calculatePan()
                    travelled += pan.getDistance() + abs(event.calculateZoom() - 1f) * 100f + abs(event.calculateRotation())
                    gone += pan
                    zoom *= event.calculateZoom()
                    turn += event.calculateRotation()
                    event.changes.forEach { it.consume() }
                    if (travelled <= viewConfiguration.touchSlop) continue
                    going = true
                    desk.moving = true
                    held = base.set(
                        if (pinching) frame.pinched(gone.x.toDouble(), gone.y.toDouble(), zoom.toDouble(), turn.toDouble())
                        else frame.dragged(grip, x, y, x + gone.x, y + gone.y),
                        at, near,
                    )
                    desk.live = held
                    change(of, held, gesture)
                }
                desk.moving = false
                if (!going && grip == MaskGrip.Move) {
                    val slack = 12.dp.toPx().toDouble()
                    // Of those under the finger the one after the chosen, so that taps go through a pile.
                    val under = desk.shown(of).filter { framed(it.value).holds(x, y, slack) }.map { it.index }
                    (under.firstOrNull { it > desk.index } ?: under.firstOrNull())?.let {
                        desk.live = null
                        desk.index = it
                    }
                }
            }
        },
    ) {
        val halo = Color.Black.copy(alpha = 0.45f)
        fun path(lines: List<List<Pair<Double, Double>>>, closed: Boolean) = Path().apply {
            for (line in lines) {
                line.forEachIndexed { i, (px, py) -> if (i == 0) moveTo(px.toFloat(), py.toFloat()) else lineTo(px.toFloat(), py.toFloat()) }
                if (closed) close()
            }
        }
        for ((index, mask) in desk.shown(clip)) {
            val frame = frameOf(view, clip, mask, position, size)
            val chosen = index == desk.index
            val edge = path(frame.edges(), mask.hasWidth)
            val thick = (if (chosen) 2.dp else 1.dp).toPx()
            drawPath(edge, halo, style = Stroke(thick + 2.5.dp.toPx(), join = StrokeJoin.Round))
            drawPath(edge, if (chosen) ConcatColors.accent else Color.White.copy(alpha = 0.6f), style = Stroke(thick, join = StrokeJoin.Round))
            if (!chosen) continue
            if (frame.band > 2.dp.toPx()) {
                val dashes = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 5.dp.toPx()))
                drawPath(path(frame.edges(frame.band), mask.hasWidth), Color.White.copy(alpha = 0.7f), style = Stroke(1.dp.toPx(), pathEffect = dashes))
            }
            for ((grip, place) in gripsOn(frame, size, density)) {
                val round = (if (grip == MaskGrip.Move) 3.dp else 7.dp).toPx()
                drawCircle(halo, round + 2.dp.toPx(), place)
                when (grip) {
                    MaskGrip.Move, MaskGrip.Width, MaskGrip.Height -> drawCircle(Color.White, round, place)
                    MaskGrip.Turn -> {
                        drawCircle(ConcatColors.accent, round, place)
                        drawArc(Color.White, -60f, 270f, false, place - Offset(round, round) * 0.55f, Size(round, round) * 1.1f, style = Stroke(1.5.dp.toPx()))
                    }
                    // Fades away from its middle, as the edge does.
                    MaskGrip.Feather -> for (ring in 3 downTo 1) drawCircle(Color.White.copy(alpha = 0.35f), round * ring / 3, place)
                }
            }
        }
    }
}

/** The handles of [frame] on a [screen]: one that would be off it waits at its side, where a finger still gets it. */
private fun gripsOn(frame: MaskFrame, screen: Size, density: Float): Map<MaskGrip, Offset> {
    val side = min(10 * density, min(screen.width, screen.height) / 2)
    return frame.grips(STEM * density.toDouble()).mapValues { (grip, place) ->
        val (x, y) = place.first.toFloat() to place.second.toFloat()
        if (grip == MaskGrip.Move) Offset(x, y) else Offset(x.coerceIn(side, screen.width - side), y.coerceIn(side, screen.height - side))
    }
}

/** How far off the edge the turn and the softness are held, in dp: clear of the size's handle for a finger. */
private const val STEM = 30
