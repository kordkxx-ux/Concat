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
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.Follow
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlin.math.min
import kotlin.math.roundToInt

/** What a clip is called on a chip: a title by its words. */
private fun Clip.called(): String = (text?.optString("content")?.lines()?.firstOrNull { it.isNotBlank() } ?: name).trim().let { if (it.length > 18) it.take(17) + "…" else it }

@Composable
private fun Chips(content: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, content = content)

/**
 * Motion tracking: what to follow is shown on the preview ([TrackOverlay]),
 * followed, and then a clip over it goes along or an effect works only
 * where it is.
 */
@Composable
fun TrackPanel(track: TrackViewModel, editor: EditorViewModel, position: Double, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by track.ui.collectAsStateWithLifecycle()
    val view = ui.view
    val film = view?.clip(now.film)
    val found = film?.let { now.found[it.id] }
    val on = film != null && position >= film.start && position < film.end
    var casting by rememberSaveable { mutableStateOf(false) }
    val riders = remember(view, film) { if (view != null && film != null) Follow.riders(view, film) else emptyList() }
    val rider = riders.firstOrNull { it.id == ui.selected }
    LaunchedEffect(view != null) { if (view != null) track.open(view, position) }

    ToolPanel(stringResource(R.string.phoneTrack_title), onClose = onClose, actions = {
        if (now.running != null || film == null) return@ToolPanel
        // Up here so that it is at hand however long the body is.
        if (now.pointing == Pointing.Rest) {
            if (found != null && rider != null && !casting) {
                AccentButton(stringResource(R.string.phoneTrack_attach), { track.attach(editor, rider.id, film, position) }, Modifier.padding(end = Spacing.sm), enabled = !ui.busy, icon = ConcatIcons.Link, height = 34.dp)
            }
        } else {
            AccentButton(
                stringResource(R.string.phoneTrack_go),
                {
                    editor.pause()
                    track.follow(film, position)
                },
                modifier = Modifier.padding(end = Spacing.sm), enabled = on && !ui.busy, icon = ConcatIcons.Pointer, height = 34.dp,
            )
        }
    }) {
        now.running?.let { along ->
            PanelLabel(stringResource(R.string.phoneTrack_looking, (along * 100).roundToInt().toString()))
            LinearProgressIndicator(progress = { along }, modifier = Modifier.fillMaxWidth())
            GhostButton(stringResource(R.string.common_cancel), track::stop, height = 34.dp)
            return@ToolPanel
        }
        now.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        // Another picture under the playhead can be looked at instead.
        val films = view?.let { (Follow.films(it, position) + listOfNotNull(film)).distinctBy(Clip::id) }.orEmpty()
        if (films.isEmpty()) {
            PanelLabel(stringResource(R.string.phoneTrack_noFilm))
            return@ToolPanel
        }
        if (films.size > 1 || film == null) Chips { for (one in films) ChoiceChip(one.called(), one.id == film?.id, { track.choose(one.id) }) }
        if (film == null) return@ToolPanel
        when {
            now.pointing == Pointing.Fix -> {
                PanelLabel(stringResource(if (on) R.string.phoneTrack_fixNote else R.string.phoneTrack_noFilm))
                GhostButton(stringResource(R.string.common_cancel), { track.fixing(false, position) }, height = 34.dp)
            }
            now.pointing == Pointing.Aim || found == null -> {
                Chips {
                    ChoiceChip(stringResource(R.string.phoneTrack_point), !now.aim.head, { track.aim(now.aim.copy(head = false)) })
                    ChoiceChip(stringResource(R.string.phoneTrack_head), now.aim.head, { track.aim(now.aim.copy(head = true, placed = false)) })
                    if (found != null) GhostButton(stringResource(R.string.phoneCommon_back), { track.fixing(false, position) }, height = 34.dp)
                }
                PanelLabel(stringResource(if (!on) R.string.phoneTrack_noFilm else if (now.aim.head) R.string.phoneTrack_headNote else R.string.phoneTrack_pointNote))
            }
            else -> FoundBody(track, editor, now, film, found, position, on, casting, { casting = it }) { RideBody(track, editor, now, found, riders, rider, film, ui.busy) }
        }
    }
}

