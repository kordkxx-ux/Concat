// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.share

import android.app.Application
import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import app.concat.editor.R
import app.concat.editor.api.ProjectInfo
import app.concat.editor.concat
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.projects.Aspect
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Files another app shared, for the project at [path] to take in as it opens. */
data class Delivery(val path: String, val pictures: List<Uri>, val sounds: List<Uri>)

/**
 * What an intent from another app's Share brings. Only content its provider
 * hands over: a file path could name this app's own private files.
 */
fun sharedFiles(intent: Intent): List<Uri> {
    if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return emptyList()
    val uris = when (intent.action) {
        Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
        Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
        else -> emptyList()
    }
    return uris.filter { it.scheme == ContentResolver.SCHEME_CONTENT }.distinct()
}

data class ShareInUi(val projects: List<ProjectInfo> = emptyList(), val busy: Boolean = false, val message: String? = null)

class ShareInViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application.concat
    private val _ui = MutableStateFlow(ShareInUi())
    val ui: StateFlow<ShareInUi> = _ui

    fun load() {
        _ui.value = ShareInUi()
        viewModelScope.launch {
            try {
                val projects = app.api.listProjects()
                val there = withContext(Dispatchers.IO) { projects.filter { File(it.path).isDirectory } }
                _ui.update { it.copy(projects = there) }
            } catch (error: Exception) {
                _ui.update { it.copy(message = error.message) }
            }
        }
    }

    /** [uris] sent on to the project at [path], or to a new one for none; then [done] with where it is. */
    fun deliver(uris: List<Uri>, path: String?, done: (String) -> Unit) {
        if (_ui.value.busy) return
        _ui.update { it.copy(busy = true, message = null) }
        viewModelScope.launch {
            try {
                val types = withContext(Dispatchers.IO) { uris.associateWith { app.contentResolver.getType(it).orEmpty() } }
                val sounds = uris.filter { types.getValue(it).startsWith("audio/") }
                val pictures = uris.filter { uri -> types.getValue(uri).let { it.startsWith("video/") || it.startsWith("image/") } }
                if (sounds.isEmpty() && pictures.isEmpty()) {
                    _ui.update { it.copy(busy = false, message = app.getString(R.string.phoneShare_nothing)) }
                    return@launch
                }
                val into = path ?: run {
                    val aspect = Aspect.entries.firstOrNull { it.name == AppSettings.newAspect } ?: Aspect.Portrait
                    val name = app.getString(R.string.phoneProjects_defaultName, SimpleDateFormat("MMM d HH.mm.ss", Locale.getDefault()).format(Date()))
                    app.api.createProject(app.projectsDir.absolutePath, name, aspect.width, aspect.height, AppSettings.newRate)
                }
                app.inbox.value = Delivery(into, pictures, sounds)
                _ui.update { it.copy(busy = false) }
                done(into)
            } catch (error: Exception) {
                _ui.update { it.copy(busy = false, message = error.message) }
            }
        }
    }
}

/** Where shared files go: the project that is open, or else a new one or one of the others. */
@Composable
fun ShareIn(uris: List<Uri>, open: String?, onOpen: (String) -> Unit, onDismiss: () -> Unit, model: ShareInViewModel = viewModel()) {
    val ui by model.ui.collectAsStateWithLifecycle()
    LaunchedEffect(uris) { model.load() }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = ConcatColors.launchRaised,
        title = { Text(stringResource(R.string.phoneShare_title, uris.size), style = ConcatType.title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(Spacing.md)) {
                ui.message?.let { Text(it, style = ConcatType.body, color = ConcatColors.danger) }
                AccentButton(
                    stringResource(if (open != null) R.string.phoneShare_here else R.string.start_newProject),
                    { model.deliver(uris, open, onOpen) },
                    Modifier.fillMaxWidth(),
                    enabled = !ui.busy,
                    icon = ConcatIcons.Plus,
                )
                if (open == null && ui.projects.isNotEmpty()) {
                    LazyColumn(Modifier.heightIn(max = 280.dp)) {
                        items(ui.projects, key = { it.path }) { project ->
                            Row(
                                Modifier.fillMaxWidth().clickable(enabled = !ui.busy) { model.deliver(uris, project.path, onOpen) }.padding(vertical = Spacing.md),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(Spacing.md),
                            ) {
                                ConcatIcon(ConcatIcons.Film, tint = ConcatColors.fgMuted, size = 18.dp)
                                Text(project.name, style = ConcatType.body, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.common_cancel)) } },
    )
}
