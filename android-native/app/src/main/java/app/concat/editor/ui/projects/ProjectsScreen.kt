// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.projects

import android.app.Application
import app.concat.editor.R
import androidx.compose.ui.res.stringResource
import android.graphics.BitmapFactory
import android.text.format.DateUtils
import android.text.format.Formatter
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import app.concat.editor.ui.theme.nightLights
import app.concat.editor.ui.theme.Glow
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import app.concat.editor.api.ProjectInfo
import app.concat.editor.concat
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.sp
import app.concat.editor.settings.AppSettings
import app.concat.editor.storage.ProjectSize
import app.concat.editor.ui.editor.Library
import app.concat.editor.ui.editor.ReelClock
import app.concat.editor.ui.editor.SmallTile
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.secondsLabel
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** One project's card: its recents entry, its frame and its length when the editor left them, and what it takes on the phone: its folder and, once [size] is known, the videos it uses. */
data class ProjectCard(val info: ProjectInfo, val thumbnail: ImageBitmap?, val duration: Double?, val folderBytes: Long, val size: ProjectSize? = null) {
    val bytes: Long get() = size?.whole ?: folderBytes
}

data class ProjectsUi(
    val projects: List<ProjectCard> = emptyList(),
    val loading: Boolean = true,
    val message: String? = null,
    val fake: Boolean = false,
)

/** The aspect choices for a new project, as frame sizes. */
enum class Aspect(val label: String, val width: Int, val height: Int) {
    Portrait("9:16", 1080, 1920),
    Landscape("16:9", 1920, 1080),
    Square("1:1", 1080, 1080),
}

private const val THUMBNAIL = ".concat-thumb.png"
private const val CARD = ".concat-card.json"

class ProjectsViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application.concat
    private val _ui = MutableStateFlow(ProjectsUi())
    val ui: StateFlow<ProjectsUi> = _ui

    fun reload() {
        viewModelScope.launch {
            try {
                val list = app.api.listProjects()
                val cards = withContext(Dispatchers.IO) {
                    list.filter { File(it.path).isDirectory }.map { info -> card(info) }
                }
                _ui.update { it.copy(projects = cards, loading = false, fake = app.api.engine.isFake) }
                weigh()
            } catch (error: Exception) {
                _ui.update { it.copy(loading = false, message = error.message) }
            }
        }
    }

    /** Each project's whole size, once every project is looked through; where that cannot be, the cards show the folders'. */
    private suspend fun weigh() {
        val sizes = try {
            val survey = app.storage.survey()
            withContext(Dispatchers.IO) { survey.sizes.associateBy { it.folder.path } }
        } catch (error: CancellationException) {
            throw error
        } catch (_: Exception) {
            return
        }
        _ui.update { ui -> ui.copy(projects = ui.projects.map { it.copy(size = sizes[it.info.path]) }) }
    }

    /** The frame the editor left in the folder; the in-memory engine paints one on asking. */
    private suspend fun card(info: ProjectInfo): ProjectCard {
        val folder = File(info.path)
        val thumb = File(folder, THUMBNAIL)
        if (!thumb.exists() && app.api.engine.isFake) {
            try {
                app.api.previewFrameTo(info.path, 0.5, thumb.absolutePath, 270, (270.0 * info.height / info.width.coerceAtLeast(1)).toInt())
            } catch (_: Exception) {
            }
        }
        val image = if (thumb.exists()) {
            try {
                BitmapFactory.decodeFile(thumb.absolutePath)?.asImageBitmap()
            } catch (_: Exception) {
                null
            }
        } else {
            null
        }
        val duration = try {
            File(folder, CARD).takeIf { it.exists() }?.let { JSONObject(it.readText()).optDouble("duration").takeIf { d -> !d.isNaN() && d > 0 } }
        } catch (_: Exception) {
            null
        }
        val bytes = folder.walkTopDown().filter { it.isFile }.sumOf { it.length() }
        return ProjectCard(info, image, duration, bytes)
    }

    fun create(name: String, aspect: Aspect, rate: Int, onOpen: (String) -> Unit) {
        viewModelScope.launch {
            try {
                val path = app.api.createProject(app.projectsDir.absolutePath, name.trim(), aspect.width, aspect.height, rate)
                onOpen(path)
            } catch (error: Exception) {
                _ui.update { it.copy(message = error.message) }
            }
        }
    }

    /** A new name: open, `project.save` with the name, close. */
    fun rename(project: ProjectInfo, name: String) {
        viewModelScope.launch {
            try {
                app.api.open(project.path)
                app.api.rename(project.path, name.trim())
                app.api.close(project.path, save = false)
            } catch (error: Exception) {
                _ui.update { it.copy(message = error.message) }
            }
            reload()
        }
    }

    /** The folder copied beside itself, then renamed as a project of its own. */
    fun duplicate(project: ProjectInfo) {
        viewModelScope.launch {
            try {
                val source = File(project.path)
                val name = uniqueName(getApplication<Application>().getString(R.string.phoneProjects_copyName, project.name))
                val target = File(source.parentFile, name.replace(Regex("[^A-Za-z0-9 _.-]"), "_"))
                withContext(Dispatchers.IO) { source.copyRecursively(target, overwrite = false) }
                app.api.open(target.absolutePath)
                app.api.rename(target.absolutePath, name)
                app.api.close(target.absolutePath, save = false)
            } catch (error: Exception) {
                _ui.update { it.copy(message = error.message ?: getApplication<Application>().getString(R.string.phoneProjects_copyFailed)) }
            }
            reload()
        }
    }

    /** The project packed into a template, as the window's Save as template does: open, `template.save`, close. */
    fun saveTemplate(project: ProjectInfo) {
        viewModelScope.launch {
            val context = getApplication<Application>()
            try {
                app.api.open(project.path)
                val saved = try {
                    app.api.saveTemplate(project.path, project.name)
                } finally {
                    app.api.close(project.path, save = false)
                }
                _ui.update {
                    it.copy(
                        message = if (saved.slots.isEmpty()) context.getString(R.string.phoneTemplates_savedNoSlots, saved.name)
                        else context.getString(R.string.studio_savedTemplate, saved.name),
                    )
                }
            } catch (error: Exception) {
                _ui.update { it.copy(message = error.message) }
            }
        }
    }

    private fun uniqueName(base: String): String {
        val taken = _ui.value.projects.map { it.info.name }.toSet()
        if (base !in taken) return base
        var n = 2
        while ("$base $n" in taken) n++
        return "$base $n"
    }

    fun delete(project: ProjectInfo) {
        viewModelScope.launch {
            try {
                try {
                    app.api.close(project.path, save = false)
                } catch (_: Exception) {
                }
                if (app.api.engine.isFake) {
                    withContext(Dispatchers.IO) { File(project.path).deleteRecursively() }
                } else {
                    app.storage.deleteProject(project.path)
                }
            } catch (error: Exception) {
                _ui.update { it.copy(message = error.message) }
            }
            reload()
        }
    }

    fun dismissMessage() = _ui.update { it.copy(message = null) }
}

/**
 * Home: a big New project card, quick actions, and the projects as a grid
 * of cards with their frames, lengths and dates. A long press on a card
 * renames, duplicates or deletes it.
 */
