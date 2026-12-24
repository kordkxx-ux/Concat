// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.storage

import android.app.Application
import android.text.format.DateUtils
import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import app.concat.editor.R
import app.concat.editor.concat
import app.concat.editor.settings.AppSettings
import app.concat.editor.storage.Hold
import app.concat.editor.storage.ProjectSize
import app.concat.editor.storage.Spare
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Glow
import app.concat.editor.ui.theme.Spacing
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class StorageUi(
    val loading: Boolean = true,
    val busy: Boolean = false,
    /** The picked files, the projects' folders and the downloaded models. */
    val media: Long = 0,
    val projects: Long = 0,
    val models: Long = 0,
    /** The light copies the previews read, which are part of [projects]. */
    val copies: Long = 0,
    val free: Long = 0,
    val sizes: List<Pair<String, ProjectSize>> = emptyList(),
    val spare: List<Spare> = emptyList(),
    val exports: List<Spare> = emptyList(),
    /** Why nothing can be cleaned now, in words. */
    val hold: String? = null,
    val message: String? = null,
)

class StorageViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application.concat
    private val _ui = MutableStateFlow(StorageUi())
    val ui: StateFlow<StorageUi> = _ui

    fun load() {
        viewModelScope.launch { look() }
    }

    private suspend fun look() {
        try {
            val survey = app.storage.survey()
            val names = app.api.listProjects().associate { it.path to it.name }
            val seen = withContext(Dispatchers.IO) {
                fun weigh(folder: File?) = folder?.walkTopDown()?.filter { it.isFile }?.sumOf { it.length() } ?: 0L
                val sizes = survey.sizes
                StorageUi(
                    loading = false,
                    media = survey.mediaBytes,
                    projects = sizes.sumOf { it.own },
                    models = weigh(File(app.filesDir, "app.concat.editor/models")) + weigh(app.getExternalFilesDir("ai")),
                    copies = sizes.sumOf { app.api.engine.copiesKept(it.folder.path) },
                    free = app.filesDir.usableSpace,
                    sizes = sizes.map { (names[it.folder.path] ?: it.folder.name) to it },
                    spare = survey.spare,
                    exports = app.exports.kept().map { Spare(it, it.length(), it.lastModified()) }.sortedByDescending { it.bytes },
                    hold = when (val hold = app.storage.files.hold(survey)) {
                        null -> null
                        is Hold.Open -> app.getString(R.string.phoneStorage_holdOpen, names.entries.firstOrNull { File(it.key).name == hold.project }?.value ?: hold.project)
                        Hold.Exporting -> app.getString(R.string.phoneStorage_holdExport)
                        is Hold.Unreadable -> app.getString(R.string.phoneStorage_holdUnreadable, hold.file.parentFile?.name ?: hold.file.name)
                    },
                )
            }
            _ui.update { seen.copy(busy = it.busy, message = it.message) }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            _ui.update { it.copy(loading = false, hold = error.message) }
        }
    }

    /** The files that were on the screen, those of them that nothing has come to need since. */
    fun cleanSpare() = clean { files ->
        val freed = app.storage.clean(files.spare.map { it.file })
        app.getString(R.string.phoneStorage_freed, Formatter.formatShortFileSize(app, freed.bytes))
    }

    fun cleanExports() = clean { files ->
        withContext(Dispatchers.IO) { app.exports.forget(files.exports.map { it.file }) }
        null
    }

    /** Every project's light copies: only the preview reads them, so nothing has to be asked. */
    fun cleanCopies() = clean { files ->
        val freed = withContext(Dispatchers.IO) { files.sizes.sumOf { (_, taken) -> app.api.engine.clearCopies(taken.folder.path) } }
        app.getString(R.string.phoneStorage_freed, Formatter.formatShortFileSize(app, freed))
    }

    private fun clean(how: suspend (StorageUi) -> String?) {
        if (_ui.value.busy) return
        _ui.update { it.copy(busy = true) }
        viewModelScope.launch {
            val message = try {
                how(_ui.value)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                error.message
            }
            look()
            _ui.update { it.copy(busy = false, message = message) }
        }
    }

    fun dismissMessage() = _ui.update { it.copy(message = null) }
}

