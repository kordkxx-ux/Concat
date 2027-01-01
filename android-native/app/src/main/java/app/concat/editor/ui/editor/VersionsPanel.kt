// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.Version
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing

/** The project as it stood at other moments: one kept now, or the edit back to one of them. */
@Composable
fun VersionsPanel(editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { editor.loadVersions() }
    VersionsBody(ui.versions, ui.busy, editor::keepVersion, { editor.restoreVersion(it.id) }, { editor.removeVersion(it.id) }, onClose)
}

/** The panel itself, on plain state; [versions] are newest first, none while they are looked for. */
@Composable
fun VersionsBody(versions: List<Version>?, busy: Boolean, onKeep: (String) -> Unit, onRestore: (Version) -> Unit, onRemove: (Version) -> Unit, onClose: () -> Unit) {
    var name by rememberSaveable { mutableStateOf("") }
    // What is asked about before it goes for good.
    var leaving by remember { mutableStateOf<String?>(null) }
    ToolPanel(stringResource(R.string.phoneVersions_title), onClose = onClose) {
        PanelLabel(stringResource(R.string.phoneVersions_note))
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
            Words(name, R.string.phoneVersions_name, 60, Modifier.weight(1f)) { name = it }
            AccentButton(
                stringResource(R.string.phoneVersions_keep),
                {
                    onKeep(name)
                    name = ""
                },
                enabled = !busy, icon = ConcatIcons.Plus, height = 40.dp,
            )
        }
        if (versions != null && versions.isEmpty()) PanelLabel(stringResource(R.string.phoneVersions_none))
        for (version in versions.orEmpty()) {
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.md)).background(ConcatColors.panel).padding(horizontal = Spacing.md, vertical = Spacing.xs),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Spacing.xs),
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        version.name.ifEmpty { stringResource(if (version.unasked) R.string.phoneVersions_before else R.string.phoneVersions_unnamed) },
                        style = ConcatType.body, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    val whenKept = DateUtils.formatDateTime(LocalContext.current, version.at, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_ABBREV_MONTH)
                    Text(
                        stringResource(R.string.phoneVersions_facts, whenKept, version.clips.toString(), PlanTeller.clock(version.seconds)),
                        style = ConcatType.caption, color = ConcatColors.fgMuted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
                if (leaving == version.id) {
                    GhostButton(
                        stringResource(R.string.common_delete),
                        {
                            leaving = null
                            onRemove(version)
                        },
                        enabled = !busy, height = 32.dp,
                    )
                    IconAction(ConcatIcons.Close, stringResource(R.string.common_cancel), { leaving = null }, box = 36.dp)
                } else {
                    GhostButton(stringResource(R.string.phoneVersions_restore), { onRestore(version) }, enabled = !busy, height = 32.dp)
                    IconAction(ConcatIcons.Trash, stringResource(R.string.common_delete), { leaving = version.id }, enabled = !busy, box = 36.dp, tint = ConcatColors.fgMuted)
                }
            }
        }
    }
}
