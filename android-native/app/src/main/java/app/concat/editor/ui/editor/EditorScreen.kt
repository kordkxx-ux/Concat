// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.editor

import android.app.Activity
import android.app.Application
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.AndroidExternalSurface
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.ProjectView
import app.concat.editor.concat
import app.concat.editor.engine.Showing
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.DoneButton
import app.concat.editor.ui.components.GlassIconButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.LocalTakeBack
import app.concat.editor.ui.components.ToolButton
import app.concat.editor.ui.glass.AlertDialog
import app.concat.editor.ui.glass.Backdrop
import app.concat.editor.ui.glass.DropdownMenu
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.glass.Glasses
import app.concat.editor.ui.glass.LocalBackdrop
import app.concat.editor.ui.glass.OutlinedTextField
import app.concat.editor.ui.glass.TextButton
import app.concat.editor.ui.glass.backdropSource
import app.concat.editor.ui.glass.givesWay
import app.concat.editor.ui.glass.glass
import app.concat.editor.ui.glass.rememberBackdrop
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.shortTimecode
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Dimens
import app.concat.editor.ui.theme.Motion
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import app.concat.editor.ui.theme.nightLights
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** Which of a picture's tools show: a page of them each. */
private enum class Group(val label: Int) {
    Main(R.string.phoneTools_main),
    Edit(R.string.titleBar_edit),
    Look(R.string.common_effects),
    Move(R.string.phoneLibrary_motion),
    Sound(R.string.common_audio),
}

/** Which row of tools shows when nothing is selected. */
private enum class Menu { Root, Audio, Text }

/** A tool's options, open above the toolbar. */
private enum class Panel { Transform, Speed, Sound, Opacity, Fade, Crop, Mask, Animation, TextNew, TextEdit, Colour, Cutout, Aspect, Background, Captions, Speech, Voiceover, Stickers, Cover, Beats, Hits, Remap, Ai, Critic, HeadBump, Mixtape, Football, MotionBlur, Reframe, BeatMarks, Track, Script, CaptionList, Steady, Rig, Camera }

/** Panels that set something as it is touched, so their cross puts it all back; the others start work of their own. */
private val SETTINGS = setOf(
    Panel.Transform, Panel.Speed, Panel.Opacity, Panel.Fade, Panel.Crop, Panel.Mask, Panel.Animation, Panel.Colour, Panel.Aspect,
    Panel.Background, Panel.Stickers, Panel.Cover, Panel.Hits, Panel.Remap, Panel.HeadBump, Panel.MotionBlur, Panel.Rig, Panel.Camera,
)

/** One opening of a panel on one clip. */
private class Opening(var depth: Int)

/** The panels that belong to the selected clip, closed when it is let go. */
private val CLIP_PANELS = setOf(Panel.Transform, Panel.Speed, Panel.Opacity, Panel.Fade, Panel.Crop, Panel.Mask, Panel.Animation, Panel.TextEdit, Panel.Hits, Panel.Remap, Panel.Steady, Panel.BeatMarks, Panel.Rig, Panel.Camera)

/** The panels made to be read, which take the toolbar's place too. */
private val TALL_PANELS = setOf(Panel.Script, Panel.CaptionList)

/** One tool of the bottom toolbar. */
private class Tool(val icon: ImageVector, val label: String, val enabled: Boolean = true, val active: Boolean = false, val strong: Boolean = false, val onClick: () -> Unit)

