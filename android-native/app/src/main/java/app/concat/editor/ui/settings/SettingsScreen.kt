// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.settings

import android.app.Activity
import android.app.Application
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import app.concat.editor.BuildConfig
import app.concat.editor.R
import app.concat.editor.ai.Accounts
import app.concat.editor.ai.ConnectDialog
import app.concat.editor.ai.LocalModel
import app.concat.editor.ai.LocalModels
import app.concat.editor.ai.LocalState
import app.concat.editor.ai.Provider
import app.concat.editor.api.ModelInfo
import app.concat.editor.api.VersionInfo
import app.concat.editor.concat
import app.concat.editor.export.EXPORT_RATES
import app.concat.editor.export.EXPORT_SIDES
import app.concat.editor.export.ExportChoice
import app.concat.editor.export.ExportQuality
import app.concat.editor.models.sizeLabel
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.Palette
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.GlassIconButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.editor.ModelFacts
import app.concat.editor.ui.editor.STYLES
import app.concat.editor.ui.editor.StyleStore
import app.concat.editor.ui.editor.QUALITIES
import app.concat.editor.ui.editor.Section
import app.concat.editor.ui.editor.movedTool
import app.concat.editor.ui.editor.orderedTools
import app.concat.editor.ui.glass.AlertDialog
import app.concat.editor.ui.glass.GlassChoice
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.OutlinedButton
import app.concat.editor.ui.glass.Switch
import app.concat.editor.ui.glass.TextButton
import app.concat.editor.ui.glass.backdropSource
import app.concat.editor.ui.glass.gloss
import app.concat.editor.ui.glass.rememberBackdrop
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.projects.Aspect
import app.concat.editor.ui.storage.StoragePage
import app.concat.editor.ui.theme.COLOUR_THEMES
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Glow
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import app.concat.editor.ui.theme.nightLights
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class SettingsViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application.concat
    val models = app.models
    val fake get() = app.api.engine.isFake
    private val _version = MutableStateFlow<VersionInfo?>(null)
    val version: StateFlow<VersionInfo?> = _version

    fun load() {
        models.refresh()
        viewModelScope.launch {
            _version.value = try {
                app.api.version()
            } catch (_: Exception) {
                null
            }
        }
    }
}

/** Settings' pages: the first lists the others. */
private enum class Page(val title: Int, val icon: ImageVector) {
    Root(R.string.common_settings, ConcatIcons.Settings),
    Ai(R.string.phoneSettings_ai, ConcatIcons.Sparkle),
    Look(R.string.phoneSettings_look, ConcatIcons.Brush),
    Editing(R.string.phoneSettings_editing, ConcatIcons.Wand),
    Tools(R.string.phoneSettings_tools, ConcatIcons.Rows),
    Export(R.string.common_export, ConcatIcons.Export),
    Models(R.string.phoneSettings_models, ConcatIcons.Mic),
    Storage(R.string.phoneStorage_title, ConcatIcons.Folder),
    About(R.string.settings_about, ConcatIcons.Info),
}

