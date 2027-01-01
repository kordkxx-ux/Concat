// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.AppliedEffect
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Placement
import app.concat.editor.api.ProjectView
import app.concat.editor.api.objects
import app.concat.editor.api.shareAt
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.OutlinedTextField
import app.concat.editor.ui.glass.Slider
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import org.json.JSONObject

/** The engine's presets by the names it takes; what they are called is the same in every language. */
val HEAD_PRESETS = listOf(
    "side_to_side" to "Side to Side", "aggressive_mixtape" to "Aggressive Mixtape", "bass_impact" to "Bass Impact", "hard_head_bump" to "Hard Head Bump",
    "soft_head_bob" to "Soft Head Bob", "smooth_bounce" to "Smooth Bounce", "anime_head_bump" to "Anime Head Bump",
)

private class HeadDial(val knob: String, val label: Int, val low: Float, val high: Float, val rest: Double, val unit: String)

private val HEAD_DIALS = listOf(
    HeadDial("amount", R.string.phoneHead_strength, 0f, 150f, 100.0, "%"),
    HeadDial("tilt", R.string.phoneHead_tilt, 0f, 30f, 9.0, "°"),
    HeadDial("down", R.string.phoneHead_dip, 0f, 40f, 11.0, "%"),
    HeadDial("sway", R.string.phoneHead_sway, 0f, 40f, 4.0, "%"),
    HeadDial("ease", R.string.phoneHead_smooth, 0f, 100f, 50.0, "%"),
    HeadDial("offset", R.string.phoneHead_offset, -300f, 300f, 0.0, " ms"),
    HeadDial("soft", R.string.phoneHead_neck, 0f, 100f, 50.0, "%"),
    HeadDial("blur", R.string.phoneLibrary_blur, 0f, 100f, 35.0, "%"),
)

/** A knob at a share of the clip, along its keys when it rides. */
private fun AppliedEffect.at(knob: String, share: Double, rest: Double): Double {
    val held = raw.optJSONObject("keys")?.optJSONArray(knob)?.objects().orEmpty()
    if (held.isEmpty()) return params[knob] ?: rest
    val next = held.indexOfFirst { it.optDouble("at") >= share }
    if (next < 0) return held.last().optDouble("value", rest)
    if (next == 0) return held.first().optDouble("value", rest)
    val (a, b) = held[next - 1] to held[next]
    val part = (share - a.optDouble("at")) / (b.optDouble("at") - a.optDouble("at")).coerceAtLeast(1e-9)
    return a.optDouble("value", rest) + (b.optDouble("value", rest) - a.optDouble("value", rest)) * part
}

/**
 * A head that nods to the song while the body stays: a preset, how hard,
 * and where the head is when the app found it wrong. The ring on the
 * preview is [HeadOverlay]'s, up while this is open.
 */