/**
 * The editor: a top bar, the preview (at most about 42% of
 * the height: the timeline is the product), the transport, the timeline,
 * and a scrollable toolbar whose tools open their options in a panel
 * above it. [startTool] opens a panel at once ("captions", "speech").
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun EditorScreen(path: String, session: Int, onClosed: () -> Unit, startTool: String? = null) {
    val application = LocalContext.current.applicationContext as Application
    val model: EditorViewModel = viewModel(
        key = "$path#$session",
        factory = viewModelFactory { initializer { EditorViewModel(application, path) } },
    )
    // The panels' own models, one each per open project: their jobs outlive the panel.
    val captions: CaptionsViewModel = viewModel(
        key = "$path#$session#captions",
        factory = viewModelFactory { initializer { CaptionsViewModel(application, path) } },
    )
    val speech: SpeechViewModel = viewModel(
        key = "$path#$session#speech",
        factory = viewModelFactory { initializer { SpeechViewModel(application, path) } },
    )
    val voiceover: VoiceoverViewModel = viewModel(
        key = "$path#$session#voiceover",
        factory = viewModelFactory { initializer { VoiceoverViewModel(application) } },
    )
    val beats: BeatsViewModel = viewModel(
        key = "$path#$session#beats",
        factory = viewModelFactory { initializer { BeatsViewModel(application, path) } },
    )
    val marks: BeatMarksViewModel = viewModel(
        key = "$path#$session#marks",
        factory = viewModelFactory { initializer { BeatMarksViewModel(application, path) } },
    )
    val bridge: BridgeViewModel = viewModel(
        key = "$path#$session#bridge",
        factory = viewModelFactory { initializer { BridgeViewModel(application, path) } },
    )
    val steady: SteadyViewModel = viewModel(
        key = "$path#$session#steady",
        factory = viewModelFactory { initializer { SteadyViewModel(application, path) } },
    )
    LaunchedEffect(steady) { steady.watch(model) }
    val track: TrackViewModel = viewModel(
        key = "$path#$session#track",
        factory = viewModelFactory { initializer { TrackViewModel(application, path) } },
    )
    val ai: AiViewModel = viewModel(
        key = "$path#$session#ai",
        factory = viewModelFactory { initializer { AiViewModel(application, path) } },
    )
    val critic: CriticViewModel = viewModel(
        key = "$path#$session#critic",
        factory = viewModelFactory { initializer { CriticViewModel(application, path) } },
    )
    val script: ScriptViewModel = viewModel(
        key = "$path#$session#script",
        factory = viewModelFactory { initializer { ScriptViewModel(application, path) } },
    )
    val captionList: CaptionListViewModel = viewModel(
        key = "$path#$session#captionList",
        factory = viewModelFactory { initializer { CaptionListViewModel(application, path) } },
    )
    val sound: SoundViewModel = viewModel(
        key = "$path#$session#sound",
        factory = viewModelFactory { initializer { SoundViewModel(application, path) } },
    )
    val catalogue: CatalogueViewModel = viewModel(
        key = "catalogue",
        factory = viewModelFactory { initializer { CatalogueViewModel(application) } },
    )
    val ui by model.ui.collectAsStateWithLifecycle()
    val heard by marks.ui.collectAsStateWithLifecycle()
    val haptics = LocalHapticFeedback.current
    var menu by remember { mutableStateOf(Menu.Root) }
    var panel by remember {
        mutableStateOf(
            when (startTool) {
                "captions" -> Panel.Captions
                "beats" -> Panel.Beats
                "speech" -> Panel.Speech
                "ai" -> Panel.Ai
                "critic" -> Panel.Critic
                "colour" -> Panel.Colour
                "cutout" -> Panel.Cutout
                "headbump" -> Panel.HeadBump
                "mixtape" -> Panel.Mixtape
                "football" -> Panel.Football
                "motionblur" -> Panel.MotionBlur
                "reframe" -> Panel.Reframe
                "script" -> Panel.Script
                "captionlist" -> Panel.CaptionList
                "track" -> Panel.Track
                "sounds", "voice", "volume", "duck" -> Panel.Sound
                else -> null
            },
        )
    }
    var soundTab by remember {
        mutableStateOf(
            when (startTool) {
                "voice" -> SoundTab.Voice
                "volume" -> SoundTab.Volume
                "duck" -> SoundTab.Duck
                else -> SoundTab.Shelf
            },
        )
    }
    var library by remember {
        mutableStateOf(
            when (startTool) {
                "library" -> LibraryTab.Effects
                "presets" -> LibraryTab.Presets
                "transitions" -> LibraryTab.Transitions
                "layer" -> LibraryTab.Layer
                else -> null
            },
        )
    }
    var shownLibrary by remember { mutableStateOf(LibraryTab.Effects) }
    library?.let { shownLibrary = it }
    var group by remember { mutableStateOf(Group.Main) }
    var shownPanel by remember { mutableStateOf(panel) }
    if (panel != null) shownPanel = panel
    // Each opening of a panel, and how many steps there were to undo then: how far back its cross goes.
    val opening = remember(panel, ui.selected.takeIf { panel in CLIP_PANELS }) { Opening(ui.view?.undoDepth ?: 0) }
    opening.depth = minOf(opening.depth, ui.view?.undoDepth ?: 0)
    val panelOpening = remember(panel) { Any() }
    var shownOpening by remember { mutableStateOf(panelOpening) }
    if (panel != null) shownOpening = panelOpening
    /** The text studio at work, or last at work. */
    var studio by remember { mutableStateOf<TitleStudio?>(null) }
    var exporting by remember { mutableStateOf(startTool?.startsWith("export") == true) }
    var renaming by remember { mutableStateOf(false) }
    var fullscreen by remember { mutableStateOf(false) }
    var inlineEdit by remember { mutableStateOf<String?>(null) }
    // The clip whose footage a drag slides, until another is chosen.
    var slipping by remember { mutableStateOf<String?>(null) }
    var marker by remember { mutableStateOf<String?>(null) }

    // Pause when the app is covered; save when it is no longer seen.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle, model) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_PAUSE -> {
                    model.pause()
                    sound.hush()
                }
                Lifecycle.Event.ON_STOP -> model.stopped()
                Lifecycle.Event.ON_START -> model.started()
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    val activity = LocalContext.current as? Activity
    DisposableEffect(model) {
        // An activity made anew shows this same model again.
        onDispose { if (activity?.isChangingConfigurations != true) model.leave() }
    }
    BackHandler {
        when {
            inlineEdit != null -> inlineEdit = null
            fullscreen -> fullscreen = false
            library != null -> library = null
            panel != null -> panel = null
            slipping != null -> slipping = null
            ui.view?.outerId != null && ui.selected == null && !ui.picking && menu == Menu.Root -> model.leaveGroup()
            ui.selected != null || ui.picking -> model.select(null)
            menu != Menu.Root -> menu = Menu.Root
            else -> model.close(onClosed)
        }
    }

    val pickVisual = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(50)) { uris ->
        model.import(uris, audio = false)
    }
    val pickOverlay = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(10)) { uris ->
        model.importOverlay(uris)
    }
    val pickAudio = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        model.import(uris, audio = true)
    }
    val pickReplacement = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        model.replace(uri)
    }
    val pickCover = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        model.setCoverPicture(uri)
    }
    val pickColour = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        model.matchColour(uri)
    }
    val pickLut = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) {
            catalogue.importLuts(uris) { made ->
                model.say(if (made > 0) application.getString(R.string.phoneColour_lutDone, made) else application.getString(R.string.phoneColour_lutBad))
                if (made > 0) {
                    panel = null
                    library = LibraryTab.Filters
                }
            }
        }
    }
    val pickReplacementSound = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        model.replace(uri)
    }
    fun addMedia() = pickVisual.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))

    // The finger on the preview moves the anchor, not the picture.
    var anchoring by remember { mutableStateOf(false) }
    // And while the head bump is open, the ring on the head.
    var ringing by remember { mutableStateOf(false) }
    var headAsk by remember { mutableStateOf(org.json.JSONObject().put("preset", "side_to_side")) }
    val view = ui.view
    // Opened for captions on a project with nothing in it to caption (the
    // home's Auto captions): the video is asked for first, then the
    // captions open on it. Cancelling the pick still opens the captions.
    var askedForVideo by remember { mutableStateOf(startTool != "captions") }
    val pickForCaptions = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) model.import(listOf(uri), audio = false)
        panel = Panel.Captions
    }
    LaunchedEffect(view != null) {
        if (askedForVideo || view == null) return@LaunchedEffect
        askedForVideo = true
        if (view.clips.none { it.kind.hasSound }) {
            panel = null
            pickForCaptions.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.VideoOnly))
        }
    }
    val coverImage = remember(ui.cover) { ui.cover?.asImageBitmap() }
    val selected = view?.clip(ui.selected)
    val mainTrackId = view?.let { v -> v.tracks.getOrNull(mainTrackIndex(v))?.id }

    // Opened for a clip's panel: the clip under the playhead is picked for it.
    LaunchedEffect(view != null) {
        val wanted = when (startTool) {
            "remap" -> Panel.Remap
            "hits" -> Panel.Hits
            "speed" -> Panel.Speed
            "transform", "curve" -> Panel.Transform
            "stabilize" -> Panel.Steady
            "rig" -> Panel.Rig
            "text" -> Panel.TextEdit
            else -> null
        }
        if (startTool == "before") model.show(Showing.NoEffects)
        if (startTool == "marks") {
            model.select(view?.clips?.firstOrNull { it.kind == ClipKind.Audio }?.id)
            delay(300)
            panel = Panel.BeatMarks
        }
        if (startTool == "camera") {
            model.camera()
            delay(500)
            panel = Panel.Camera
        }
        if (startTool == "pick") {
            model.startPicking()
            model.pickLanes()
        }
        if (wanted == Panel.TextEdit) {
            model.select(view?.clips?.firstOrNull { it.kind == ClipKind.Text }?.id ?: return@LaunchedEffect)
            delay(300)
            panel = wanted
            return@LaunchedEffect
        }
        if (library != null) model.selectAtPlayhead(mainTrackId)
        if (wanted == null || view == null) return@LaunchedEffect
        model.selectAtPlayhead(mainTrackId)
        delay(300)
        panel = wanted
    }
    // A clip's panels go when the clip does.
    LaunchedEffect(selected?.id) {
        if (selected == null && panel in CLIP_PANELS) panel = null
        // A new title is chosen as it is made; any other choice ends its making.
        if (selected != null && panel == Panel.TextNew && selected.id != studio?.clipId) panel = null
        if (selected?.id != slipping) slipping = null
    }
    LaunchedEffect(view) { marks.follow(view) }

    // The timeline runs to the screen's very foot, under the glass that floats over it.
    val backdrop = rememberBackdrop()
    val foot = WindowInsets.safeDrawing.asPaddingValues().calculateBottomPadding()
    BoxWithConstraints(Modifier.fillMaxSize().nightLights().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top))) {
        val total = maxHeight - foot
        val imeVisible = WindowInsets.isImeVisible
        // The size a finger gave the preview. Anything open under it needs the room of the usual size.
        var share by remember { mutableFloatStateOf(AppSettings.previewShare / 1000f) }
        var resizing by remember { mutableStateOf(false) }
        val largest = if (panel != null || library != null) Dimens.PREVIEW_SHARE else LARGEST_PREVIEW
        val shareShown = minOf(share, largest)
        val previewHeight: Dp = if (fullscreen) total - Dimens.topBar - Dimens.transport else total * shareShown
        val totalPx = with(LocalDensity.current) { total.toPx() }.coerceAtLeast(1f)
        val shown by rememberUpdatedState(shareShown)
        val sizing = Modifier.draggable(
            rememberDraggableState { delta -> share = (share + delta / totalPx).coerceIn(SMALLEST_PREVIEW, largest) },
            Orientation.Vertical,
            onDragStarted = {
                share = shown
                resizing = true
            },
            onDragStopped = {
                resizing = false
                AppSettings.previewShare = (share * 1000).roundToInt()
            },
        )
        Column(Modifier.fillMaxSize()) {
            TopBar(
                name = view?.name ?: "",
                resolution = view?.let { resolutionLabel(it) } ?: "",
                canExport = view != null && view.clips.isNotEmpty(),
                onClose = { model.close(onClosed) },
                onRename = { renaming = true },
                onExport = {
                    model.pause()
                    model.leaveGroups { exporting = true }
                },
            )

            // The preview, letterboxed on the page.
            BoxWithConstraints(
                Modifier.fillMaxWidth().height(previewHeight).padding(vertical = 6.dp),
                contentAlignment = Alignment.Center,
            ) {
                if (view != null) {
                    val aspect = if (view.height > 0) view.width.toFloat() / view.height else 9f / 16f
                    val roomW = maxWidth - 24.dp
                    val roomH = maxHeight
                    val (w, h) = if (roomW / roomH > aspect) Pair(roomH * aspect, roomH) else Pair(roomW, roomW / aspect)
                    // While the size is under a finger the picture keeps its pixels and is
                    // stretched: new ones for every step would stop it each time.
                    val pixels = with(LocalDensity.current) { IntSize(w.roundToPx(), h.roundToPx()) }
                    var settled by remember { mutableStateOf(pixels) }
                    if (!resizing) settled = pixels
                    Box(Modifier.size(w, h).background(Color.Black)) {
                        PreviewSurface(model, settled, Modifier.fillMaxSize())
                        if (ui.previewSlower) SlowerPreviewNote(Modifier.align(Alignment.BottomCenter))
                        AtPlayhead(model) { at ->
                            PreviewOverlay(
                                view = view,
                                position = at,
                                selected = if (inlineEdit != null) null else ui.selected,
                                mainTrackId = mainTrackId,
                                bounds = ui.bounds,
                                onSelect = {
                                    if (!ui.picking) model.select(it) else if (it != null) model.pick(it)
                                    if (it != null) menu = Menu.Root
                                },
                                onCommit = model::place,
                                onAnchor = model::setAnchor,
                                anchoring = anchoring,
                                onEditText = {
                                    model.pause()
                                    inlineEdit = it
                                },
                            )
                        }
                        val head = view.clip(ui.selected)?.takeIf { ringing && it.isPicture() && it.videoEffects.any { fx -> fx.id == HEAD_BUMP } }
                        if (head != null) {
                            AtPlayhead(model) { at ->
                                if (at >= head.start && at < head.end) HeadOverlay(view, head, at, onPlace = { place -> bridge.placeHead(model, head, place, headAsk) })
                            }
                        }
                        if (panel == Panel.Track && inlineEdit == null) AtPlayhead(model) { at -> TrackOverlay(track, model, at) }
                        inlineEdit?.let { id ->
                            view.clip(id)?.let { clip ->
                                InlineTextEditor(clip, w, h, onDone = { content ->
                                    model.setWords(clip.id, content)
                                    inlineEdit = null
                                })
                            }
                        }
                    }
                    if (inlineEdit == null) {
                        if (view.outerId != null) GroupNote(model::leaveGroup, Modifier.align(Alignment.TopStart).padding(horizontal = Dimens.float))
                        ShowingNote(ui.showing, ui.before, { model.show(Showing.Everything) }, Modifier.align(Alignment.BottomStart).padding(horizontal = Dimens.float))
                        if (view.hasEffects() && ui.showing != Showing.NoEffects) {
                            BeforeButton(ui.before, model::showBefore, Modifier.align(Alignment.BottomEnd).padding(horizontal = Dimens.float))
                        }
                    }
                }
            }

            // The keyframe under the playhead: worked out as it moves, shown again only when it changes.
            val keyframe by remember(model, selected, view?.fps) {
                derivedStateOf {
                    selected?.takeIf { it.posed }?.let { clip ->
                        val at = ((model.position - clip.start) / clip.duration.coerceAtLeast(1e-6)).coerceIn(0.0, 1.0)
                        clip.keyedAt(at, 0.5 / ((view?.fps ?: 30.0) * clip.duration.coerceAtLeast(1e-6)))
                    }
                }
            }
            if (!fullscreen) SizeHandle(onReset = {
                share = Dimens.PREVIEW_SHARE
                AppSettings.previewShare = (share * 1000).roundToInt()
            }, modifier = sizing)
            Transport(
                model = model,
                duration = view?.duration ?: 0.0,
                playing = ui.playing,
                canUndo = view?.canUndo == true,
                canRedo = view?.canRedo == true,
                keyframe = keyframe,
                fullscreen = fullscreen,
                quality = ui.quality,
                onQuality = model::setQuality,
                showing = ui.showing,
                onShow = model::show,
                onPlay = model::togglePlay,
                onUndo = model::undo,
                onRedo = model::redo,
                onKeyframe = model::toggleKeyframe,
                onFullscreen = { fullscreen = !fullscreen },
                onDelete = if (selected == null && ui.picked.isEmpty()) null else model::delete,
                modifier = if (fullscreen) Modifier else sizing,
            )

            if (!fullscreen) {
                // Clipped, so a panel sliding up never draws over the transport.
                BoxWithConstraints(Modifier.fillMaxWidth().weight(1f).clipToBounds()) {
                    // A picture's tools come in pages; an open panel takes their row's place.
                    val paged = selected?.isPicture() == true && panel == null
                    val dock by animateDpAsState(if (paged) Dimens.toolbar + Dimens.groups else Dimens.toolbar, Motion.sheet(), label = "dock")
                    val docked = !imeVisible && panel !in TALL_PANELS
                    val under = foot + if (docked) Dimens.float * 2 + dock else Dimens.float
                    val room = maxHeight - under
                    if (view != null) {
                        Timeline(
                            view = view,
                            projectPath = path,
                            media = application.concat.media,
                            position = { model.position },
                            selected = ui.selected,
                            onScrub = model::scrubTo,
                            onSelect = {
                                model.select(it)
                                if (it != null) menu = Menu.Root
                            },
                            onMove = model::move,
                            onTrim = model::trim,
                            onAddMedia = ::addMedia,
                            onTransition = { next ->
                                model.select(next)
                                panel = null
                                library = LibraryTab.Transitions
                            },
                            onMuteTrack = model::setTrackSoundMuted,
                            onCover = {
                                model.select(null)
                                panel = Panel.Cover
                            },
                            cover = coverImage,
                            modifier = Modifier.backdropSource(backdrop),
                            foot = under,
                            picking = ui.picking,
                            picked = ui.picked,
                            onPick = model::pick,
                            onMovePicked = model::movePicked,
                            beats = heard.beats,
                            ripple = AppSettings.rippleTrim,
                            slipping = slipping != null,
                            onSlip = model::slip,
                            heads = AppSettings.trackHeads,
                            onHeads = { AppSettings.trackHeads = it },
                            onShowTrack = model::showLane,
                            onMarker = { marker = it.id },
                            onMoveMarker = model::moveMarker,
                        )
                    }
                    PanelSlot(visible = panel != null, backdrop = backdrop, modifier = Modifier.align(Alignment.BottomCenter).padding(horizontal = Dimens.float).padding(bottom = under).consumeWindowInsets(WindowInsets.safeDrawing)) {
                        Box(Modifier.fillMaxWidth().heightIn(max = room)) {
                            val close = { panel = null }
                            val back = {
                                model.takeBack(opening.depth)
                                panel = null
                            }
                            CompositionLocalProvider(LocalTakeBack provides if (shownPanel in SETTINGS) back else null) { when (shownPanel) {
                                Panel.Transform -> selected?.let { clip -> AtPlayhead(model) { at -> TransformPanel(clip, at, model, anchoring, { on -> anchoring = on }, close, curving = startTool == "curve") } }
                                Panel.Speed -> selected?.let { SpeedPanel(it, model::setSpeed, model::setSpeedCurve, close) }
                                Panel.Sound -> SoundPanel(sound, model, soundTab, { soundTab = it }, onImport = { pickAudio.launch(arrayOf("audio/*")) }, onClose = close)
                                Panel.Opacity -> selected?.let { OpacityPanel(it, model::setOpacity, { name -> model.setLook(R.string.clipInspector_blend, org.json.JSONObject().put("blend", name)) }, close) }
                                Panel.Fade -> selected?.let { FadePanel(it, model::setFades, close) }
                                Panel.Crop -> selected?.let { CropPanel(it, { patch -> model.setLook(R.string.clipInspector_crop, patch) }, close) }
                                Panel.Mask -> selected?.let { MaskPanel(it, { patch -> model.setLook(R.string.mask_title, patch) }, close) }
                                Panel.Animation -> selected?.let { AnimationPanel(it, { patch -> model.setLook(R.string.phoneClipLook_animation, patch) }, close) }
                                Panel.TextNew -> key(shownOpening) { TextStudioPanel(model, null, { studio = it }, close) }
                                Panel.TextEdit -> selected?.let { key(shownOpening, it.id) { TextStudioPanel(model, it.id, { made -> studio = made }, close) } }
                                Panel.Colour -> ColourPanel(
                                    model,
                                    onPickPicture = { pickColour.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                                    onPickLut = { pickLut.launch(arrayOf("*/*")) },
                                    onMore = {
                                        panel = null
                                        library = LibraryTab.Filters
                                    },
                                    onClose = close,
                                )
                                Panel.Cutout -> CutoutPanel(model, bridge, close)
                                Panel.Aspect -> view?.let { v -> AspectPanel(v, { model.setAspect(it.width, it.height) }, close) }
                                Panel.Background -> BackgroundPanel(model::setBackground, close)
                                Panel.Cover -> CoverPanel(
                                    ui.cover,
                                    named = view?.cover != null,
                                    onFrame = model::setCoverFrame,
                                    onPicture = { pickCover.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                                    onReset = model::resetCover,
                                    onClose = close,
                                )
                                Panel.Stickers -> StickersPanel(ui.stickers, { card -> model.addSticker(card, stickerName(application, card)) }, close)
                                Panel.Captions -> CaptionsSheet(captions, model, preferClip = selected?.id, onDismiss = close, onList = { panel = Panel.CaptionList })
                                Panel.Speech -> SpeechSheet(speech, model, onDismiss = close)
                                Panel.Voiceover -> VoiceoverSheet(voiceover, model, onDismiss = close)
                                Panel.Beats -> BeatsPanel(
                                    beats, model,
                                    preferClip = selected?.id,
                                    onAddSong = { pickAudio.launch(arrayOf("audio/*")) },
                                    onClose = close,
                                )
                                Panel.BeatMarks -> selected?.let { clip -> view?.let { v -> BeatMarksPanel(clip, v, marks, model, close) } }
                                Panel.HeadBump -> HeadBumpPanel(bridge, model, headAsk, { headAsk = it }, { ringing = it }, close)
                                Panel.MotionBlur -> MotionBlurPanel(bridge, model, close)
                                Panel.Reframe -> ReframePanel(bridge, model, close)
                                Panel.Steady -> SteadyPanel(steady, model, close)
                                Panel.Track -> TrackPanel(track, model, model.position, close)
                                Panel.Mixtape -> MixtapePanel(bridge, model, onAddSong = { pickAudio.launch(arrayOf("audio/*")) }, onClose = close)
                                Panel.Football -> FootballPanel(bridge, model, onAddSong = { pickAudio.launch(arrayOf("audio/*")) }, onClose = close)
                                Panel.Hits -> HitsPanel(model, close)
                                Panel.Rig -> selected?.let { clip -> view?.let { v -> RigPanel(clip, v, { model.tie(clip, it) }, { model.setDepth(clip, it) }, close) } }
                                Panel.Camera -> selected?.let { clip -> CameraPanel(clip, { model.moveCamera(clip, it) }, { panel = Panel.Transform }, close) }
                                Panel.Remap -> selected?.let { RemapPanel(it, ui, model, close) }
                                Panel.Ai -> AiPanel(ai, beats, bridge, model, close)
                                Panel.Critic -> CriticPanel(critic, beats, model, close)
                                Panel.Script -> ScriptPanel(script, model, { model.position }, close)
                                Panel.CaptionList -> CaptionListPanel(captionList, model, { model.position }, onHear = { panel = Panel.Captions }, onClose = close)
                                null -> Unit
                            } }
                        }
                    }

                    if (docked) {
                        val tools = if (ui.picking) pickTools(ui, model) else toolsFor(
                            selected = selected,
                            menu = menu,
                            mainTrackId = mainTrackId,
                            panel = panel,
                            group = group,
                            actions = ToolActions(
                                openPanel = { panel = if (panel == it) null else it },
                                openSound = { tab ->
                                    panel = if (panel == Panel.Sound && soundTab == tab) null else Panel.Sound
                                    soundTab = tab
                                },
                                soundTab = soundTab.takeIf { panel == Panel.Sound },
                                setMenu = { menu = it },
                                deselect = {
                                    model.select(null)
                                    panel = null
                                },
                                addMedia = ::addMedia,
                                addOverlay = { pickOverlay.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) },
                                addAudio = { pickAudio.launch(arrayOf("audio/*")) },
                                replace = { sound ->
                                    if (sound) pickReplacementSound.launch(arrayOf("audio/*"))
                                    else pickReplacement.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))
                                },
                                reversing = ui.reversing,
                                copied = ui.copied.isNotEmpty(),
                                slipping = slipping != null,
                                slip = {
                                    val clip = selected
                                    if (slipping != null) {
                                        slipping = null
                                    } else if (clip != null && view != null) {
                                        if (slipRange(view, clip) == null) {
                                            model.say(application.getString(R.string.phoneTimeline_slipNone))
                                        } else {
                                            panel = null
                                            slipping = clip.id
                                            model.say(application.getString(R.string.phoneTimeline_slipHint))
                                        }
                                    }
                                },
                                pick = {
                                    panel = null
                                    model.startPicking()
                                },
                                view = view,
                                selectMain = { model.selectAtPlayhead(mainTrackId) },
                                split = {
                                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                    model.split()
                                },
                                library = {
                                    panel = null
                                    library = it
                                },
                                model = model,
                            ),
                        )
                        Dock(
                            tools, key = "${ui.picking}-${selected?.kind}-${selected != null}-$menu-${if (selected?.isPicture() == true) group else null}",
                            group = group.takeIf { paged },
                            onBack = {
                                model.select(null)
                                panel = null
                            },
                            onGroup = { group = it },
                            backdrop = backdrop,
                            modifier = Modifier.align(Alignment.BottomCenter).padding(horizontal = Dimens.float).padding(bottom = foot + Dimens.float).height(dock),
                        )
                    }
                }
            }
        }

        // The library lies over everything under the preview, which stays in sight.
        AnimatedVisibility(
            visible = library != null && !fullscreen,
            modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth().height((total - Dimens.topBar - previewHeight).coerceAtLeast(240.dp) + foot),
            enter = slideInVertically(Motion.tweenMedium()) { it } + fadeIn(Motion.tweenShort()),
            exit = slideOutVertically(Motion.tweenShort()) { it } + fadeOut(Motion.tweenShort()),
        ) {
            LibraryScreen(shownLibrary, catalogue, model, beats, onClose = { library = null }, modifier = Modifier.fillMaxSize(), foot = foot)
        }

        // What the editor has to say, for a moment, over the bottom of the preview.
        ui.message?.let { message ->
            LaunchedEffect(message) {
                delay(3500)
                model.dismissMessage()
            }
            Box(
                Modifier.align(Alignment.TopCenter).padding(top = Dimens.topBar + previewHeight - 52.dp).padding(horizontal = Spacing.xl)
                    // Over the video, which no recording holds: the page's lights are painted behind it.
                    .glass(RoundedCornerShape(Radii.lg), Glasses.thick).clickable { model.dismissMessage() }
                    .padding(horizontal = Spacing.lg, vertical = Spacing.md),
            ) { Text(message, style = ConcatType.label.copy(fontSize = 13.sp), color = ConcatColors.fg, textAlign = TextAlign.Center) }
        }
    }

    view?.markers?.firstOrNull { it.id == marker }?.let { held ->
        MarkerDialog(
            held,
            count = view.markers.size,
            onSave = { name, color ->
                marker = null
                model.setMarker(held.id, name, color)
            },
            onDelete = { all ->
                marker = null
                model.removeMarkers(if (all) view.markers.map { it.id } else listOf(held.id))
            },
            onDismiss = { marker = null },
        )
    }
    if (exporting) ExportSheet(model, onDismiss = { exporting = false })
    if (renaming && view != null) {
        RenameDialog(view.name, onDismiss = { renaming = false }) {
            model.rename(it)
            renaming = false
        }
    }
}

