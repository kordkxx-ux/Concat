// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.api.CameraMove
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Commands
import app.concat.editor.api.ProjectView
import app.concat.editor.api.Stand
import app.concat.editor.api.parentsFor
import app.concat.editor.api.placed
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.Glasses
import app.concat.editor.ui.glass.glass
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs
import kotlin.math.roundToInt
import org.json.JSONObject

/*
 * Layers that move as one: a clip tied to another, clips put in a group,
 * and the camera over them all.
 */

// -- what the tools do --

/** The clip moved by [parent] from here on, or on its own again; nothing jumps. */
fun EditorViewModel.tie(clip: Clip, parent: Clip?) =
    edit(t(R.string.phoneRig_link)) { apply(Commands.setClipParent(listOf(clip.id), parent?.id, position)) }

fun EditorViewModel.setDepth(clip: Clip, depth: Double) =
    edit(t(R.string.phoneRig_depth)) { apply(Commands.updateClip(clip.id, JSONObject().put("depth", depth))) }

/** The chosen clips put in a group, left selected. */
fun EditorViewModel.groupPicked() {
    val ids = ui.value.picked.toList()
    edit(t(R.string.phoneRig_group)) {
        apply(Commands.groupClips(ids, t(R.string.phoneRig_group))).also { select(it.createdId) }
    }
}

fun EditorViewModel.ungroup(clip: Clip) = edit(t(R.string.phoneRig_ungroup)) { apply(Commands.ungroupClips(clip.id)) }

/** Into the group: its own timeline shown, the playhead on the same frame. */
fun EditorViewModel.openGroup(clip: Clip) {
    val inside = clip.timelineId ?: return
    val outer = ui.value.view?.timelineId ?: return
    val at = position
    outside[outer] = at
    edit(t(R.string.phoneRig_open), then = { scrubTo((at.coerceIn(clip.start, clip.end) - clip.start) * clip.speed + clip.sourceStart) }) {
        apply(Commands.selectTimeline(inside)).also { select(null) }
    }
}

/** Out of the group it is in, the group selected and the playhead where it was. */
fun EditorViewModel.leaveGroup() {
    val view = ui.value.view ?: return
    val outer = view.outerId ?: return
    edit(t(R.string.phoneRig_group), then = { scrubTo(outside[outer] ?: 0.0) }) {
        apply(Commands.selectTimeline(outer)).also { select(view.groupId) }
    }
}

/** Out of every group, then [then]: what an export is of. */
fun EditorViewModel.leaveGroups(then: () -> Unit) {
    if (ui.value.view?.outerId == null) return then()
    edit(t(R.string.phoneRig_group), then = then) {
        var view = ui.value.view
        while (true) view = apply(Commands.selectTimeline(view?.outerId ?: break))
        select(null)
        view
    }
}

/** A camera over the whole of the timeline, or the one already there at the playhead; selected either way. */
fun EditorViewModel.camera() {
    val view = ui.value.view ?: return
    val there = view.clips.firstOrNull { it.kind == ClipKind.Camera && position >= it.start && position < it.end }
    if (there != null) return select(there.id)
    if (view.clips.none { it.placeable }) return say(t(R.string.phoneRig_nothingToFilm))
    edit(t(R.string.phoneRig_camera)) {
        apply(Commands.addCamera(0.0, view.duration, t(R.string.phoneRig_camera))).also { select(it.createdId) }
    }
}

fun EditorViewModel.moveCamera(camera: Clip, move: CameraMove?) =
    edit(t(R.string.phoneRig_camera)) { apply(Commands.batch(move?.commands(camera) ?: CameraMove.still(camera))) }

// -- the panels --

/** What a clip is called where it is picked from others: a title by its words. */
private fun Clip.called(): String = text?.optString("content")?.lineSequence()?.firstOrNull()?.trim()?.takeIf { it.isNotEmpty() } ?: name

/** What moves the clip along with it, and how far from the camera it is. */
@Composable
fun RigPanel(clip: Clip, view: ProjectView, onTie: (Clip?) -> Unit, onDepth: (Double) -> Unit, onClose: () -> Unit) {
    val others = view.parentsFor(clip)
    val filmed = view.clips.any { it.kind == ClipKind.Camera && it.start < clip.end && it.end > clip.start }
    var depth by remember(clip.id, clip.depth) { mutableFloatStateOf(clip.depth.toFloat()) }
    ToolPanel(stringResource(R.string.phoneRig_link), onClose = onClose, onConfirm = onClose) {
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            ChoiceChip(stringResource(R.string.phoneRig_alone), selected = clip.parent == null, onClick = { if (clip.parent != null) onTie(null) })
            for (other in others) {
                ChoiceChip(other.called(), selected = clip.parent == other.id, onClick = { if (clip.parent != other.id) onTie(other) }, modifier = Modifier.widthIn(max = 180.dp))
            }
        }
        PanelLabel(stringResource(if (others.isEmpty()) R.string.phoneRig_nobody else R.string.phoneRig_note))
        if (filmed) {
            ValueSlider(
                stringResource(R.string.phoneRig_depth), depth, NEAREST..FARTHEST, { "${(it * 100).roundToInt()}%" },
                // On the frame is easy to come back to.
                onChange = { depth = if (abs(it) < 0.06f) 0f else it },
                onDone = { onDepth(depth.toDouble()) },
            )
            PanelLabel(stringResource(R.string.phoneRig_depthNote))
        }
    }
}

private const val NEAREST = -0.5f
private const val FARTHEST = 4f

/** The moves by rows; none is the camera held still. */
private val MOVES = listOf(
    listOf(null to R.string.phoneRig_still, CameraMove.In to R.string.phoneRig_moveIn, CameraMove.Out to R.string.phoneRig_moveOut),
    listOf(
        CameraMove.Left to R.string.phoneRig_moveLeft, CameraMove.Right to R.string.phoneRig_moveRight,
        CameraMove.Up to R.string.phoneRig_moveUp, CameraMove.Down to R.string.phoneRig_moveDown,
    ),
    listOf(CameraMove.Roll to R.string.phoneRig_moveRoll),
)

/** The camera's moves, each a tap; its numbers and keyframes are the Transform panel's. */
@Composable
fun CameraPanel(clip: Clip, onMove: (CameraMove?) -> Unit, onNumbers: () -> Unit, onClose: () -> Unit) {
    val still = clip.seenTracks.isEmpty() && Stand(clip.offsetX, clip.offsetY, clip.scale, clip.rotation) == Stand.REST
    ToolPanel(stringResource(R.string.phoneRig_camera), onClose = onClose, onConfirm = onClose) {
        for (row in MOVES) {
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                for ((move, name) in row) ChoiceChip(stringResource(name), selected = move?.on(clip) ?: still, onClick = { onMove(move) })
                if (row === MOVES.last()) ChoiceChip(stringResource(R.string.phoneRig_numbers), selected = false, onClick = onNumbers)
            }
        }
        PanelLabel(stringResource(R.string.phoneRig_cameraNote))
    }
}

/** Said over the preview while a group is open, and the way out of it. */
@Composable
fun GroupNote(onLeave: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier.height(32.dp).glass(CircleShape, Glasses.thick).clickable(onClick = onLeave).padding(start = Spacing.sm, end = Spacing.md),
        horizontalArrangement = Arrangement.spacedBy(Spacing.xs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ConcatIcon(ConcatIcons.ChevronLeft, tint = ConcatColors.accent, size = 16.dp)
        Text(stringResource(R.string.phoneRig_leave), style = ConcatType.label, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