/** Settings: a page for each thing that can be set, what it is set to in a line under its name. */
@Composable
fun SettingsScreen(onBack: () -> Unit, start: String? = null, model: SettingsViewModel = viewModel()) {
    val models by model.models.state.collectAsStateWithLifecycle()
    var page by rememberSaveable { mutableStateOf(Page.entries.firstOrNull { it.name == start } ?: Page.Root) }
    var deleting by remember { mutableStateOf<ModelInfo?>(null) }
    val accounts = Accounts.of(LocalContext.current)
    LaunchedEffect(Unit) {
        model.load()
        withContext(Dispatchers.IO) { accounts.refresh() }
    }
    fun back() {
        if (page == Page.Root) onBack() else page = Page.Root
    }
    BackHandler(onBack = ::back)

    val backdrop = rememberBackdrop()
    val edges = WindowInsets.safeDrawing.asPaddingValues()
    val side = LocalLayoutDirection.current
    // Another page starts from its top.
    val list = remember(page) { LazyListState() }
    Box(Modifier.fillMaxSize().nightLights()) {
        LazyColumn(
            Modifier.fillMaxSize().backdropSource(backdrop),
            state = list,
            contentPadding = PaddingValues(
                start = Spacing.lg + edges.calculateStartPadding(side),
                end = Spacing.lg + edges.calculateEndPadding(side),
                top = edges.calculateTopPadding() + 64.dp,
                bottom = edges.calculateBottomPadding() + Spacing.sm,
            ),
            verticalArrangement = Arrangement.spacedBy(Spacing.md),
        ) {
            item { Text(stringResource(page.title), style = ConcatType.display.copy(fontSize = 30.sp), color = ConcatColors.fg, modifier = Modifier.padding(bottom = Spacing.xs)) }
            when (page) {
                Page.Root -> {
                    item {
                        Group {
                            for ((i, one) in listOf(Page.Ai, Page.Look, Page.Editing, Page.Tools, Page.Export, Page.Models, Page.Storage, Page.About).withIndex()) {
                                if (i > 0) Rule()
                                PageRow(one.icon, stringResource(one.title), summary(one, accounts)) { page = one }
                            }
                        }
                    }
                }
                Page.Ai -> {
                    item { Note(stringResource(R.string.phoneAi_connectNote)) }
                    items(Provider.online, key = { it.id }) { AccountCard(accounts, it) }
                    item { Heading(stringResource(R.string.phoneLocal_title)) }
                    item { Note(stringResource(R.string.phoneLocal_about)) }
                    items(LocalModels.all, key = { it.id }) { LocalCard(accounts, it) }
                    item { LocalRunsOn() }
                }
                Page.Look -> item { LookPage() }
                Page.Editing -> item { EditingPage() }
                Page.Tools -> item { ToolsPage() }
                Page.Export -> item { ExportPage() }
                Page.Models -> {
                    item { Heading(stringResource(R.string.phoneSettings_captionsModels)) }
                    items(models.info.transcribers, key = { "t-${it.id}" }) { info ->
                        ModelRow(info, models.downloads[info.id]?.fraction, onDownload = { model.models.download(info) }, onDelete = { deleting = info })
                    }
                    item { Heading(stringResource(R.string.phoneSettings_readAloudModels)) }
                    items(models.info.speech, key = { "s-${it.id}" }) { info ->
                        ModelRow(info, models.downloads[info.id]?.fraction, onDownload = { model.models.download(info) }, onDelete = { deleting = info })
                    }
                    if (!models.loaded) item { Text(stringResource(R.string.phoneCommon_loading), color = Palette.muted, fontSize = 12.sp) }
                }
                Page.Storage -> item { StoragePage() }
                Page.About -> item { AboutPage(model) }
            }
            item { Spacer(Modifier.height(24.dp)) }
        }
        GlassIconButton(
            ConcatIcons.ChevronLeft, stringResource(R.string.phoneCommon_back), ::back,
            Modifier.padding(start = Spacing.md + edges.calculateStartPadding(side), top = Spacing.sm + edges.calculateTopPadding()),
            over = backdrop,
        )
    }

    deleting?.let { info ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            confirmButton = {
                TextButton(onClick = {
                    model.models.delete(info)
                    deleting = null
                }) { Text(stringResource(R.string.common_delete)) }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.phoneSettings_keep)) } },
            text = { Text(stringResource(R.string.phoneSettings_deleteModel, info.label, sizeLabel(info.sizeBytes))) },
        )
    }
    models.error?.let { message ->
        AlertDialog(
            onDismissRequest = model.models::dismissError,
            confirmButton = { TextButton(onClick = model.models::dismissError) { Text(stringResource(R.string.phoneCommon_ok)) } },
            text = { Text(message) },
        )
    }
}

