// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.editor

import android.app.Activity
import android.app.Application
import android.content.pm.ActivityInfo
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
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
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
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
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

/** What a person wants of the chosen picture: a page of its tools each, and every tool on one of them only. */
private enum class Group(val label: Int) {
    Edit(R.string.titleBar_edit),
    Look(R.string.common_effects),
    Move(R.string.phoneLibrary_motion),
    Frame(R.string.phoneMenu_frame),
    Sound(R.string.common_audio),
}

/** The preview's sizes in words, from the whole one down. */
internal val QUALITIES = listOf(R.string.phonePreview_full, R.string.phonePreview_half, R.string.phonePreview_third, R.string.phonePreview_quarter)

/** A tool's options, open above the toolbar. */
private enum class Panel { Transform, Speed, Sound, Opacity, Fade, Crop, Mask, Animation, TextNew, TextEdit, Colour, Cutout, Aspect, Background, Captions, Speech, Voiceover, Stickers, Cover, Beats, Hits, Remap, Ai, Critic, HeadBump, Mixtape, Football, MotionBlur, Reframe, BeatMarks, React, Track, Script, CaptionList, Steady, Brush, Rig, Camera, Repeat, LivePhoto, Clones, Collage, Doodle, Versions }

/** Panels that set something as it is touched, so their cross puts it all back; the others start work of their own. */
private val SETTINGS = setOf(
    Panel.Transform, Panel.Speed, Panel.Opacity, Panel.Fade, Panel.Crop, Panel.Mask, Panel.Animation, Panel.Colour, Panel.Aspect,
    Panel.Background, Panel.Stickers, Panel.Cover, Panel.Hits, Panel.Remap, Panel.HeadBump, Panel.MotionBlur, Panel.Steady, Panel.BeatMarks, Panel.React, Panel.Brush, Panel.Rig, Panel.Camera,
)

/** One opening of a panel on one clip. */
private class Opening(var depth: Int)

/** The panels that belong to the selected clip, closed when it is let go. */
private val CLIP_PANELS = setOf(Panel.Transform, Panel.Speed, Panel.Opacity, Panel.Fade, Panel.Crop, Panel.Mask, Panel.Animation, Panel.TextEdit, Panel.Hits, Panel.Remap, Panel.Steady, Panel.BeatMarks, Panel.React, Panel.Brush, Panel.Rig, Panel.Camera)

/** The panels made to be read, which take the toolbar's place too. */
private val TALL_PANELS = setOf(Panel.Script, Panel.CaptionList)

/** One tool of the bottom toolbar. */
private class Tool(val icon: ImageVector, val label: String, val enabled: Boolean = true, val active: Boolean = false, val strong: Boolean = false, val onClick: () -> Unit)