/**
 * What shows the playhead, in a place of its own: [content] is drawn again
 * as it moves, and what is around it is not.
 */
@Composable
internal fun AtPlayhead(model: EditorViewModel, content: @Composable (Double) -> Unit) {
    content(model.position)
}

/** How much of the editor's height a finger may give the preview: the timeline keeps a lane or two under the tools. */
private const val SMALLEST_PREVIEW = 0.22f
private const val LARGEST_PREVIEW = 0.58f

/** The bar between the preview and the timeline that is pulled to share the height out; two taps give it back as it was. */
@Composable
private fun SizeHandle(onReset: () -> Unit, modifier: Modifier) {
    val reset by rememberUpdatedState(onReset)
    val label = stringResource(R.string.phonePreview_size)
    Box(
        modifier.fillMaxWidth().height(14.dp).pointerInput(Unit) { detectTapGestures(onDoubleTap = { reset() }) }.semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { Box(Modifier.size(36.dp, 4.dp).clip(CircleShape).background(ConcatColors.fgDim)) }
}

private fun Showing.label(): Int = when (this) {
    Showing.Everything -> R.string.phonePreview_all
    Showing.NoBlur -> R.string.phonePreview_noBlur
    Showing.NoEffects -> R.string.phonePreview_noEffects
}

/** Whether "before" would look any different. */
private fun ProjectView.hasEffects(): Boolean = clips.any { it.kind == ClipKind.Transition || it.kind == ClipKind.Layer || it.videoEffects.isNotEmpty() }

/** Says that the preview leaves something out, so nobody looks for a lost effect; a tap brings it back. */
@Composable
private fun ShowingNote(showing: Showing, before: Boolean, onReset: () -> Unit, modifier: Modifier) {
    if (showing == Showing.Everything && !before) return
    Box(
        modifier.height(32.dp).glass(CircleShape, Glasses.thick).clickable(enabled = !before, onClickLabel = stringResource(R.string.phonePreview_all), onClick = onReset).padding(horizontal = Spacing.md),
        contentAlignment = Alignment.Center,
    ) { Text(stringResource(if (before) R.string.phonePreview_before else showing.label()), style = ConcatType.label, color = ConcatColors.fg, maxLines = 1) }
}

/** Held, it shows the picture without its effects: before and after. */
@Composable
private fun BeforeButton(held: Boolean, onHold: (Boolean) -> Unit, modifier: Modifier) {
    val hold by rememberUpdatedState(onHold)
    val haptics = LocalHapticFeedback.current
    val label = stringResource(R.string.phonePreview_holdBefore)
    // Taken away under the finger, it lets go too.
    DisposableEffect(Unit) { onDispose { hold(false) } }
    Box(
        modifier.size(44.dp).glass(CircleShape, Glasses.thick)
            .pointerInput(Unit) {
                detectTapGestures(onPress = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    hold(true)
                    try {
                        tryAwaitRelease()
                    } finally {
                        hold(false)
                    }
                })
            }
            .semantics {
                role = Role.Button
                contentDescription = label
            },
        contentAlignment = Alignment.Center,
    ) { ConcatIcon(if (held) ConcatIcons.EyeOff else ConcatIcons.Eye, tint = if (held) ConcatColors.accent else ConcatColors.fg, size = 20.dp) }
}