@Composable
private fun summary(page: Page, accounts: Accounts): String = when (page) {
    Page.Ai -> accounts.connected.joinToString { it.title }.ifEmpty { stringResource(R.string.phoneSettings_nothingConnected) }
    Page.Look -> COLOUR_THEMES.firstOrNull { it.id == AppSettings.theme }?.name.orEmpty()
    Page.Editing -> "${AppSettings.newRate} fps, ${AppSettings.beatStyle}"
    Page.Tools -> stringResource(R.string.phoneSettings_toolsNote)
    Page.Export -> LocalContext.current.concat.exports.lastChoice.let { choice -> "${EXPORT_SIDES.firstOrNull { it.first == choice.shortSide }?.second ?: choice.shortSide}, ${choice.fps?.let { "$it fps" } ?: stringResource(R.string.export_asTheTimeline)}" }
    Page.Models -> stringResource(R.string.phoneSettings_modelsNote)
    Page.Storage -> stringResource(R.string.phoneStorage_note)
    else -> "OverFlow ${BuildConfig.VERSION_NAME}"
}

@Composable
private fun Group(content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(Radii.xl)
    Column(Modifier.fillMaxWidth().clip(shape).background(ConcatColors.panel).gloss(shape, 0.2f), content = content)
}

@Composable
private fun Rule(from: Dp = 62.dp) = Box(Modifier.fillMaxWidth().padding(start = from).height(1.dp).background(ConcatColors.line))

@Composable
private fun Note(text: String) = Text(text, style = ConcatType.label, color = ConcatColors.fgMuted)

@Composable
private fun PageRow(icon: ImageVector, title: String, note: String, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 12.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(38.dp).clip(RoundedCornerShape(12.dp)).background(Glow.button), contentAlignment = Alignment.Center) { ConcatIcon(icon, tint = Color.White, size = 20.dp) }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = ConcatType.heading, color = ConcatColors.fg)
            Text(note, style = ConcatType.caption, color = ConcatColors.fgDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        ConcatIcon(ConcatIcons.ChevronRight, tint = ConcatColors.fgDim, size = 18.dp)
    }
}

/** A switch with its name and what it does. */
@Composable
private fun SwitchRow(title: String, note: String?, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().clickable { onChange(!on) }.padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, style = ConcatType.heading, color = ConcatColors.fg)
            if (note != null) Text(note, style = ConcatType.caption, color = ConcatColors.fgDim)
        }
        Switch(checked = on, onCheckedChange = onChange)
    }
}

/** One of a few, as chips under a name. */
@Composable
private fun <T> PickRow(title: String, options: List<T>, picked: T, label: @Composable (T) -> String, onPick: (T) -> Unit) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(title, style = ConcatType.heading, color = ConcatColors.fg)
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for (option in options) ChoiceChip(label(option), picked == option, { onPick(option) })
        }
    }
}

/** A service: connected or not, its model, and its key put in, tried or taken off. */
@Composable
private fun AccountCard(accounts: Accounts, provider: Provider) {
    var connecting by remember { mutableStateOf(false) }
    val on = provider in accounts.connected
    val answers = on && accounts.provider == provider
    Group {
        Row(Modifier.fillMaxWidth().padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier.size(38.dp).clip(RoundedCornerShape(12.dp)).background(if (on) Glow.button else SolidColor(ConcatColors.raised)),
                contentAlignment = Alignment.Center,
            ) { Text(when (provider) { Provider.Claude -> "C"; Provider.OpenAi -> "GPT"; Provider.Gemini -> "G"; else -> "+" }, style = ConcatType.title, color = Color.White) }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(provider.title, style = ConcatType.heading, color = ConcatColors.fg)
                Text(
                    stringResource(
                        when {
                            answers -> R.string.phoneAi_answers
                            on -> R.string.phoneAi_connected
                            provider == Provider.Other -> R.string.phoneAi_otherNote
                            else -> R.string.phoneAi_notConnected
                        },
                    ),
                    style = ConcatType.caption, color = if (on) ConcatColors.green else ConcatColors.fgDim,
                )
            }
            GhostButton(stringResource(if (on) R.string.phoneEditor_change else R.string.phoneAi_connectShort), { connecting = true }, height = 34.dp)
        }
        if (on) {
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 14.dp, end = 14.dp, bottom = 14.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (!answers) ChoiceChip(stringResource(R.string.phoneAi_use), false, { accounts.choose(provider) })
                val held = accounts.picked[provider].orEmpty()
                val names = (provider.models.map { it.first } + held + accounts.offered[provider].orEmpty()).filter { it.isNotEmpty() }.distinct()
                for (id in names.take(40)) ChoiceChip(accounts.modelName(provider, id), held == id, { accounts.chooseModel(provider, id) })
            }
        }
    }
    if (connecting) ConnectDialog(accounts, provider, onDismiss = { connecting = false })
}