/** What was found, where it is lost, and what goes along with it. */
@Composable
private fun FoundBody(track: TrackViewModel, editor: EditorViewModel, now: TrackUi, film: Clip, found: Follow.Found, position: Double, on: Boolean, casting: Boolean, onCasting: (Boolean) -> Unit, ride: @Composable () -> Unit) {
    // The picture was moved, cut or cropped since: the places on the preview are not where they were.
    val same = remember(film, found) { Follow.shapeOf(film) == found.shape }

    PanelLabel(stringResource(R.string.phoneTrack_seen, (found.seen * 100).roundToInt().toString()))
    if (!same) PanelLabel(stringResource(R.string.phoneTrack_moved))
    Chips {
        if (same) GhostButton(stringResource(R.string.phoneTrack_fix), {
            editor.pause()
            track.fixing(true, position)
        }, enabled = on, height = 34.dp)
        GhostButton(stringResource(R.string.phoneTrack_afresh), track::afresh, height = 34.dp)
        if (same) for (gap in found.lost.take(MOST_GAPS)) {
            ChoiceChip(stringResource(R.string.phoneTrack_lostAt, "%.1f".format(gap.from), "%.1f".format(gap.to)), position >= gap.from && position < gap.to, {
                editor.pause()
                editor.scrubTo(gap.from + 1e-3)
            })
        }
    }
    GlassTabs(listOf(stringResource(R.string.phoneTrack_attach), stringResource(R.string.common_effects)), if (casting) 1 else 0, {
        onCasting(it == 1)
        track.settle()
    }, Modifier.fillMaxWidth())
    now.said?.let { PanelLabel(it) }
    if (casting) CastBody(track, editor, now, film, found) else ride()
}

@Composable
private fun RideBody(track: TrackViewModel, editor: EditorViewModel, now: TrackUi, found: Follow.Found, riders: List<Clip>, rider: Clip?, film: Clip, busy: Boolean) {
    PanelLabel(stringResource(if (riders.isEmpty()) R.string.phoneTrack_nothingOver else R.string.phoneTrack_attachNote))
    Chips {
        for (one in riders) ChoiceChip(one.called(), one.id == rider?.id, {
            track.settle()
            editor.select(one.id)
        })
        GhostButton(stringResource(R.string.phonePanels_addText), { track.attachWords(editor, film) }, enabled = !busy, icon = ConcatIcons.Plus, height = 34.dp)
    }
    if (rider == null) return
    val ride = now.ride
    Chips {
        ChoiceChip(stringResource(R.string.common_size), ride.scale, { track.ride(editor, ride.copy(scale = !ride.scale)) })
        ChoiceChip(stringResource(R.string.common_rotation), ride.rotation, { track.ride(editor, ride.copy(rotation = !ride.rotation)) })
        ChoiceChip(stringResource(R.string.phoneTrack_snap), ride.snap, { track.ride(editor, ride.copy(snap = !ride.snap)) })
    }
    if (found.lost.isNotEmpty()) LostChips(ride.lost) { track.ride(editor, ride.copy(lost = it)) }
    Knob(stringResource(R.string.phoneHead_smooth), ride.smooth ?: if (found.aim.head) 10.0 else 0.0, 0.0, 100.0, { "${it.roundToInt()}%" }) { track.ride(editor, ride.copy(smooth = it)) }
}

@Composable
private fun CastBody(track: TrackViewModel, editor: EditorViewModel, now: TrackUi, film: Clip, found: Follow.Found) {
    val cast = now.cast
    fun put(next: Follow.Cast) = track.cast(editor, film, next)
    PanelLabel(stringResource(R.string.phoneTrack_castNote))
    Chips {
        for (spell in Follow.SPELLS) ChoiceChip(spell.name, cast?.spell?.id == spell.id, { put(cast?.copy(spell = spell, strength = spell.rest) ?: Follow.Cast(spell, square = !found.aim.head)) })
    }
    if (cast == null) return
    Chips {
        ChoiceChip(stringResource(R.string.mask_circle), !cast.square, { put(cast.copy(square = false)) })
        ChoiceChip(stringResource(R.string.mask_rectangle), cast.square, { put(cast.copy(square = true)) })
        ChoiceChip(stringResource(R.string.phoneTrack_outside), cast.outside, { put(cast.copy(outside = !cast.outside)) })
    }
    val spell = cast.spell
    Knob(stringResource(R.string.phoneHead_strength), cast.strength, spell.low, spell.high, { if (spell.high <= 3.0) "%.1f".format(it) else "${it.roundToInt()}" }) { put(cast.copy(strength = it)) }
    Knob(stringResource(R.string.common_size), cast.grow * 100, 50.0, 400.0, { "${it.roundToInt()}%" }) { put(cast.copy(grow = it / 100)) }
    if (found.lost.isNotEmpty()) LostChips(cast.lost) { put(cast.copy(lost = it)) }
    GhostButton(stringResource(R.string.phoneTrack_another), track::settle, height = 34.dp)
}

/** What to do while the thing is out of sight. */
@Composable
private fun LostChips(held: Follow.Lost, onPick: (Follow.Lost) -> Unit) {
    PanelLabel(stringResource(R.string.phoneTrack_whenLost))
    Chips {
        for ((lost, name) in listOf(Follow.Lost.Glide to R.string.phoneTrack_glide, Follow.Lost.Hold to R.string.phoneTrack_hold, Follow.Lost.Hide to R.string.phoneTrack_hide)) {
            ChoiceChip(stringResource(name), held == lost, { onPick(lost) })
        }
    }
}