/** Where a tool's panel rises from behind the toolbar, and sinks back. */
@Composable
private fun PanelSlot(visible: Boolean, backdrop: Backdrop, modifier: Modifier, content: @Composable () -> Unit) {
    AnimatedVisibility(
        visible = visible,
        modifier = modifier,
        enter = slideInVertically(Motion.sheet()) { it / 2 } + scaleIn(Motion.sheet(), 0.92f, TransformOrigin(0.5f, 1f)) + fadeIn(Motion.tweenShort()),
        exit = slideOutVertically(Motion.tweenShort()) { it / 2 } + scaleOut(Motion.tweenShort(), 0.94f, TransformOrigin(0.5f, 1f)) + fadeOut(Motion.tweenShort()),
    ) { CompositionLocalProvider(LocalBackdrop provides backdrop) { content() } }
}

private fun resolutionLabel(view: ProjectView): String = when (minOf(view.width, view.height)) {
    in 2000..Int.MAX_VALUE -> "4K"
    in 1300..1999 -> "2K"
    in 1000..1299 -> "1080P"
    in 700..999 -> "720P"
    else -> "${minOf(view.width, view.height)}P"
}

@Composable
private fun TopBar(
    name: String,
    resolution: String,
    canExport: Boolean,
    onClose: () -> Unit,
    onRename: () -> Unit,
    onExport: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().height(Dimens.topBar).padding(horizontal = Dimens.float),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Spacing.sm),
    ) {
        GlassIconButton(ConcatIcons.Close, stringResource(R.string.phoneEditor_saveAndClose), onClose)
        // The name and the frame's size share one piece of glass, each with its own tap.
        Row(Modifier.weight(1f).height(44.dp).glass(CircleShape), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f).fillMaxHeight().clickable(onClickLabel = stringResource(R.string.phoneCommon_rename), onClick = onRename), contentAlignment = Alignment.CenterStart) {
                Text(name, style = ConcatType.heading, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = Spacing.lg, end = Spacing.sm))
            }
            if (resolution.isNotEmpty()) {
                Row(
                    Modifier.fillMaxHeight().clickable(onClickLabel = stringResource(R.string.phoneEditor_exportSettings), onClick = onExport).padding(start = Spacing.sm, end = Spacing.md),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(resolution, style = ConcatType.badge.copy(fontSize = 11.sp), color = ConcatColors.fgMuted)
                    ConcatIcon(ConcatIcons.ChevronDown, tint = ConcatColors.fgMuted, size = 14.dp)
                }
            }
        }
        AccentButton(stringResource(R.string.common_export), onExport, enabled = canExport, height = 44.dp)
    }
}