/** A model for the phone: what it takes, and its download, use and removal. */
@Composable
private fun LocalCard(accounts: Accounts, model: LocalModel) {
    val context = LocalContext.current
    val states by LocalModels.states.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { withContext(Dispatchers.IO) { LocalModels.refresh(context) } }
    val state = states[model.id] ?: LocalState.Absent
    val unfit = remember(state) { LocalModels.unfit(context, model) }
    val answers = state == LocalState.Ready && accounts.provider == Provider.Local && accounts.model == model.id
    Group {
        Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(model.name, style = ConcatType.heading, color = ConcatColors.fg)
                    Text(
                        when {
                            answers -> stringResource(R.string.phoneAi_answers)
                            state == LocalState.Ready -> stringResource(R.string.phoneSettings_ready)
                            else -> stringResource(R.string.phoneLocal_needs, sizeLabel(model.bytes), "%.0f".format(model.needsMemory / 0.9e9))
                        },
                        style = ConcatType.caption, color = if (state == LocalState.Ready) ConcatColors.green else ConcatColors.fgDim,
                    )
                }
                when (state) {
                    is LocalState.Downloading -> GhostButton(stringResource(R.string.common_cancel), { LocalModels.cancel(context, model) }, height = 34.dp)
                    LocalState.Checking -> Unit
                    LocalState.Ready -> GhostButton(stringResource(R.string.common_delete), { LocalModels.delete(context, model) }, height = 34.dp)
                    else -> GhostButton(stringResource(R.string.settings_download), { LocalModels.download(context, model) }, enabled = unfit == null, height = 34.dp)
                }
            }
            when (state) {
                is LocalState.Downloading -> {
                    LinearProgressIndicator(progress = { state.fraction }, modifier = Modifier.fillMaxWidth())
                    Text("${(state.fraction * 100).toInt()}%. ${stringResource(R.string.phoneLocal_background)}", style = ConcatType.caption, color = ConcatColors.fgDim)
                }
                LocalState.Checking -> Text(stringResource(R.string.phoneLocal_checking), style = ConcatType.caption, color = ConcatColors.fgDim)
                is LocalState.Failed -> Text(state.why, style = ConcatType.caption, color = ConcatColors.warn)
                LocalState.Ready -> if (!answers) {
                    ChoiceChip(stringResource(R.string.phoneAi_use), false, {
                        accounts.chooseModel(Provider.Local, model.id)
                        accounts.choose(Provider.Local)
                    })
                }
                LocalState.Absent -> unfit?.let { Text(it, style = ConcatType.caption, color = ConcatColors.warn) }
            }
        }
    }
}

/** What a model on the phone runs on. */
@Composable
private fun LocalRunsOn() {
    val context = LocalContext.current
    var processor by remember { mutableStateOf(LocalModels.onProcessor(context)) }
    Group {
        PickRow(stringResource(R.string.phoneLocal_runsOn), listOf(false, true), processor, { stringResource(if (it) R.string.phoneLocal_processor else R.string.phoneLocal_graphics) }) {
            processor = it
            LocalModels.useProcessor(context, it)
        }
    }
}