/**
 * The editor: a top bar, the preview (about 42% of the height until a
 * finger gives it another), the transport, the timeline, and the tools by
 * pages, which open their options in a panel above them. Where each stands
 * on a phone upright, on its side or on a tablet is [EditorPlaces]' to say. [startTool] opens a panel at once ("captions", "speech").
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
    val react: ReactViewModel = viewModel(
        key = "$path#$session#react",
        factory = viewModelFactory { initializer { ReactViewModel(application, path) } },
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
    val desk = remember(model, beats, bridge, sound) { AiDesk(model, beats, bridge, sound) }
    val catalogue: CatalogueViewModel = viewModel(
        key = "catalogue",
        factory = viewModelFactory { initializer { CatalogueViewModel(application) } },
    )
    val ui by model.ui.collectAsStateWithLifecycle()
    val heard by marks.ui.collectAsStateWithLifecycle()
    val struck by react.ui.collectAsStateWithLifecycle()
    val haptics = LocalHapticFeedback.current
    var panel by remember {
        mutableStateOf(
            when (startTool) {
                "captions" -> Panel.Captions
                "beats" -> Panel.Beats
                "speech" -> Panel.Speech
                "ai", "ai.plan", "ai.done" -> Panel.Ai
                "critic" -> Panel.Critic
                "colour", "curves", "wheels", "mixer" -> Panel.Colour
                "cutout" -> Panel.Cutout
                "headbump" -> Panel.HeadBump
                "mixtape" -> Panel.Mixtape
                "football" -> Panel.Football
                "repeat" -> Panel.Repeat
                "livephoto" -> Panel.LivePhoto
                "collage" -> Panel.Collage
                "doodle" -> Panel.Doodle
                "versions" -> Panel.Versions
                "motionblur" -> Panel.MotionBlur
                "reframe" -> Panel.Reframe
                "script" -> Panel.Script
                "captionlist" -> Panel.CaptionList
                "track" -> Panel.Track
                "sounds", "voice", "volume", "duck", "soundstyles", "equalizer", "process" -> Panel.Sound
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
                "soundstyles" -> SoundTab.Styles
                "equalizer" -> SoundTab.Equalizer
                "process" -> SoundTab.Process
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
    var group by remember { mutableStateOf(Group.Edit) }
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
    var fullscreen by remember { mutableStateOf(startTool == "full") }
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
            ui.view?.outerId != null && ui.selected == null && !ui.picking -> model.leaveGroup()
            ui.selected != null || ui.picking -> model.select(null)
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
    val masking = remember { MaskDesk() }
    val brushing = remember { BrushDesk() }
    val doodling = remember { DoodleDesk() }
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
            "react" -> Panel.React
            "speed" -> Panel.Speed
            "transform", "curve" -> Panel.Transform
            "stabilize" -> Panel.Steady
            "rig" -> Panel.Rig
            "text" -> Panel.TextEdit
            "mask" -> Panel.Mask
            "brush" -> Panel.Brush
            "clones" -> Panel.Clones
            else -> null
        }
        if (startTool == "before") model.show(Showing.NoEffects)
        if (startTool == "ai.plan" || startTool == "ai.done") ai.sample(desk, done = startTool == "ai.done")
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
    LaunchedEffect(view, struck.listening == null) { react.follow(view) }
    LaunchedEffect(view) { marks.follow(view) }
    val workers = remember(model) { Workers(model, captions, script, speech, sound, beats, marks, react, bridge, steady, track, ai) }
    CaptionsReady(captions, model, seen = panel == Panel.Captions) { panel = Panel.Captions }
    FullScreen(fullscreen, wide = view != null && view.width > view.height)

    // The timeline runs to the screen's very foot, under the glass that floats over it.
    val backdrop = rememberBackdrop()
    val foot = WindowInsets.safeDrawing.asPaddingValues().calculateBottomPadding()
    BoxWithConstraints(
        (if (fullscreen) Modifier.fillMaxSize().background(Color.Black) else Modifier.fillMaxSize().nightLights())
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top)),
    ) {
        val total = maxHeight - foot
        val imeVisible = WindowInsets.isImeVisible
        // The size a finger gave the preview. Anything open under it needs the room of the usual size.
        var share by remember { mutableFloatStateOf(AppSettings.previewShare / 1000f) }
        var resizing by remember { mutableStateOf(false) }
        val aspect = if (view != null && view.height > 0) view.width.toFloat() / view.height else 9f / 16f
        val places = EditorPlaces.of(maxWidth, maxHeight, foot, share, aspect, open = panel != null || library != null, typing = imeVisible, fullscreen = fullscreen)
        val largest = places.largest
        val wide = places.shape == EditorShape.Wide
        val totalPx = with(LocalDensity.current) { total.toPx() }.coerceAtLeast(1f)
        val shown by rememberUpdatedState(minOf(share, largest))
        val sizing = if (places.handle == null) Modifier else Modifier.draggable(
            rememberDraggableState { delta -> share = (share + delta / totalPx).coerceIn(EditorPlaces.SMALLEST, largest) },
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
        // In full screen the controls come and go with a tap, and go by themselves while it plays.
        var controls by remember(fullscreen) { mutableStateOf(true) }
        LaunchedEffect(fullscreen, controls, ui.playing) {
            if (fullscreen && controls && ui.playing) {
                delay(2500)
                controls = false
            }
        }
        Box(Modifier.fillMaxSize()) {
            if (!fullscreen && !(places.shape == EditorShape.Sideways && imeVisible)) TopBar(
                name = view?.name ?: "",
                resolution = view?.let { resolutionLabel(it) } ?: "",
                canExport = view != null && view.clips.isNotEmpty(),
                onClose = { model.close(onClosed) },
                onRename = { renaming = true },
                onExport = {
                    model.pause()
                    model.leaveGroups { exporting = true }
                },
                jobs = { JobsMark(workers) },
                modifier = Modifier.at(places.topBar),
            )

            // The preview, letterboxed on the page.
            BoxWithConstraints(
                Modifier.at(places.preview).padding(vertical = if (fullscreen) 0.dp else 6.dp),
                contentAlignment = Alignment.Center,
            ) {
                if (view != null) {
                    val roomW = maxWidth - if (fullscreen) 0.dp else 24.dp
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
                        // A mask and the brush work on the preview themselves, and the clip's frame would crowd them.
                        val ownHandles = selected != null && (panel == Panel.Mask && masking.chosen(selected) != null || panel == Panel.Brush && selected.cutout)
                        if (!fullscreen) AtPlayhead(model) { at ->
                            PreviewOverlay(
                                view = view,
                                position = at,
                                selected = if (inlineEdit != null || ownHandles) null else ui.selected,
                                mainTrackId = mainTrackId,
                                bounds = ui.bounds,
                                onSelect = {
                                    if (!ui.picking) model.select(it) else if (it != null) model.pick(it)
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
                        val head = view.clip(ui.selected)?.takeIf { ringing && !fullscreen && it.isPicture() && it.videoEffects.any { fx -> fx.id == HEAD_BUMP } }
                        if (head != null) {
                            AtPlayhead(model) { at ->
                                if (at >= head.start && at < head.end) HeadOverlay(view, head, at, onPlace = { place -> bridge.placeHead(model, head, place, headAsk) })
                            }
                        }
                        if (panel == Panel.Mask && !fullscreen) selected?.let { clip -> AtPlayhead(model) { at -> MaskOverlay(view, clip, at, masking, model) } }
                        if (panel == Panel.Brush && !fullscreen) selected?.let { clip -> AtPlayhead(model) { at -> BrushOverlay(clip, at, brushing, model) } }
                        if (panel == Panel.Doodle && !fullscreen) DoodleCanvas(doodling, model::pause)
                        if (panel == Panel.Track && inlineEdit == null && !fullscreen) AtPlayhead(model) { at -> TrackOverlay(track, model, at) }
                        inlineEdit?.let { id ->
                            view.clip(id)?.let { clip ->
                                InlineTextEditor(clip, w, h, onDone = { content ->
                                    model.setWords(clip.id, content)
                                    inlineEdit = null
                                })
                            }
                        }
                    }
                    if (fullscreen) {
                        val label = stringResource(R.string.phonePreview_controls)
                        Box(Modifier.fillMaxSize().clickable(remember { MutableInteractionSource() }, indication = null, onClickLabel = label) { controls = !controls })
                    }
                    if (inlineEdit == null && !fullscreen) {
                        GlassIconButton(ConcatIcons.Expand, stringResource(R.string.phoneEditor_fullScreen), { fullscreen = true }, Modifier.align(Alignment.TopEnd).padding(horizontal = Dimens.float))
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
            places.handle?.let { handle ->
                SizeHandle(onReset = {
                    share = Dimens.PREVIEW_SHARE
                    AppSettings.previewShare = (share * 1000).roundToInt()
                }, modifier = Modifier.at(handle).then(sizing))
            }
            if (!fullscreen || controls) Transport(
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
                modifier = Modifier.at(places.transport).then(sizing),
            )

            if (!fullscreen) {
                // Clipped, so a panel sliding up never draws over the transport.
                BoxWithConstraints(Modifier.at(places.work).clipToBounds()) {
                    // The tools come in pages, but for a few that need none; an open panel takes the pages' place.
                    val paged = (if (selected == null) !ui.picking else selected.isPicture()) && panel == null
                    val dock by animateDpAsState(if (paged) Dimens.toolbar + Dimens.groups else Dimens.toolbar, Motion.sheet(), label = "dock")
                    val docked = !imeVisible && panel !in TALL_PANELS && (panel == null || places.shape != EditorShape.Sideways)
                    val under = foot + if (docked) Dimens.float * 2 + dock else Dimens.float
                    // On a wide screen a panel stands beside the picture, and the timeline stays whole.
                    val room = if (wide) places.above else maxHeight - under
                    val lies = if (wide) 0.dp else under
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
                            modifier = Modifier.padding(top = places.above).backdropSource(backdrop)
                                .timelineSpoken(view, ui.selected, { model.position }, model::scrubTo, model::select),
                            foot = under,
                            picking = ui.picking,
                            picked = ui.picked,
                            onPick = model::pick,
                            onMovePicked = model::movePicked,
                            beats = heard.beats,
                            drums = struck.drawn,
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
                    PanelSlot(visible = panel != null, backdrop = backdrop, modifier = Modifier.align(if (wide) Alignment.TopEnd else Alignment.BottomCenter).width(places.panelWidth).padding(horizontal = Dimens.float).padding(bottom = lies).consumeWindowInsets(WindowInsets.safeDrawing)) {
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
                                Panel.Mask -> selected?.let { clip -> AtPlayhead(model) { at -> MaskPanel(clip, at, masking, model, catalogue, close) } }
                                Panel.Brush -> selected?.let { clip -> AtPlayhead(model) { at -> BrushPanel(clip, at, brushing, model, close) } }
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
                                    start = when (startTool) {
                                        "curves" -> ColourPage.Curves
                                        "wheels" -> ColourPage.Wheels
                                        "mixer" -> ColourPage.Mixer
                                        else -> ColourPage.Ready
                                    },
                                    scopes = startTool == "wheels",
                                )
                                Panel.Cutout -> CutoutPanel(model, bridge, close, onBrush = { panel = Panel.Brush })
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
                                Panel.BeatMarks -> selected?.let { clip -> view?.let { v -> BeatMarksPanel(clip, v, marks, react, model, close) } }
                                Panel.React -> ReactPanel(react, model, catalogue, { model.position }, onAddSong = { pickAudio.launch(arrayOf("audio/*")) }, onClose = close)
                                Panel.HeadBump -> HeadBumpPanel(bridge, model, headAsk, { headAsk = it }, { ringing = it }, close)
                                Panel.MotionBlur -> MotionBlurPanel(bridge, model, close)
                                Panel.Reframe -> ReframePanel(bridge, model, close)
                                Panel.Steady -> SteadyPanel(steady, model, close)
                                Panel.Track -> TrackPanel(track, model, model.position, close)
                                Panel.Mixtape -> MixtapePanel(bridge, model, onAddSong = { pickAudio.launch(arrayOf("audio/*")) }, onClose = close)
                                Panel.Football -> FootballPanel(bridge, model, onAddSong = { pickAudio.launch(arrayOf("audio/*")) }, onClose = close)
                                Panel.Repeat -> RepeatPanel(bridge, model, application.concat.media, onAddVideo = { pickOverlay.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.VideoOnly)) }, onClose = close)
                                Panel.LivePhoto -> LivePhotoPanel(bridge, model, close)
                                Panel.Clones -> ClonesPanel(bridge, model, close)
                                Panel.Collage -> CollagePanel(bridge, model, application.concat.media, close)
                                Panel.Doodle -> DoodlePanel(doodling, bridge, model, close)
                                Panel.Versions -> VersionsPanel(model, close)
                                Panel.Hits -> HitsPanel(model, close)
                                Panel.Rig -> selected?.let { clip -> view?.let { v -> RigPanel(clip, v, { model.tie(clip, it) }, { model.setDepth(clip, it) }, close) } }
                                Panel.Camera -> selected?.let { clip -> CameraPanel(clip, { model.moveCamera(clip, it) }, { panel = Panel.Transform }, close) }
                                Panel.Remap -> selected?.let { RemapPanel(it, ui, model, close) }
                                Panel.Ai -> AiPanel(ai, desk, close)
                                Panel.Critic -> CriticPanel(critic, beats, model, close)
                                Panel.Script -> ScriptPanel(script, model, { model.position }, close)
                                Panel.CaptionList -> CaptionListPanel(captionList, model, { model.position }, onHear = { panel = Panel.Captions }, onClose = close)
                                null -> Unit
                            } }
                        }
                    }

                    if (docked) {
                        val pages = if (selected == null && !ui.picking) menuPages(AppSettings.toolOrder, AppSettings.toolsHidden, AppSettings.toolsRecent) else emptyList()
                        // The page it was left on, or what an edit starts with.
                        val page = pages.firstOrNull { (it.section?.name ?: RECENT) == AppSettings.menuSection } ?: pages.firstOrNull { it.section != null }
                        val tools = if (ui.picking) pickTools(ui, model) else toolsFor(
                            selected = selected,
                            page = page,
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
                        val names = if (selected == null) pages.map { it.label } else Group.entries.map { it.label }
                        Dock(
                            tools, key = "${ui.picking}-${selected?.kind}-${selected != null}-${if (selected == null) page?.label else if (selected.isPicture()) group else null}",
                            pages = names.takeIf { paged && it.isNotEmpty() },
                            pinned = pages.lastIndex.takeIf { selected == null && pages.lastOrNull()?.section == Section.Ai },
                            picked = if (selected == null) pages.indexOf(page).coerceAtLeast(0) else group.ordinal,
                            onBack = if (selected == null) null else {
                                {
                                    model.select(null)
                                    panel = null
                                }
                            },
                            onPage = { at -> if (selected == null) AppSettings.menuSection = pages[at].section?.name ?: RECENT else group = Group.entries[at] },
                            backdrop = backdrop,
                            // Beside a library that stands at the screen's side, not under it.
                            modifier = Modifier.align(Alignment.BottomCenter).padding(end = if (library != null && places.shape == EditorShape.Wide) places.library.width else 0.dp).widthIn(max = DOCK_WIDEST).padding(horizontal = Dimens.float).padding(bottom = foot + Dimens.float).height(dock),
                        )
                    }
                }
            }
        }

        // The library lies over everything under the preview, which stays in sight.
        AnimatedVisibility(
            visible = library != null && !fullscreen,
            modifier = Modifier.at(places.library),
            enter = slideInVertically(Motion.tweenMedium()) { it } + fadeIn(Motion.tweenShort()),
            exit = slideOutVertically(Motion.tweenShort()) { it } + fadeOut(Motion.tweenShort()),
        ) {
            LibraryScreen(shownLibrary, catalogue, model, beats, onReact = { clip, tied, knob ->
                react.choose(clip, tied, knob)
                library = null
                panel = Panel.React
            }, onClose = { library = null }, modifier = Modifier.fillMaxSize(), foot = foot)
        }

        // What the editor has to say, for a moment, over the bottom of the preview.
        ui.message?.let { message ->
            LaunchedEffect(message, ui.offer) {
                // Longer when there is something to answer it with.
                delay(if (ui.offer == null) 3500 else 7000)
                model.dismissMessage()
            }
            Box(Modifier.at(places.preview).padding(bottom = if (fullscreen) foot + Dimens.transport else 6.dp), contentAlignment = Alignment.BottomCenter) {
                Row(
                    // Over the video, which no recording holds: the page's lights are painted behind it.
                    Modifier.widthIn(max = 480.dp).padding(horizontal = Spacing.lg).glass(RoundedCornerShape(Radii.lg), Glasses.thick).clickable { model.dismissMessage() }
                        .semantics { liveRegion = LiveRegionMode.Polite }.padding(start = Spacing.lg, end = if (ui.offer == null) Spacing.lg else Spacing.sm).padding(vertical = if (ui.offer == null) Spacing.md else Spacing.xs),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(message, style = ConcatType.label.copy(fontSize = 13.sp), color = ConcatColors.fg, textAlign = TextAlign.Center, modifier = Modifier.weight(1f, fill = false))
                    ui.offer?.let { offer ->
                        TextButton(onClick = {
                            model.dismissMessage()
                            offer.act()
                        }, modifier = Modifier.padding(start = Spacing.sm)) { Text(stringResource(offer.label)) }
                    }
                }
            }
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

/** The place [spot] says, in a box over the whole editor. */
private fun Modifier.at(spot: Spot): Modifier = offset(spot.x, spot.y).size(spot.width, spot.height)