@Composable
private fun Transport(
    model: EditorViewModel,
    duration: Double,
    playing: Boolean,
    canUndo: Boolean,
    canRedo: Boolean,
    keyframe: Boolean?,
    fullscreen: Boolean,
    quality: Int,
    onQuality: (Int) -> Unit,
    showing: Showing,
    onShow: (Showing) -> Unit,
    onPlay: () -> Unit,
    onUndo: () -> Unit,
    onRedo: () -> Unit,
    onKeyframe: () -> Unit,
    onFullscreen: () -> Unit,
    /** Takes the chosen clip away; none while nothing is chosen. */
    onDelete: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    // A narrow phone has no room for the length beside four buttons.
    val tight = keyframe != null && LocalConfiguration.current.screenWidthDp < 390
    Row(
        modifier.fillMaxWidth().height(Dimens.transport).padding(horizontal = Dimens.float, vertical = Spacing.xs).glass(CircleShape).padding(start = Spacing.lg, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AtPlayhead(model) { at ->
            Text(
                buildAnnotatedString {
                    withStyle(SpanStyle(color = ConcatColors.fg)) { append(shortTimecode(at)) }
                    if (!tight) withStyle(SpanStyle(color = ConcatColors.fgDim)) { append(" / " + shortTimecode(duration)) }
                },
                style = ConcatType.timecode,
                maxLines = 1,
            )
        }
        Box(Modifier.weight(1f).padding(horizontal = 6.dp)) { QualityPicker(quality, onQuality, showing, onShow, fullscreen, onFullscreen) }
        PlayButton(playing, enabled = duration > 0, onPlay)
        // As wide as its buttons: with the key's there are four, more than half the row would hold.
        Row(Modifier.padding(start = Spacing.xs), verticalAlignment = Alignment.CenterVertically) {
            if (keyframe != null) {
                IconAction(
                    if (keyframe) ConcatIcons.KeyframeFilled else ConcatIcons.Keyframe,
                    stringResource(R.string.phoneEditor_keyframe),
                    onKeyframe,
                    tint = if (keyframe) ConcatColors.accent else ConcatColors.fg,
                    size = 18.dp,
                    box = 36.dp,
                )
            }
            IconAction(ConcatIcons.Undo, stringResource(R.string.studio_undo), onUndo, enabled = canUndo, size = 20.dp, box = 36.dp)
            IconAction(ConcatIcons.Redo, stringResource(R.string.studio_redo), onRedo, enabled = canRedo, size = 20.dp, box = 36.dp)
            IconAction(ConcatIcons.Trash, stringResource(R.string.common_delete), { onDelete?.invoke() }, enabled = onDelete != null, size = 20.dp, box = 36.dp)
        }
    }
}

/** The one white thing in the glass: where the thumb goes most. */
@Composable
private fun PlayButton(playing: Boolean, enabled: Boolean, onPlay: () -> Unit) {
    val touches = remember { MutableInteractionSource() }
    val label = stringResource(if (playing) R.string.previewPane_pause else R.string.previewPane_play)
    Box(
        Modifier.size(54.dp, 38.dp).givesWay(touches, 0.9f).clip(CircleShape).background(ConcatColors.fgHot.copy(alpha = if (enabled) 1f else 0.3f))
            .clickable(touches, ripple(), enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onPlay),
        contentAlignment = Alignment.Center,
    ) { ConcatIcon(if (playing) ConcatIcons.Pause else ConcatIcons.Play, tint = ConcatColors.page, size = 20.dp, label = label) }
}

/**
 * The preview's size, as After Effects names it, and what of the edit it
 * draws: a smaller one, or one without blur, plays heavy effects smoothly.
 */
@Composable
private fun QualityPicker(quality: Int, onPick: (Int) -> Unit, showing: Showing, onShow: (Showing) -> Unit, fullscreen: Boolean, onFullscreen: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    val shape = CircleShape
    Box {
        Box(
            Modifier.height(26.dp).clip(shape).background(if (quality == 1) ConcatColors.launchField else ConcatColors.accentSoft)
                .clickable(onClickLabel = stringResource(R.string.phonePreview_quality)) { open = true }.padding(horizontal = 10.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                listOf("Full", "1/2", "1/3", "1/4")[(quality - 1).coerceIn(0, 3)],
                style = ConcatType.badge,
                color = if (quality == 1) ConcatColors.fgMuted else ConcatColors.accent,
                maxLines = 1,
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            listOf("Full", "Half", "Third", "Quarter").forEachIndexed { index, name ->
                DropdownMenuItem(
                    text = { Text(name, style = ConcatType.body, color = if (quality == index + 1) ConcatColors.accent else ConcatColors.fg) },
                    onClick = {
                        open = false
                        onPick(index + 1)
                    },
                )
            }
            HorizontalDivider(color = ConcatColors.line)
            for (one in Showing.entries) {
                DropdownMenuItem(
                    text = { Text(stringResource(one.label()), style = ConcatType.body, color = if (showing == one) ConcatColors.accent else ConcatColors.fg) },
                    onClick = {
                        open = false
                        onShow(one)
                    },
                )
            }
            Text(stringResource(R.string.phonePreview_exportsWhole), style = ConcatType.caption, color = ConcatColors.fgDim, modifier = Modifier.padding(horizontal = Spacing.md, vertical = Spacing.xs))
            HorizontalDivider(color = ConcatColors.line)
            DropdownMenuItem(
                text = { Text(stringResource(if (fullscreen) R.string.phoneEditor_leaveFullScreen else R.string.phoneEditor_fullScreen), style = ConcatType.body, color = if (fullscreen) ConcatColors.accent else ConcatColors.fg) },
                onClick = {
                    open = false
                    onFullscreen()
                },
            )
        }
    }
}

/**
 * The tools, floating over the timeline's foot. A picture's come in pages:
 * their names are a row of their own in the same glass, with the way back
 * to the main menu, for as long as [group] is told.
 */
@Composable
private fun Dock(tools: List<Tool>, key: String, group: Group?, onBack: () -> Unit, onGroup: (Group) -> Unit, backdrop: Backdrop, modifier: Modifier) {
    var last by remember { mutableStateOf(Group.Main) }
    if (group != null) last = group
    Column(
        modifier.fillMaxWidth().glass(RoundedCornerShape(Radii.glass), over = backdrop)
            // Taps between the tools stay in the glass, never reaching the timeline below.
            .clickable(remember { MutableInteractionSource() }, indication = null) {},
        verticalArrangement = Arrangement.Bottom,
    ) {
        AnimatedVisibility(group != null, Modifier.weight(1f), enter = fadeIn(Motion.tweenShort()), exit = fadeOut(Motion.tweenShort())) {
            Row(Modifier.fillMaxSize().padding(start = 6.dp, end = 6.dp, top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                IconAction(ConcatIcons.ChevronLeft, stringResource(R.string.phoneCommon_back), onBack, size = 20.dp, box = 36.dp)
                GlassTabs(Group.entries.map { stringResource(it.label) }, last.ordinal, { onGroup(Group.entries[it]) }, Modifier.weight(1f).clip(CircleShape))
            }
        }
        Toolbar(tools, key)
    }
}

@Composable
private fun Toolbar(tools: List<Tool>, key: String) {
    Box(Modifier.fillMaxWidth().height(Dimens.toolbar)) {
        // Keyed by what is selected, not by the tools' states, so a tool
        // lighting up does not swap the row (and lose its scroll).
        Crossfade(targetState = key, animationSpec = Motion.tweenShort(), label = "toolbar") { _ ->
            val shown = tools
            Row(
                Modifier.fillMaxSize().horizontalScroll(rememberScrollState()).padding(horizontal = Spacing.sm),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                for ((i, tool) in shown.withIndex()) {
                    if (i == 0 && tool.label.isEmpty()) {
                        // The way back: a narrow chevron and a rule after it.
                        IconAction(tool.icon, stringResource(R.string.phoneCommon_back), tool.onClick, size = 20.dp, box = 36.dp)
                        Box(Modifier.width(1.dp).height(32.dp).background(ConcatColors.lineStrong))
                        Spacer(Modifier.width(Spacing.xs))
                    } else {
                        ToolButton(tool.icon, tool.label, tool.onClick, active = tool.active, enabled = tool.enabled, strong = tool.strong)
                    }
                }
            }
        }
    }
}

private class ToolActions(
    val openPanel: (Panel) -> Unit,
    /** The sound screen on one of its pages, or away when it is on it. */
    val openSound: (SoundTab) -> Unit,
    val soundTab: SoundTab?,
    val setMenu: (Menu) -> Unit,
    val deselect: () -> Unit,
    val addMedia: () -> Unit,
    val addOverlay: () -> Unit,
    val addAudio: () -> Unit,
    /** A file picked to stand in for the selected clip's: a sound file when true. */
    val replace: (Boolean) -> Unit,
    /** The clip a reverse is being written for, and how far it is. */
    val reversing: Pair<String, Float>?,
    /** Something was copied that can be pasted. */
    val copied: Boolean,
    /** A drag slides the clip's footage; [slip] starts and ends that. */
    val slipping: Boolean,
    val slip: () -> Unit,
    /** Starts choosing several clips. */
    val pick: () -> Unit,
    /** The project as it stands: which files are a template's slots. */
    val view: ProjectView?,
    val selectMain: () -> Unit,
    val split: () -> Unit,
    val library: (LibraryTab) -> Unit,
    val model: EditorViewModel,
)

/** The toolbar for what is selected (or the menu open when nothing is): only what the engine does. */
@Composable
private fun toolsFor(selected: Clip?, menu: Menu, mainTrackId: String?, panel: Panel?, group: Group, actions: ToolActions): List<Tool> {
    val a = actions
    val m = a.model
    fun open(which: Panel) = { a.openPanel(which) }
    @Composable
    fun sound(icon: ImageVector, label: Int, tab: SoundTab, strong: Boolean = false) =
        Tool(icon, stringResource(label), active = a.soundTab == tab, strong = strong) { a.openSound(tab) }
    // For the tools that need a clip: the one under the playhead when none is chosen.
    fun onClip(then: () -> Unit) = {
        a.selectMain()
        then()
    }
    if (selected == null) {
        return when (menu) {
            Menu.Root -> listOfNotNull(
                Tool(ConcatIcons.Slot, stringResource(R.string.studio_paste), strong = true, onClick = m::paste).takeIf { a.copied },
            ) + orderedTools(AppSettings.toolOrder).filter { it.id !in AppSettings.toolsHidden }.map { tool ->
                val (active, action) = when (tool.id) {
                    "beats" -> (panel == Panel.Beats) to open(Panel.Beats)
                    "effects" -> false to onClip { a.library(LibraryTab.Effects) }
                    "presets" -> false to onClip { a.library(LibraryTab.Presets) }
                    "ai" -> (panel == Panel.Ai) to open(Panel.Ai)
                    "critic" -> (panel == Panel.Critic) to open(Panel.Critic)
                    "colour" -> (panel == Panel.Colour) to onClip(open(Panel.Colour))
                    "mixtape" -> (panel == Panel.Mixtape) to open(Panel.Mixtape)
                    "football" -> (panel == Panel.Football) to open(Panel.Football)
                    "motionblur" -> (panel == Panel.MotionBlur) to open(Panel.MotionBlur)
                    "headbump" -> (panel == Panel.HeadBump) to onClip(open(Panel.HeadBump))
                    "cutout" -> (panel == Panel.Cutout) to onClip(open(Panel.Cutout))
                    "transitions" -> false to onClip { a.library(LibraryTab.Transitions) }
                    "media" -> false to a.addMedia
                    "audio" -> false to { a.setMenu(Menu.Audio) }
                    "text" -> false to { a.setMenu(Menu.Text) }
                    "captions" -> (panel == Panel.Captions) to open(Panel.Captions)
                    "script" -> (panel == Panel.Script) to open(Panel.Script)
                    "overlay" -> false to a.addOverlay
                    "stickers" -> (panel == Panel.Stickers) to open(Panel.Stickers)
                    "filters" -> false to onClip { a.library(LibraryTab.Filters) }
                    "hits" -> (panel == Panel.Hits) to onClip(open(Panel.Hits))
                    "reframe" -> (panel == Panel.Reframe) to open(Panel.Reframe)
                    "stabilize" -> (panel == Panel.Steady) to onClip(open(Panel.Steady))
                    "track" -> (panel == Panel.Track) to open(Panel.Track)
                    "aspect" -> (panel == Panel.Aspect) to open(Panel.Aspect)
                    "background" -> (panel == Panel.Background) to open(Panel.Background)
                    "marker" -> false to m::addMarker
                    "camera" -> false to m::camera
                    "pick" -> false to a.pick
                    else -> false to a.selectMain
                }
                Tool(tool.icon, stringResource(tool.label), active = active, strong = tool.id == "beats" || tool.id == "effects" || tool.id == "ai", onClick = action)
            }
            Menu.Audio -> listOf(
                Tool(ConcatIcons.ChevronLeft, "") { a.setMenu(Menu.Root) },
                sound(ConcatIcons.Music, R.string.sounds_sounds, SoundTab.Shelf, strong = true),
                Tool(ConcatIcons.Import, stringResource(R.string.phoneSound_fromPhone), onClick = a.addAudio),
                sound(ConcatIcons.Mic, R.string.voice_title, SoundTab.Voice),
                sound(ConcatIcons.Meter, R.string.phoneSound_duck, SoundTab.Duck),
                sound(ConcatIcons.Volume, R.string.phoneCommon_volume, SoundTab.Volume),
                Tool(ConcatIcons.Mic, stringResource(R.string.voiceover_title), active = panel == Panel.Voiceover, onClick = open(Panel.Voiceover)),
                Tool(ConcatIcons.Waveform, stringResource(R.string.speech_textToSpeech), active = panel == Panel.Speech, onClick = open(Panel.Speech)),
                Tool(ConcatIcons.Rows, stringResource(R.string.captions_captions), active = panel == Panel.Captions, onClick = open(Panel.Captions)),
            )
            Menu.Text -> listOf(
                Tool(ConcatIcons.ChevronLeft, "") { a.setMenu(Menu.Root) },
                Tool(ConcatIcons.Plus, stringResource(R.string.phonePanels_addText), active = panel == Panel.TextNew, onClick = open(Panel.TextNew)),
                Tool(ConcatIcons.Rows, stringResource(R.string.mediaPane_autoCaptions), active = panel == Panel.Captions, onClick = open(Panel.Captions)),
                Tool(ConcatIcons.Search, stringResource(R.string.captions_captionList), active = panel == Panel.CaptionList, onClick = open(Panel.CaptionList)),
                Tool(ConcatIcons.AlignLeft, stringResource(R.string.phoneScript_title), active = panel == Panel.Script, onClick = open(Panel.Script)),
                Tool(ConcatIcons.Waveform, stringResource(R.string.speech_textToSpeech), active = panel == Panel.Speech, onClick = open(Panel.Speech)),
            )
        }
    }
    val back = Tool(ConcatIcons.ChevronLeft, "", onClick = a.deselect)
    if (selected.kind == ClipKind.Transition) {
        return listOf(
            back,
            Tool(ConcatIcons.Transition, stringResource(R.string.phoneEditor_change), strong = true) { a.library(LibraryTab.Transitions) },
            Tool(ConcatIcons.Copy, stringResource(R.string.studio_duplicate), onClick = m::duplicate),
            Tool(ConcatIcons.Pointer, stringResource(R.string.phoneTimeline_pick), onClick = a.pick),
            Tool(ConcatIcons.Trash, stringResource(R.string.common_delete), onClick = m::delete),
        )
    }
    if (selected.kind == ClipKind.Camera) {
        return listOf(
            back,
            Tool(ConcatIcons.Camera, stringResource(R.string.phoneRig_moves), active = panel == Panel.Camera, strong = true, onClick = open(Panel.Camera)),
            Tool(ConcatIcons.Move, stringResource(R.string.phoneMove_title), active = panel == Panel.Transform, onClick = open(Panel.Transform)),
            Tool(ConcatIcons.Split, stringResource(R.string.phoneEditor_split), onClick = a.split),
            Tool(ConcatIcons.Copy, stringResource(R.string.studio_duplicate), onClick = m::duplicate),
            Tool(ConcatIcons.Reset, stringResource(R.string.phoneCommon_reset), onClick = { m.moveCamera(selected, null) }),
            Tool(ConcatIcons.Trash, stringResource(R.string.common_delete), onClick = m::delete),
        )
    }
    val video = selected.kind == ClipKind.Video
    val audio = selected.kind == ClipKind.Audio
    val grouped = selected.kind == ClipKind.Group
    val link = Tool(ConcatIcons.Link, stringResource(R.string.phoneRig_link), active = panel == Panel.Rig || selected.parent != null, onClick = open(Panel.Rig))
    val moved = selected.scale != 1.0 || selected.offsetX != 0.0 || selected.offsetY != 0.0 || selected.rotation != 0.0 ||
        selected.stretchX != 1.0 || selected.stretchY != 1.0 || selected.anchorX != 0.0 || selected.anchorY != 0.0 || selected.seenTracks.isNotEmpty()
    val laid = selected.videoEffects.size + selected.filters.size

    val transform = Tool(ConcatIcons.Move, stringResource(R.string.phoneMove_title), active = panel == Panel.Transform, onClick = open(Panel.Transform))
    val split = Tool(ConcatIcons.Split, stringResource(R.string.phoneEditor_split), onClick = a.split)
    val delete = Tool(ConcatIcons.Trash, stringResource(R.string.common_delete), onClick = m::delete)
    val duplicate = Tool(ConcatIcons.Copy, stringResource(R.string.studio_duplicate), onClick = m::duplicate)
    val cutLeft = Tool(ConcatIcons.DeleteLeft, stringResource(R.string.phoneTimeline_cutLeft)) { m.cut(left = true) }
    val cutRight = Tool(ConcatIcons.DeleteRight, stringResource(R.string.phoneTimeline_cutRight)) { m.cut(left = false) }
    val ripple = Tool(ConcatIcons.TrimFollow, stringResource(R.string.phoneTimeline_follow), active = AppSettings.rippleTrim) { AppSettings.rippleTrim = !AppSettings.rippleTrim }
    val slip = Tool(ConcatIcons.Hand, stringResource(R.string.phoneTimeline_slip), active = a.slipping, onClick = a.slip)
    val pick = Tool(ConcatIcons.Pointer, stringResource(R.string.phoneTimeline_pick), onClick = a.pick)
    val copying = copyTools(m, a.copied, paste = true)
    val beatMarks = Tool(ConcatIcons.Meter, stringResource(R.string.phoneTimeline_beats), active = panel == Panel.BeatMarks, onClick = open(Panel.BeatMarks))
    val over = Tool(ConcatIcons.Copy, stringResource(R.string.phoneLayer_over)) { m.duplicateOver(false) }
    val overCut = Tool(ConcatIcons.Razor, stringResource(R.string.phoneLayer_cut)) { m.duplicateOver(true) }
    val effects = Tool(ConcatIcons.Brush, stringResource(R.string.common_effects), strong = true) { a.library(if (audio) LibraryTab.Sound else LibraryTab.Effects) }
    val presets = Tool(ConcatIcons.Sun, stringResource(R.string.phoneLibrary_presets)) { a.library(LibraryTab.Presets) }
    val onLayer = Tool(ConcatIcons.Sliders, stringResource(R.string.phoneLibrary_onLayer) + if (laid > 0) " $laid" else "", active = laid > 0) { a.library(LibraryTab.Layer) }
    val filters = Tool(ConcatIcons.Filter, stringResource(R.string.mediaPane_filters)) { a.library(LibraryTab.Filters) }
    val colour = Tool(ConcatIcons.Pipette, stringResource(R.string.phoneLibrary_colour), active = panel == Panel.Colour, onClick = open(Panel.Colour))
    val cutout = Tool(ConcatIcons.Razor, stringResource(R.string.phoneCutout_title), active = panel == Panel.Cutout, onClick = open(Panel.Cutout))
    val headBump = Tool(ConcatIcons.MirrorRotate, stringResource(R.string.phoneHead_title), active = panel == Panel.HeadBump, onClick = open(Panel.HeadBump))
    val motionBlur = Tool(ConcatIcons.Waveform, stringResource(R.string.phoneBlur_title), active = panel == Panel.MotionBlur, onClick = open(Panel.MotionBlur))
    val reframe = Tool(ConcatIcons.Frame, stringResource(R.string.phoneReframe_title), active = panel == Panel.Reframe, onClick = open(Panel.Reframe))
    val steady = Tool(ConcatIcons.Hand, stringResource(R.string.clipInspector_stabilize), active = panel == Panel.Steady || selected.steady != null, onClick = open(Panel.Steady))
    val follow = Tool(ConcatIcons.Pointer, stringResource(R.string.phoneTrack_title), active = panel == Panel.Track, onClick = open(Panel.Track))
    val hits = Tool(ConcatIcons.Curves, stringResource(R.string.phoneHits_title), active = panel == Panel.Hits, onClick = open(Panel.Hits))
    val remap = Tool(ConcatIcons.SpeedCurve, "Time Remap", active = panel == Panel.Remap, onClick = open(Panel.Remap))
    val speed = Tool(ConcatIcons.SpeedConstant, stringResource(R.string.common_speed), active = panel == Panel.Speed, onClick = open(Panel.Speed))
    val animation = Tool(ConcatIcons.Wand, stringResource(R.string.phoneClipLook_animation), active = panel == Panel.Animation, onClick = open(Panel.Animation))
    val opacity = Tool(ConcatIcons.Eye, stringResource(R.string.common_opacity), active = panel == Panel.Opacity, onClick = open(Panel.Opacity))
    val volume = sound(ConcatIcons.Volume, R.string.phoneCommon_volume, SoundTab.Volume)
    val voice = sound(ConcatIcons.Mic, R.string.voice_title, SoundTab.Voice)
    val duck = sound(ConcatIcons.Meter, R.string.phoneSound_duck, SoundTab.Duck)
    val apart = selected.soundOf != null || a.view?.clips.orEmpty().any { it.soundOf == selected.id }
    val detach = Tool(ConcatIcons.Link, stringResource(if (apart) R.string.studio_reattachAudio else R.string.studio_detachAudio), active = apart, onClick = m::toggleDetached)
    val shots = Tool(ConcatIcons.Film, stringResource(R.string.phoneScenes_title), onClick = m::splitScenes)
    val fade = Tool(ConcatIcons.Curves, stringResource(R.string.motion_fade), active = panel == Panel.Fade, onClick = open(Panel.Fade))
    val captions = Tool(ConcatIcons.Rows, stringResource(R.string.captions_captions), active = panel == Panel.Captions, onClick = open(Panel.Captions))
    val replace = Tool(ConcatIcons.Import, stringResource(R.string.export_replace)) { a.replace(audio) }
    val script = Tool(ConcatIcons.AlignLeft, stringResource(R.string.phoneScript_title), active = panel == Panel.Script, onClick = open(Panel.Script))
    // A file the template asks a person for, when this project is saved as one.
    val slot = Tool(
        ConcatIcons.Slot, stringResource(R.string.phoneTemplates_slot),
        active = a.view?.media?.firstOrNull { it.id == selected.mediaId }?.placeholder == true, onClick = m::toggleSlot,
    )
    val reset = Tool(ConcatIcons.Reset, stringResource(R.string.phoneCommon_reset), enabled = moved, onClick = m::resetTransform)
    val running = a.reversing
    val reverse = if (running?.first == selected.id) {
        Tool(ConcatIcons.Reverse, stringResource(R.string.phoneEditor_reversing, (running.second * 100).toInt()), active = true, onClick = m::cancelReverse)
    } else {
        Tool(ConcatIcons.Reverse, stringResource(R.string.common_reverse), enabled = running == null) { m.reverse() }
    }

    if (selected.isPicture()) {
        val crop = Tool(ConcatIcons.Frame, stringResource(R.string.clipInspector_crop), active = panel == Panel.Crop, onClick = open(Panel.Crop))
        val mask = Tool(ConcatIcons.MaskCircle, stringResource(R.string.mask_title), active = panel == Panel.Mask, onClick = open(Panel.Mask))
        val flip = Tool(ConcatIcons.FlipH, stringResource(R.string.motion_flip), active = selected.flipH, onClick = m::flip)
        val freeze = Tool(ConcatIcons.Pause, stringResource(R.string.timelinePane_freeze), onClick = m::freeze)
        val transition = Tool(ConcatIcons.Transition, stringResource(R.string.clipInspector_transition)) { a.library(LibraryTab.Transitions) }
        val mute = Tool(if (selected.muted) ConcatIcons.VolumeOff else ConcatIcons.Volume, stringResource(if (selected.muted) R.string.phoneEditor_unmute else R.string.studio_mute), onClick = m::toggleMute)
        return when (group) {
            Group.Main -> listOfNotNull(split, cutLeft, cutRight, over, overCut, effects, onLayer, presets, transform, follow, remap.takeIf { video }, headBump, motionBlur, colour, cutout, delete)
            Group.Edit -> listOf(split, cutLeft, cutRight, delete, pick, link) + copying + listOfNotNull(slip.takeIf { video }, ripple, shots.takeIf { video }, script.takeIf { video }, duplicate, over, overCut, transform, crop, steady.takeIf { video }, reframe.takeIf { video }, freeze, reverse.takeIf { video }, replace, flip, reset, slot)
            Group.Look -> listOfNotNull(effects, presets, hits, motionBlur, onLayer, colour, filters, cutout, transition.takeIf { selected.trackId == mainTrackId }, mask, opacity)
            Group.Move -> listOfNotNull(headBump, follow, link, steady.takeIf { video }, transform, remap.takeIf { video }, speed, animation, freeze, reverse.takeIf { video }, flip, reset)
            Group.Sound -> if (video) listOf(volume, voice, detach, duck, fade, mute, beatMarks, captions, script) else listOf(captions)
        }
    }
    return buildList {
        add(back)
        if (grouped) {
            add(Tool(ConcatIcons.Group, stringResource(R.string.phoneRig_open), strong = true) { m.openGroup(selected) })
            add(Tool(ConcatIcons.Shapes, stringResource(R.string.phoneRig_ungroup)) { m.ungroup(selected) })
        }
        if (selected.kind == ClipKind.Text) add(Tool(ConcatIcons.TextMark, stringResource(R.string.titleBar_edit), active = panel == Panel.TextEdit, strong = true, onClick = open(Panel.TextEdit)))
        if (audio) add(Tool(ConcatIcons.Wand, stringResource(R.string.beats_title), active = panel == Panel.Beats, strong = true, onClick = open(Panel.Beats)))
        if (a.view?.tracks?.firstOrNull { it.id == selected.trackId }?.captions != null) {
            add(Tool(ConcatIcons.Rows, stringResource(R.string.captions_captionList), active = panel == Panel.CaptionList, onClick = open(Panel.CaptionList)))
        }
        if (audio) add(beatMarks)
        add(split)
        add(cutLeft)
        add(cutRight)
        add(effects)
        if (laid > 0) add(onLayer)
        if (!audio) add(presets)
        if (audio) add(remap)
        if (selected.kind != ClipKind.Text) add(speed)
        if (audio || grouped) add(volume)
        if (grouped) add(colour)
        if (grouped) add(filters)
        if (audio) add(voice)
        if (audio) add(duck)
        if (audio && apart) add(detach)
        if (audio) add(fade)
        if (selected.placeable) add(transform)
        if (selected.placeable) add(link)
        if (selected.kind == ClipKind.Text || selected.kind == ClipKind.Shape) add(follow)
        if (!audio) add(opacity)
        if (selected.placeable) add(animation)
        add(pick)
        addAll(copying)
        if (audio) add(slip)
        add(follow)
        add(duplicate)
        if (audio) add(reverse)
        if (audio) add(replace)
        if (audio) add(slot)
        if (selected.placeable) add(reset)
        if (selected.kind.hasSound) add(captions)
        if (selected.kind.hasSound) add(script)
        add(delete)
    }
}

/** Copy, and what can be done with what was copied. */
@Composable
private fun copyTools(m: EditorViewModel, copied: Boolean, paste: Boolean): List<Tool> = listOfNotNull(
    Tool(ConcatIcons.Copy, stringResource(R.string.common_copy), onClick = m::copy),
    Tool(ConcatIcons.Slot, stringResource(R.string.studio_paste), onClick = m::paste).takeIf { copied && paste },
    Tool(ConcatIcons.Wand, stringResource(R.string.phoneTimeline_pasteLook)) { m.pasteLook(placement = false) }.takeIf { copied },
    Tool(ConcatIcons.Move, stringResource(R.string.phoneTimeline_pasteLookPlace)) { m.pasteLook(placement = true) }.takeIf { copied },
)

/** The toolbar while several clips are being chosen: what can be done to them all at once. */
@Composable
private fun pickTools(ui: EditorUi, m: EditorViewModel): List<Tool> {
    val some = ui.picked.isNotEmpty()
    return buildList {
        add(Tool(ConcatIcons.ChevronLeft, "", onClick = m::stopPicking))
        add(Tool(ConcatIcons.Check, stringResource(R.string.phoneTimeline_picked, ui.picked.size), active = some, onClick = m::stopPicking))
        add(Tool(ConcatIcons.Rows, stringResource(R.string.phoneTimeline_pickLane), onClick = m::pickLanes))
        add(Tool(ConcatIcons.SkipForward, stringResource(R.string.phoneTimeline_pickAfter), onClick = m::pickAfter))
        if (!some) return@buildList
        add(Tool(ConcatIcons.Group, stringResource(R.string.phoneRig_makeGroup), strong = true, onClick = m::groupPicked))
        add(Tool(ConcatIcons.Split, stringResource(R.string.phoneEditor_split), onClick = m::split))
        add(Tool(ConcatIcons.DeleteLeft, stringResource(R.string.phoneTimeline_cutLeft)) { m.cut(left = true) })
        add(Tool(ConcatIcons.DeleteRight, stringResource(R.string.phoneTimeline_cutRight)) { m.cut(left = false) })
        addAll(copyTools(m, ui.copied.isNotEmpty(), paste = true))
        add(Tool(ConcatIcons.Trash, stringResource(R.string.common_delete), onClick = m::delete))
    }
}

/** A title's words edited where they sit: the keyboard up, the words over a dimmed frame. */
@Composable
private fun InlineTextEditor(clip: Clip, frameWidth: Dp, frameHeight: Dp, onDone: (String) -> Unit) {
    var content by remember(clip.id) { mutableStateOf(clip.text?.optString("content") ?: clip.name) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(clip.id) { focus.requestFocus() }
    val colour = colourOf(clip.text?.optString("color", "#ffffff") ?: "#ffffff")
    val size = ((clip.text?.optDouble("fontSize", 0.07) ?: 0.07) * frameHeight.value * clip.scale).coerceIn(14.0, 40.0)
    Box(
        Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.72f))
            .clickable(remember { MutableInteractionSource() }, indication = null) { onDone(content) },
    ) {
        BasicTextField(
            value = content,
            onValueChange = { content = it },
            textStyle = ConcatType.title.copy(color = colour, fontSize = size.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center),
            cursorBrush = SolidColor(ConcatColors.accent),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
            // Where the title sits on the frame, upright, so the words are edited in place.
            modifier = Modifier.align(Alignment.Center)
                .offset(x = frameWidth * clip.offsetX.toFloat(), y = frameHeight * clip.offsetY.toFloat())
                .fillMaxWidth().padding(horizontal = Spacing.lg).focusRequester(focus),
        )
        DoneButton({ onDone(content) }, Modifier.align(Alignment.TopEnd).padding(Spacing.sm))
    }
}

@Composable
private fun RenameDialog(current: String, onDismiss: () -> Unit, onRename: (String) -> Unit) {
    var name by remember { mutableStateOf(current) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.phoneProjects_renameProject), style = ConcatType.title) },
        text = { OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true) },
        confirmButton = { TextButton(onClick = { onRename(name) }, enabled = name.isNotBlank()) { Text(stringResource(R.string.phoneCommon_rename)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.common_cancel)) } },
    )
}

