// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.projects

import android.app.Application
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.text.format.DateUtils
import android.text.format.Formatter
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import app.concat.editor.R
import app.concat.editor.api.ProjectInfo
import app.concat.editor.concat
import app.concat.editor.settings.AppSettings
import app.concat.editor.storage.ProjectSize
import app.concat.editor.storage.folderFor
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.editor.Library
import app.concat.editor.ui.editor.ReelClock
import app.concat.editor.ui.editor.SmallTile
import app.concat.editor.ui.glass.AlertDialog
import app.concat.editor.ui.glass.Backdrop
import app.concat.editor.ui.glass.DropdownMenu
import app.concat.editor.ui.glass.Glasses
import app.concat.editor.ui.glass.OutlinedTextField
import app.concat.editor.ui.glass.TextButton
import app.concat.editor.ui.glass.backdropSource
import app.concat.editor.ui.glass.givesWay
import app.concat.editor.ui.glass.glass
import app.concat.editor.ui.glass.gloss
import app.concat.editor.ui.glass.rememberBackdrop
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.secondsLabel
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Glow
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import app.concat.editor.ui.theme.nightLights
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** One project's card: its recents entry, its frame and its length when the editor left them, and, once it is known, what it takes on the phone with the videos it uses. */
data class ProjectCard(
    val info: ProjectInfo,
    val thumbnail: ImageBitmap?,
    val duration: Double?,
    val size: ProjectSize? = null,
    /** The frame at a few pixels: drawn large, it is the blur its name lies on. */
    val soft: ImageBitmap? = null,
    /** When the frame and the length were written: one not written since is not read again. */
    val stamp: Long = 0,
) {
    val bytes: Long? get() = size?.whole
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
private const val SOFT = 14

class ProjectsViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application.concat
    private val _ui = MutableStateFlow(ProjectsUi())
    val ui: StateFlow<ProjectsUi> = _ui

    fun reload() {
        viewModelScope.launch {
            try {
                val list = app.api.listProjects()
                val cards = withContext(Dispatchers.IO) {
                    val before = _ui.value.projects.associateBy { it.info.path }
                    list.filter { File(it.path).isDirectory }
                        .map { info -> async { card(info, before[info.path]) } }.awaitAll()
                }
                _ui.update { it.copy(projects = cards, loading = false, fake = app.api.engine.isFake) }
                weigh()
            } catch (error: Exception) {
                _ui.update { it.copy(loading = false, message = error.message) }
            }
        }
    }

    /** Each project's whole size, once every project is looked through: after the cards are up, since it reads every folder. */
    private suspend fun weigh() {
        val sizes = try {
            val survey = app.storage.survey()
            withContext(Dispatchers.IO) { survey.sizes.associateBy { it.folder.path } }
        } catch (error: CancellationException) {
            throw error
        } catch (_: Exception) {
            return
        }
        _ui.update { ui -> ui.copy(projects = ui.projects.map { it.copy(size = sizes[it.info.path] ?: it.size) }) }
    }

    /** The frame the editor left in the folder; the in-memory engine paints one on asking. [before] is the card as it was. */
    private suspend fun card(info: ProjectInfo, before: ProjectCard?): ProjectCard {
        val folder = File(info.path)
        val thumb = File(folder, THUMBNAIL)
        val stamp = thumb.lastModified() * 31 + File(folder, CARD).lastModified()
        if (before != null && before.stamp == stamp && stamp != 0L) return before.copy(info = info)
        if (!thumb.exists() && app.api.engine.isFake) {
            try {
                app.api.previewFrameTo(info.path, 0.5, thumb.absolutePath, 270, (270.0 * info.height / info.width.coerceAtLeast(1)).toInt())
            } catch (_: Exception) {
            }
        }
        val image = if (thumb.exists()) {
            try {
                BitmapFactory.decodeFile(thumb.absolutePath)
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
        val soft = image?.let { Bitmap.createScaledBitmap(it, SOFT, (SOFT * it.height / it.width).coerceIn(1, SOFT * 4), true) }
        return ProjectCard(info, image?.asImageBitmap(), duration, before?.size, soft?.asImageBitmap(), stamp)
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
                try {
                    app.api.rename(project.path, name.trim())
                } finally {
                    app.api.close(project.path, save = false)
                }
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
                val target = withContext(Dispatchers.IO) { folderFor(source.parentFile, name) }
                try {
                    withContext(Dispatchers.IO) { source.copyRecursively(target, overwrite = false) }
                    app.api.open(target.absolutePath)
                    try {
                        app.api.rename(target.absolutePath, name)
                    } finally {
                        app.api.close(target.absolutePath, save = false)
                    }
                } catch (error: Exception) {
                    // Half a copy - the phone is full - is not left to take up room.
                    withContext(NonCancellable + Dispatchers.IO) { target.deleteRecursively() }
                    throw error
                }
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
 * Home: the last project to go on with, quick actions, and the others as a
 * grid of cards, all sliding under the dock at the foot, whose plus starts
 * a new one. A long press on a card renames, duplicates or deletes it.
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
    val latest = ui.projects.maxByOrNull { it.info.openedAt }.takeIf { !searching }
    val shown = ui.projects.filter { it !== latest && (query.isBlank() || it.info.name.contains(query.trim(), ignoreCase = true)) }
    val backdrop = rememberBackdrop()
    val grid = rememberLazyGridState()
    val scope = rememberCoroutineScope()
    val edges = WindowInsets.safeDrawing.asPaddingValues()
    val side = LocalLayoutDirection.current

    @Composable
    fun Tile(card: ProjectCard, large: Boolean) = ProjectTile(
        card, large,
        onOpen = { onOpen(card.info.path, null) },
        onRename = { renaming = card.info },
        onDuplicate = { model.duplicate(card.info) },
        onSaveTemplate = { model.saveTemplate(card.info) },
        onDelete = { deleting = card.info },
    )

    Box(Modifier.fillMaxSize().nightLights()) {
        LazyVerticalGrid(
            columns = GridCells.Adaptive(150.dp),
            state = grid,
            modifier = Modifier.fillMaxSize().backdropSource(backdrop),
            contentPadding = PaddingValues(
                start = Spacing.lg + edges.calculateStartPadding(side),
                end = Spacing.lg + edges.calculateEndPadding(side),
                top = Spacing.lg + edges.calculateTopPadding(),
                bottom = DOCK + Spacing.xxl + edges.calculateBottomPadding(),
            ),
            horizontalArrangement = Arrangement.spacedBy(Spacing.md),
            verticalArrangement = Arrangement.spacedBy(Spacing.md),
        ) {
            item(span = { GridItemSpan(maxLineSpan) }) {
                Column {
                    Text("OverFlow", style = ConcatType.display.copy(brush = Brush.linearGradient(listOf(ConcatColors.fgHot, ConcatColors.accentHover)), fontSize = 34.sp))
                    if (ui.fake) {
                        Text(stringResource(R.string.phoneProjects_inMemory), style = ConcatType.caption, color = ConcatColors.fgDim)
                    }
                }
            }
            if (latest != null) {
                item(key = "latest", span = { GridItemSpan(maxLineSpan) }) { Tile(latest, large = true) }
            } else if (!ui.loading && ui.projects.isEmpty()) {
                item(span = { GridItemSpan(maxLineSpan) }) { NewProjectCard { creating = "" } }
            }
            item(span = { GridItemSpan(maxLineSpan) }) {
                Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    QuickAction(ConcatIcons.Wand, stringResource(R.string.beats_title), Modifier.weight(1f)) { creating = "beats" }
                    QuickAction(ConcatIcons.Sparkle, stringResource(R.string.phoneAi_title), Modifier.weight(1f)) { creating = "ai" }
                    QuickAction(ConcatIcons.Rows, stringResource(R.string.captions_captions), Modifier.weight(1f)) { creating = "captions" }
                    QuickAction(ConcatIcons.Slot, stringResource(R.string.mediaPane_templates), Modifier.weight(1f)) { templates = true }
                }
            }
            item(span = { GridItemSpan(maxLineSpan) }) { Showcase { creating = "presets" } }
            // One project is the large card already.
            if (latest == null || shown.isNotEmpty()) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Row(Modifier.padding(top = Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
                        Text(stringResource(R.string.phoneProjects_projects), style = ConcatType.title.copy(fontSize = 20.sp), color = ConcatColors.fg)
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
            }
            if (searching) {
                item(span = { GridItemSpan(maxLineSpan) }) { SearchField(query) { query = it } }
            }
            if (!ui.loading && shown.isEmpty() && latest == null) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Text(
                        if (ui.projects.isEmpty()) stringResource(R.string.phoneProjects_none) else stringResource(R.string.phoneProjects_noMatch, query),
                        style = ConcatType.body,
                        color = ConcatColors.fgMuted,
                        modifier = Modifier.padding(vertical = Spacing.xl),
                    )
                }
            }
            items(shown, key = { it.info.path }) { card -> Tile(card, large = false) }
        }
        HomeDock(
            backdrop,
            onHome = { scope.launch { grid.animateScrollToItem(0) } },
            onNew = { creating = "" },
            onSettings = onSettings,
            modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = edges.calculateBottomPadding() + Spacing.md).padding(horizontal = Spacing.xl),
        )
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
            confirmButton = { TextButton(onClick = model::dismissMessage) { Text(stringResource(R.string.phoneCommon_ok)) } },
            text = { Text(message) },
        )
    }
}