/** The menu's page of what was last used, as the settings keep it. */
private const val RECENT = "Recent"
/** The tools' glass is no wider than this, however wide the screen. */
private val DOCK_WIDEST = 720.dp

/**
 * The phone's own bars put away in full screen, and the phone turned for a
 * [wide] video; everything as it was after. A tablet shows it well either way.
 */
@Composable
private fun FullScreen(on: Boolean, wide: Boolean) {
    val activity = LocalContext.current as? Activity ?: return
    val phone = LocalConfiguration.current.smallestScreenWidthDp < 600
    DisposableEffect(on, wide) {
        if (!on) return@DisposableEffect onDispose {}
        val turned = phone && wide
        val before = activity.requestedOrientation
        val bars = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        bars.hide(WindowInsetsCompat.Type.systemBars())
        if (turned) activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        onDispose {
            bars.show(WindowInsetsCompat.Type.systemBars())
            if (turned) activity.requestedOrientation = before
        }
    }
}

/** Says that the captions are heard and wait to be looked over, when their panel was closed meanwhile. */
@Composable
private fun CaptionsReady(captions: CaptionsViewModel, model: EditorViewModel, seen: Boolean, onOpen: () -> Unit) {
    val now by captions.ui.collectAsStateWithLifecycle()
    val away by rememberUpdatedState(!seen)
    val open by rememberUpdatedState(onOpen)
    val ready = stringResource(R.string.phoneTasks_captionsReady)
    LaunchedEffect(now.step, now.error) {
        if (!away) return@LaunchedEffect
        val error = now.error
        if (now.step == CaptionsStep.Review) model.say(ready, Offer(R.string.phoneTasks_open) { open() })
        else if (error != null) model.say(error, Offer(R.string.phoneTasks_open) { open() })
    }
}

