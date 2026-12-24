// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.ClipKind
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import org.json.JSONObject

/** The football style as one page: the goal, the drop, then every shot there and back, and one button. */
@Composable
fun FootballPanel(bridge: BridgeViewModel, editor: EditorViewModel, onAddSong: () -> Unit, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    var caption by rememberSaveable { mutableStateOf("") }
    var tag by rememberSaveable { mutableStateOf("") }
    var power by rememberSaveable { mutableFloatStateOf(50f) }
    var length by rememberSaveable { mutableIntStateOf(0) }
    var zoom by rememberSaveable { mutableStateOf("in_turn") }
    var intro by rememberSaveable { mutableStateOf(true) }
    var back by rememberSaveable { mutableStateOf(true) }
    var smear by rememberSaveable { mutableStateOf(true) }
    var light by rememberSaveable { mutableStateOf(true) }
    var look by rememberSaveable { mutableStateOf(true) }
    var strobe by rememberSaveable { mutableStateOf(false) }
    var doubles by rememberSaveable { mutableStateOf(false) }
    var seed by rememberSaveable { mutableIntStateOf(0) }
    val clips = ui.view?.clips.orEmpty()
    val song = clips.any { it.kind == ClipKind.Audio }
    val pictures = clips.any { it.isPicture() }
    fun ask() = JSONObject().put("intensity", power.toDouble()).put("zoom", zoom).put("shuffle", seed).put("no_intro", !intro).put("no_reverse", !back)
        .put("motion_blur", if (smear) 150 else 0).put("light", if (light) 30 else 0).put("no_look", !look).put("strobe", strobe).put("doubles", doubles).apply {
            if (caption.isNotBlank()) put("caption", caption.trim())
            if (tag.isNotBlank()) put("tag", tag.trim())
            if (length > 0) put("length", length)
        }
    ToolPanel("Football", onClose = onClose, actions = {
        AccentButton(
            stringResource(R.string.phoneMixtape_go), { bridge.football(editor, ask()) },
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
                    bridge.football(editor, ask())
                },
                enabled = !ui.busy, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Reset, height = 36.dp,
            )
        }
        PanelLabel(stringResource(R.string.phoneFootball_note))
        if (!song) GhostButton(stringResource(R.string.phoneBeats_needSong), onAddSong, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Music, height = 36.dp)
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            Words(caption, R.string.phoneFootball_caption, 80, Modifier.weight(1.6f)) { caption = it }
            Words(tag, R.string.phoneMixtape_tag, 24, Modifier.weight(1f)) { tag = it }
        }
        HeadRow("football", stringResource(R.string.phoneHead_strength), power.toDouble(), 0f, 100f, "%") { power = it.toFloat() }
        Chips {
            for (seconds in listOf(0, 10, 15, 20, 30)) ChoiceChip(if (seconds == 0) stringResource(R.string.phoneMixtape_auto) else stringResource(R.string.phoneMixtape_seconds, seconds.toString()), length == seconds, { length = seconds })
        }
        Chips {
            for ((way, name) in listOf("in_turn" to R.string.phoneFootball_inTurn, "in" to R.string.phoneFootball_zoomIn, "out" to R.string.phoneFootball_zoomOut)) ChoiceChip(stringResource(name), zoom == way, { zoom = way })
        }
        Chips {
            ChoiceChip(stringResource(R.string.phoneFootball_reverse), back, { back = !back })
            ChoiceChip(stringResource(R.string.phoneFootball_intro), intro, { intro = !intro })
            ChoiceChip("Motion Blur", smear, { smear = !smear })
            ChoiceChip(stringResource(R.string.phoneFootball_light), light, { light = !light })
            ChoiceChip(stringResource(R.string.phoneFootball_look), look, { look = !look })
        }
        Chips {
            ChoiceChip(stringResource(R.string.phoneFootball_doubles), doubles, { doubles = !doubles })
            ChoiceChip(stringResource(R.string.phoneFootball_strobe), strobe, { strobe = !strobe })
        }
    }
}

@Composable
private fun Chips(content: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), content = content)