@Composable
fun ProjectsScreen(
    onOpen: (path: String, tool: String?) -> Unit,
    onSettings: () -> Unit = {},
    model: ProjectsViewModel = viewModel(),
) {
    val ui by model.ui.collectAsStateWithLifecycle()
    var query by rememberSaveable { mutableStateOf("") }
    var searching by rememberSaveable { mutableStateOf(false) }
    var creating by remember { mutableStateOf<String?>(null) }
    var templates by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf<ProjectInfo?>(null) }
    var deleting by remember { mutableStateOf<ProjectInfo?>(null) }
    LaunchedEffect(Unit) { model.reload() }
    val shown = ui.projects.filter { query.isBlank() || it.info.name.contains(query.trim(), ignoreCase = true) }

    LazyVerticalGrid(
        columns = GridCells.Fixed(2),
        modifier = Modifier.fillMaxSize().nightLights().safeDrawingPadding(),
        contentPadding = PaddingValues(horizontal = Spacing.lg, vertical = Spacing.md),
        horizontalArrangement = Arrangement.spacedBy(Spacing.md),
        verticalArrangement = Arrangement.spacedBy(Spacing.md),
    ) {
        item(span = { GridItemSpan(maxLineSpan) }) {
            Column {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "OverFlow",
                        style = ConcatType.display.copy(brush = Brush.linearGradient(listOf(ConcatColors.fgHot, ConcatColors.accent)), fontSize = 32.sp),
                        modifier = Modifier.weight(1f),
                    )
                    Box(Modifier.clip(CircleShape).background(ConcatColors.raised.copy(alpha = 0.7f))) {
                        IconAction(ConcatIcons.Settings, stringResource(R.string.common_settings), onSettings)
                    }
                }
                if (ui.fake) {
                    Text(stringResource(R.string.phoneProjects_inMemory), style = ConcatType.caption, color = ConcatColors.fgDim)
                }
            }
        }
        item(span = { GridItemSpan(maxLineSpan) }) { NewProjectCard { creating = "" } }
        item(span = { GridItemSpan(maxLineSpan) }) {
            Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                QuickAction(ConcatIcons.Wand, stringResource(R.string.beats_title), Modifier.weight(1f)) { creating = "beats" }
                QuickAction(ConcatIcons.Sparkle, stringResource(R.string.phoneAi_title), Modifier.weight(1f)) { creating = "ai" }
                QuickAction(ConcatIcons.Rows, stringResource(R.string.captions_captions), Modifier.weight(1f)) { creating = "captions" }
                QuickAction(ConcatIcons.Slot, stringResource(R.string.mediaPane_templates), Modifier.weight(1f)) { templates = true }
            }
        }
        item(span = { GridItemSpan(maxLineSpan) }) { Showcase { creating = "presets" } }
        item(span = { GridItemSpan(maxLineSpan) }) {
            Row(Modifier.padding(top = Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.phoneProjects_projects), style = ConcatType.title, color = ConcatColors.fg)
                if (ui.projects.isNotEmpty()) {
                    Text("  ${ui.projects.size}", style = ConcatType.label, color = ConcatColors.fgDim)
                }
                Spacer(Modifier.weight(1f))
                IconAction(if (searching) ConcatIcons.Close else ConcatIcons.Search, stringResource(if (searching) R.string.phoneProjects_stopSearching else R.string.phoneCommon_search), {
                    searching = !searching
                    if (!searching) query = ""
                }, size = 20.dp)
            }
        }
        if (searching) {
            item(span = { GridItemSpan(maxLineSpan) }) { SearchField(query) { query = it } }
        }
        if (!ui.loading && shown.isEmpty()) {
            item(span = { GridItemSpan(maxLineSpan) }) {
                Text(
                    if (ui.projects.isEmpty()) stringResource(R.string.phoneProjects_none) else stringResource(R.string.phoneProjects_noMatch, query),
                    style = ConcatType.body,
                    color = ConcatColors.fgMuted,
                    modifier = Modifier.padding(vertical = Spacing.xl),
                )
            }
        }
        items(shown, key = { it.info.path }) { card ->
            ProjectTile(
                card,
                onOpen = { onOpen(card.info.path, null) },
                onRename = { renaming = card.info },
                onDuplicate = { model.duplicate(card.info) },
                onSaveTemplate = { model.saveTemplate(card.info) },
                onDelete = { deleting = card.info },
            )
        }
    }

    creating?.let { tool ->
        NewProjectDialog(
            onDismiss = { creating = null },
            onCreate = { name, aspect, rate ->
                creating = null
                model.create(name, aspect, rate) { path -> onOpen(path, tool.ifEmpty { null }) }
            },
        )
    }
    renaming?.let { project ->
        NameDialog(stringResource(R.string.phoneProjects_renameProject), project.name, stringResource(R.string.phoneCommon_rename), onDismiss = { renaming = null }) {
            model.rename(project, it)
            renaming = null
        }
    }
    deleting?.let { project ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            containerColor = ConcatColors.launchRaised,
            title = { Text(stringResource(R.string.phoneProjects_deleteTitle, project.name), style = ConcatType.title) },
            text = {
                val freed = ui.projects.firstOrNull { it.info.path == project.path }?.size?.freed
                Text(
                    listOfNotNull(
                        stringResource(R.string.phoneProjects_deleteBody),
                        freed?.let { stringResource(R.string.phoneStorage_deleteFrees, Formatter.formatShortFileSize(LocalContext.current, it)) },
                    ).joinToString("\n\n"),
                    style = ConcatType.body, color = ConcatColors.fgMuted,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    model.delete(project)
                    deleting = null
                }) { Text(stringResource(R.string.common_delete), color = ConcatColors.danger) }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.common_cancel)) } },
        )
    }
    if (templates) {
        TemplatesSheet(onDismiss = { templates = false }, onOpen = { path ->
            templates = false
            model.reload()
            onOpen(path, null)
        })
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

@Composable
private fun NewProjectCard(onClick: () -> Unit) {
    val shape = RoundedCornerShape(24.dp)
    Box(
        Modifier.fillMaxWidth().height(132.dp).clip(shape)
            .background(Brush.linearGradient(listOf(Glow.violet, Glow.magenta, Glow.blue)))
            .border(1.dp, Brush.linearGradient(listOf(Color.White.copy(alpha = 0.4f), Color.Transparent)), shape)
            .clickable(onClickLabel = stringResource(R.string.start_newProject), onClick = onClick),
        contentAlignment = Alignment.CenterStart,
    ) {
        // Soft rings off the corner, so the card is not a flat slab.
        Canvas(Modifier.fillMaxSize()) {
            for (ring in 1..4) {
                drawCircle(Color.White.copy(alpha = 0.09f / ring + 0.03f), radius = size.height * 0.42f * ring, center = Offset(size.width * 0.94f, size.height * 0.1f), style = Stroke(1.5.dp.toPx()))
            }
        }
        Row(Modifier.padding(horizontal = Spacing.xl), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(56.dp).clip(RoundedCornerShape(18.dp)).background(Color.White.copy(alpha = 0.22f)), contentAlignment = Alignment.Center) {
                ConcatIcon(ConcatIcons.Plus, tint = Color.White, size = 30.dp)
            }
            Spacer(Modifier.width(Spacing.lg))
            Column {
                Text(stringResource(R.string.start_newProject), style = ConcatType.title.copy(fontSize = 21.sp), color = Color.White)
                Spacer(Modifier.height(2.dp))
                Text(stringResource(R.string.phoneProjects_newTagline), style = ConcatType.label, color = Color.White.copy(alpha = 0.8f))
            }
        }
    }
}

