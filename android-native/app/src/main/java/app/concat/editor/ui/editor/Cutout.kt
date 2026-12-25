// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.Spacing
import org.json.JSONObject

private fun link(id: String, vararg params: Pair<String, Double>): JSONObject =
    JSONObject().put("id", id).put("params", JSONObject().apply { params.forEach { (key, value) -> put(key, value) } }).put("enabled", true)

/** What may be done to the picture left behind the character. */
private class Behind(val id: String, val label: Int, val links: List<JSONObject>)

private val BEHIND = listOf(
    Behind("none", R.string.phoneCutout_asIs, emptyList()),
    Behind("blur", R.string.phoneLibrary_blur, listOf(link("concat.gaussian-blur"))),
    Behind("grey", R.string.phoneCutout_grey, listOf(link("concat.adjust", "saturation" to -100.0, "contrast" to 15.0))),
    Behind("dark", R.string.phoneCutout_dark, listOf(link("concat.adjust", "exposure" to -1.6, "saturation" to -30.0))),
    Behind("rush", R.string.phoneCutout_rush, listOf(link("concat.zoom-blur"))),
    Behind("glitch", R.string.phoneLibrary_glitch, listOf(link("overflow.mosh"), link("concat.adjust", "exposure" to -0.7))),
    Behind("red", R.string.phoneCutout_red, listOf(link("overflow.gradient-map"))),
)

/** What the character wears before a preset is picked, or without one. */
fun cutoutLook(name: String?, library: Library): List<JSONObject> = library.presets.firstOrNull { it.category == "Cutout" && (it.id == name || it.id == "cutout-$name") }?.links().orEmpty()

fun cutoutBehind(name: String?): List<JSONObject> = BEHIND.firstOrNull { it.id == name }?.links.orEmpty().map { JSONObject(it.toString()) }

val CUTOUT_BEHIND: List<String> = BEHIND.map { it.id }

/** The character cut out onto a layer of its own, with a line around it and something done to what is behind. */
@Composable
fun CutoutPanel(editor: EditorViewModel, bridge: BridgeViewModel, onClose: () -> Unit, onBrush: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val library = Library.of(LocalContext.current)
    val clip = ui.view?.clip(ui.selected)
    var subject by rememberSaveable { mutableStateOf("person") }
    var look by rememberSaveable { mutableStateOf<String?>(null) }
    var behind by rememberSaveable { mutableStateOf("none") }
    var everywhere by rememberSaveable { mutableStateOf(false) }
    var side by rememberSaveable { mutableStateOf("below") }
    var outline by rememberSaveable { mutableStateOf(false) }
    val bridging by bridge.ui.collectAsStateWithLifecycle()
    val cutting = ui.cutting
    ReelClock()
    LaunchedEffect(ui.view != null) { editor.chooseVideo() }

    ToolPanel(stringResource(R.string.phoneCutout_title), onClose = onClose, actions = {
        // In the header, so it is there however short the panel is.
        AccentButton(
            stringResource(R.string.phoneCutout_go),
            { editor.separate(subject, cutoutLook(look, library), cutoutBehind(behind), everywhere) },
            modifier = Modifier.padding(end = Spacing.sm),
            enabled = cutting == null && !ui.busy && ui.view?.clips.orEmpty().any { it.isPicture() },
            icon = ConcatIcons.Razor, height = 34.dp,
        )
    }) {
        if (cutting != null) {
            PanelLabel(stringResource(if (cutting.first) R.string.phoneCutout_fetching else R.string.phoneCutout_working, (cutting.second * 100).toInt()))
            LinearProgressIndicator(progress = { cutting.second }, modifier = Modifier.fillMaxWidth())
            GhostButton(stringResource(R.string.common_cancel), editor::cancelCutouts, height = 34.dp)
            return@ToolPanel
        }
        bridging.stage?.let {
            PanelLabel(stringResource(it))
            LinearProgressIndicator(progress = { bridging.fraction }, modifier = Modifier.fillMaxWidth())
            return@ToolPanel
        }
        (bridging.error ?: bridging.said)?.let { PanelLabel(it) }
        PanelLabel(stringResource(if (subject == "object") R.string.phoneCutout_slow else R.string.phoneCutout_note))
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            ChoiceChip(stringResource(R.string.phoneCutout_person), subject == "person", { subject = "person" })
            ChoiceChip(stringResource(R.string.phoneCutout_object), subject == "object", { subject = "object" })
            ChoiceChip(stringResource(R.string.phoneHits_allClips), everywhere, { everywhere = !everywhere })
        }
        LazyRow(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            item(key = "plain") { SmallTile("plain", stringResource(R.string.phoneCutout_plain), look == null) { look = null } }
            items(library.presets.filter { it.category == "Cutout" }, key = { it.id }) { preset ->
                SmallTile(preset.card, preset.name, look == preset.id) { look = preset.id }
            }
        }
        PanelLabel(stringResource(R.string.phoneCutout_behind))
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for (one in BEHIND) ChoiceChip(stringResource(one.label), behind == one.id, { behind = one.id })
        }
        GhostButton(
            stringResource(if (clip?.cutout == true) R.string.phoneCutout_giveBack else R.string.phoneCutout_onlyRemove),
            { editor.setCutout(if (clip?.cutout == true) null else subject) },
            enabled = !ui.busy, modifier = Modifier.fillMaxWidth(), height = 36.dp,
        )
        if (clip?.cutout == true) {
            GhostButton(stringResource(R.string.phoneBrush_fix), onBrush, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Brush, height = 36.dp)
        }
        PanelLabel(stringResource(R.string.phoneCutout_inNote))
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((id, name) in listOf("below" to R.string.phoneCutout_below, "left" to R.string.phoneCutout_left, "right" to R.string.phoneCutout_right, "front" to R.string.phoneCutout_front)) {
                ChoiceChip(stringResource(name), side == id, { side = id })
            }
            ChoiceChip(stringResource(R.string.phoneCutout_line), outline, { outline = !outline })
        }
        val usable = clip != null && clip.isPicture() && !ui.busy
        GhostButton(
            stringResource(R.string.phoneCutout_in), { clip?.let { bridge.cutoutIn(editor, it, side, outline, subject) } },
            enabled = usable, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Transition, height = 36.dp,
        )
        GhostButton(
            stringResource(R.string.phoneCutout_zoom), { clip?.let { bridge.faceZoom(editor, it) } },
            enabled = usable, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Search, height = 36.dp,
        )
    }
}