@Composable
private fun LookPage() {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Group {
            Text(stringResource(R.string.phoneSettings_theme), style = ConcatType.heading, color = ConcatColors.fg, modifier = Modifier.padding(start = 14.dp, top = 12.dp))
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                for (one in COLOUR_THEMES) {
                    val on = AppSettings.theme == one.id
                    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.clickable { AppSettings.theme = one.id }) {
                        Box(
                            Modifier.size(54.dp).clip(RoundedCornerShape(16.dp)).background(Brush.linearGradient(listOf(one.first, one.second)))
                                .border(if (on) 3.dp else 1.dp, if (on) ConcatColors.fgHot else ConcatColors.line, RoundedCornerShape(16.dp)),
                            contentAlignment = Alignment.Center,
                        ) { Box(Modifier.size(18.dp).clip(CircleShape).background(one.accent)) }
                        Spacer(Modifier.height(4.dp))
                        Text(one.name, style = ConcatType.caption, color = if (on) ConcatColors.accent else ConcatColors.fgMuted)
                    }
                }
            }
        }
        LanguageRow()
        if (Build.VERSION.SDK_INT >= 31) {
            Group {
                PickRow(
                    stringResource(R.string.phoneSettings_glass), GlassChoice.entries, GlassChoice.entries.getOrElse(AppSettings.glass) { GlassChoice.Auto },
                    { stringResource(when (it) { GlassChoice.Auto -> R.string.phoneSettings_glassAuto; GlassChoice.Full -> R.string.phoneSettings_glassFull; GlassChoice.Plain -> R.string.phoneSettings_glassPlain }) },
                ) { AppSettings.glass = it.ordinal }
                Text(stringResource(R.string.phoneSettings_glassNote), style = ConcatType.caption, color = ConcatColors.fgDim, modifier = Modifier.padding(start = 14.dp, end = 14.dp, bottom = Spacing.md))
            }
        }
        Group {
            SwitchRow(stringResource(R.string.phoneSettings_moving), stringResource(R.string.phoneSettings_movingNote), AppSettings.movingCards) { AppSettings.movingCards = it }
            Rule(14.dp)
            SwitchRow(stringResource(R.string.phoneSettings_large), null, AppSettings.largeCards) { AppSettings.largeCards = it }
            Rule(14.dp)
            SwitchRow(stringResource(R.string.phoneSettings_haptics), null, AppSettings.haptics) { AppSettings.haptics = it }
        }
    }
}

@Composable
private fun EditingPage() {
    val own = StyleStore.own(LocalContext.current).map { it.name }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Group {
            PickRow(stringResource(R.string.phoneSettings_newAspect), Aspect.entries, Aspect.entries.firstOrNull { it.name == AppSettings.newAspect } ?: Aspect.Portrait, { it.label }) { AppSettings.newAspect = it.name }
            PickRow(stringResource(R.string.phoneSettings_newRate), listOf(24, 25, 30, 50, 60), AppSettings.newRate, { "$it" }) { AppSettings.newRate = it }
            PickRow(stringResource(R.string.phonePreview_quality), listOf(1, 2, 3, 4), AppSettings.quality, { stringResource(QUALITIES[it - 1]) }) { AppSettings.quality = it }
        }
        Heading(stringResource(R.string.beats_title))
        Group {
            PickRow(stringResource(R.string.phoneSettings_style), STYLES.map { it.name } + own, AppSettings.beatStyle, { it }) { AppSettings.beatStyle = it }
            val whole = stringResource(R.string.phoneBeats_wholeSong)
            PickRow(stringResource(R.string.phoneBeats_length), listOf(0, 10, 15, 20, 30), AppSettings.beatLength, { if (it == 0) whole else "$it s" }) { AppSettings.beatLength = it }
            SwitchRow(stringResource(R.string.phoneBeats_smart), null, AppSettings.beatSmart) { AppSettings.beatSmart = it }
            SwitchRow(stringResource(R.string.phoneBeats_fill), null, AppSettings.beatFill) { AppSettings.beatFill = it }
        }
    }
}

