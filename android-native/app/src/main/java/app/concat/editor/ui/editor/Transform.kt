// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.KeyEase
import app.concat.editor.api.Placed
import app.concat.editor.api.placed
import app.concat.editor.api.shareAt
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs
import kotlin.math.roundToInt

/** One number of the placement as a slider shows it: [per] of what is shown to one of the engine's. */
private class PlaceDial(val what: Placed, val label: Int, val low: Float, val high: Float, val per: Float, val unit: String)

private val DIALS = listOf(
    PlaceDial(Placed.X, R.string.common_positionX, -100f, 100f, 100f, "%"),
    PlaceDial(Placed.Y, R.string.common_positionY, -100f, 100f, 100f, "%"),
    PlaceDial(Placed.Scale, R.string.common_scale, 5f, 400f, 100f, "%"),
    PlaceDial(Placed.Wide, R.string.phoneMove_scaleX, 10f, 300f, 100f, "%"),
    PlaceDial(Placed.Tall, R.string.phoneMove_scaleY, 10f, 300f, 100f, "%"),
    PlaceDial(Placed.Turn, R.string.common_rotation, -180f, 180f, 1f, "°"),
    PlaceDial(Placed.Opacity, R.string.common_opacity, 0f, 100f, 100f, "%"),
)

private val EASES = listOf(
    R.string.keyframesPane_linear to KeyEase.LINEAR,
    R.string.keyframesPane_easeInAndOut to KeyEase.BOTH,
    R.string.keyframesPane_easeIn to KeyEase.IN,
    R.string.keyframesPane_easeOut to KeyEase.OUT,
    R.string.phoneMove_snap to KeyEase.SNAP,
    R.string.phoneMove_overshoot to KeyEase.OVERSHOOT,
)

/**
 * Where the clip is on the frame, number by number, with a keyframe for
 * each: the same numbers a finger on the preview moves. While it is open
 * [onAnchoring] can hand the finger to the anchor. [curving] opens it on
 * the curve between two keyframes.
 */
@Composable
fun TransformPanel(clip: Clip, position: Double, editor: EditorViewModel, anchoring: Boolean, onAnchoring: (Boolean) -> Unit, onClose: () -> Unit, curving: Boolean = false) {
    DisposableEffect(clip.id) { onDispose { onAnchoring(false) } }
    val at = clip.shareAt(position)
    val keyed = clip.tracks.isNotEmpty()
    var curved by rememberSaveable { mutableStateOf(curving) }
    val way = Way.at(clip, editor)
    ToolPanel(
        stringResource(R.string.phoneMove_title),
        onClose = onClose,
        onConfirm = onClose,
        actions = {
            ChoiceChip(stringResource(R.string.phoneMove_autoKey), AppSettings.autoKey, { AppSettings.autoKey = !AppSettings.autoKey })
        },
    ) {
        if (keyed) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconAction(ConcatIcons.ChevronLeft, stringResource(R.string.keyframesPane_previousKey), { editor.seekKey(false) }, box = 36.dp)
                IconAction(ConcatIcons.ChevronRight, stringResource(R.string.keyframesPane_nextKey), { editor.seekKey(true) }, box = 36.dp)
                if (way != null) {
                    IconAction(
                        ConcatIcons.Curves, stringResource(R.string.speedRamp_curve), { curved = !curved },
                        tint = if (curved) ConcatColors.accent else ConcatColors.fg, box = 36.dp,
                    )
                    Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        for ((label, ease) in EASES) ChoiceChip(stringResource(label), way.key.ease == ease, { editor.setEase(ease) })
                    }
                }
            }
        }
        // The curve has the panel to itself: the numbers would push it out of reach.
        if (curved && way != null) {
            CurveEditor(clip, way, position, editor)
            return@ToolPanel
        }
        for (dial in DIALS) {
            if (!clip.anchored() && (dial.what == Placed.Wide || dial.what == Placed.Tall)) continue
            DialRow(dial, clip, at, editor)
        }
        if (clip.anchored()) {
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                ChoiceChip(stringResource(R.string.phoneMove_moveAnchor), anchoring, { onAnchoring(!anchoring) })
                for ((label, x, y) in listOf(
                    Triple(R.string.phoneMove_centre, 0.0, 0.0), Triple(R.string.common_top, 0.0, -0.5), Triple(R.string.common_bottom, 0.0, 0.5),
                    Triple(R.string.common_left, -0.5, 0.0), Triple(R.string.common_right, 0.5, 0.0),
                )) {
                    ChoiceChip(stringResource(label), abs(clip.anchorX - x) < 1e-3 && abs(clip.anchorY - y) < 1e-3, { editor.setAnchor(clip.id, x, y) })
                }
            }
            PanelLabel(stringResource(R.string.phoneMove_anchorNote))
        }
    }
}

@Composable
private fun DialRow(dial: PlaceDial, clip: Clip, at: Double, editor: EditorViewModel) {
    val told = (clip.placed(dial.what, at) * dial.per).toFloat()
    var value by remember(clip.id, dial.what) { mutableFloatStateOf(told) }
    var moving by remember(clip.id, dial.what) { mutableStateOf(false) }
    // The clip's own number, but for a finger on the slider: the playhead moved, or an edit came back.
    LaunchedEffect(told) { if (!moving) value = told }
    val keys = clip.tracks[dial.what.id].orEmpty()
    val on = keys.any { abs(it.at - at) * clip.duration < 0.02 }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(
            stringResource(dial.label), style = ConcatType.label, color = ConcatColors.fgMuted,
            modifier = Modifier.width(92.dp), maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        Slider(
            value = value.coerceIn(dial.low, dial.high),
            onValueChange = {
                moving = true
                // The number it rests at is easy to come back to.
                val rest = (dial.what.rest * dial.per).toFloat()
                value = if (abs(it - rest) < (dial.high - dial.low) * 0.01f) rest else it
            },
            onValueChangeFinished = {
                moving = false
                editor.place(clip.id, mapOf(dial.what to (value / dial.per).toDouble()))
            },
            valueRange = dial.low..dial.high,
            colors = SliderDefaults.colors(thumbColor = ConcatColors.fgHot, activeTrackColor = ConcatColors.accent, inactiveTrackColor = ConcatColors.fieldActive),
            modifier = Modifier.weight(1f).height(34.dp),
        )
        Text("${value.roundToInt()}${dial.unit}", style = ConcatType.timecode, color = ConcatColors.accent, modifier = Modifier.width(48.dp).padding(start = Spacing.xs), maxLines = 1)
        IconAction(
            if (on) ConcatIcons.KeyframeFilled else ConcatIcons.Keyframe, stringResource(R.string.phoneEditor_keyframe), { editor.toggleKey(dial.what) },
            tint = if (keys.isNotEmpty()) ConcatColors.accent else ConcatColors.fgDim, size = 16.dp, box = 30.dp,
        )
    }
}