@Composable
fun HeadBumpPanel(bridge: BridgeViewModel, editor: EditorViewModel, ask: JSONObject, onAsk: (JSONObject) -> Unit, onRing: (Boolean) -> Unit, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    val clip = ui.view?.clip(ui.selected)?.takeIf { it.isPicture() }
    val bump = clip?.videoEffects?.firstOrNull { it.id == HEAD_BUMP }
    var everywhere by rememberSaveable { mutableStateOf(false) }
    val clips = if (everywhere) ui.view?.clips.orEmpty().filter { it.isPicture() && !it.cutout } else listOfNotNull(clip)
    DisposableEffect(Unit) {
        onRing(true)
        onDispose { onRing(false) }
    }
    // Opened with nothing chosen: the picture under the playhead.
    LaunchedEffect(ui.view != null) {
        val pictures = ui.view?.clips.orEmpty().filter { it.isPicture() }
        if (clip == null) (pictures.firstOrNull { editor.position >= it.start && editor.position < it.end } ?: pictures.firstOrNull())?.let { editor.select(it.id) }
    }
    fun with(change: JSONObject.() -> Unit) = JSONObject(ask.toString()).apply(change)
    fun apply(next: JSONObject) {
        onAsk(next)
        if (clips.isNotEmpty()) bridge.headBump(editor, clips, next)
    }
    ToolPanel("Head Bump", onClose = onClose, onConfirm = onClose, actions = {
        ChoiceChip(stringResource(R.string.phoneHits_allClips), everywhere, { everywhere = !everywhere })
    }) {
        val stage = now.stage
        if (stage != null) {
            PanelLabel(stringResource(stage))
            LinearProgressIndicator(progress = { now.fraction }, modifier = Modifier.fillMaxWidth())
            GhostButton(stringResource(R.string.common_cancel), bridge::stop, height = 34.dp)
            return@ToolPanel
        }
        if (clips.isEmpty()) PanelLabel(stringResource(R.string.phoneCatalogue_selectToApply))
        now.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        now.said?.let { PanelLabel(it) }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((id, name) in HEAD_PRESETS) ChoiceChip(name, bump != null && ask.optString("preset") == id, { apply(with { put("preset", id) }) })
        }
        if (bump == null && clip != null) {
            PanelLabel(stringResource(R.string.phoneHead_note))
            GhostButton(
                stringResource(R.string.phoneHead_byHand),
                { bridge.placeHead(editor, clip, placeOf(0.5, 0.35, 0.35, 0.5, 0.56), ask) },
                enabled = !ui.busy, modifier = Modifier.fillMaxWidth(), height = 36.dp,
            )
            return@ToolPanel
        }
        if (bump == null || clip == null) return@ToolPanel
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((beats, name) in listOf(0.5 to "½", 1.0 to "1", 2.0 to "2", 4.0 to "4")) {
                ChoiceChip(stringResource(R.string.phoneHead_everyBeats, name), abs((bump.params["every"] ?: 1.0) - beats) < 0.01, { bridge.turnHead(editor, clip, "every", beats) })
            }
            ChoiceChip(stringResource(R.string.phoneHead_everyone), ask.optBoolean("everyone"), { apply(with { put("everyone", !ask.optBoolean("everyone")) }) })
        }
        for (dial in HEAD_DIALS) {
            HeadRow("${clip.id} ${dial.knob}", stringResource(dial.label), abs(bump.params[dial.knob] ?: dial.rest).takeIf { dial.low >= 0 } ?: (bump.params[dial.knob] ?: dial.rest), dial.low, dial.high, dial.unit) {
                bridge.turnHead(editor, clip, dial.knob, it)
            }
        }
        HeadRow("${clip.id} bass", stringResource(R.string.phoneHead_bass), ask.optDouble("bass", 0.0).takeIf { !it.isNaN() } ?: 0.0, 0f, 100f, "%") { apply(with { put("bass", it) }) }
        PanelLabel(stringResource(R.string.phoneHead_ring))
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            GhostButton(stringResource(R.string.phoneHead_again), { bridge.findAgain(editor, clip, ask) }, enabled = !ui.busy, modifier = Modifier.weight(1f), height = 36.dp)
            GhostButton(stringResource(R.string.phoneHead_off), { bridge.removeHead(editor, clips) }, enabled = !ui.busy, modifier = Modifier.weight(1f), height = 36.dp)
        }
    }
}

