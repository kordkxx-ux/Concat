// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.ProjectView
import app.concat.editor.media.MediaCache
import app.concat.editor.media.StripKey
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import org.json.JSONArray
import org.json.JSONObject

/** The most cells of a collage. */
private const val MOST_CELLS = 9

@Composable
internal fun IdeaChips(content: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, content = content)

/** What the engine is busy with, in place of the panel's settings; whether it is. */
@Composable
private fun working(now: BridgeUi, onStop: () -> Unit): Boolean {
    val stage = now.stage ?: return false
    val part = now.part
    PanelLabel(if (part == null) stringResource(stage) else stringResource(stage, (part.first + 1).toString(), part.second.toString()))
    LinearProgressIndicator(progress = { now.fraction }, modifier = Modifier.fillMaxWidth())
    GhostButton(stringResource(R.string.common_cancel), onStop, height = 34.dp)
    return true
}

@Composable
private fun Outcome(now: BridgeUi) {
    now.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
    now.said?.let { PanelLabel(it) }
}

/** The clips of a project as small pictures of theirs, to choose from; [mark] is what a chosen one wears. */
@Composable
fun ClipShelf(view: ProjectView, clips: List<Clip>, media: MediaCache, mark: (Clip) -> String?, onPick: (Clip) -> Unit) {
    // Read, so a picture that lands is drawn.
    media.version
    LazyRow(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        items(clips, key = { it.id }) { clip ->
            val worn = mark(clip)
            val shape = RoundedCornerShape(Radii.md)
            val file = view.media.firstOrNull { it.id == clip.mediaId }?.path
            Column(Modifier.width(64.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Box(
                    Modifier.size(64.dp).clip(shape).background(ConcatColors.raised)
                        .border(if (worn != null) 2.dp else 1.dp, if (worn != null) ConcatColors.accent else ConcatColors.line, shape)
                        .clickable { onPick(clip) }
                        .semantics {
                            contentDescription = clip.name
                            selected = worn != null
                        },
                ) {
                    // One picture: a longer strip standing in until it loads would be cut from its middle.
                    val picture = file?.let { media.strip(StripKey(it, clip.sourceStart, clip.sourceStart + 0.1, 1, 128)) }?.takeIf { it.of.count == 1 }?.image
                    if (picture != null) Image(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    if (!worn.isNullOrEmpty()) {
                        Box(Modifier.align(Alignment.TopStart).padding(4.dp).size(20.dp).clip(CircleShape).background(ConcatColors.accent), contentAlignment = Alignment.Center) {
                            Text(worn, style = ConcatType.caption, color = ConcatColors.page)
                        }
                    }
                }
                Text(clip.name, style = ConcatType.caption, color = if (worn != null) ConcatColors.accent else ConcatColors.fgMuted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
            }
        }
    }
}

/** The pictures there are, in the order they are shown. */
private fun ProjectView.shots(): List<Clip> = clips.filter { it.isPicture() && !it.cutout }.sortedBy { it.start }

/** Somebody's edit done again with the person's own clips: the video to go by, and one button. */
@Composable
fun RepeatPanel(bridge: BridgeViewModel, editor: EditorViewModel, media: MediaCache, onAddVideo: () -> Unit, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    var sound by rememberSaveable { mutableStateOf(true) }
    var seed by rememberSaveable { mutableIntStateOf(0) }
    val view = ui.view
    val shots = view?.shots().orEmpty()
    val videos = shots.filter { it.kind == ClipKind.Video }
    val pattern = videos.firstOrNull { it.id == (chosen ?: ui.selected) }
    ToolPanel(stringResource(R.string.phoneRepeat_title), onClose = onClose, actions = {
        AccentButton(
            stringResource(R.string.phoneMixtape_go), { pattern?.let { bridge.repeat(editor, it.id, sound, seed) } },
            modifier = Modifier.padding(end = Spacing.sm), enabled = now.stage == null && !ui.busy && pattern != null && shots.size > 1, icon = ConcatIcons.Wand, height = 34.dp,
        )
    }) {
        if (working(now, bridge::stop)) return@ToolPanel
        Outcome(now)
        if (bridge.canRepeatAgain(view)) {
            GhostButton(
                stringResource(R.string.phoneMixtape_other),
                {
                    seed += 1
                    bridge.repeat(editor, null, sound, seed)
                },
                enabled = !ui.busy, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Reset, height = 36.dp,
            )
            return@ToolPanel
        }
        PanelLabel(stringResource(R.string.phoneRepeat_note))
        if (view != null && videos.isNotEmpty()) ClipShelf(view, videos, media, { if (it.id == pattern?.id) "★" else null }, { chosen = it.id })
        GhostButton(stringResource(R.string.phoneRepeat_add), onAddVideo, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Import, height = 36.dp)
        IdeaChips { ChoiceChip(stringResource(R.string.phoneRepeat_sound), sound, { sound = !sound }) }
    }
}

private val WAYS = listOf(
    "in_turn" to R.string.phoneLive_inTurn, "in" to R.string.phoneFootball_zoomIn, "out" to R.string.phoneFootball_zoomOut,
    "left" to R.string.phoneLive_left, "right" to R.string.phoneLive_right,
)

/** Photos that move as if the camera did, the character nearer than what is behind. */
@Composable
fun LivePhotoPanel(bridge: BridgeViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    var way by rememberSaveable { mutableStateOf("in_turn") }
    var amount by rememberSaveable { mutableFloatStateOf(50f) }
    var blur by rememberSaveable { mutableFloatStateOf(0f) }
    var subject by rememberSaveable { mutableStateOf("person") }
    val photos = ui.view?.shots().orEmpty().filter { it.kind == ClipKind.Image }
    val one = photos.firstOrNull { it.id == ui.selected }
    ToolPanel(stringResource(R.string.phoneLive_title), onClose = onClose, actions = {
        AccentButton(
            stringResource(R.string.phoneLive_go),
            { bridge.livePhoto(editor, one?.let { listOf(it) } ?: photos, JSONObject().put("way", way).put("amount", amount.toDouble()).put("blur", blur.toDouble()).put("subject", subject)) },
            modifier = Modifier.padding(end = Spacing.sm), enabled = now.stage == null && !ui.busy && photos.isNotEmpty(), icon = ConcatIcons.Image, height = 34.dp,
        )
    }) {
        if (working(now, bridge::stop)) return@ToolPanel
        Outcome(now)
        PanelLabel(stringResource(if (photos.isEmpty()) R.string.phoneLive_none else if (one != null) R.string.phoneLive_one else R.string.phoneLive_all))
        IdeaChips { for ((id, name) in WAYS) ChoiceChip(stringResource(name), way == id, { way = id }) }
        HeadRow("live", stringResource(R.string.phoneHead_strength), amount.toDouble(), 0f, 100f, "%") { amount = it.toFloat() }
        HeadRow("live.blur", stringResource(R.string.phoneLive_blur), blur.toDouble(), 0f, 100f, "%") { blur = it.toFloat() }
        SubjectChips(subject) { subject = it }
    }
}

@Composable
private fun SubjectChips(subject: String, onPick: (String) -> Unit) = IdeaChips {
    for ((id, name) in listOf("person" to R.string.phoneCutout_person, "object" to R.string.phoneCutout_object)) ChoiceChip(stringResource(name), subject == id, { onPick(id) })
}

private val SIDES = listOf("both" to R.string.phoneClones_both, "left" to R.string.phoneClones_left, "right" to R.string.phoneClones_right, "behind" to R.string.phoneClones_trail)

/** Copies of a clip's character that do what they do a moment later. */
@Composable
fun ClonesPanel(bridge: BridgeViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    var side by rememberSaveable { mutableStateOf("both") }
    var count by rememberSaveable { mutableIntStateOf(4) }
    var delay by rememberSaveable { mutableFloatStateOf(0.12f) }
    var spread by rememberSaveable { mutableFloatStateOf(18f) }
    var fade by rememberSaveable { mutableFloatStateOf(0f) }
    var subject by rememberSaveable { mutableStateOf("person") }
    val clip = ui.view?.clip(ui.selected)?.takeIf { it.isPicture() }
    ToolPanel(stringResource(R.string.phoneClones_title), onClose = onClose, actions = {
        AccentButton(
            stringResource(R.string.phoneClones_go),
            {
                clip?.let {
                    bridge.clones(
                        editor, it,
                        JSONObject().put("side", side).put("count", count).put("delay", (delay * 100).toInt() / 100.0).put("spread", spread / 100.0).put("fade", fade.toDouble()).put("subject", subject),
                    )
                }
            },
            modifier = Modifier.padding(end = Spacing.sm), enabled = now.stage == null && !ui.busy && clip != null, icon = ConcatIcons.Copy, height = 34.dp,
        )
    }) {
        if (working(now, bridge::stop)) return@ToolPanel
        Outcome(now)
        PanelLabel(stringResource(if (clip == null) R.string.phoneCatalogue_selectToApply else R.string.phoneClones_note))
        IdeaChips {
            for ((id, name) in SIDES) ChoiceChip(stringResource(name), side == id, {
                // A trail that does not fade is a crowd in one place.
                if (id == "behind" && fade == 0f) fade = 25f else if (side == "behind" && fade == 25f) fade = 0f
                side = id
            })
        }
        IdeaChips { for (many in 1..6) ChoiceChip("×$many", count == many, { count = many }) }
        HeadRow("clones.delay", stringResource(R.string.phoneClones_delay), delay * 100.0, 0f, 100f, "") { delay = (it / 100).toFloat() }
        if (side != "behind") HeadRow("clones.spread", stringResource(R.string.phoneClones_spread), spread.toDouble(), 2f, 60f, "%") { spread = it.toFloat() }
        HeadRow("clones.fade", stringResource(R.string.phoneClones_fade), fade.toDouble(), 0f, 90f, "%") { fade = it.toFloat() }
        SubjectChips(subject) { subject = it }
    }
}

private val LAYOUTS = listOf(
    "grid" to R.string.phoneCollage_grid, "rows" to R.string.phoneCollage_rows, "columns" to R.string.phoneCollage_columns,
    "big_top" to R.string.phoneCollage_bigTop, "big_left" to R.string.phoneCollage_bigLeft,
)

/** Several clips on one screen, which can come in one after another or on the beats. */
@Composable
fun CollagePanel(bridge: BridgeViewModel, editor: EditorViewModel, media: MediaCache, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    val view = ui.view
    val shots = view?.shots().orEmpty()
    // The first four to begin with: a collage is seen before anything is chosen.
    var picked by remember { mutableStateOf(shots.take(4).map { it.id }) }
    LaunchedEffect(view) { picked = picked.filter { id -> shots.any { it.id == id } } }
    var layout by rememberSaveable { mutableStateOf("grid") }
    var gap by rememberSaveable { mutableFloatStateOf(1.5f) }
    var round by rememberSaveable { mutableFloatStateOf(0f) }
    var come by rememberSaveable { mutableStateOf("once") }
    val song = view?.clips.orEmpty().any { it.kind == ClipKind.Audio }
    ToolPanel(stringResource(R.string.phoneCollage_title), onClose = onClose, actions = {
        AccentButton(
            stringResource(R.string.phoneMixtape_go),
            {
                bridge.collage(
                    editor,
                    JSONObject().put("clips", JSONArray(picked)).put("layout", layout).put("gap", gap.toDouble()).put("round", round.toDouble())
                        .put("stagger", if (come == "turn") 0.25 else 0.0).put("on_beats", come == "beat" && song),
                )
            },
            modifier = Modifier.padding(end = Spacing.sm), enabled = now.stage == null && !ui.busy && picked.size in 2..MOST_CELLS, icon = ConcatIcons.Slot, height = 34.dp,
        )
    }) {
        if (working(now, bridge::stop)) return@ToolPanel
        Outcome(now)
        PanelLabel(stringResource(if (shots.size < 2) R.string.phoneCollage_few else R.string.phoneCollage_note))
        if (view != null && shots.isNotEmpty()) {
            ClipShelf(view, shots, media, { clip -> picked.indexOf(clip.id).takeIf { it >= 0 }?.let { (it + 1).toString() } }) { clip ->
                picked = if (clip.id in picked) picked - clip.id else if (picked.size < MOST_CELLS) picked + clip.id else picked
            }
        }
        IdeaChips { for ((id, name) in LAYOUTS) ChoiceChip(stringResource(name), layout == id, { layout = id }) }
        IdeaChips {
            ComeChip("once", come, R.string.phoneCollage_once) { come = it }
            ComeChip("turn", come, R.string.phoneCollage_turn) { come = it }
            if (song) ComeChip("beat", come, R.string.phoneCollage_beat) { come = it }
        }
        HeadRow("collage.gap", stringResource(R.string.phoneCollage_gap), gap.toDouble(), 0f, 10f, "%") { gap = it.toFloat() }
        HeadRow("collage.round", stringResource(R.string.phoneCollage_round), round.toDouble(), 0f, 100f, "%") { round = it.toFloat() }
    }
}

@Composable
private fun ComeChip(id: String, now: String, @StringRes name: Int, onPick: (String) -> Unit) = ChoiceChip(stringResource(name), now == id, { onPick(id) })