/** The main menu's tools: their order, and which are there at all. */
@Composable
private fun ToolsPage() {
    val order = orderedTools(AppSettings.toolOrder)
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Note(stringResource(R.string.phoneSettings_toolsAbout))
        for (section in Section.entries) {
            val tools = order.filter { it.section == section }
            Heading(stringResource(section.label))
            Group {
                for ((i, tool) in tools.withIndex()) {
                    if (i > 0) Rule()
                    val shown = tool.id !in AppSettings.toolsHidden
                    fun move(by: Int) {
                        AppSettings.toolOrder = movedTool(AppSettings.toolOrder, tool.id, by)
                    }
                    Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        ConcatIcon(tool.icon, tint = if (shown) ConcatColors.accent else ConcatColors.fgDim, size = 22.dp)
                        Spacer(Modifier.width(14.dp))
                        Text(stringResource(tool.label), style = ConcatType.body, color = if (shown) ConcatColors.fg else ConcatColors.fgDim, modifier = Modifier.weight(1f))
                        IconAction(ConcatIcons.ChevronUp, stringResource(R.string.phoneLibrary_up), { move(-1) }, enabled = i > 0, size = 18.dp, box = 44.dp)
                        IconAction(ConcatIcons.ChevronDown, stringResource(R.string.phoneLibrary_down), { move(1) }, enabled = i < tools.size - 1, size = 18.dp, box = 44.dp)
                        IconAction(if (shown) ConcatIcons.Eye else ConcatIcons.EyeOff, stringResource(R.string.phoneLibrary_onOff), {
                            AppSettings.toolsHidden = if (shown) AppSettings.toolsHidden + tool.id else AppSettings.toolsHidden - tool.id
                        }, size = 20.dp, box = 44.dp, tint = if (shown) ConcatColors.fg else ConcatColors.fgDim)
                    }
                }
            }
        }
        GhostButton(stringResource(R.string.phoneCommon_reset), {
            AppSettings.toolOrder = emptyList()
            AppSettings.toolsHidden = emptySet()
        }, icon = ConcatIcons.Reset)
    }
}

@Composable
private fun ExportPage() {
    val exports = LocalContext.current.concat.exports
    var choice by remember { mutableStateOf(exports.lastChoice) }
    fun keep(next: ExportChoice) {
        choice = next
        exports.lastChoice = next
    }
    val same = stringResource(R.string.export_asTheTimeline)
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Note(stringResource(R.string.phoneSettings_exportNote))
        Group {
            PickRow(stringResource(R.string.export_resolution), EXPORT_SIDES.map { it.first }, choice.shortSide, { side -> EXPORT_SIDES.first { it.first == side }.second }) { keep(choice.copy(shortSide = it)) }
            PickRow(stringResource(R.string.common_frameRate), listOf<Int?>(null) + EXPORT_RATES, choice.fps, { it?.toString() ?: same }) { keep(choice.copy(fps = it)) }
            PickRow(stringResource(R.string.phoneExport_quality), ExportQuality.entries, choice.quality, { stringResource(it.label) }) { keep(choice.copy(quality = it)) }
        }
    }
}

@Composable
private fun AboutPage(model: SettingsViewModel) {
    val version by model.version.collectAsStateWithLifecycle()
    val context = LocalContext.current
    var copied by remember { mutableStateOf(false) }
    var noLog by remember { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Group {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                About(stringResource(R.string.phoneSettings_app), "${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})")
                // What the AGPL asks of a changed copy: whose work it is, and where its source is.
                Text("A modified version of Concat by Jareer Abdullah, AGPL-3.0. Source: github.com/kordkxx-ux/Concat", color = Palette.muted, fontSize = 12.sp)
            }
        }
        // What a bug report needs, kept off the screen: copied whole.
        GhostButton(stringResource(if (copied) R.string.phoneSettings_copied else R.string.phoneSettings_copyDetails), {
            val details = listOf(
                "OverFlow ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})",
                "Engine ${version?.concat ?: "?"}, API ${version?.apiVersion ?: "?"}" + if (model.fake) ", in memory" else "",
                "${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL}, Android ${android.os.Build.VERSION.RELEASE} (API ${android.os.Build.VERSION.SDK_INT})",
                "ABI ${android.os.Build.SUPPORTED_ABIS.firstOrNull() ?: "?"}",
            ).joinToString("\n")
            context.getSystemService(android.content.ClipboardManager::class.java)
                .setPrimaryClip(ClipData.newPlainText("OverFlow", details))
            copied = true
        }, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Copy)
        GhostButton(stringResource(R.string.phoneSettings_shareLog), { noLog = !shareLatestLog(context) }, modifier = Modifier.fillMaxWidth(), icon = ConcatIcons.Bug)
        if (noLog) Text(stringResource(R.string.phoneSettings_noLog), color = Palette.muted, fontSize = 12.sp)
    }
}