/** A slider whose value is told once, as the finger lifts. */
@Composable
private fun Knob(label: String, told: Double, low: Double, high: Double, describe: (Float) -> String, onDone: (Double) -> Unit) {
    var value by remember(told, low, high) { mutableFloatStateOf(told.toFloat()) }
    ValueSlider(label, value, low.toFloat()..high.toFloat(), describe, { value = it }, onDone = { onDone(value.toDouble()) })
}

/**
 * On the preview while the panel is open: a mark a finger puts on the thing
 * (a tap puts it there, a drag moves it, two fingers size it), and once it
 * was followed, where it is and the way it goes. That last is only drawn,
 * so clips over it can still be moved.
 */
@Composable
fun TrackOverlay(track: TrackViewModel, editor: EditorViewModel, position: Double, modifier: Modifier = Modifier) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by track.ui.collectAsStateWithLifecycle()
    val film = ui.view?.clip(now.film)?.takeIf { position >= it.start && position < it.end } ?: return
    if (now.running == null && now.pointing != Pointing.Rest) {
        val aim by rememberUpdatedState(now.aim)
        Canvas(
            modifier.fillMaxSize().pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    down.consume()
                    editor.pause()
                    var held = aim
                    var moved = 0f
                    while (true) {
                        val event = awaitPointerEvent()
                        if (event.changes.none { it.pressed }) break
                        val pan = event.calculatePan()
                        val zoom = event.calculateZoom()
                        moved += pan.getDistance() + kotlin.math.abs(zoom - 1f) * 100f
                        // A head nobody pointed at has no mark to drag: it comes to the finger.
                        if (held.head && !held.placed) held = held.at(down.position.x.toDouble() / size.width, down.position.y.toDouble() / size.height)
                        held = held.movedBy(pan.x.toDouble() / size.width, pan.y.toDouble() / size.height, zoom.toDouble())
                        if (moved > viewConfiguration.touchSlop) track.aim(held)
                        event.changes.forEach { it.consume() }
                    }
                    if (moved <= viewConfiguration.touchSlop) track.aim(aim.at(down.position.x.toDouble() / size.width, down.position.y.toDouble() / size.height))
                }
            },
        ) {
            val shown = now.aim
            if (shown.head && !shown.placed) return@Canvas
            val side = (shown.size * min(size.width, size.height)).toFloat()
            mark(Offset((shown.x * size.width).toFloat(), (shown.y * size.height).toFloat()), Size(side, if (shown.head) side * 1.25f else side), 0f, shown.head, cross = true)
        }
        return
    }
    val found = now.found[film.id] ?: return
    val same = remember(film, found) { Follow.shapeOf(film) == found.shape }
    if (!same) return
    Canvas(modifier.fillMaxSize()) {
        for (line in found.trail(position, TRAIL)) {
            val way = Path()
            line.forEachIndexed { i, spot ->
                val (x, y) = (spot.x * size.width).toFloat() to (spot.y * size.height).toFloat()
                if (i == 0) way.moveTo(x, y) else way.lineTo(x, y)
            }
            for ((colour, wide) in inks(2.dp.toPx())) drawPath(way, colour.copy(alpha = colour.alpha * 0.7f), style = Stroke(wide, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        val spot = found.spotAt(position) ?: return@Canvas
        mark(Offset((spot.x * size.width).toFloat(), (spot.y * size.height).toFloat()), Size((spot.width * size.width).toFloat(), (spot.height * size.height).toFloat()), spot.rotation.toFloat(), found.aim.head, cross = false)
    }
}

/** A line that shows on any picture: dark under the app's colour. */
private fun DrawScope.inks(thick: Float) = listOf(Color.Black.copy(alpha = 0.45f) to thick + 2.5.dp.toPx(), ConcatColors.accent to thick)

private fun DrawScope.mark(at: Offset, box: Size, turn: Float, round: Boolean, cross: Boolean) {
    val corner = at - Offset(box.width / 2, box.height / 2)
    for ((colour, wide) in inks(2.dp.toPx())) {
        rotate(turn, at) {
            if (round) drawOval(colour, corner, box, style = Stroke(wide)) else drawRoundRect(colour, corner, box, CornerRadius(6.dp.toPx()), style = Stroke(wide))
        }
        if (cross) {
            val arm = 6.dp.toPx()
            drawLine(colour, at - Offset(arm, 0f), at + Offset(arm, 0f), wide, StrokeCap.Round)
            drawLine(colour, at - Offset(0f, arm), at + Offset(0f, arm), wide, StrokeCap.Round)
        }
    }
}

/** Seconds of the way drawn before and after the playhead. */
private const val TRAIL = 1.0
private const val MOST_GAPS = 12
