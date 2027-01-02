// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.annotation.StringRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.api.AppliedEffect
import app.concat.editor.api.BANDS
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.EQUALIZER
import app.concat.editor.api.EqShapes
import app.concat.editor.api.Loudness
import app.concat.editor.api.SoundStyles
import app.concat.editor.api.Sounding
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.Switch
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import java.util.Locale
import kotlin.math.abs
import kotlin.math.log10
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONObject

// -- the meter --

/** How loud the edit plays, left and right, from -48 dB to full scale; the light at the end stays on once the sound broke up, until a tap. */
@Composable
internal fun LevelMeter(editor: EditorViewModel, playing: Boolean) {
    var left by remember { mutableFloatStateOf(0f) }
    var right by remember { mutableFloatStateOf(0f) }
    var over by remember { mutableStateOf(false) }
    LaunchedEffect(playing) {
        // What was played before this page opened is not what is playing.
        withContext(Dispatchers.IO) { editor.levels() }
        while (playing) {
            delay(33)
            val now = withContext(Dispatchers.IO) { editor.levels() }
            if (now.size < 2) break
            if (now[0] >= 0.999f || now[1] >= 0.999f) over = true
            left = maxOf(shown(now[0]), left - FALL)
            right = maxOf(shown(now[1]), right - FALL)
        }
        while (left > 0 || right > 0) {
            delay(33)
            left = (left - FALL).coerceAtLeast(0f)
            right = (right - FALL).coerceAtLeast(0f)
        }
    }
    MeterBars(left, right, over) { over = false }
}

private const val FALL = 0.035f
private const val FLOOR = 48f

/** A sample as a share of the meter's length. */
private fun shown(level: Float): Float = if (level <= 0f) 0f else (1 + 20 * log10(level) / FLOOR).coerceIn(0f, 1f)

@Composable
internal fun MeterBars(left: Float, right: Float, over: Boolean, onClear: () -> Unit) {
    val name = stringResource(if (over) R.string.phoneSound_clipping else R.string.phoneSound_meter)
    Row(
        Modifier.fillMaxWidth().clickable(remember { MutableInteractionSource() }, indication = null, onClick = onClear).semantics { contentDescription = name },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Spacing.sm),
    ) {
        Canvas(Modifier.weight(1f).height(18.dp)) {
            val high = 7.dp.toPx()
            val round = CornerRadius(high / 2, high / 2)
            val ink = Brush.horizontalGradient(0f to ConcatColors.meterLow, 0.62f to ConcatColors.meterLow, 0.8f to ConcatColors.meterMid, 1f to ConcatColors.meterHigh, endX = size.width)
            for ((row, level) in listOf(left, right).withIndex()) {
                val top = row * (size.height - high)
                drawRoundRect(ConcatColors.well, Offset(0f, top), Size(size.width, high), round)
                if (level > 0) drawRoundRect(ink, Offset(0f, top), Size(size.width * level, high), round)
            }
        }
        Box(Modifier.size(12.dp).clip(CircleShape).background(if (over) ConcatColors.meterHigh else ConcatColors.well).border(1.dp, ConcatColors.line, CircleShape))
    }
}

// -- ready sounds --

private class StyleCard(@StringRes val name: Int, @StringRes val note: Int)

private val STYLE_CARDS = mapOf(
    "voice" to StyleCard(R.string.phoneSound_styleVoice, R.string.phoneSound_styleVoiceNote),
    "podcast" to StyleCard(R.string.phoneSound_stylePodcast, R.string.phoneSound_stylePodcastNote),
    "phonk" to StyleCard(R.string.phoneSound_stylePhonk, R.string.phoneSound_stylePhonkNote),
    "slowed" to StyleCard(R.string.phoneSound_styleSlowed, R.string.phoneSound_styleSlowedNote),
    "sped" to StyleCard(R.string.phoneSound_styleSped, R.string.phoneSound_styleSpedNote),
    "eightD" to StyleCard(R.string.phoneSound_styleEightD, R.string.phoneSound_styleEightDNote),
    "nextRoom" to StyleCard(R.string.phoneSound_styleNextRoom, R.string.phoneSound_styleNextRoomNote),
    "loud" to StyleCard(R.string.phoneSound_styleLoud, R.string.phoneSound_styleLoudNote),
)