/** What the app takes on the phone, what of it nothing needs, and which projects take the most. */
@Composable
fun StoragePage(model: StorageViewModel = viewModel()) {
    val ui by model.ui.collectAsStateWithLifecycle()
    var asking by remember { mutableStateOf<Ask?>(null) }
    LaunchedEffect(Unit) { model.load() }
    if (ui.loading) {
        Text(stringResource(R.string.phoneCommon_loading), style = ConcatType.label, color = ConcatColors.fgMuted)
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(Spacing.md)) {
        Whole(ui)
        Card {
            Text(stringResource(R.string.phoneStorage_spare), style = ConcatType.heading, color = ConcatColors.fg)
            val hold = ui.hold
            when {
                hold != null -> Note(hold)
                ui.spare.isEmpty() -> Note(stringResource(R.string.phoneStorage_spareNone))
                else -> {
                    Note(stringResource(R.string.phoneStorage_spareNote))
                    Files(ui.spare)
                    AccentButton(
                        stringResource(R.string.phoneStorage_free, size(ui.spare.sumOf { it.bytes })), { asking = Ask.Spare },
                        Modifier.fillMaxWidth(), enabled = !ui.busy, icon = ConcatIcons.Trash,
                    )
                }
            }
        }
        if (ui.exports.isNotEmpty()) {
            Card {
                Text(stringResource(R.string.phoneStorage_exports), style = ConcatType.heading, color = ConcatColors.fg)
                Note(stringResource(R.string.phoneStorage_exportsNote))
                Files(ui.exports)
                GhostButton(
                    stringResource(R.string.phoneStorage_free, size(ui.exports.sumOf { it.bytes })), { asking = Ask.Exports },
                    Modifier.fillMaxWidth(), enabled = !ui.busy, icon = ConcatIcons.Trash,
                )
            }
        }
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.phoneStorage_copies), Modifier.weight(1f), style = ConcatType.heading, color = ConcatColors.fg)
                Switch(checked = AppSettings.copies, onCheckedChange = { AppSettings.copies = it })
            }
            Note(stringResource(R.string.phoneStorage_copiesNote))
            if (ui.copies > 0) {
                GhostButton(
                    stringResource(R.string.phoneStorage_free, size(ui.copies)), model::cleanCopies,
                    Modifier.fillMaxWidth(), enabled = !ui.busy, icon = ConcatIcons.Trash,
                )
            }
        }
        if (ui.sizes.isNotEmpty()) {
            Card {
                Text(stringResource(R.string.phoneProjects_projects), style = ConcatType.heading, color = ConcatColors.fg)
                Note(stringResource(R.string.phoneStorage_projectsNote))
                for ((name, taken) in ui.sizes) Line(name, stringResource(R.string.phoneStorage_deleteFrees, size(taken.freed)), size(taken.whole))
            }
        }
    }
    asking?.let { ask ->
        AlertDialog(
            onDismissRequest = { asking = null },
            containerColor = ConcatColors.launchRaised,
            text = {
                Text(
                    if (ask == Ask.Spare) stringResource(R.string.phoneStorage_askSpare, ui.spare.size, size(ui.spare.sumOf { it.bytes }))
                    else stringResource(R.string.phoneStorage_askExports, ui.exports.size, size(ui.exports.sumOf { it.bytes })),
                    style = ConcatType.body, color = ConcatColors.fg,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    asking = null
                    if (ask == Ask.Spare) model.cleanSpare() else model.cleanExports()
                }) { Text(stringResource(R.string.common_delete), color = ConcatColors.danger) }
            },
            dismissButton = { TextButton(onClick = { asking = null }) { Text(stringResource(R.string.common_cancel)) } },
        )
    }
    ui.message?.let { message ->
        AlertDialog(
            onDismissRequest = model::dismissMessage,
            containerColor = ConcatColors.launchRaised,
            confirmButton = { TextButton(onClick = model::dismissMessage) { Text(stringResource(R.string.phoneCommon_ok)) } },
            text = { Text(message) },
        )
    }
}

private enum class Ask { Spare, Exports }

@Composable
private fun size(bytes: Long): String = Formatter.formatShortFileSize(LocalContext.current, bytes)

/** All of it as one bar, with what each part is. */
@Composable
private fun Whole(ui: StorageUi) {
    val parts = listOf(
        Triple(R.string.phoneStorage_media, ui.media, Glow.violet),
        Triple(R.string.phoneProjects_projects, ui.projects, Glow.blue),
        Triple(R.string.phoneStorage_models, ui.models, Glow.magenta),
        Triple(R.string.phoneStorage_exports, ui.exports.sumOf { it.bytes }, ConcatColors.green),
    )
    val whole = parts.sumOf { it.second }
    Card {
        Text(size(whole), style = ConcatType.display.copy(fontSize = 28.sp), color = ConcatColors.fg)
        Note(stringResource(R.string.phoneStorage_left, size(ui.free)))
        Row(Modifier.fillMaxWidth().height(10.dp).clip(CircleShape).background(ConcatColors.raised)) {
            for ((_, bytes, colour) in parts) if (bytes > 0) Box(Modifier.weight(bytes.toFloat()).fillMaxHeight().background(colour))
        }
        for ((name, bytes, colour) in parts) if (bytes > 0) Line(stringResource(name), null, size(bytes), colour)
    }
}

/** The largest files, so it is seen what would go. */
@Composable
private fun Files(files: List<Spare>) {
    for (one in files.take(SHOWN)) {
        val picked = DateUtils.formatDateTime(LocalContext.current, one.modified, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_YEAR or DateUtils.FORMAT_ABBREV_MONTH)
        // Without the time its copy's name begins with.
        Line(one.file.name.replace(Regex("^\\d{13}-"), ""), picked, size(one.bytes))
    }
    if (files.size > SHOWN) Note(stringResource(R.string.phoneStorage_more, files.size - SHOWN))
}

private const val SHOWN = 8

@Composable
private fun Line(name: String, note: String?, value: String, colour: Color? = null) {
    Row(Modifier.fillMaxWidth().padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        if (colour != null) {
            Box(Modifier.size(10.dp).clip(CircleShape).background(colour))
            Spacer(Modifier.width(Spacing.sm))
        }
        Column(Modifier.weight(1f)) {
            Text(name, style = ConcatType.body, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (note != null) Text(note, style = ConcatType.caption, color = ConcatColors.fgDim)
        }
        Spacer(Modifier.width(Spacing.sm))
        Text(value, style = ConcatType.label, color = ConcatColors.fgMuted)
    }
}

@Composable
private fun Note(text: String) = Text(text, style = ConcatType.label, color = ConcatColors.fgMuted)

@Composable
private fun Card(content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(18.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(ConcatColors.panel.copy(alpha = 0.86f)).border(1.dp, ConcatColors.line, shape).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(Spacing.sm),
        content = content,
    )
}