private val DOCK = 64.dp

/** Home's glass: where one is, a new project in the middle, and Settings. */
@Composable
private fun HomeDock(backdrop: Backdrop, onHome: () -> Unit, onNew: () -> Unit, onSettings: () -> Unit, modifier: Modifier) {
    Row(
        modifier.widthIn(max = 360.dp).fillMaxWidth().height(DOCK).glass(CircleShape, over = backdrop).padding(horizontal = Spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        DockItem(ConcatIcons.Film, stringResource(R.string.phoneProjects_projects), on = true, Modifier.weight(1f), onHome)
        val touches = remember { MutableInteractionSource() }
        Box(
            Modifier.width(76.dp).height(48.dp).givesWay(touches).clip(CircleShape).background(Glow.button).gloss(CircleShape, 0.6f)
                .clickable(touches, ripple(color = Color.White), role = Role.Button, onClick = onNew),
            contentAlignment = Alignment.Center,
        ) { ConcatIcon(ConcatIcons.Plus, tint = Color.White, size = 26.dp, label = stringResource(R.string.start_newProject)) }
        DockItem(ConcatIcons.Settings, stringResource(R.string.common_settings), on = false, Modifier.weight(1f), onSettings)
    }
}

@Composable
private fun DockItem(icon: ImageVector, label: String, on: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val touches = remember { MutableInteractionSource() }
    Column(
        modifier.height(52.dp).givesWay(touches).clip(CircleShape).clickable(touches, ripple(color = Color.White), role = Role.Button, onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        ConcatIcon(icon, tint = if (on) ConcatColors.accentHover else ConcatColors.fg, size = 21.dp)
        Spacer(Modifier.height(3.dp))
        Text(label, style = ConcatType.badge, color = if (on) ConcatColors.accentHover else ConcatColors.fgMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun NewProjectCard(onClick: () -> Unit) {
    val shape = RoundedCornerShape(Radii.xl)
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
            Text(stringResource(R.string.phoneLibrary_presets), style = ConcatType.title.copy(fontSize = 20.sp), color = ConcatColors.fg)
            Text("  ${library.presets.size}", style = ConcatType.label, color = ConcatColors.fgDim)
        }
        LazyRow(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            items(shown, key = { it.id }) { preset -> SmallTile(preset.card, preset.name, on = false, onClick = onClick) }
        }
    }
}

@Composable
private fun QuickAction(icon: ImageVector, label: String, modifier: Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(Radii.lg)
    Column(
        modifier.height(84.dp).clip(shape).background(ConcatColors.panel).gloss(shape, 0.22f)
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
                Modifier.fillMaxWidth().height(44.dp).clip(CircleShape).background(ConcatColors.launchField).padding(horizontal = Spacing.md),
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

/** A project: its frame, with its name on a plate of the same frame gone soft. The [large] one is the last, to go on with. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ProjectTile(card: ProjectCard, large: Boolean, onOpen: () -> Unit, onRename: () -> Unit, onDuplicate: () -> Unit, onSaveTemplate: () -> Unit, onDelete: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    val haptics = LocalHapticFeedback.current
    val touches = remember { MutableInteractionSource() }
    val project = card.info
    val shape = RoundedCornerShape(if (large) Radii.glass else Radii.xl)
    // The large one runs the screen's width: on a wide screen it is held to half its height.
    val screen = LocalConfiguration.current
    val ratio = if (large) maxOf(1.45f, screen.screenWidthDp / (screen.screenHeightDp * 0.5f)) else 0.82f
    Box(
        Modifier.fillMaxWidth().aspectRatio(ratio).givesWay(touches, 0.97f).clip(shape).background(ConcatColors.launchRaised)
            .combinedClickable(
                touches, ripple(color = Color.White),
                onClick = onOpen,
                onLongClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    menu = true
                },
                onLongClickLabel = stringResource(R.string.trackHeader_more),
            ),
    ) {
        if (card.thumbnail != null) {
            Image(card.thumbnail, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        } else {
            ConcatIcon(ConcatIcons.Film, tint = Color.White.copy(alpha = 0.4f), size = 30.dp, modifier = Modifier.align(Alignment.Center).padding(bottom = 40.dp))
        }
        // The frame's own rim, so a dark one does not melt into the page.
        Box(Modifier.fillMaxSize().gloss(shape, 0.3f))
        val facts = listOfNotNull(card.duration?.let(::secondsLabel), card.bytes?.let { Formatter.formatShortFileSize(LocalContext.current, it) }).joinToString("  ")
        if (facts.isNotEmpty()) Text(
            facts,
            style = ConcatType.badge.copy(fontFeatureSettings = "tnum"),
            color = Color.White,
            modifier = Modifier.align(Alignment.TopStart).padding(Spacing.md).clip(CircleShape).background(Color.Black.copy(alpha = 0.5f)).padding(horizontal = 8.dp, vertical = 4.dp),
        )
        Row(
            Modifier.align(Alignment.BottomCenter).padding(PLATE).fillMaxWidth()
                .softPlate(card.soft, ratio, RoundedCornerShape((if (large) Radii.glass else Radii.xl) - PLATE)).padding(start = if (large) Spacing.lg else Spacing.md, end = Spacing.xs, top = Spacing.sm, bottom = Spacing.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                if (large) Text(stringResource(R.string.phoneProjects_continue), style = ConcatType.caption, color = Color.White.copy(alpha = 0.8f), maxLines = 1)
                Text(project.name, style = if (large) ConcatType.title else ConcatType.label.copy(fontSize = 13.sp), color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(openedLabel(project.openedAt), style = ConcatType.badge, color = Color.White.copy(alpha = 0.72f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Box {
                IconAction(ConcatIcons.More, stringResource(R.string.trackHeader_more), { menu = true }, tint = Color.White, size = 18.dp, box = if (large) 40.dp else 32.dp)
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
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
    }
}

/** From a name's plate to its card's sides. */
private val PLATE = 6.dp

/** The card's own frame behind its name, as if through frosted glass: [soft] drawn where the full frame lies, a few pixels made large. */
private fun Modifier.softPlate(soft: ImageBitmap?, ratio: Float, shape: Shape): Modifier = clip(shape).drawBehind {
    val gap = PLATE.toPx()
    val card = Size(size.width + 2 * gap, (size.width + 2 * gap) / ratio)
    if (soft != null) {
        // As ContentScale.Crop lays the frame itself.
        val scale = maxOf(card.width / soft.width, card.height / soft.height)
        val laid = Size(soft.width * scale, soft.height * scale)
        val left = (card.width - laid.width) / 2 - gap
        val top = (card.height - laid.height) / 2 - (card.height - gap - size.height)
        drawImage(
            soft,
            dstOffset = IntOffset(left.roundToInt(), top.roundToInt()),
            dstSize = IntSize(laid.width.roundToInt(), laid.height.roundToInt()),
            filterQuality = FilterQuality.Medium,
        )
    }
    drawRect(Glasses.regular.tint)
    drawRect(Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.16f), Color.White.copy(alpha = 0.03f))))
}.gloss(shape, 0.3f)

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
        title = { Text(title, style = ConcatType.title) },
        text = { OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true) },
        confirmButton = { TextButton(onClick = { onDone(name) }, enabled = name.isNotBlank()) { Text(action) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.common_cancel)) } },
    )
}