/** One tap each: a clean voice, phonk bass, slowed with reverb, sound that goes round the head. */
@Composable
internal fun StylesPage(editor: EditorViewModel, ui: EditorUi, clip: Clip) {
    var everywhere by rememberSaveable { mutableStateOf(false) }
    val worn = SoundStyles.worn(clip)
    if (ui.view?.let { Sounding.row(it, clip).size > 1 } == true) ChoiceChip(stringResource(R.string.phoneHits_allClips), everywhere, { everywhere = !everywhere })
    StyleCards(worn?.id, !ui.busy) { id -> editor.wearSound(SoundStyles.ALL.firstOrNull { it.id == id }.takeIf { it !== worn }, everywhere) }
    PanelLabel(stringResource(if (clip.kind == ClipKind.Video) R.string.phoneSound_stylesVideoNote else R.string.phoneSound_stylesNote))
}

@Composable
internal fun StyleCards(worn: String?, enabled: Boolean, onPick: (String) -> Unit) {
    for (pair in SoundStyles.ALL.chunked(2)) {
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            for (style in pair) {
                val card = STYLE_CARDS.getValue(style.id)
                val on = style.id == worn
                val shape = RoundedCornerShape(Radii.md)
                Column(
                    Modifier.weight(1f).fillMaxHeight().clip(shape).background(if (on) ConcatColors.accentSoft else ConcatColors.panel).border(1.dp, if (on) ConcatColors.accent else ConcatColors.line, shape)
                        .clickable(enabled = enabled, role = Role.RadioButton) { onPick(style.id) }.semantics { selected = on }.padding(horizontal = 12.dp, vertical = 10.dp),
                ) {
                    Text(stringResource(card.name), style = ConcatType.label, color = if (on) ConcatColors.accentHover else ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(stringResource(card.note), style = ConcatType.caption, color = ConcatColors.fgDim, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

// -- the equalizer --

private fun JSONObject?.orFresh(id: String): JSONObject = JSONObject((this ?: AppliedEffect.fresh(id)).toString()).put("enabled", true)
private fun hertz(value: Float) = if (value >= 1000) String.format(Locale.ROOT, "%.1f kHz", value / 1000) else "%.0f Hz".format(value)

/** The clip's equalizer: a line to pull at seven places, and its ends cut off. Heard when the finger lifts. */
@Composable
internal fun EqualizerPage(editor: EditorViewModel, ui: EditorUi, clip: Clip) {
    val link = clip.filters.firstOrNull { it.id == EQUALIZER }
    val told = link?.params.orEmpty()
    val name = stringResource(R.string.phoneSound_equalizer)
    var held by remember(clip.id, told) { mutableStateOf(told) }
    fun send(next: Map<String, Double>) {
        held = next
        val idle = next.all { (key, value) -> if (key == "high_cut") value >= 20_000 else value == 0.0 }
        editor.setSound(clip, EQUALIZER, name, if (idle) null else link?.raw.orFresh(EQUALIZER).put("params", JSONObject().apply { next.forEach { (key, value) -> put(key, value) } }))
    }
    EqualizerBody(held, onHold = { held = it }, onSend = { send(held) }, onPut = ::send)
}

@Composable
internal fun EqualizerBody(held: Map<String, Double>, onHold: (Map<String, Double>) -> Unit, onSend: () -> Unit, onPut: (Map<String, Double>) -> Unit) {
    val gains = BANDS.map { (key, _) -> (held[key] ?: 0.0).toFloat() }
    EqualizerPad(gains, onMove = { band, gain -> onHold(held + (BANDS[band].first to gain.toDouble())) }, onDone = onSend)
    SideRow {
        val names = listOf(R.string.phoneSound_eqBass, R.string.phoneSound_eqTreble, R.string.phoneSound_eqSmile, R.string.phoneSound_eqSpeech, R.string.phoneSound_eqWarm)
        ChoiceChip(stringResource(R.string.phoneSound_eqFlat), gains.all { it == 0f }, { onPut(held - BANDS.map { it.first }.toSet()) })
        EqShapes.ALL.forEachIndexed { i, shape ->
            ChoiceChip(stringResource(names[i]), gains == shape.gains.map { it.toFloat() }, { onPut(held + EqShapes.knobs(shape)) })
        }
    }
    val low = (held["low_cut"] ?: 0.0).toFloat()
    val high = (held["high_cut"] ?: 20_000.0).toFloat()
    val off = stringResource(R.string.phoneSound_off)
    ValueSlider(stringResource(R.string.phoneSound_lowCut), low, 0f..500f, { if (it < 10) off else hertz(it) }, onChange = { onHold(held + ("low_cut" to if (it < 10) 0.0 else Math.round(it / 5) * 5.0)) }, onDone = onSend)
    // By ear: half of the slider is the last octave otherwise.
    val share = (log10(high / 1000f) / log10(20f)).coerceIn(0f, 1f)
    ValueSlider(stringResource(R.string.phoneSound_highCut), share, 0f..1f, { if (high >= 20_000) off else hertz(high) }, onChange = {
        onHold(held + ("high_cut" to if (it > 0.985f) 20_000.0 else Math.round(1000 * Math.pow(20.0, it.toDouble()) / 100) * 100.0))
    }, onDone = onSend)
}

private const val SPAN = 15f

/** Seven bands side by side, each pulled up or down by a finger anywhere in its column. */
@Composable
private fun EqualizerPad(gains: List<Float>, onMove: (Int, Float) -> Unit, onDone: () -> Unit) {
    val now by rememberUpdatedState(gains)
    val move by rememberUpdatedState(onMove)
    val done by rememberUpdatedState(onDone)
    var pulled by remember { mutableStateOf<Int?>(null) }
    val shape = RoundedCornerShape(Radii.md)
    val name = stringResource(R.string.phoneSound_equalizer)
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Canvas(
            Modifier.fillMaxWidth().height(150.dp).clip(shape).background(ConcatColors.well).border(1.dp, ConcatColors.line, shape).semantics { contentDescription = name }
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        down.consume()
                        val band = (down.position.x / size.width * BANDS.size).toInt().coerceIn(BANDS.indices)
                        val from = now[band]
                        var last = from
                        pulled = band
                        try {
                            while (true) {
                                val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                change.consume()
                                val gain = (from - (change.position.y - down.position.y) / size.height * 2.2f * SPAN).coerceIn(-SPAN, SPAN)
                                // By half decibels, and the middle holds on a little.
                                val next = if (abs(gain) < 0.75f) 0f else Math.round(gain * 2) / 2f
                                if (next != last) {
                                    last = next
                                    move(band, next)
                                }
                            }
                        } finally {
                            pulled = null
                            if (last != from) done()
                        }
                    }
                },
        ) {
            fun y(gain: Float) = size.height / 2 - gain / SPAN * (size.height / 2 - 14.dp.toPx())
            fun x(band: Int) = size.width * (band + 0.5f) / BANDS.size
            for (gain in listOf(-10f, 0f, 10f)) drawLine(if (gain == 0f) ConcatColors.lineStrong else ConcatColors.line, Offset(0f, y(gain)), Offset(size.width, y(gain)), 1f)
            val line = Path().apply {
                moveTo(0f, y(gains.first()))
                lineTo(x(0), y(gains.first()))
                for (band in 1 until gains.size) {
                    val middle = (x(band - 1) + x(band)) / 2
                    cubicTo(middle, y(gains[band - 1]), middle, y(gains[band]), x(band), y(gains[band]))
                }
                lineTo(size.width, y(gains.last()))
            }
            val under = Path().apply {
                addPath(line)
                lineTo(size.width, y(0f))
                lineTo(0f, y(0f))
                close()
            }
            drawPath(under, ConcatColors.accentSoft)
            drawPath(line, ConcatColors.accentHover, style = Stroke(3.dp.toPx(), cap = StrokeCap.Round))
            gains.forEachIndexed { band, gain ->
                drawLine(ConcatColors.line, Offset(x(band), 0f), Offset(x(band), size.height), 1f)
                if (band == pulled) drawCircle(ConcatColors.accentSoft, 20.dp.toPx(), Offset(x(band), y(gain)))
                drawCircle(ConcatColors.fgHot, 7.dp.toPx(), Offset(x(band), y(gain)))
            }
        }
        Row(Modifier.fillMaxWidth()) {
            BANDS.forEachIndexed { band, (_, at) ->
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                    val gain = gains[band]
                    Text(if (gain == 0f) "0" else String.format(Locale.ROOT, if (gain % 1f == 0f) "%+.0f" else "%+.1f", gain), style = ConcatType.timecode, color = if (gain == 0f) ConcatColors.fgDim else ConcatColors.accent, textAlign = TextAlign.Center)
                    Text(if (at >= 1000) "${at / 1000f}k".replace(".0k", "k") else "$at", style = ConcatType.caption, color = ConcatColors.fgDim, textAlign = TextAlign.Center)
                }
            }
        }
    }
}

// -- what is done to the sound --

private class Turn(val key: String, @StringRes val label: Int, val low: Float, val high: Float, val rest: Float, val describe: (Float) -> String)
private class Process(val id: String, @StringRes val name: Int, @StringRes val note: Int, vararg val turns: Turn)

private val share: (Float) -> String = { "%.0f%%".format(it) }
private val decibels: (Float) -> String = { "%.0f dB".format(it) }
private val moments: (Float) -> String = { "%.0f ms".format(it) }

private val PROCESSES = listOf(
    Process("concat.denoise", R.string.phoneSound_denoise, R.string.phoneSound_denoiseNote, Turn("strength", R.string.phoneHits_strength, 0f, 100f, 50f, share)),
    Process(
        "overflow.gate", R.string.phoneSound_gate, R.string.phoneSound_gateNote,
        Turn("threshold", R.string.phoneSound_threshold, -70f, -10f, -40f, decibels), Turn("depth", R.string.phoneSound_depth, 6f, 60f, 30f, decibels),
    ),
    Process("overflow.de-esser", R.string.phoneSound_deesser, R.string.phoneSound_deesserNote, Turn("amount", R.string.phoneHits_strength, 0f, 100f, 50f, share)),
    Process(
        "overflow.compressor", R.string.phoneSound_compressor, R.string.phoneSound_compressorNote,
        Turn("threshold", R.string.phoneSound_threshold, -50f, 0f, -20f, decibels), Turn("ratio", R.string.phoneSound_ratio, 1f, 20f, 4f) { String.format(Locale.ROOT, "%.1f : 1", it) },
        Turn("attack", R.string.phoneSound_attack, 1f, 200f, 10f, moments), Turn("release", R.string.phoneSound_release, 20f, 1000f, 150f, moments),
        Turn("makeup", R.string.phoneSound_makeup, 0f, 24f, 7f, decibels),
    ),
    Process(
        "overflow.bass-drive", R.string.phoneSound_bassDrive, R.string.phoneSound_bassDriveNote,
        Turn("bass", R.string.phoneSound_eqBass, 0f, 20f, 10f, decibels), Turn("drive", R.string.phoneSound_drive, 0f, 100f, 45f, share),
    ),
    Process(
        "overflow.reverb", R.string.phoneSound_reverb, R.string.phoneSound_reverbNote,
        Turn("amount", R.string.phoneHits_strength, 1f, 100f, 45f, share), Turn("size", R.string.phoneSound_room, 0f, 100f, 50f, share), Turn("tail", R.string.phoneSound_tail, 0f, 100f, 50f, share),
    ),
    Process(
        "concat.echo", R.string.phoneSound_echo, R.string.phoneSound_echoNote,
        Turn("delay", R.string.phoneSound_delay, 0.05f, 1f, 0.25f) { String.format(Locale.ROOT, "%.2f s", it) }, Turn("decay", R.string.phoneSound_tail, 0.1f, 0.9f, 0.4f) { "%.0f%%".format(it * 100) },
    ),
    Process(
        "overflow.orbit", R.string.phoneSound_styleEightD, R.string.phoneSound_styleEightDNote,
        Turn("depth", R.string.phoneHits_strength, 0f, 100f, 85f, share), Turn("rate", R.string.common_speed, 0.02f, 1f, 0.12f) { String.format(Locale.ROOT, "%.2f Hz", it) },
    ),
    Process(
        "overflow.stereo", R.string.phoneSound_stereo, R.string.phoneSound_stereoNote,
        Turn("width", R.string.phoneSound_width, 0f, 300f, 160f, share), Turn("balance", R.string.phoneSound_balance, -100f, 100f, 0f) { "%.0f".format(it) },
    ),
    Process("overflow.next-room", R.string.phoneSound_styleNextRoom, R.string.phoneSound_styleNextRoomNote, Turn("distance", R.string.phoneSound_distance, 0f, 100f, 60f, share)),
)

/** Every sound tool as a switch, its knobs under it while it is on. Heard when a finger lifts: the clip's sound is worked out anew. */
@Composable
internal fun ProcessPage(editor: EditorViewModel, ui: EditorUi, clip: Clip) {
    ProcessList(clip, !ui.busy) { id, name, link -> editor.setSound(clip, id, name, link) }
}

@Composable
internal fun ProcessList(clip: Clip, enabled: Boolean, onSet: (id: String, name: String, link: JSONObject?) -> Unit) {
    for (process in PROCESSES) {
        val link = clip.filters.firstOrNull { it.id == process.id }
        val name = stringResource(process.name)
        val shape = RoundedCornerShape(Radii.md)
        Column(Modifier.fillMaxWidth().clip(shape).background(if (link != null) ConcatColors.accentSoft else ConcatColors.panel).padding(horizontal = 12.dp, vertical = 8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(end = Spacing.sm)) {
                    Text(name, style = ConcatType.label, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(stringResource(process.note), style = ConcatType.caption, color = ConcatColors.fgDim)
                }
                Switch(link != null, { on ->
                    if (enabled) onSet(process.id, name, if (on) AppliedEffect.fresh(process.id).apply { getJSONObject("params").let { params -> process.turns.forEach { params.put(it.key, it.rest.toDouble()) } } } else null)
                })
            }
            if (link != null) Spacer(Modifier.height(6.dp))
            if (link != null) for (turn in process.turns) {
                val told = (link.params[turn.key] ?: turn.rest.toDouble()).toFloat()
                var held by remember(clip.id, process.id, turn.key, told) { mutableFloatStateOf(told) }
                ValueSlider(stringResource(turn.label), held, turn.low..turn.high, turn.describe, onChange = { held = it }, onDone = { if (held != told) onSet(process.id, name, link.withParam(turn.key, held.toDouble())) })
            }
        }
    }
}

// -- one loudness --

/** How loud the clip is by the measure platforms use, and a tap that brings it, or its whole track, to theirs. */
@Composable
internal fun LoudnessRow(editor: EditorViewModel, ui: EditorUi, clip: Clip) {
    var heard by remember(clip.id) { mutableStateOf<Loudness?>(null) }
    var silent by remember(clip.id) { mutableStateOf(false) }
    // Once the edit rests: each is the whole clip listened to.
    LaunchedEffect(clip, ui.busy) {
        if (ui.busy) return@LaunchedEffect
        delay(500)
        heard = editor.loudnessOf(clip)
        silent = heard != null && heard?.lufs == null
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        ConcatIcon(ConcatIcons.Meter, tint = ConcatColors.fgMuted, size = 18.dp)
        val lufs = heard?.lufs
        PanelLabel(
            when {
                silent -> stringResource(R.string.phoneSound_silent)
                lufs != null -> stringResource(R.string.phoneSound_loudness, String.format(Locale.ROOT, "%.1f", lufs))
                else -> stringResource(R.string.phoneSound_measuring)
            },
        )
    }
    SideRow {
        AccentButton(stringResource(R.string.phoneSound_level), { editor.levelSound(Loudness.PLATFORMS, false) }, enabled = !ui.busy && !silent, height = 34.dp)
        if (ui.view?.let { Sounding.row(it, clip).size > 1 } == true) {
            GhostButton(stringResource(R.string.phoneSound_levelAll), { editor.levelSound(Loudness.PLATFORMS, true) }, enabled = !ui.busy, height = 34.dp)
        }
    }
    PanelLabel(stringResource(R.string.phoneSound_levelNote))
}