/** A few presets on the move: what the library holds, seen before a project is open. */
@Composable
private fun Showcase(onClick: () -> Unit) {
    val library = Library.of(LocalContext.current)
    val shown = remember { library.bundled.groupBy { it.category }.values.let { groups -> (0 until 3).flatMap { i -> groups.mapNotNull { it.getOrNull(i) } } } }
    ReelClock()
    Column(verticalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        Row(Modifier.fillMaxWidth().padding(top = Spacing.xs), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.phoneLibrary_presets), style = ConcatType.title, color = ConcatColors.fg)
            Text("  ${library.presets.size}", style = ConcatType.label, color = ConcatColors.fgDim)
        }
        LazyRow(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            items(shown, key = { it.id }) { preset -> SmallTile(preset.card, preset.name, on = false, onClick = onClick) }
        }
    }
}

@Composable
private fun QuickAction(icon: ImageVector, label: String, modifier: Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(18.dp)
    Column(
        modifier.height(84.dp).clip(shape).background(ConcatColors.panel.copy(alpha = 0.8f)).border(1.dp, ConcatColors.line, shape)
            .clickable(onClick = onClick).padding(vertical = 10.dp, horizontal = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.SpaceBetween,
    ) {
        Box(Modifier.size(38.dp).clip(RoundedCornerShape(12.dp)).background(ConcatColors.accentSoft), contentAlignment = Alignment.Center) {
            ConcatIcon(icon, tint = ConcatColors.accent, size = 20.dp)
        }
        Text(label, style = ConcatType.caption, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun SearchField(query: String, onChange: (String) -> Unit) {
    BasicTextField(
        value = query,
        onValueChange = onChange,
        singleLine = true,
        textStyle = ConcatType.body.copy(color = ConcatColors.fg),
        cursorBrush = SolidColor(ConcatColors.accent),
        decorationBox = { field ->
            Row(
                Modifier.fillMaxWidth().height(40.dp).clip(RoundedCornerShape(Radii.md)).background(ConcatColors.launchField).padding(horizontal = Spacing.md),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ConcatIcon(ConcatIcons.Search, tint = ConcatColors.fgDim, size = 18.dp)
                Spacer(Modifier.width(Spacing.sm))
                Box(Modifier.weight(1f)) {
                    if (query.isEmpty()) Text(stringResource(R.string.start_searchProjects), style = ConcatType.body, color = ConcatColors.fgDim)
                    field()
                }
            }
        },
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ProjectTile(card: ProjectCard, onOpen: () -> Unit, onRename: () -> Unit, onDuplicate: () -> Unit, onSaveTemplate: () -> Unit, onDelete: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    val haptics = LocalHapticFeedback.current
    val project = card.info
    Column(
        Modifier.clip(RoundedCornerShape(Radii.lg)).combinedClickable(
            onClick = onOpen,
            onLongClick = {
                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                menu = true
            },
            onLongClickLabel = stringResource(R.string.trackHeader_more),
        ),
    ) {
        Box(Modifier.fillMaxWidth().aspectRatio(0.92f).clip(RoundedCornerShape(Radii.lg)).background(ConcatColors.launchPanel)) {
            if (card.thumbnail != null) {
                Image(card.thumbnail, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            } else {
                Box(
                    Modifier.fillMaxSize().background(ConcatColors.launchRaised),
                    contentAlignment = Alignment.Center,
                ) { ConcatIcon(ConcatIcons.Film, tint = Color.White.copy(alpha = 0.5f), size = 28.dp) }
            }
            card.duration?.let {
                Text(
                    secondsLabel(it),
                    style = ConcatType.badge.copy(fontFeatureSettings = "tnum"),
                    color = Color.White,
                    modifier = Modifier.align(Alignment.BottomEnd).padding(Spacing.sm)
                        .clip(RoundedCornerShape(Radii.xs)).background(Color.Black.copy(alpha = 0.6f)).padding(horizontal = 5.dp, vertical = 2.dp),
                )
            }
            Text(
                Formatter.formatShortFileSize(LocalContext.current, card.bytes),
                style = ConcatType.badge,
                color = Color.White.copy(alpha = 0.85f),
                modifier = Modifier.align(Alignment.TopStart).padding(Spacing.sm)
                    .clip(RoundedCornerShape(Radii.xs)).background(Color.Black.copy(alpha = 0.45f)).padding(horizontal = 5.dp, vertical = 2.dp),
            )
            Box(Modifier.align(Alignment.TopEnd)) {
                IconAction(ConcatIcons.More, stringResource(R.string.trackHeader_more), { menu = true }, tint = Color.White, size = 18.dp, box = 36.dp)
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = ConcatColors.launchRaised) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.phoneCommon_rename)) }, leadingIcon = { ConcatIcon(ConcatIcons.TextMark, size = 18.dp) }, onClick = {
                        menu = false
                        onRename()
                    })
                    DropdownMenuItem(text = { Text(stringResource(R.string.studio_duplicate)) }, leadingIcon = { ConcatIcon(ConcatIcons.Copy, size = 18.dp) }, onClick = {
                        menu = false
                        onDuplicate()
                    })
                    DropdownMenuItem(text = { Text(stringResource(R.string.phoneTemplates_saveAs)) }, leadingIcon = { ConcatIcon(ConcatIcons.Slot, size = 18.dp) }, onClick = {
                        menu = false
                        onSaveTemplate()
                    })
                    DropdownMenuItem(text = { Text(stringResource(R.string.common_delete), color = ConcatColors.danger) }, leadingIcon = { ConcatIcon(ConcatIcons.Trash, tint = ConcatColors.danger, size = 18.dp) }, onClick = {
                        menu = false
                        onDelete()
                    })
                }
            }
        }
        Spacer(Modifier.height(6.dp))
        Text(project.name, style = ConcatType.label.copy(fontSize = ConcatType.body.fontSize), color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(horizontal = 2.dp))
        Text(openedLabel(project.openedAt), style = ConcatType.caption, color = ConcatColors.fgDim, modifier = Modifier.padding(horizontal = 2.dp, vertical = 1.dp))
    }
}

/** When it was last opened: recents give milliseconds (the in-memory engine) or seconds (the engine). */
private fun openedLabel(openedAt: Long): String {
    if (openedAt <= 0) return ""
    val ms = if (openedAt < 100_000_000_000L) openedAt * 1000 else openedAt
    return DateUtils.getRelativeTimeSpanString(ms, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString()
}

@Composable
private fun NewProjectDialog(onDismiss: () -> Unit, onCreate: (String, Aspect, Int) -> Unit) {
    // A name of its own by default: a second "Untitled" would be refused as a folder that exists.
    val initial = stringResource(R.string.phoneProjects_defaultName, SimpleDateFormat("MMM d HH.mm", Locale.getDefault()).format(Date()))
    val untitled = stringResource(R.string.phoneProjects_untitled)
    var name by remember { mutableStateOf(initial) }
    var aspect by remember { mutableStateOf(Aspect.entries.firstOrNull { it.name == AppSettings.newAspect } ?: Aspect.Portrait) }
    var rate by remember { mutableStateOf(AppSettings.newRate) }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = ConcatColors.launchRaised,
        title = { Text(stringResource(R.string.start_newProject), style = ConcatType.title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(Spacing.md)) {
                OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true, label = { Text(stringResource(R.string.common_name)) })
                Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    for (option in Aspect.entries) {
                        ChoiceChip(option.label, selected = aspect == option, onClick = { aspect = option })
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    for (option in listOf(24, 30, 60)) ChoiceChip("$option fps", selected = rate == option, onClick = { rate = option })
                }
            }
        },
        confirmButton = { TextButton(onClick = { onCreate(name.ifBlank { untitled }, aspect, rate) }) { Text(stringResource(R.string.start_create)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.common_cancel)) } },
    )
}

@Composable
private fun NameDialog(title: String, current: String, action: String, onDismiss: () -> Unit, onDone: (String) -> Unit) {
    var name by remember { mutableStateOf(current) }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = ConcatColors.launchRaised,
        title = { Text(title, style = ConcatType.title) },
        text = { OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true) },
        confirmButton = { TextButton(onClick = { onDone(name) }, enabled = name.isNotBlank()) { Text(action) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.common_cancel)) } },
    )
}