@Composable
internal fun HeadRow(key: String, label: String, told: Double, low: Float, high: Float, unit: String, onDone: (Double) -> Unit) {
    var value by remember(key) { mutableFloatStateOf(told.toFloat()) }
    var moving by remember(key) { mutableStateOf(false) }
    LaunchedEffect(told) { if (!moving) value = told.toFloat() }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(label, style = ConcatType.label, color = ConcatColors.fgMuted, modifier = Modifier.width(104.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Slider(
            value = value.coerceIn(low, high),
            onValueChange = {
                moving = true
                value = it
            },
            onValueChangeFinished = {
                moving = false
                onDone(value.roundToInt().toDouble())
            },
            valueRange = low..high,
            modifier = Modifier.weight(1f).height(34.dp),
        )
        Text("${value.roundToInt()}$unit", style = ConcatType.timecode, color = ConcatColors.accent, modifier = Modifier.width(60.dp).padding(start = Spacing.xs), maxLines = 1)
    }
}

/** A head's place as the engine takes it: shares of the picture. */
private fun placeOf(x: Double, y: Double, size: Double, neckX: Double, neckY: Double): JSONObject =
    JSONObject().put("x", x.coerceIn(0.0, 1.0)).put("y", y.coerceIn(0.0, 1.0)).put("size", size.coerceIn(0.04, 1.0)).put("neckX", neckX.coerceIn(0.0, 1.0)).put("neckY", neckY.coerceIn(0.0, 1.3))

/**
 * The ring on the head and the point on the neck, over the preview: a
 * finger moves the ring with its neck, or the neck alone; two make the ring
 * larger or smaller. Written once, as the fingers lift.
 */
@Composable
fun HeadOverlay(view: ProjectView, clip: Clip, position: Double, onPlace: (JSONObject) -> Unit, modifier: Modifier = Modifier) {
    val bump = clip.videoEffects.firstOrNull { it.id == HEAD_BUMP } ?: return
    val share = clip.shareAt(position)
    val told = DoubleArray(5).also {
        it[0] = bump.at("head_x", share, 50.0) / 100
        it[1] = bump.at("head_y", share, 30.0) / 100
        it[2] = bump.at("size", share, 34.0) / 100
        it[3] = bump.at("neck_x", share, 50.0) / 100
        it[4] = bump.at("neck_y", share, 50.0) / 100
    }
    var live by remember(clip.id) { mutableStateOf<DoubleArray?>(null) }
    val key = told.joinToString { "%.4f".format(it) }
    LaunchedEffect(key) { live = null }
    val at by rememberUpdatedState(live ?: told)
    val currentView by rememberUpdatedState(view)
    val currentClip by rememberUpdatedState(clip)
    val currentPosition by rememberUpdatedState(position)
    val place by rememberUpdatedState(onPlace)

    fun toScreen(box: Box, x: Double, y: Double): Offset {
        val r = box.degrees * PI.toFloat() / 180f
        val dx = ((x - 0.5) * box.width).toFloat()
        val dy = ((y - 0.5) * box.height).toFloat()
        return box.centre + Offset(dx * cos(r) - dy * sin(r), dx * sin(r) + dy * cos(r))
    }

    Canvas(
        modifier.fillMaxSize().pointerInput(Unit) {
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false)
                val frame = Size(size.width.toFloat(), size.height.toFloat())
                val box = boxOf(currentView, currentClip, Placement.of(currentClip, currentPosition), frame, emptyMap())
                if (box.width < 1f || box.height < 1f) return@awaitEachGesture
                val now = at.copyOf()
                // The neck's point is small: it wins when the finger is on it.
                val neckOnly = (toScreen(box, now[3], now[4]) - down.position).getDistance() < 28.dp.toPx()
                down.consume()
                var moved = 0f
                while (true) {
                    val event = awaitPointerEvent()
                    if (event.changes.none { it.pressed }) break
                    val pan = event.calculatePan()
                    val turned = box.unrotate(box.centre + pan)
                    val dx = turned.x / box.width
                    val dy = turned.y / box.height
                    if (!neckOnly || event.changes.count { it.pressed } > 1) {
                        now[0] = (now[0] + dx).coerceIn(0.0, 1.0)
                        now[1] = (now[1] + dy).coerceIn(0.0, 1.0)
                        val grown = (now[2] * event.calculateZoom()).coerceIn(0.04, 1.0)
                        // The neck stays as far under the chin as it was.
                        now[4] = now[1] + (now[4] + dy - now[1]) * (grown / now[2])
                        now[3] += dx
                        now[2] = grown
                    } else {
                        now[3] += dx
                        now[4] += dy
                    }
                    now[3] = now[3].coerceIn(0.0, 1.0)
                    now[4] = now[4].coerceIn(0.0, 1.3)
                    moved += pan.getDistance() + abs(event.calculateZoom() - 1f) * 100f
                    live = now.copyOf()
                    event.changes.forEach { it.consume() }
                }
                if (moved > viewConfiguration.touchSlop) place(placeOf(now[0], now[1], now[2], now[3], now[4])) else live = null
            }
        },
    ) {
        val box = boxOf(view, clip, Placement.of(clip, position), size, emptyMap())
        val head = toScreen(box, at[0], at[1])
        val neck = toScreen(box, at[3], at[4])
        val tall = (at[2] * box.height).toFloat()
        val wide = tall * 0.82f
        for ((colour, thick) in listOf(Color.Black.copy(alpha = 0.45f) to 5.dp.toPx(), ConcatColors.accent to 2.5.dp.toPx())) {
            rotate(box.degrees, head) { drawOval(colour, head - Offset(wide / 2, tall / 2), Size(wide, tall), style = Stroke(thick)) }
            drawLine(colour, head + (neck - head) * 0.75f, neck, thick)
            drawCircle(colour, if (thick > 4.dp.toPx()) 8.dp.toPx() else 6.dp.toPx(), neck)
        }
    }
}