/** The bar between the preview and the timeline that is pulled to share the height out; two taps give it back as it was. */
@Composable
private fun SizeHandle(onReset: () -> Unit, modifier: Modifier) {
    val reset by rememberUpdatedState(onReset)
    val label = stringResource(R.string.phonePreview_size)
    Box(
        modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures(onDoubleTap = { reset() }) }.semantics { contentDescription = label },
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
    /** What is being worked on, while something is. */
    jobs: @Composable () -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier.fillMaxWidth().height(Dimens.topBar).padding(horizontal = Dimens.float),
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
                    Text(resolution, style = ConcatType.badge, color = ConcatColors.fgMuted)
                    ConcatIcon(ConcatIcons.ChevronDown, tint = ConcatColors.fgMuted, size = 14.dp)
                }
            }
        }
        jobs()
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
    BoxWithConstraints(modifier) {
    // A narrow phone has no room for the length beside four buttons, and half of one on its side has less.
    val tight = maxWidth < if (keyframe != null) 440.dp else 392.dp
    val box = if (maxWidth < 376.dp) 36.dp else 42.dp
    Row(
        Modifier.fillMaxWidth().height(Dimens.transport).padding(horizontal = Dimens.float, vertical = Spacing.xs).glass(CircleShape).padding(start = Spacing.lg, end = 6.dp),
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
                    box = box,
                )
            }
            IconAction(ConcatIcons.Undo, stringResource(R.string.studio_undo), onUndo, enabled = canUndo, size = 20.dp, box = box)
            IconAction(ConcatIcons.Redo, stringResource(R.string.studio_redo), onRedo, enabled = canRedo, size = 20.dp, box = box)
            if (fullscreen) {
                IconAction(ConcatIcons.Shrink, stringResource(R.string.phoneEditor_leaveFullScreen), onFullscreen, tint = ConcatColors.accent, size = 20.dp, box = box)
            } else {
                IconAction(ConcatIcons.Trash, stringResource(R.string.common_delete), { onDelete?.invoke() }, enabled = onDelete != null, size = 20.dp, box = box)
            }
        }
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
            Modifier.height(Dimens.chip).clip(shape).background(if (quality == 1) ConcatColors.launchField else ConcatColors.accentSoft)
                .clickable(onClickLabel = stringResource(R.string.phonePreview_quality)) { open = true }.padding(horizontal = 10.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                listOf("1:1", "1/2", "1/3", "1/4")[(quality - 1).coerceIn(0, 3)],
                style = ConcatType.badge,
                color = if (quality == 1) ConcatColors.fgMuted else ConcatColors.accent,
                maxLines = 1,
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            QUALITIES.forEachIndexed { index, name ->
                DropdownMenuItem(
                    text = { Text(stringResource(name), style = ConcatType.body, color = if (quality == index + 1) ConcatColors.accent else ConcatColors.fg) },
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
 * The tools, floating over the timeline's foot, by pages: their names are a
 * row of their own in the same glass for as long as there are [pages], with
 * the way back to the main menu where there is one. The [pinned] page is a
 * button at the row's end, in sight however far the names reach.
 */
@Composable
private fun Dock(tools: List<Tool>, key: String, pages: List<Int>?, pinned: Int?, picked: Int, onBack: (() -> Unit)?, onPage: (Int) -> Unit, backdrop: Backdrop, modifier: Modifier) {
    Column(
        modifier.fillMaxWidth().glass(RoundedCornerShape(Radii.glass), over = backdrop)
            // Taps between the tools stay in the glass, never reaching the timeline below.
            .clickable(remember { MutableInteractionSource() }, indication = null) {},
        verticalArrangement = Arrangement.Bottom,
    ) {
        AnimatedVisibility(pages != null, Modifier.weight(1f), enter = fadeIn(Motion.tweenShort()), exit = fadeOut(Motion.tweenShort())) {
            Row(Modifier.fillMaxSize().padding(start = 6.dp, end = 6.dp, top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                if (onBack != null) IconAction(ConcatIcons.ChevronLeft, stringResource(R.string.phoneCommon_back), onBack, size = 20.dp, box = 42.dp)
                // Another menu's pages are other tabs: the light does not travel between the two.
                if (pages != null) key(pages) { GlassTabs(pages.filterIndexed { at, _ -> at != pinned }.map { stringResource(it) }, picked, onPage, Modifier.weight(1f).clip(CircleShape), height = 40.dp, inset = 10.dp) }
                if (pages != null && pinned != null) {
                    val on = picked == pinned
                    IconAction(
                        ConcatIcons.Sparkle, stringResource(pages[pinned]), { onPage(pinned) },
                        Modifier.padding(start = Spacing.xs).background(if (on) ConcatColors.accent else ConcatColors.fieldActive, CircleShape).semantics { this.selected = on },
                        tint = if (on) ConcatColors.fgHot else ConcatColors.accent, size = 20.dp, box = 40.dp,
                    )
                }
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
                        IconAction(tool.icon, stringResource(R.string.phoneCommon_back), tool.onClick, size = 20.dp, box = 42.dp)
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

/** The tools a page of the main menu leads with. */
private val STRONG = setOf("media", "beats", "effects", "text", "sounds", "ai")

/** The toolbar for what is selected (or the menu's [page] when nothing is): only what the engine does. */
@Composable
private fun toolsFor(selected: Clip?, page: MenuPage?, mainTrackId: String?, panel: Panel?, group: Group, actions: ToolActions): List<Tool> {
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
        return listOfNotNull(
            Tool(ConcatIcons.Slot, stringResource(R.string.studio_paste), strong = true, onClick = m::paste).takeIf { a.copied },
        ) + page?.tools.orEmpty().map { tool ->
            val (active, action) = when (tool.id) {
                "beats" -> (panel == Panel.Beats) to open(Panel.Beats)
                "effects" -> false to onClip { a.library(LibraryTab.Effects) }
                "presets" -> false to onClip { a.library(LibraryTab.Presets) }
                "ai" -> (panel == Panel.Ai) to open(Panel.Ai)
                "critic" -> (panel == Panel.Critic) to open(Panel.Critic)
                "colour" -> (panel == Panel.Colour) to onClip(open(Panel.Colour))
                "mixtape" -> (panel == Panel.Mixtape) to open(Panel.Mixtape)
                "football" -> (panel == Panel.Football) to open(Panel.Football)
                "repeat" -> (panel == Panel.Repeat) to open(Panel.Repeat)
                "livephoto" -> (panel == Panel.LivePhoto) to open(Panel.LivePhoto)
                "clones" -> (panel == Panel.Clones) to onClip(open(Panel.Clones))
                "collage" -> (panel == Panel.Collage) to open(Panel.Collage)
                "doodle" -> (panel == Panel.Doodle) to open(Panel.Doodle)
                "versions" -> (panel == Panel.Versions) to open(Panel.Versions)
                "motionblur" -> (panel == Panel.MotionBlur) to open(Panel.MotionBlur)
                "headbump" -> (panel == Panel.HeadBump) to onClip(open(Panel.HeadBump))
                "cutout" -> (panel == Panel.Cutout) to onClip(open(Panel.Cutout))
                "transitions" -> false to onClip { a.library(LibraryTab.Transitions) }
                "media" -> false to a.addMedia
                "text" -> (panel == Panel.TextNew) to open(Panel.TextNew)
                "captions" -> (panel == Panel.Captions) to open(Panel.Captions)
                "captionlist" -> (panel == Panel.CaptionList) to open(Panel.CaptionList)
                "script" -> (panel == Panel.Script) to open(Panel.Script)
                "sounds" -> (a.soundTab == SoundTab.Shelf) to { a.openSound(SoundTab.Shelf) }
                "fromphone" -> false to a.addAudio
                "voice" -> (a.soundTab == SoundTab.Voice) to { a.openSound(SoundTab.Voice) }
                "duck" -> (a.soundTab == SoundTab.Duck) to { a.openSound(SoundTab.Duck) }
                "soundstyles" -> (a.soundTab == SoundTab.Styles) to { a.openSound(SoundTab.Styles) }
                "equalizer" -> (a.soundTab == SoundTab.Equalizer) to { a.openSound(SoundTab.Equalizer) }
                "process" -> (a.soundTab == SoundTab.Process) to { a.openSound(SoundTab.Process) }
                "volume" -> (a.soundTab == SoundTab.Volume) to { a.openSound(SoundTab.Volume) }
                "voiceover" -> (panel == Panel.Voiceover) to open(Panel.Voiceover)
                "speech" -> (panel == Panel.Speech) to open(Panel.Speech)
                "overlay" -> false to a.addOverlay
                "stickers" -> (panel == Panel.Stickers) to open(Panel.Stickers)
                "filters" -> false to onClip { a.library(LibraryTab.Filters) }
                "hits" -> (panel == Panel.Hits) to onClip(open(Panel.Hits))
                "react" -> (panel == Panel.React) to onClip(open(Panel.React))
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
            Tool(tool.icon, stringResource(tool.label), active = active, strong = tool.id in STRONG) {
                AppSettings.toolsRecent = usedTool(AppSettings.toolsRecent, tool.id)
                action()
            }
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
    val react = Tool(ConcatIcons.Meter, stringResource(R.string.phoneReact_title), active = panel == Panel.React, onClick = open(Panel.React))
    val remap = Tool(ConcatIcons.SpeedCurve, stringResource(R.string.phoneRemap_title), active = panel == Panel.Remap, onClick = open(Panel.Remap))
    val speed = Tool(ConcatIcons.SpeedConstant, stringResource(R.string.common_speed), active = panel == Panel.Speed, onClick = open(Panel.Speed))
    val animation = Tool(ConcatIcons.Wand, stringResource(R.string.phoneClipLook_animation), active = panel == Panel.Animation, onClick = open(Panel.Animation))
    val opacity = Tool(ConcatIcons.Eye, stringResource(R.string.common_opacity), active = panel == Panel.Opacity, onClick = open(Panel.Opacity))
    val volume = sound(ConcatIcons.Volume, R.string.phoneCommon_volume, SoundTab.Volume)
    val voice = sound(ConcatIcons.Mic, R.string.voice_title, SoundTab.Voice)
    val duck = sound(ConcatIcons.Meter, R.string.phoneSound_duck, SoundTab.Duck)
    val styles = sound(ConcatIcons.Sparkle, R.string.phoneSound_styles, SoundTab.Styles)
    val equalizer = sound(ConcatIcons.Sliders, R.string.phoneSound_equalizer, SoundTab.Equalizer)
    val process = sound(ConcatIcons.Waveform, R.string.phoneSound_process, SoundTab.Process)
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
        val brush = Tool(ConcatIcons.Brush, stringResource(R.string.phoneBrush_title), active = panel == Panel.Brush, onClick = open(Panel.Brush))
        val flip = Tool(ConcatIcons.FlipH, stringResource(R.string.motion_flip), active = selected.flipH, onClick = m::flip)
        val freeze = Tool(ConcatIcons.Pause, stringResource(R.string.timelinePane_freeze), onClick = m::freeze)
        val transition = Tool(ConcatIcons.Transition, stringResource(R.string.clipInspector_transition)) { a.library(LibraryTab.Transitions) }
        val mute = Tool(if (selected.muted) ConcatIcons.VolumeOff else ConcatIcons.Volume, stringResource(if (selected.muted) R.string.phoneEditor_unmute else R.string.studio_mute), onClick = m::toggleMute)
        return when (group) {
            Group.Edit -> listOfNotNull(split, cutLeft, cutRight, delete, duplicate, over, overCut, pick) + copying + listOfNotNull(slip.takeIf { video }, ripple, freeze, reverse.takeIf { video }, shots.takeIf { video }, script.takeIf { video }, replace, slot)
            Group.Look -> listOfNotNull(effects, onLayer.takeIf { laid > 0 }, presets, hits, react, colour, filters, motionBlur, transition.takeIf { selected.trackId == mainTrackId }, opacity)
            Group.Move -> listOfNotNull(remap.takeIf { video }, speed, headBump, animation, follow, link)
            Group.Frame -> listOfNotNull(transform, crop, cutout, mask, brush, steady.takeIf { video }, reframe.takeIf { video }, flip, reset)
            Group.Sound -> if (video) listOf(volume, mute, styles, equalizer, process, fade, voice, duck, detach, beatMarks, captions) else listOf(captions)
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
        if (!audio) add(react)
        if (audio) add(remap)
        if (selected.kind != ClipKind.Text) add(speed)
        if (audio || grouped) add(volume)
        if (grouped) add(colour)
        if (grouped) add(filters)
        if (audio) add(styles)
        if (audio) add(equalizer)
        if (audio) add(process)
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