/**
 * Said over the preview once it draws the slower way: this phone's graphics
 * failed under it, so playback may stutter. Exports are not affected.
 */
@Composable
private fun SlowerPreviewNote(modifier: Modifier) {
    Text(
        stringResource(R.string.phoneEditor_slowerPreview),
        modifier = modifier
            .padding(6.dp)
            .background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(6.dp))
            .padding(horizontal = 8.dp, vertical = 4.dp),
        style = ConcatType.caption,
        color = ConcatColors.fgMuted,
    )
}

/** The engine's picture: a SurfaceView it draws on, attached and detached with the surface's life. */
@Composable
private fun PreviewSurface(model: EditorViewModel, pixels: IntSize, modifier: Modifier) {
    // Before Android 12 a SurfaceView makes its hole in the window by
    // clearing the whole clip it is drawn under, and Compose does not clip a
    // view to its own bounds: the hole took in the top bar, which then took
    // taps while showing nothing (#924). Clipped, the hole is the preview's.
    AndroidExternalSurface(modifier = modifier.clipToBounds(), surfaceSize = pixels) {
        onSurface { surface, width, height ->
            model.surfaceChanged(surface, width, height)
            surface.onChanged { w, h -> model.surfaceChanged(this, w, h) }
            surface.onDestroyed { model.surfaceDestroyed() }
        }
    }
}