/** The app's language: the phone's own, or one of the 27 Concat speaks. */
@Composable
private fun LanguageRow() {
    val context = LocalContext.current
    val activity = context as? Activity ?: return
    val tags = stringArrayResource(R.array.concat_language_tags)
    val names = stringArrayResource(R.array.concat_language_names)
    val phone = stringResource(R.string.settings_phoneLanguage)
    var choosing by remember { mutableStateOf(false) }
    val picked = AppLanguage.picked(context)
    val shown = picked?.let { tag -> tags.indexOfFirst { it.equals(tag, ignoreCase = true) }.takeIf { it >= 0 }?.let { names[it] } } ?: phone
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.xl)).background(ConcatColors.panel).gloss(RoundedCornerShape(Radii.xl), 0.2f)
            .clickable { choosing = true }.padding(Spacing.lg),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(shown, color = Palette.text, fontSize = 14.sp, modifier = Modifier.weight(1f))
        Icon(ConcatIcons.ChevronRight, contentDescription = null, tint = Palette.muted)
    }
    if (choosing) {
        AlertDialog(
            onDismissRequest = { choosing = false },
            confirmButton = {},
            title = { Text(stringResource(R.string.settings_language)) },
            text = {
                LazyColumn {
                    item { LanguageChoice(phone, picked == null) { choosing = false; AppLanguage.pick(activity, null) } }
                    items(tags.indices.toList()) { i ->
                        LanguageChoice(names[i], picked.equals(tags[i], ignoreCase = true)) {
                            choosing = false
                            AppLanguage.pick(activity, tags[i])
                        }
                    }
                }
            },
        )
    }
}

@Composable
private fun LanguageChoice(name: String, chosen: Boolean, onClick: () -> Unit) =
    Text(
        name,
        color = if (chosen) Palette.accent else Palette.text,
        fontSize = 15.sp,
        fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Normal,
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 12.dp),
    )

@Composable
private fun Heading(text: String) =
    Text(text, color = Palette.muted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(top = 16.dp, bottom = 4.dp))

@Composable
private fun About(label: String, value: String) {
    Row {
        Text(label, color = Palette.muted, fontSize = 13.sp, modifier = Modifier.width(88.dp))
        Text(value, color = Palette.text, fontSize = 13.sp)
    }
}

@Composable
private fun ModelRow(info: ModelInfo, progress: Float?, onDownload: () -> Unit, onDelete: () -> Unit) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.lg)).background(ConcatColors.panel).gloss(RoundedCornerShape(Radii.lg), 0.2f).padding(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(info.label, color = Palette.text, fontWeight = FontWeight.Medium)
                ModelFacts(info)
            }
            when {
                progress != null -> Text("${(progress * 100).toInt()}%", color = Palette.accent, fontSize = 12.sp)
                info.downloaded && info.sizeBytes > 0 -> OutlinedButton(onClick = onDelete) { Text(stringResource(R.string.common_delete)) }
                info.downloaded -> Text(stringResource(R.string.phoneSettings_ready), color = Palette.muted, fontSize = 12.sp)
                else -> OutlinedButton(onClick = onDownload) { Text(stringResource(R.string.settings_download)) }
            }
        }
        if (progress != null) {
            Spacer(Modifier.height(8.dp))
            LinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
        }
    }
}

/**
 * Hands this run's log - the newest file in the engine's log folder - to
 * the share sheet, for a bug report. False when there is none.
 */
private fun shareLatestLog(context: Context): Boolean {
    val folder = File(context.filesDir, "app.concat.editor/logs")
    val newest = folder.listFiles { file -> file.isFile && file.name.endsWith(".log") }
        ?.maxByOrNull { it.lastModified() }
        ?: return false
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", newest)
    val send = Intent(Intent.ACTION_SEND)
        .setType("text/plain")
        .putExtra(Intent.EXTRA_STREAM, uri)
        .putExtra(Intent.EXTRA_SUBJECT, context.getString(R.string.phoneSettings_logSubject, newest.name))
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    // The chooser reads the file too, for its preview; the grant reaches
    // it through the clip.
    send.clipData = ClipData.newRawUri(newest.name, uri)
    context.startActivity(Intent.createChooser(send, context.getString(R.string.phoneSettings_shareLog)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    return true
}
