// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.Reframe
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

/**
 * The project in another shape with its people kept in the frame: the shape,
 * which clips, and one button. The look through the footage outlives the
 * panel and can be stopped.
 */
@Composable
fun ReframePanel(bridge: BridgeViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by bridge.ui.collectAsStateWithLifecycle()
    val view = ui.view
    var everywhere by rememberSaveable { mutableStateOf(true) }
    // None picked is the shape the project has.
    var picked by rememberSaveable { mutableStateOf<AspectChoice?>(null) }
    val clips by remember(view, ui.selected, everywhere) {
        derivedStateOf { view?.let { Reframe.clips(it, ui.selected, editor.position, everywhere) }.orEmpty() }
    }

    ToolPanel(stringResource(R.string.phoneReframe_title), onClose = onClose, actions = {
        // In the header, so it is there however short the panel is.
        AccentButton(
            stringResource(R.string.phoneReframe_go),
            { view?.let { bridge.reframe(editor, clips, picked?.width ?: it.width, picked?.height ?: it.height) } },
            modifier = Modifier.padding(end = Spacing.sm),
            enabled = now.stage == null && !ui.busy && clips.isNotEmpty(),
            icon = ConcatIcons.Frame, height = 34.dp,
        )
    }) {
        val stage = now.stage
        if (stage != null) {
            val part = now.part
            PanelLabel(if (part == null) stringResource(stage) else stringResource(stage, (part.first + 1).toString(), part.second.toString()))
            LinearProgressIndicator(progress = { now.fraction }, modifier = Modifier.fillMaxWidth())
            GhostButton(stringResource(R.string.common_cancel), bridge::stop, height = 34.dp)
            return@ToolPanel
        }
        if (clips.isEmpty()) PanelLabel(stringResource(R.string.phoneCatalogue_selectToApply))
        now.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        now.said?.let { PanelLabel(it) }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for (choice in AspectChoice.entries) {
                val held = picked == null && view != null && view.width * choice.height == view.height * choice.width
                ChoiceChip(choice.label, picked == choice || held, { picked = choice })
            }
        }
        ChoiceChip(stringResource(R.string.phoneHits_allClips), everywhere, { everywhere = !everywhere })
        PanelLabel(stringResource(R.string.phoneReframe_note))
    }
}