/** Motion blur that follows what moved in the picture, on one clip or on all of them. */
@Composable
fun MotionBlurPanel(bridge: BridgeViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    var everywhere by rememberSaveable { mutableStateOf(true) }
    val clip = ui.view?.clip(ui.selected)?.takeIf { it.isPicture() }
    val clips = if (everywhere) ui.view?.clips.orEmpty().filter { it.isPicture() } else listOfNotNull(clip)
    val held = (clip ?: clips.firstOrNull { one -> one.videoEffects.any { it.id == LIVE_BLUR } })?.videoEffects?.firstOrNull { it.id == LIVE_BLUR }?.let { it.params["amount"] ?: 60.0 } ?: 0.0
    ToolPanel("Live Motion Blur", onClose = onClose, onConfirm = onClose, actions = {
        ChoiceChip(stringResource(R.string.phoneHits_allClips), everywhere, { everywhere = !everywhere })
    }) {
        if (clips.isEmpty()) PanelLabel(stringResource(R.string.phoneCatalogue_selectToApply))
        now.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((amount, name) in listOf(0.0 to R.string.phoneBlur_off, 35.0 to R.string.phoneHits_light, 60.0 to R.string.phoneHits_medium, 110.0 to R.string.phoneHits_hard)) {
                ChoiceChip(stringResource(name), abs(held - amount) < 0.5, { bridge.motionBlur(editor, clips, amount) })
            }
        }
        HeadRow("motion blur", stringResource(R.string.phoneHead_strength), held, 0f, 200f, "%") { bridge.motionBlur(editor, clips, it) }
        PanelLabel(stringResource(R.string.phoneBlur_note))
    }
}

/** The first of the team's styles as one page: the words, how long, how hard, and one button. */
@Composable
fun MixtapePanel(bridge: BridgeViewModel, editor: EditorViewModel, onAddSong: () -> Unit, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    var question by rememberSaveable { mutableStateOf("") }
    var answer by rememberSaveable { mutableStateOf("") }
    var tag by rememberSaveable { mutableStateOf("") }
    var power by rememberSaveable { mutableFloatStateOf(60f) }
    var length by rememberSaveable { mutableIntStateOf(0) }
    var preset by rememberSaveable { mutableStateOf("side_to_side") }
    var flash by rememberSaveable { mutableIntStateOf(4) }
    var cutouts by rememberSaveable { mutableStateOf(true) }
    var smear by rememberSaveable { mutableStateOf(true) }
    var dark by rememberSaveable { mutableStateOf(false) }
    var wave by rememberSaveable { mutableStateOf(false) }
    var pace by rememberSaveable { mutableStateOf("song") }
    var mirror by rememberSaveable { mutableStateOf(false) }
    var seed by rememberSaveable { mutableIntStateOf(0) }
    val clips = ui.view?.clips.orEmpty()
    val song = clips.any { it.kind == ClipKind.Audio }
    val pictures = clips.any { it.isPicture() }
    fun ask() = JSONObject().put("intensity", power.toDouble()).put("flash_every", flash).put("shuffle", seed).put("cutouts", cutouts).put("dark_look", dark).put("second_wave", wave).put("mirror", mirror).put("pace", pace).put("motion_blur", if (smear) 55 else 0).apply {
        if (question.isNotBlank()) put("question", question.trim())
        if (answer.isNotBlank()) put("answer", answer.trim())
        if (tag.isNotBlank()) put("tag", tag.trim())
        if (length > 0) put("length", length)
        if (preset.isEmpty()) put("no_head_bump", true) else put("head_bump", preset)
    }
    ToolPanel("Mixtape", onClose = onClose, actions = {
        AccentButton(
            stringResource(R.string.phoneMixtape_go), { bridge.mixtape(editor, ask()) },
            modifier = Modifier.padding(end = Spacing.sm), enabled = now.stage == null && !ui.busy && song && pictures, icon = ConcatIcons.Wand, height = 34.dp,
        )
    }) {
        val stage = now.stage
        if (stage != null) {
            PanelLabel(stringResource(stage))
            LinearProgressIndicator(progress = { now.fraction }, modifier = Modifier.fillMaxWidth())
            GhostButton(stringResource(R.string.common_cancel), bridge::stop, height = 34.dp)
            return@ToolPanel
        }
        now.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        now.said?.let {
            PanelLabel(it)
            GhostButton(
                stringResource(R.string.phoneMixtape_other),
                {
                    seed += 1
                    bridge.mixtape(editor, ask())
                },
                enabled = !ui.busy, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Reset, height = 36.dp,
            )
        }
        PanelLabel(stringResource(R.string.phoneMixtape_note))
        if (!song) GhostButton(stringResource(R.string.phoneBeats_needSong), onAddSong, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Music, height = 36.dp)
        Words(question, R.string.phoneMixtape_question, 80) { question = it }
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            Words(answer, R.string.phoneMixtape_answer, 8, Modifier.weight(1f)) { answer = it }
            Words(tag, R.string.phoneMixtape_tag, 24, Modifier.weight(1f)) { tag = it }
        }
        HeadRow("mixtape", stringResource(R.string.phoneHead_strength), power.toDouble(), 0f, 100f, "%") { power = it.toFloat() }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for (seconds in listOf(0, 10, 15, 20, 30)) ChoiceChip(if (seconds == 0) stringResource(R.string.phoneMixtape_auto) else stringResource(R.string.phoneMixtape_seconds, seconds.toString()), length == seconds, { length = seconds })
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((id, name) in listOf("song" to R.string.phoneMixtape_paceSong, "beat" to R.string.phoneMixtape_paceBeat, "two_beats" to R.string.phoneMixtape_paceTwo)) ChoiceChip(stringResource(name), pace == id, { pace = id })
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((beats, name) in listOf(2 to "2", 4 to "4", 8 to "8")) ChoiceChip(stringResource(R.string.phoneMixtape_flash, name), flash == beats, { flash = beats })
            ChoiceChip(stringResource(R.string.phoneMixtape_cutouts), cutouts, { cutouts = !cutouts })
            ChoiceChip(stringResource(R.string.phoneMixtape_dark), dark, { dark = !dark })
            ChoiceChip("Motion Blur", smear, { smear = !smear })
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            ChoiceChip(stringResource(R.string.phoneMixtape_wave), wave, { wave = !wave })
            ChoiceChip(stringResource(R.string.phoneMixtape_mirror), mirror, { mirror = !mirror })
        }
        PanelLabel("Head Bump")
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            ChoiceChip(stringResource(R.string.phoneMixtape_without), preset.isEmpty(), { preset = "" })
            for ((id, name) in HEAD_PRESETS) ChoiceChip(name, preset == id, { preset = id })
        }
    }
}

@Composable
internal fun Words(value: String, label: Int, most: Int, modifier: Modifier = Modifier, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = value, onValueChange = { onChange(it.take(most)) },
        placeholder = { Text(stringResource(label), style = ConcatType.body, color = ConcatColors.fgDim, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        textStyle = ConcatType.body.copy(color = ConcatColors.fg), singleLine = true, modifier = modifier.fillMaxWidth(),
    )
}
