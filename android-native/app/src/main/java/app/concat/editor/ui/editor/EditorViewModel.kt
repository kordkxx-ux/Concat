// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.editor

import android.app.Application
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import androidx.annotation.StringRes
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.ApiException
import app.concat.editor.api.AppliedEffect
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipBounds
import app.concat.editor.api.ClipKey
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Commands
import app.concat.editor.api.JobTracker
import app.concat.editor.api.KeyEase
import app.concat.editor.api.Masks
import app.concat.editor.api.Placed
import app.concat.editor.api.Placement
import app.concat.editor.api.ProjectView
import app.concat.editor.api.ShapeCard
import app.concat.editor.api.Sounding
import app.concat.editor.api.SpeedPoint
import app.concat.editor.api.VOLUME
import app.concat.editor.api.Version
import app.concat.editor.api.errorMessage
import app.concat.editor.api.placed
import app.concat.editor.api.shareAt
import app.concat.editor.api.volumeAt
import app.concat.editor.api.volumeKeys
import app.concat.editor.api.wasCancelled
import app.concat.editor.concat
import app.concat.editor.engine.PreviewBridge
import app.concat.editor.engine.Showing
import app.concat.editor.export.ExportChoice
import app.concat.editor.settings.AppSettings
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** What can be done about a message, on a button beside it. */
class Offer(@StringRes val label: Int, val act: () -> Unit)

data class EditorUi(
    val view: ProjectView? = null,
    val selected: String? = null,
    /** Several clips are being chosen: a tap adds one or lets it go, and [selected] is none meanwhile. */
    val picking: Boolean = false,
    /** Those chosen so. */
    val picked: Set<String> = emptySet(),
    /** The clips last copied, by id: what Paste puts at the playhead, and whose look it can put on others. */
    val copied: List<String> = emptyList(),
    val playing: Boolean = false,
    /** The preview draws the slower way: the phone's graphics failed under it. */
    val previewSlower: Boolean = false,
    val busy: Boolean = false,
    val message: String? = null,
    /** What the message offers to do about it. */
    val offer: Offer? = null,
    /** The clip a reverse is being written for, and how far it is (0..1). */
    val reversing: Pair<String, Float>? = null,
    /** The clip a copy with the frames between is being written for, and how far it is. */
    val smoothing: Pair<String, Float>? = null,
    /** A video is being looked through for its changes of shot. */
    val searching: Boolean = false,
    /** Characters being cut out: whether the model is still being fetched, and how far it is. */
    val cutting: Pair<Boolean, Float>? = null,
    /** The versions kept of the project, newest first; none until they are looked for. */
    val versions: List<Version>? = null,
    /** What the preview's size is divided by: 1 full, 2 half, 3 a third, 4 a quarter. */
    val quality: Int = 1,
    /** What of the edit the preview draws, until the project is closed. */
    val showing: Showing = Showing.Everything,
    /** A finger holds "before": the preview is without effects for as long. */
    val before: Boolean = false,
    /** Each title's and shape's block as the engine painted it, for the transform box. */
    val bounds: Map<String, ClipBounds> = emptyMap(),
    /** The Stickers page's cards, once the engine has said them. */
    val stickers: List<ShapeCard> = emptyList(),
    /** The cover the project names, painted; none while it names none (the timeline shows its first frame). */
    val cover: Bitmap? = null,
)

/**
 * One open project: its state as the API last replied, the playhead, the
 * selection and the preview. Every edit is `edit.apply` (or undo/redo),
 * then `preview.refresh()`, and the reply is the new state, so the screen
 * never guesses. Engine calls run on the IO dispatcher, one edit at a time.
 */
class EditorViewModel(application: Application, val path: String) : AndroidViewModel(application) {
    private val app = application.concat
    internal val api = app.api
    private val _ui = MutableStateFlow(EditorUi())
    val ui: StateFlow<EditorUi> = _ui
    private val playhead = mutableDoubleStateOf(0.0)
    /**
     * The playhead, in seconds. Apart from [ui], since it moves with every
     * frame that plays: what reads it is drawn again then, and nothing else.
     * On a screen it is read as close as can be to where it shows; see
     * [AtPlayhead].
     */
    val position: Double get() = playhead.doubleValue
    val exports get() = app.exports
    val models get() = app.models

    @Volatile private var preview: PreviewBridge? = null
    /** The surface waiting for the preview, when it came first. */
    private var pending: Triple<Surface, Int, Int>? = null
    private val edits = Mutex()
    private val seeks = Channel<Double>(Channel.CONFLATED)
    private val showings = Channel<(PreviewBridge) -> Unit>(Channel.CONFLATED)
    @Volatile private var scrubbedAt = 0L
    private var closed = false
    /** No screen shows this editor again: a preview still being made for it is let go. On the main thread. */
    private var left = false
    /**
     * The app out of sight, from ON_STOP to ON_START: an edit that lands
     * then - one already on its way when the app went - is written as it
     * lands, since nothing else would write it before the process may be
     * frozen or killed. Read and set on the main thread.
     */
    private var hidden = false
    /** Something was changed since the project was opened, or may have been: its card is painted again as it closes. */
    private var edited = false
    /** The write waiting for the edits to pause; see [saveSoon]. */
    private var saving: Job? = null

    init {
        viewModelScope.launch {
            try {
                app.storage.files.opened(path)
                val view = try {
                    api.open(path)
                } catch (error: Exception) {
                    app.storage.files.closed(path)
                    throw error
                }
                _ui.update { it.copy(view = view) }
                val made = withContext(Dispatchers.IO) { api.engine.preview(path).also { it.refresh() } }
                if (left) {
                    withContext(Dispatchers.IO) { made.release() }
                    return@launch
                }
                preview = made
                val share = AppSettings.quality
                made.setQuality(share)
                made.setCopies(AppSettings.copies)
                _ui.update { it.copy(quality = share) }
                pending?.let { (surface, width, height) -> made.attachSurface(surface, width, height, MODE) }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.e(TAG, "could not open $path", error)
                say(error.message ?: t(R.string.phoneEditor_wouldNotOpen))
            }
        }
        // What another app shared into this project, once it is open.
        viewModelScope.launch {
            ui.first { it.view != null }
            app.inbox.collect { delivery ->
                if (delivery == null || delivery.path != path || closed || !app.inbox.compareAndSet(delivery, null)) return@collect
                import(delivery.pictures, audio = false)
                import(delivery.sounds, audio = true)
            }
        }
        // The painted blocks of the titles and shapes, again whenever the
        // project changes, so the transform box sits on what is drawn.
        viewModelScope.launch {
            ui.map { it.view }.distinctUntilChanged().collectLatest { view ->
                if (view == null) return@collectLatest
                try {
                    val bounds = api.bounds(path)
                    _ui.update { it.copy(bounds = bounds) }
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Exception) {
                    Log.w(TAG, "clips.bounds failed", error)
                }
            }
        }
        // The cover, painted again when the document names another.
        viewModelScope.launch {
            ui.map { it.view?.cover?.toString() }.distinctUntilChanged().collectLatest { named ->
                if (named == null) {
                    _ui.update { it.copy(cover = null) }
                    return@collectLatest
                }
                try {
                    val file = File(getApplication<Application>().cacheDir, "cover-${path.hashCode()}.png")
                    api.projectCover(path, file.absolutePath, COVER_SIDE, COVER_SIDE)
                    val painted = withContext(Dispatchers.IO) { BitmapFactory.decodeFile(file.absolutePath) }
                    _ui.update { it.copy(cover = painted) }
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Exception) {
                    Log.w(TAG, "project.cover failed", error)
                }
            }
        }
        viewModelScope.launch {
            try {
                val cards = api.shapes()
                _ui.update { it.copy(stickers = cards) }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "shapes.list failed", error)
            }
        }
        // Scrubs, the latest one only: a drag sends far more than a frame can show.
        viewModelScope.launch(Dispatchers.IO) {
            for (seconds in seeks) preview?.seek(seconds)
        }
        // In turn, so a short press never leaves "before" up.
        viewModelScope.launch(Dispatchers.IO) {
            for (show in showings) preview?.let(show)
        }
        // The playhead, from the engine's clock while it plays.
        viewModelScope.launch {
            while (true) {
                val shown = preview
                if (shown != null && SystemClock.uptimeMillis() - scrubbedAt > 300) {
                    val (at, playing, slower) = withContext(Dispatchers.IO) {
                        Triple(shown.position(), shown.isPlaying(), shown.slower())
                    }
                    playhead.doubleValue = at
                    _ui.update { it.copy(playing = playing, previewSlower = slower) }
                }
                delay(if (_ui.value.playing) 33 else 250)
            }
        }
    }

    // -- the preview's surface, from the SurfaceHolder callbacks (main thread) --

    fun surfaceChanged(surface: Surface, width: Int, height: Int) {
        pending = Triple(surface, width, height)
        preview?.attachSurface(surface, width, height, MODE)
    }

    fun surfaceDestroyed() {
        pending = null
        // Must return only once nothing draws on it.
        preview?.detachSurface()
    }

    // -- transport --

    /** Draws the preview at [share] of its size, now and in every project after. */
    fun setQuality(share: Int) {
        AppSettings.quality = share
        _ui.update { it.copy(quality = share) }
        viewModelScope.launch(Dispatchers.IO) { preview?.setQuality(share) }
    }

    /** Leaves the blur or the effects out of the preview, until the project is closed. */
    fun show(showing: Showing) {
        _ui.update { it.copy(showing = showing) }
        reshow()
    }

    /** The lane and the start of the cutout a brush is over. */
    private var painted: Pair<Int, Long>? = null

    /** [clip] shown whole with what its cutout keeps tinted, for a brush; none for the edit as it is. */
    fun showPainting(clip: Clip?) {
        val lane = clip?.let { of -> _ui.value.view?.tracks?.indexOfFirst { it.id == of.trackId } } ?: -1
        painted = if (clip == null || lane < 0) null else lane to Math.round(clip.start * 1000)
        reshow()
    }

    private fun reshow() {
        val (showing, before) = _ui.value.let { it.showing to it.before }
        val over = painted
        showings.trySend { shown -> if (before) shown.setShowing(Showing.NoEffects) else if (over != null) shown.showPainting(over.first, over.second) else shown.setShowing(showing) }
    }

    /** The picture without its effects while [held], then as it was. */
    fun showBefore(held: Boolean) {
        _ui.update { it.copy(before = held) }
        reshow()
    }

    fun togglePlay() {
        val shown = preview ?: return
        viewModelScope.launch(Dispatchers.IO) {
            if (shown.isPlaying()) shown.pause() else shown.play()
            _ui.update { it.copy(playing = shown.isPlaying()) }
        }
    }

    fun pause() {
        val shown = preview ?: return
        viewModelScope.launch(Dispatchers.IO) {
            shown.pause()
            _ui.update { it.copy(playing = false) }
        }
    }

    /** The stretch being played for [playSpan]. */
    private var span: Job? = null

    /** Plays from one moment to another and stops there, unless it is stopped or moved elsewhere first. */
    fun playSpan(from: Double, to: Double) {
        val shown = preview ?: return
        span?.cancel()
        span = viewModelScope.launch(Dispatchers.IO) {
            val start = from.coerceAtLeast(0.0)
            shown.pause()
            shown.seek(start)
            shown.play()
            scrubbedAt = 0
            _ui.update { it.copy(playing = shown.isPlaying()) }
            while (shown.isPlaying()) {
                delay(30)
                val at = shown.position()
                if (at < start - 0.5 || at > to + 0.5) return@launch
                if (at >= to) shown.pause()
            }
            _ui.update { it.copy(playing = false) }
        }
    }

    /** Moves the playhead to [seconds] at once, the frame as soon as the engine can. */
    fun scrubTo(seconds: Double) {
        val duration = _ui.value.view?.duration ?: 0.0
        val at = seconds.coerceIn(0.0, duration)
        scrubbedAt = SystemClock.uptimeMillis()
        if (_ui.value.playing) pause()
        playhead.doubleValue = at
        seeks.trySend(at)
    }

    fun select(clipId: String?) = _ui.update { it.copy(selected = clipId, picking = false, picked = emptySet()) }

    // -- several clips at once --

    /** Starts choosing several, with the selected clip the first of them. */
    fun startPicking() = _ui.update { it.copy(selected = null, picking = true, picked = setOfNotNull(it.selected)) }

    fun stopPicking() = select(null)

    /** Adds the clip to those chosen, or lets it go. */
    fun pick(clipId: String) = _ui.update { it.copy(selected = null, picking = true, picked = if (clipId in it.picked) it.picked - clipId else it.picked + clipId) }

    /** Everything on the lanes the chosen clips are on; with none chosen, on the main lane. */
    fun pickLanes() = _ui.update { ui ->
        val view = ui.view ?: return@update ui
        val lanes = view.clips.filter { it.id in ui.picked }.map { it.trackId }.toSet()
            .ifEmpty { setOfNotNull(view.tracks.getOrNull(mainTrackIndex(view))?.id) }
        ui.copy(picked = ui.picked + view.clips.filter { it.trackId in lanes }.map { it.id })
    }

    /** Everything that starts at the playhead or after it, on every lane. */
    fun pickAfter() = _ui.update { ui ->
        ui.copy(picked = ui.view?.clips.orEmpty().filter { it.start >= position - 1e-3 }.map { it.id }.toSet())
    }

    /** What a tool works on: the clips chosen, or the selected one. */
    private fun chosen(): List<Clip> {
        val ui = _ui.value
        val ids = if (ui.picking) ui.picked else setOfNotNull(ui.selected)
        return ui.view?.clips.orEmpty().filter { it.id in ids }
    }

    private fun mainLane(): String? = _ui.value.view?.let { view -> view.tracks.getOrNull(mainTrackIndex(view))?.id }

    /** The chosen clips moved together, their distances kept: one undo step. */
    fun movePicked(shift: GroupShift) {
        val ui = _ui.value
        val view = ui.view ?: return
        val moves = groupMoves(view, ui.picked, groupShift(view, ui.picked, shift))
        if (moves.isNotEmpty()) change(t(R.string.phoneEditor_move)) { apply(Commands.moveClips(moves)) }
    }

    fun copy() {
        val clips = chosen()
        if (clips.isEmpty()) return
        _ui.update { it.copy(copied = clips.map { clip -> clip.id }) }
        say(if (clips.size == 1) t(R.string.phoneTimeline_copiedOne) else t(R.string.phoneTimeline_copied, clips.size))
    }

    /** What was copied and is still in the project, in order of time. */
    private fun copied(): List<Clip> = _ui.value.let { ui -> ui.view?.clips.orEmpty().filter { it.id in ui.copied } }

    /** Copies of the copied clips at the playhead, left chosen. */
    fun paste() {
        val clips = copied()
        if (clips.isEmpty()) return say(t(R.string.phoneTimeline_copiedGone))
        val at = position
        change(t(R.string.studio_paste)) {
            val before = _ui.value.view?.clips.orEmpty().map { it.id }.toSet()
            val view = apply(Commands.copyClips(clips.map { it.id }, at))
            val made = view.clips.map { it.id }.filter { it !in before }.toSet()
            _ui.update { ui ->
                if (made.size > 1) ui.copy(selected = null, picking = true, picked = made)
                else ui.copy(selected = made.firstOrNull() ?: view.createdId, picking = false, picked = emptySet())
            }
            view
        }
    }

    /** The first copied clip's look and sound on the chosen ones; with [placement], where it sits in the frame too. */
    fun pasteLook(placement: Boolean) {
        val from = copied().firstOrNull() ?: return say(t(R.string.phoneTimeline_copiedGone))
        val onto = chosen().map { it.id } - from.id
        if (onto.isEmpty()) return say(t(R.string.phoneTimeline_otherClip))
        change(t(R.string.phoneTimeline_pasteLook)) {
            try {
                apply(Commands.copyLook(from.id, onto, placement))
            } catch (error: ApiException) {
                Log.w(TAG, "copyLook refused", error)
                say(t(R.string.studio_settingsNothingToPaste))
                null
            }
        }
    }

    /**
     * What is left (or right) of the playhead cut off the chosen clips it
     * stands in. The main lane closes up, as when a clip is deleted, and
     * the playhead stays on the same picture.
     */
    fun cut(left: Boolean) {
        val at = position
        val main = mainLane()
        val cuts = chosen().mapNotNull { clip -> cutAt(clip, at, left)?.let { clip to it } }
        if (cuts.isEmpty()) return say(t(R.string.phoneTimeline_headOutside))
        val commands = cuts.map { (clip, cut) -> Commands.trimClip(clip.id, cut.first, cut.second, ripple = clip.trackId == main) }
        change(t(if (left) R.string.phoneTimeline_cutLeft else R.string.phoneTimeline_cutRight)) {
            val view = apply(commands.singleOrNull() ?: Commands.batch(commands))
            if (left) cuts.firstOrNull { (clip, _) -> clip.trackId == main }?.let { (clip, _) -> scrubTo(clip.start) }
            view
        }
    }

    /** The footage under a clip slid by [by] seconds of its file, the clip itself left where it is. */
    fun slip(clipId: String, by: Double) = change(t(R.string.phoneTimeline_slip)) { apply(Commands.slipClip(clipId, by)) }

    // -- lanes, beats and marks --

    fun showLane(trackId: String, visible: Boolean) =
        change(t(if (visible) R.string.phoneTimeline_showLane else R.string.phoneTimeline_hideLane)) { apply(Commands.setTrackFlag(trackId, "visible", visible)) }

    /** Which beats of a file are marked on its clips, or none. */
    fun markBeats(mediaId: String, marks: BeatMarks?) =
        change(t(R.string.phoneTimeline_beats)) { apply(Commands.setMediaBeats(mediaId, marks?.wire)) }

    /** One of the person's own marks where the playhead is: tapped along to the music, too. */
    fun addMarker() {
        val at = position
        change(t(R.string.phoneTimeline_marker)) { apply(Commands.addMarker(at)) }
    }

    fun moveMarker(id: String, time: Double) = change(t(R.string.phoneTimeline_marker)) { apply(Commands.setMarker(id, time = time)) }

    fun setMarker(id: String, name: String, color: String) =
        change(t(R.string.phoneTimeline_marker)) { apply(Commands.setMarker(id, name = name, color = color)) }

    fun removeMarkers(ids: List<String>) = change(t(R.string.common_delete)) { apply(Commands.removeMarkers(ids)) }

    // -- edits --

    private fun change(label: String, then: () -> Unit = {}, body: suspend () -> ProjectView?) {
        viewModelScope.launch {
            edits.withLock {
                _ui.update { it.copy(busy = true) }
                try {
                    catchUp()
                    val view = body()
                    if (view != null) {
                        withContext(Dispatchers.IO) { preview?.refresh() }
                        _ui.update { ui ->
                            ui.copy(
                                view = view,
                                selected = ui.selected?.takeIf { view.clip(it) != null },
                                picked = ui.picked.filterTo(HashSet()) { view.clip(it) != null },
                            )
                        }
                        playhead.doubleValue = position.coerceAtMost(view.duration)
                        then()
                    }
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Exception) {
                    Log.w(TAG, "$label failed", error)
                    say(error.message ?: t(R.string.phoneEditor_didNotWork, label))
                } finally {
                    _ui.update { it.copy(busy = false) }
                    saveSoon()
                }
            }
        }
    }

    suspend fun apply(command: JSONObject, gesture: String? = null) = api.apply(path, command, gesture)

    /**
     * What a finger moved last and no edit has taken yet, before the edit
     * asked for after it: left where it was, it came after that edit and put
     * back the chain from before it - an effect just taken off among it.
     */
    private suspend fun catchUp() {
        val moves = listOfNotNull(
            liveChains.tryReceive().getOrNull()?.let { (clipId, field, chain) -> Commands.setChain(clipId, field, chain) to null },
            liveCommands.tryReceive().getOrNull(),
        )
        for ((command, gesture) in moves) {
            try {
                val view = apply(command, gesture)
                _ui.update { it.copy(view = view) }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "a live edit failed", error)
            }
        }
    }

    /**
     * Named actions done by the engine as one undo step, in turn with every
     * other edit; how each went. What it refuses is in the report, not thrown.
     * With [insteadOfLast] the last edit is taken back first.
     */
    suspend fun bridge(actions: JSONArray, insteadOfLast: Boolean = false): JSONObject = edits.withLock {
        _ui.update { it.copy(busy = true) }
        try {
            catchUp()
            if (insteadOfLast) api.undo(path)
            val report = try {
                api.bridgeRun(path, actions)
            } catch (error: Exception) {
                if (insteadOfLast) withContext(NonCancellable) { api.redo(path) }
                throw error
            }
            // Refused, so nothing took the last edit's place: it stays.
            if (insteadOfLast && !report.optBoolean("changed")) api.redo(path)
            if (insteadOfLast || report.optBoolean("changed")) {
                val view = api.get(path)
                withContext(Dispatchers.IO) { preview?.refresh() }
                _ui.update { ui ->
                    ui.copy(view = view, selected = ui.selected?.takeIf { view.clip(it) != null }, picked = ui.picked.filterTo(HashSet()) { view.clip(it) != null })
                }
                playhead.doubleValue = position.coerceAtMost(view.duration)
            }
            // A character cut out is seen cut out once its masks are found.
            if (report.optBoolean("changed") && actions.toString().let { "\"cutout\":true" in it || "cutout_in" in it || "\"cutouts\":true" in it || "\"clones\"" in it || "\"live_photo\"" in it }) prepareCutouts()
            report
        } finally {
            _ui.update { it.copy(busy = false) }
            saveSoon()
        }
    }

    /** The last edit taken back, in turn with every other, for one made afresh in its place. */
    suspend fun takeBack() = step { api.undo(path) }

    /** What [takeBack] took, back again when nothing came in its place. */
    suspend fun putBack() = step { api.redo(path) }

    private suspend fun step(body: suspend () -> ProjectView) = edits.withLock {
        val view = body()
        withContext(Dispatchers.IO) { preview?.refresh() }
        _ui.update { ui -> ui.copy(view = view, selected = ui.selected?.takeIf { view.clip(it) != null }, picked = ui.picked.filterTo(HashSet()) { view.clip(it) != null }) }
        playhead.doubleValue = position.coerceAtMost(view.duration)
        saveSoon()
    }

    /**
     * An edit another screen's model makes (captions placed, a file read
     * aloud): run in turn with every other edit, its reply shown and the
     * preview refreshed, as [change] does; [then] comes after it is shown.
     */
    fun edit(label: String, then: () -> Unit = {}, body: suspend () -> ProjectView?) = change(label, then, body)

    /** Where the playhead was on each timeline a group was opened from. */
    val outside = mutableMapOf<String, Double>()

    /**
     * A clip dragged to [start] on [target]: `moveClips`, or onto a new lane
     * `moveClipsToNewTrack`, which makes the lane and moves the clip in one
     * undo step.
     */
    fun move(clipId: String, start: Double, target: LaneTarget) {
        val at = start.coerceAtLeast(0.0)
        change(t(R.string.phoneEditor_move)) {
            when (target) {
                is LaneTarget.Existing -> apply(Commands.moveClips(listOf(Triple(clipId, at, target.trackId))))
                LaneTarget.NewTop, LaneTarget.NewBottom ->
                    apply(Commands.moveClipsToNewTrack(listOf(clipId to at), bottom = target == LaneTarget.NewBottom))
            }
        }
    }

    /** One end of a clip dragged by [delta] seconds: `trimClip`; the rest of the lane follows only where the person asked for that. */
    fun trim(clipId: String, edge: String, delta: Double) {
        change(t(R.string.phoneEditor_trim)) { apply(Commands.trimClip(clipId, edge, delta, ripple = AppSettings.rippleTrim)) }
    }

    /** A sound file (read aloud, recorded) into the bin and onto the timeline at [at]. */
    fun placeSound(file: String, at: Double, label: String) {
        change(label) {
            val after = api.import(path, file)
            val id = after.createdId ?: after.media.firstOrNull { it.path == file || File(it.path).name == File(file).name }?.id
                ?: return@change after
            val view = apply(Commands.addClipsInSequence(listOf(id), at))
            view.createdId?.let { created -> _ui.update { it.copy(selected = created) } }
            view
        }
    }

    // -- effects, filters, transitions --

    /**
     * A package from the catalogue onto the selected clip: an effect or a
     * filter at the end of its picture chain (`updateClip` with the whole
     * `videoEffects`), a sound effect at the end of its sound chain
     * (`filters`). A transition is a clip of its own, centred on the cut
     * into the selected clip, or at the playhead with nothing selected.
     */
    fun applyPackage(kind: String, packageId: String, name: String) {
        if (kind == "transition") {
            val clip = selectedClip()
            if (clip?.kind == ClipKind.Transition) {
                // A transition clip selected: this one in its place, at its
                // defaults, one undo step. A transition's package is the clip.
                change(t(R.string.clipInspector_transition)) {
                    val view = apply(
                        Commands.batch(
                            listOf(
                                Commands.removeClips(listOf(clip.id), ripple = false),
                                Commands.addTransitionClip(packageId, name, clip.start, clip.duration, clip.trackId),
                            ),
                        ),
                    )
                    view.createdId?.let { id -> _ui.update { it.copy(selected = id) } }
                    view
                }
                return
            }
            val at = clip?.start ?: position
            val start = (at - 0.5).coerceAtLeast(0.0)
            change(t(R.string.clipInspector_transition)) {
                val view = apply(Commands.addTransitionClip(packageId, name, start, duration = 1.0))
                view.createdId?.let { id -> _ui.update { it.copy(selected = id) } }
                view
            }
            return
        }
        val clip = selectedClip() ?: return say(t(R.string.phoneEditor_selectClipFirst))
        val field = if (kind == "audio") "filters" else "videoEffects"
        rechain(name, listOf(clip.id), field) { chainOf(it, field) + AppliedEffect.fresh(packageId) }
    }

    private val liveChains = Channel<Triple<String, String, List<JSONObject>>>(Channel.CONFLATED)

    init {
        viewModelScope.launch {
            for ((clipId, field, chain) in liveChains) {
                edits.withLock {
                    try {
                        val view = apply(Commands.setChain(clipId, field, chain))
                        saveSoon()
                        withContext(Dispatchers.IO) { preview?.refresh() }
                        _ui.update { it.copy(view = view) }
                    } catch (error: CancellationException) {
                        throw error
                    } catch (error: Exception) {
                        Log.w(TAG, "live parameter failed", error)
                    }
                }
            }
        }
    }

    /**
     * One link of a chain changed as a slider moves: the newest whole chain
     * wins, so a drag sends only what the engine can keep up with.
     */
    fun setLink(clipId: String, field: String, index: Int, link: JSONObject) {
        val clip = _ui.value.view?.clip(clipId) ?: return
        // A transition's package and knobs are the clip itself, not a chain an edit replaces.
        if (clip.kind == ClipKind.Transition) return
        val chain = (if (field == "filters") clip.filters else clip.videoEffects).map { it.raw }.toMutableList()
        if (index !in chain.indices) return
        chain[index] = link
        liveChains.trySend(Triple(clipId, field, chain))
    }

    /** An edit made as a finger moves, and the gesture it is a move of. */
    private val liveCommands = Channel<Pair<JSONObject, String?>>(Channel.CONFLATED)

    init {
        viewModelScope.launch {
            for ((command, gesture) in liveCommands) {
                edits.withLock {
                    try {
                        val view = apply(command, gesture)
                        saveSoon()
                        withContext(Dispatchers.IO) { preview?.refresh() }
                        _ui.update { it.copy(view = view) }
                    } catch (error: CancellationException) {
                        throw error
                    } catch (error: Exception) {
                        Log.w(TAG, "live keyframe failed", error)
                    }
                }
            }
        }
    }

    /** One knob keyed at a share of the clip, as its slider moves. */
    fun setKeyLive(clipId: String, entry: Int, key: String, at: Double, value: Double) {
        liveCommands.trySend(Commands.setEffectKey(clipId, entry, key, at, value) to null)
    }

    fun setKey(clipId: String, entry: Int, key: String, at: Double, value: Double) =
        change(t(R.string.phoneLibrary_key)) { apply(Commands.setEffectKey(clipId, entry, key, at, value)) }

    fun clearKey(clipId: String, entry: Int, key: String, at: Double) =
        change(t(R.string.phoneLibrary_key)) { apply(Commands.clearEffectKey(clipId, entry, key, at)) }

    fun clearKeys(clipId: String, entry: Int, key: String) =
        change(t(R.string.phoneLibrary_key)) { apply(Commands.clearEffectKeys(clipId, entry, key)) }

    /** The knob jumps to [peak] on each of [beats] (seconds of the timeline) and falls back to [rest] before the next. */
    fun pulse(clipId: String, entry: Int, key: String, rest: Double, peak: Double, beats: List<Double>) {
        val clip = _ui.value.view?.clip(clipId) ?: return
        val inside = beats.filter { it >= clip.start - 1e-3 && it < clip.end - 0.05 }.take(160)
        if (inside.isEmpty()) return say(t(R.string.beats_none))
        val commands = ArrayList<JSONObject>()
        fun lay(seconds: Double, value: Double) {
            commands += Commands.setEffectKey(clipId, entry, key, ((seconds - clip.start) / clip.duration).coerceIn(0.0, 1.0), value)
        }
        for ((i, beat) in inside.withIndex()) {
            val room = (inside.getOrNull(i + 1) ?: clip.end) - beat
            if (beat - clip.start > 0.08) lay(beat - 0.04, rest)
            lay(beat, peak)
            lay(beat + minOf(0.32, room * 0.7), rest)
        }
        change(t(R.string.phoneLibrary_pulse)) { apply(Commands.batch(commands)) }
    }

    private fun chainOf(clip: Clip, field: String): MutableList<JSONObject> =
        (if (field == "filters") clip.filters else clip.videoEffects).map { it.raw }.toMutableList()

    /**
     * Where a link that was at [index] is in [chain] now: still there, moved
     * by an edit since, or none when it is gone. A second tap on the same
     * cross finds it gone, and takes nothing else off.
     */
    private fun placeOf(link: JSONObject, index: Int, chain: List<JSONObject>): Int? {
        val same = link.toString()
        if (chain.getOrNull(index)?.toString() == same) return index
        return chain.indexOfFirst { it.toString() == same }.takeIf { it >= 0 }
    }

    /** A link drawn later (over more of the others) or earlier. */
    fun moveLink(clipId: String, field: String, from: Int, to: Int) {
        val chain = chainOf(_ui.value.view?.clip(clipId) ?: return, field)
        if (from !in chain.indices || to !in chain.indices) return
        chain.add(to, chain.removeAt(from))
        change(t(R.string.phoneEditor_move)) { apply(Commands.setChain(clipId, field, chain)) }
    }

    fun duplicateLink(clipId: String, field: String, index: Int) {
        val link = _ui.value.view?.clip(clipId)?.let { chainOf(it, field).getOrNull(index) } ?: return
        rechain(t(R.string.studio_duplicate), listOf(clipId), field) { clip ->
            chainOf(clip, field).also { chain -> placeOf(link, index, chain)?.let { chain.add(it + 1, JSONObject(chain[it].toString())) } }
        }
    }

    /** The clip's whole stack on every picture of its track, in place of theirs. */
    fun copyChainToAll(clipId: String, only: ((String) -> Boolean)? = null) {
        val view = _ui.value.view ?: return
        val clip = view.clip(clipId) ?: return
        val commands = view.clips.filter { it.id != clipId && it.trackId == clip.trackId && it.isPicture() }.map { other ->
            val chain = if (only == null) {
                clip.videoEffects.map { it.raw }
            } else {
                clip.videoEffects.filter { only(it.id) }.map { it.raw } + other.videoEffects.filter { !only(it.id) }.map { it.raw }
            }
            Commands.setChain(other.id, "videoEffects", chain)
        }
        if (commands.isEmpty()) return say(t(R.string.phoneLibrary_onlyClip))
        change(t(R.string.phoneHits_allClips)) {
            val after = apply(if (commands.size == 1) commands[0] else Commands.batch(commands))
            say(t(R.string.phoneLibrary_copied, commands.size))
            after
        }
    }

    /** [links] over what the clip has, or over what every picture of its track has: one undo step. */
    fun addChain(name: String, links: List<JSONObject>, everywhere: Boolean) {
        val chosen = selectedClip()?.takeIf { it.kind != ClipKind.Transition && it.kind != ClipKind.Audio && it.kind != ClipKind.SoundLayer && it.kind != ClipKind.Camera }
        val clips = if (!everywhere && chosen != null) listOf(chosen) else pictures(everywhere)
        if (clips.isEmpty() || links.isEmpty()) return say(t(R.string.phoneEditor_selectClipFirst))
        if (chosen == null && !everywhere) select(clips.first().id)
        rechain(name, clips.map { it.id }) { clip -> beforeBlur(clip.videoEffects.map { it.raw }, links.map { JSONObject(it.toString()) }) }
    }

    /**
     * The clips' chains as [chain] makes them, each worked out when the
     * edit's turn comes: worked out when it was asked for, the second of two
     * in a row was made of the chain before the first and took it off again.
     */
    private fun rechain(name: String, clipIds: List<String>, field: String = "videoEffects", chain: (Clip) -> List<JSONObject>) {
        if (clipIds.isEmpty()) return
        change(name) {
            val view = _ui.value.view
            val commands = clipIds.mapNotNull { view?.clip(it) }.map { Commands.setChain(it.id, field, chain(it)) }
            if (commands.isEmpty()) null else apply(if (commands.size == 1) commands[0] else Commands.batch(commands))
        }
    }

    /**
     * The first link of package [id] on the clip changed, or put under the
     * others when it has none: as a slider moves. The colour tools keep the
     * order they are worked in among themselves ([GRADE]).
     */
    fun setOnly(clipId: String, id: String, link: JSONObject, field: String = "videoEffects") {
        val chain = chainOf(_ui.value.view?.clip(clipId) ?: return, field)
        val at = chain.indexOfFirst { it.optString("id") == id }
        if (at >= 0) {
            chain[at] = link
        } else if (field == "filters") {
            chain.add(link)
        } else {
            chain.add(chain.indexOfLast { GRADE.indexOf(it.optString("id")) in 0 until GRADE.indexOf(id) } + 1, link)
        }
        liveChains.trySend(Triple(clipId, field, chain))
    }

    /** A layer over everything, wearing [links]: as long as the selected clip, or from the playhead for three seconds. */
    fun addLayer(name: String, links: List<JSONObject>) {
        val view = _ui.value.view ?: return
        val first = links.firstOrNull()?.optString("id") ?: return
        val clip = selectedClip()
        val start = clip?.start ?: position.coerceAtMost((view.duration - 0.5).coerceAtLeast(0.0))
        val length = clip?.duration ?: (view.duration - start).coerceIn(0.5, 3.0)
        change(name) {
            val made = apply(Commands.addLayerClip(first, name, start, length))
            val id = made.createdId ?: return@change made
            val after = apply(Commands.setChain(id, "videoEffects", links))
            _ui.update { it.copy(selected = id) }
            after
        }
    }

    // -- a character cut out --

    private val cutouts = JobTracker("cutout", ::onCutout)

    init {
        viewModelScope.launch { api.rawEvents.collect { cutouts.offer(it) } }
    }

    /** The clip's subject on a track of its own above it, wearing [front], with [back] on what stays beneath. */
    fun separate(subject: String, front: List<JSONObject>, back: List<JSONObject>, everywhere: Boolean) {
        val clips = pictures(everywhere)
        if (clips.isEmpty()) return say(t(R.string.phoneEditor_selectClipFirst))
        change(t(R.string.phoneCutout_title)) {
            val view = api.clipsSeparate(path, clips.map { it.id }, subject, plan(front), plan(back))
            prepareCutouts()
            view
        }
    }

    private fun plan(links: List<JSONObject>) = JSONArray().apply {
        links.forEach { put(JSONObject().put("package", it.optString("id")).put("params", it.optJSONObject("params") ?: JSONObject())) }
    }

    /** The clip's background taken away, or given back. */
    fun setCutout(subject: String?) {
        val clip = pictures(false).firstOrNull() ?: return say(t(R.string.phoneEditor_selectClipFirst))
        change(t(R.string.phoneCutout_title)) {
            val view = apply(Commands.setClipCutout(clip.id, subject))
            if (subject != null) prepareCutouts()
            view
        }
    }

    /**
     * A clip's masks as they are to be, whole, and with [chain] the effects
     * that work inside them. Moves of one [gesture] are one undo step, and
     * only the last of those not yet done is done.
     */
    fun setMasks(clip: Clip, masks: List<JSONObject>, chain: List<JSONObject>? = null, gesture: String? = null) {
        val commands = Masks.commands(clip, masks, chain)
        if (gesture == null) send(t(R.string.mask_title), commands) else liveCommands.trySend(commands.single() to gesture)
    }

    /** One stroke of a brush over a clip's cutout, painted at [at]; see [app.concat.editor.api.ConcatApi.cutoutPaint]. */
    fun paintCutout(clipId: String, tool: String, size: Double, points: List<Pair<Double, Double>>, at: Double, subject: String) =
        change(t(R.string.phoneBrush_title)) { api.cutoutPaint(path, clipId, tool, size, points, at, subject).also { prepareCutouts() } }

    /** The strokes after the first [strokes] taken off, another edge, or another [subject] looked for. */
    fun tuneCutout(clipId: String, strokes: Int? = null, feather: Double? = null, subject: String? = null) =
        change(t(R.string.phoneBrush_title)) { api.cutoutTune(path, clipId, strokes, feather, subject).also { if (subject != null) prepareCutouts() } }

    /** The clip's effects with another line round its cutout: [chain] whole. */
    fun putLine(clip: Clip, chain: List<JSONObject>) = change(t(R.string.phoneBrush_line)) { apply(Commands.setChain(clip.id, "videoEffects", chain)) }

    /** Something was cut or painted while the masks before it were being found. */
    private var moreToCut = false
    private var cutShownAt = 0L

    /** Finds the masks that are missing, so the cutouts show while editing. */
    private fun prepareCutouts() {
        if (_ui.value.cutting != null) {
            moreToCut = true
            return
        }
        _ui.update { it.copy(cutting = false to 0f) }
        cutouts.expect()
        viewModelScope.launch {
            try {
                cutouts.start(api.cutoutPrepare(path))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                cutouts.stop()
                _ui.update { it.copy(cutting = null) }
                say(error.message ?: t(R.string.phoneJobs_didNotWork))
            }
        }
    }

    fun cancelCutouts() {
        val job = cutouts.job ?: return
        viewModelScope.launch {
            try {
                api.cutoutCancel(job)
            } catch (error: Exception) {
                Log.w(TAG, "cutout cancel failed", error)
            }
        }
    }

    private fun onCutout(event: JSONObject) {
        when (event.optString("event")) {
            "cutout.progress" -> {
                _ui.update { it.copy(cutting = event.optBoolean("fetching") to event.optDouble("fraction", 0.0).toFloat()) }
                // A stroke's own frame is read first: it is shown long before the last one is.
                val now = SystemClock.uptimeMillis()
                if (painted != null && now - cutShownAt > 1_000) {
                    cutShownAt = now
                    viewModelScope.launch(Dispatchers.IO) { preview?.refresh() }
                }
            }
            "cutout.done" -> {
                cutouts.stop()
                _ui.update { it.copy(cutting = null) }
                viewModelScope.launch(Dispatchers.IO) { preview?.refresh() }
                if (moreToCut) {
                    moreToCut = false
                    prepareCutouts()
                } else if (painted == null) {
                    say(t(R.string.phoneCutout_done))
                }
            }
            "cutout.failed" -> {
                cutouts.stop()
                moreToCut = false
                _ui.update { it.copy(cutting = null) }
                if (!event.wasCancelled()) sayFailed(event) { prepareCutouts() }
            }
        }
    }

    /** A ready colour on the selected clip, in place of another one put on the same way. */
    fun putLook(name: String, links: List<JSONObject>) {
        val clip = pictures(false).firstOrNull() ?: return say(t(R.string.phoneEditor_selectClipFirst))
        rechain(name, listOf(clip.id)) { now -> now.videoEffects.filter { it.id !in LOOKS_BY_ID }.map { it.raw } + links }
    }

    // -- colour taken from a picture --

    /** The clip's colour brought to the picture's at [uri]: both measured small, the difference laid on as one effect. */
    fun matchColour(uri: Uri?) {
        val clip = pictures(false).firstOrNull() ?: return say(t(R.string.phoneEditor_selectClipFirst))
        if (uri == null) return
        select(clip.id)
        change(t(R.string.phoneColour_match)) {
            val wanted = withContext(Dispatchers.IO) {
                val how = BitmapFactory.Options().apply { inSampleSize = 8 }
                getApplication<Application>().contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, how) }?.let(ColourStats::of)
            } ?: throw IOException(t(R.string.phoneJobs_didNotWork))
            val rest = clip.videoEffects.filter { it.id != MATCH }.map { it.raw }
            if (rest.size != clip.videoEffects.size) apply(Commands.setChain(clip.id, "videoEffects", rest))
            val now = frameAt(within(clip), 240)?.let(ColourStats::of) ?: throw IOException(t(R.string.phoneJobs_didNotWork))
            apply(Commands.setChain(clip.id, "videoEffects", listOf(again(clip, MATCH, now.to(wanted))) + rest))
        }
    }

    /** The playhead when it is on the clip, else the clip's middle. */
    internal fun within(clip: Clip): Double = position.takeIf { it >= clip.start && it < clip.end } ?: (clip.start + clip.duration / 2)

    /** The frame at [at] as the engine draws it, [high] pixels high; null when it would not. */
    internal suspend fun frameAt(at: Double, high: Int): Bitmap? {
        val view = _ui.value.view ?: return null
        val wide = (high * view.width / view.height.coerceAtLeast(1)).coerceAtLeast(16)
        // A file for each asker: a scope's frame and a match's may be on their way at once.
        val file = File.createTempFile("frame", ".png", getApplication<Application>().cacheDir)
        return try {
            api.previewFrameTo(path, at, file.absolutePath, wide, high)
            withContext(Dispatchers.IO) { BitmapFactory.decodeFile(file.absolutePath) }
        } finally {
            file.delete()
        }
    }

    /** How loud each side of the sound got since it was last asked: 0 to 1 is silence to full scale. */
    internal fun levels(): FloatArray = preview?.levels() ?: FloatArray(0)

    /** The link [id] made anew with [params], still held to the target the one it replaces was on: without its mask it would cover the frame. */
    internal fun again(clip: Clip, id: String, params: JSONObject): JSONObject {
        val link = JSONObject().put("id", id).put("params", params).put("enabled", true)
        clip.videoEffects.firstOrNull { it.id == id }?.raw?.optString("mask")?.takeIf { it.isNotEmpty() }?.let { link.put("mask", it) }
        return link
    }

    fun removeLink(clipId: String, field: String, index: Int) {
        removeLinks(clipId, listOf(field to index))
    }

    /** Several links off one clip at once, (field, index) each: one undo step. */
    fun removeLinks(clipId: String, links: List<Pair<String, Int>>) {
        val clip = _ui.value.view?.clip(clipId) ?: return
        if (links.isEmpty()) return
        // Known by what they are: an edit before this one may have moved them.
        val chosen = links.mapNotNull { (field, index) -> chainOf(clip, field).getOrNull(index)?.let { Triple(field, index, it) } }
        change(t(R.string.common_remove)) {
            val now = _ui.value.view?.clip(clipId) ?: return@change null
            val commands = listOf("videoEffects", "filters").mapNotNull { field ->
                val chain = chainOf(now, field)
                val gone = chosen.filter { it.first == field }.mapNotNull { (_, index, link) -> placeOf(link, index, chain) }.toSet()
                if (gone.isEmpty()) null else Commands.setChain(clipId, field, chain.filterIndexed { i, _ -> i !in gone })
            }
            if (commands.isEmpty()) null else apply(commands.singleOrNull() ?: Commands.batch(commands))
        }
    }

    /**
     * [hit] at [amount] put on the selected clip, or on every picture of
     * its track: off again when the selected clip has it at that strength.
     */
    fun toggleHit(hit: Hit, amount: Double, everywhere: Boolean) {
        val clip = selectedClip() ?: return
        val view = _ui.value.view ?: return
        val off = clip.videoEffects.any { it.id == hit.id && it.params["amount"] == amount }
        val clips = if (everywhere) {
            view.clips.filter { it.trackId == clip.trackId && (it.kind == ClipKind.Video || it.kind == ClipKind.Image) }
        } else {
            listOf(clip)
        }
        rechain(hit.name, clips.map { it.id }) { one ->
            val chain = one.videoEffects.filter { it.id != hit.id }.map { it.raw }.toMutableList()
            if (!off) {
                val params = JSONObject().put("amount", amount)
                hit.with.forEach { (key, value) -> params.put(key, value) }
                chain += again(one, hit.id, params)
            }
            chain
        }
    }

    /** The clips an edit asked for in words is about: the selected one, or every picture of the main lane. */
    internal fun pictures(everywhere: Boolean): List<Clip> {
        val view = _ui.value.view ?: return emptyList()
        val isPicture = { clip: Clip -> clip.kind == ClipKind.Video || clip.kind == ClipKind.Image }
        val chosen = selectedClip()?.takeIf(isPicture)
        if (!everywhere && chosen != null) return listOf(chosen)
        val lanes = view.clips.filter(isPicture).groupBy { it.trackId }
        val lane = chosen?.trackId ?: lanes.maxByOrNull { (_, clips) -> clips.sumOf { it.duration } }?.key ?: return emptyList()
        if (everywhere) return lanes[lane].orEmpty()
        val at = position
        return lanes[lane].orEmpty().filter { at >= it.start && at < it.end }.take(1)
    }

    /** [id] put on with [params], over one of the same kind. */
    fun addEffect(id: String, name: String, params: Map<String, Double>, everywhere: Boolean) {
        rechain(name, pictures(everywhere).map { it.id }) { clip ->
            beforeBlur(clip.videoEffects.filter { it.id != id }.map { it.raw }, listOf(again(clip, id, JSONObject(params))))
        }
    }

    /** Every effect taken off. */
    fun clearEffects(everywhere: Boolean) {
        rechain(t(R.string.common_effects), pictures(everywhere).map { it.id }) { emptyList() }
    }

    /** The transition [id] on the cut into the clip, or on every cut of its lane, where there is none yet. */
    fun addTransitions(id: String, name: String, seconds: Double, everywhere: Boolean) {
        val view = _ui.value.view ?: return
        val lane = pictures(true).sortedBy { it.start }
        val wanted = pictures(everywhere).map { it.id }.toSet()
        val held = view.clips.filter { it.kind == ClipKind.Transition }
        val commands = lane.zipWithNext().filter { (a, b) -> b.id in wanted && kotlin.math.abs(a.end - b.start) < 0.02 }
            .filter { (_, b) -> held.none { b.start > it.start - 0.05 && b.start < it.end + 0.05 } }
            .mapNotNull { (a, b) ->
                val length = minOf(seconds, a.duration * 0.9, b.duration * 0.9)
                if (length < 0.1) null else Commands.addTransitionClip(id, name, (b.start - length / 4).coerceAtLeast(0.0), length)
            }
        if (commands.isNotEmpty()) change(name) { apply(if (commands.size == 1) commands[0] else Commands.batch(commands)) }
    }

    /** One pace for the clip, or for all. */
    fun setSpeeds(speed: Double, everywhere: Boolean) {
        val commands = pictures(everywhere).filter { it.kind == ClipKind.Video }.map { Commands.setClipSpeed(it.id, speed) }
        if (commands.isNotEmpty()) change(t(R.string.common_speed)) { apply(if (commands.size == 1) commands[0] else Commands.batch(commands)) }
    }

    /** A speed graph by its shape for the clip, or for all. */
    fun shapeSpeeds(points: List<SpeedPoint>, everywhere: Boolean) {
        val ids = pictures(everywhere).filter { it.kind == ClipKind.Video }.map { it.id }
        if (ids.isNotEmpty()) change(t(R.string.phoneRemap_title)) { api.clipsShapeSpeed(path, ids, points) }
    }

    /** Chooses the clip an edit is about when none is; whether there is one. */
    fun chooseVideo(): Boolean {
        if (selectedClip()?.kind == ClipKind.Video) return true
        val clip = pictures(false).firstOrNull { it.kind == ClipKind.Video } ?: return false
        select(clip.id)
        return true
    }

    fun undo() = change(t(R.string.studio_undo)) { api.undo(path) }
    fun redo() = change(t(R.string.studio_redo)) { api.redo(path) }

    // -- versions --

    fun loadVersions() = versioned { api.versionsList(path) }
    fun keepVersion(name: String) = versioned(t(R.string.phoneVersions_kept)) { api.versionsKeep(path, name) }
    fun removeVersion(id: String) = versioned { api.versionsRemove(path, id) }

    /** The edit as it was in a version: one undo step, and what it replaces is kept too. */
    fun restoreVersion(id: String) = change(t(R.string.phoneVersions_restore), then = {
        say(t(R.string.phoneVersions_back))
        loadVersions()
    }) { api.versionsRestore(path, id) }

    private fun versioned(done: String? = null, body: suspend () -> List<Version>) {
        change(t(R.string.phoneVersions_title)) {
            val versions = body()
            _ui.update { it.copy(versions = versions) }
            done?.let(::say)
            null
        }
    }

    fun split() {
        val clips = chosen().map { it.id }
        if (clips.isEmpty()) return
        change(t(R.string.phoneEditor_split)) { apply(Commands.splitClips(clips, position)) }
    }

    fun delete() {
        val clips = chosen()
        if (clips.isEmpty()) return
        // What is after it closes up on the main lane alone: a layer's place is over something.
        val main = mainLane()
        val commands = clips.groupBy { it.trackId == main }.map { (onMain, some) -> Commands.removeClips(some.map { it.id }, ripple = onMain) }
        select(null)
        change(t(R.string.common_delete)) { apply(commands.singleOrNull() ?: Commands.batch(commands)).also { sayDone(t(R.string.phoneTasks_deleted, clips.size.toString()), it) } }
    }

    /**
     * A copy of the whole clip right after it, on its lane, in one undo
     * step: the edit model's own `duplicateClips`.
     */
    fun duplicate() {
        val clip = selectedClip() ?: return
        change(t(R.string.studio_duplicate)) {
            val view = apply(Commands.duplicateClips(listOf(clip.id)))
            view.createdId?.let { id -> _ui.update { it.copy(selected = id) } }
            view
        }
    }

    /**
     * A copy in the same place on a layer over it, left selected: with
     * [cutout] the character alone, whose own effects then leave what is
     * behind alone.
     */
    fun duplicateOver(cutout: Boolean) {
        val clip = selectedClip() ?: return
        viewModelScope.launch {
            try {
                val action = JSONObject().put("do", "duplicate_over").put("clip", clip.id).put("cutout", cutout && clip.isPicture())
                val done = bridge(JSONArray().put(action)).optJSONArray("actions")?.optJSONObject(0)
                if (done?.optBoolean("ok") != true) return@launch say(done?.optString("error")?.ifBlank { null } ?: t(R.string.phoneJobs_didNotWork))
                done.optJSONArray("clips")?.optString(0)?.let { id -> _ui.update { it.copy(selected = id) } }
                say(t(if (cutout) R.string.phoneLayer_cutDone else R.string.phoneLayer_done))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                say(error.message ?: t(R.string.phoneJobs_didNotWork))
            }
        }
    }

    /**
     * The picture under the playhead held for a second: `clips.freeze`, the
     * hold left selected. The playhead has to be inside the clip.
     */
    fun freeze() {
        val clip = selectedClip() ?: return
        val at = position
        val edge = 1.0 / (_ui.value.view?.fps ?: 30.0)
        if (at <= clip.start + edge || at >= clip.end - edge) return say(t(R.string.phoneEditor_moveInsideToFreeze))
        change(t(R.string.timelinePane_freeze)) {
            val view = api.clipsFreeze(path, clip.id, at)
            view.clips.firstOrNull { it.trackId == clip.trackId && kotlin.math.abs(it.start - at) < 1e-6 }
                ?.let { hold -> _ui.update { it.copy(selected = hold.id) } }
            view
        }
    }

    /** A picked file in place of the selected clip's, its place, length and look kept. */
    fun replace(uri: Uri?) {
        val clip = selectedClip() ?: return
        if (uri == null) return
        change(t(R.string.export_replace)) {
            app.storage.bring(listOf(uri)) { (file) -> api.clipsReplace(path, clip.id, file.absolutePath) }
        }
    }

    private val reverses = JobTracker("reverse", ::onReverse)
    private val smooths = JobTracker("smooth", ::onSmooth)
    private val scenes = JobTracker("scenes", ::onScenes)

    /** The clip looked through for its shots. */
    private var scenesOf: String? = null

    /** The reverse being written is the way back of a Reverse Remap. */
    private var returning = false

    init {
        viewModelScope.launch {
            api.rawEvents.collect {
                reverses.offer(it)
                smooths.offer(it)
                scenes.offer(it)
            }
        }
    }

    /**
     * The selected clip's span written backwards (`clips.reverse`, a job),
     * then shown from the copy (`clips.useReversed`) as one undo step.
     */
    fun reverse(thereAndBack: Boolean = false) {
        val clip = selectedClip() ?: return
        if (_ui.value.reversing != null) return say(t(R.string.phoneEditor_reverseRunning))
        returning = thereAndBack
        _ui.update { it.copy(reversing = clip.id to 0f) }
        reverses.expect()
        viewModelScope.launch {
            try {
                reverses.start(api.clipsReverse(path, clip.id))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                reverses.stop()
                _ui.update { it.copy(reversing = null) }
                say(error.message ?: t(R.string.phoneEditor_reverseNotStarted))
            }
        }
    }

    fun cancelReverse() {
        val job = reverses.job ?: return
        viewModelScope.launch {
            try {
                api.reverseCancel(job)
            } catch (error: Exception) {
                Log.w(TAG, "reverse cancel failed", error)
            }
        }
    }

    private fun onReverse(event: JSONObject) {
        when (event.optString("event")) {
            "reverse.progress" -> _ui.update { ui ->
                ui.copy(reversing = ui.reversing?.copy(second = event.optDouble("fraction", 0.0).toFloat()))
            }
            "reverse.done" -> {
                reverses.stop()
                _ui.update { it.copy(reversing = null) }
                if (returning) {
                    change(t(R.string.phoneRemap_back)) { api.clipsBoomerang(path, event, Ramps.fastSlow, Ramps.slowFast) }
                } else {
                    change(t(R.string.common_reverse)) { api.clipsUseReversed(path, event) }
                }
            }
            "reverse.failed" -> {
                reverses.stop()
                val clip = _ui.value.reversing?.first
                val back = returning
                _ui.update { it.copy(reversing = null) }
                if (!event.wasCancelled()) sayFailed(event, again(clip) { reverse(back) })
            }
        }
    }

    /**
     * Smooth slow motion on the selected clip: its span written with the
     * frames between its frames, then shown from that copy; off again when
     * it already is.
     */
    fun toggleSmooth() {
        val clip = selectedClip() ?: return
        if (clip.smooth) return change(t(R.string.phoneRemap_smooth)) { apply(Commands.setClipEnhanced(clip.id, false)) }
        if (_ui.value.smoothing != null) return
        _ui.update { it.copy(smoothing = clip.id to 0f) }
        smooths.expect()
        viewModelScope.launch {
            try {
                smooths.start(api.clipsSmooth(path, clip.id))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                smooths.stop()
                _ui.update { it.copy(smoothing = null) }
                say(error.message ?: t(R.string.phoneJobs_didNotWork))
            }
        }
    }

    /** Cuts the selected video up where its footage changes shot by itself. */
    fun splitScenes() {
        val clip = selectedClip()?.takeIf { it.kind == ClipKind.Video } ?: return
        if (_ui.value.searching) return
        scenesOf = clip.id
        say(t(R.string.phoneScenes_looking))
        _ui.update { it.copy(searching = true) }
        scenes.expect()
        viewModelScope.launch {
            try {
                scenes.start(api.clipsScenes(path, clip.id))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                scenes.stop()
                _ui.update { it.copy(searching = false) }
                say(error.message ?: t(R.string.phoneJobs_didNotWork))
            }
        }
    }

    private fun onScenes(event: JSONObject) {
        when (event.optString("event")) {
            "scenes.done" -> {
                scenes.stop()
                _ui.update { it.copy(searching = false) }
                val clipId = event.optString("clipId")
                val cuts = event.optJSONArray("cuts")?.let { list -> (0 until list.length()).map(list::getDouble) }.orEmpty()
                if (cuts.isEmpty()) return say(t(R.string.phoneScenes_none))
                change(t(R.string.phoneScenes_title)) {
                    // From the last to the first: what is left of a cut keeps the clip's id.
                    apply(Commands.batch(cuts.sortedDescending().map { Commands.splitClips(listOf(clipId), it) })).also { sayDone(t(R.string.phoneScenes_done, (cuts.size + 1).toString()), it) }
                }
            }
            "scenes.failed" -> {
                scenes.stop()
                _ui.update { it.copy(searching = false) }
                sayFailed(event, again(event.optString("clipId").ifEmpty { null } ?: scenesOf) { splitScenes() })
            }
        }
    }

    fun cancelSmooth() {
        val job = smooths.job ?: return
        viewModelScope.launch {
            try {
                api.smoothCancel(job)
            } catch (error: Exception) {
                Log.w(TAG, "smooth cancel failed", error)
            }
        }
    }

    private fun onSmooth(event: JSONObject) {
        when (event.optString("event")) {
            "smooth.progress" -> _ui.update { ui ->
                ui.copy(smoothing = ui.smoothing?.copy(second = event.optDouble("fraction", 0.0).toFloat()))
            }
            "smooth.done" -> {
                smooths.stop()
                _ui.update { it.copy(smoothing = null) }
                change(t(R.string.phoneRemap_smooth)) { api.clipsUseSmooth(path, event) }
            }
            "smooth.failed" -> {
                smooths.stop()
                val clip = _ui.value.smoothing?.first
                _ui.update { it.copy(smoothing = null) }
                if (!event.wasCancelled()) sayFailed(event, again(clip) { toggleSmooth() })
            }
        }
    }

    /**
     * The speed graph of the selected clip, or of every video of its track:
     * by its shape, each clip keeping its length, or at the speeds it says.
     */
    fun setSpeedGraph(points: List<SpeedPoint>, keepLength: Boolean, everywhere: Boolean) {
        val clip = selectedClip() ?: return
        val view = _ui.value.view ?: return
        val clips = if (everywhere) view.clips.filter { it.trackId == clip.trackId && it.kind == clip.kind } else listOf(clip)
        change(t(R.string.phoneRemap_title)) {
            if (keepLength) {
                api.clipsShapeSpeed(path, clips.map { it.id }, points)
            } else {
                val commands = clips.map { Commands.setClipSpeedGraph(it.id, points) }
                apply(if (commands.size == 1) commands[0] else Commands.batch(commands))
            }
        }
    }

    fun setSpeed(speed: Double) {
        val clip = selectedClip() ?: return
        change(t(R.string.common_speed)) { apply(Commands.setClipSpeed(clip.id, speed)) }
    }

    fun setSpeedCurve(points: List<Pair<Double, Double>>) {
        val clip = selectedClip() ?: return
        change(t(R.string.speedRamp_curve)) { apply(Commands.setClipSpeedCurve(clip.id, points)) }
    }

    /** The selected clip's volume: a keyframe where it has them, or while they are automatic, else for all of it. */
    fun setVolume(volume: Double) {
        val clip = selectedClip() ?: return
        val at = clip.shareAt(position)
        val keys = clip.volumeKeys
        val command = if (keys.isEmpty() && !AppSettings.autoKey) {
            Commands.updateClip(clip.id, JSONObject().put("volume", volume))
        } else {
            val held = keys.firstOrNull { kotlin.math.abs(it.at - at) <= reach(clip) }
            Commands.setClipKey(clip.id, VOLUME, held?.at ?: at, volume, held?.ease ?: KeyEase.LINEAR)
        }
        change(t(R.string.phoneCommon_volume)) { apply(command) }
    }

    /** Whether the playhead is on a keyframe of [clip]'s volume. */
    fun onVolumeKey(clip: Clip): Boolean = clip.shareAt(position).let { at -> clip.volumeKeys.any { kotlin.math.abs(it.at - at) <= reach(clip) } }

    /** The volume's keyframe at the playhead put on or taken off; the last one gone, the volume stays as it was heard. */
    fun toggleVolumeKey() {
        val clip = selectedClip() ?: return
        val at = clip.shareAt(position)
        val held = clip.volumeKeys.firstOrNull { kotlin.math.abs(it.at - at) <= reach(clip) }
        val heard = clip.volumeAt(at)
        send(
            t(R.string.phoneEditor_keyframe),
            when {
                held == null -> listOf(Commands.setClipKey(clip.id, VOLUME, at, heard))
                clip.volumeKeys.size > 1 -> listOf(Commands.clearClipKey(clip.id, VOLUME, held.at))
                else -> listOf(Commands.clearClipKeys(clip.id, VOLUME), Commands.updateClip(clip.id, JSONObject().put("volume", heard)))
            },
        )
    }

    /** The playhead to the volume's next keyframe, or the one before. */
    fun seekVolumeKey(forward: Boolean) {
        val clip = selectedClip() ?: return
        val at = clip.shareAt(position)
        val all = clip.volumeKeys.map { it.at }.filter { it in 0.0..1.0 }
        val next = if (forward) all.firstOrNull { it > at + reach(clip) } else all.lastOrNull { it < at - reach(clip) }
        next?.let { scrubTo((clip.start + it * clip.duration).coerceAtMost(clip.end - 1e-3)) }
    }

    /** Every keyframe of these clips' volume taken off: each back at the number it is set to. */
    fun clearVolumeKeys(clipIds: List<String>) {
        val keyed = _ui.value.view?.clips.orEmpty().filter { it.id in clipIds && it.volumeKeys.isNotEmpty() }
        send(t(R.string.phoneCommon_volume), keyed.map { Commands.clearClipKeys(it.id, VOLUME) })
    }

    /** The clip the sound screen is for, chosen when none with sound is. */
    fun chooseSound() {
        val view = _ui.value.view ?: return
        Sounding.clip(view, _ui.value.selected, position)?.let { select(it.id) }
    }

    /** The selected video's sound onto a track of its own, left selected; or the two together again. */
    fun toggleDetached() {
        val clip = selectedClip() ?: return
        val view = _ui.value.view ?: return
        val apart = clip.soundOf != null || view.clips.any { it.soundOf == clip.id }
        if (apart) {
            change(t(R.string.studio_reattachAudio)) {
                val after = apply(Commands.reattachAudio(clip.id))
                clip.soundOf?.let { video -> select(video) }
                after
            }
            return
        }
        if (clip.kind != ClipKind.Video || !clip.hasSound) return say(t(R.string.studio_detachNoSound))
        // The engine leaves a silenced video as it is, and would say nothing.
        if (clip.muted) return say(t(R.string.phoneSound_unmuteFirst))
        change(t(R.string.studio_detachAudio)) {
            val after = apply(Commands.detachAudio(clip.id))
            after.clips.firstOrNull { it.soundOf == clip.id }?.let { select(it.id) }
            after
        }
    }

    /** The preview made again from what is on disk: a split voice is heard once its files are there. */
    fun hearAgain() {
        viewModelScope.launch(Dispatchers.IO) { runCatching { preview?.refresh() }.onFailure { Log.w(TAG, "refresh failed", it) } }
    }

    /** The selected clip's opacity: a keyframe where it has them, as [place] does. */
    fun setOpacity(opacity: Double) {
        val clip = selectedClip() ?: return
        place(clip.id, mapOf(Placed.Opacity to opacity))
    }

    fun setFades(fadeIn: Double, fadeOut: Double) {
        val clip = selectedClip() ?: return
        change(t(R.string.motion_fade)) { apply(Commands.updateClip(clip.id, JSONObject().put("fadeIn", fadeIn).put("fadeOut", fadeOut))) }
    }

    /** A crop, mask or animation patch ([ClipLook.kt]) onto the selected clip: one undo step. */
    fun setLook(@StringRes label: Int, patch: JSONObject) {
        val clip = selectedClip() ?: return
        change(t(label)) { apply(Commands.updateClip(clip.id, patch)) }
    }

    fun toggleMute() {
        val clip = selectedClip() ?: return
        change(t(if (clip.muted) R.string.phoneEditor_unmute else R.string.studio_mute)) { apply(Commands.updateClip(clip.id, JSONObject().put("muted", !clip.muted))) }
    }

    /**
     * A lane's sound off, or on: by its own switch, and on again for the
     * clips on it too when every one of them had been silenced by itself.
     */
    fun setTrackSoundMuted(trackId: String, muted: Boolean) {
        val view = _ui.value.view ?: return
        val sounding = view.clips.filter { it.trackId == trackId && it.kind.hasSound }
        val commands = buildList {
            if (view.tracks.any { it.id == trackId && it.muted != muted }) add(Commands.setTrackFlag(trackId, "muted", muted))
            if (!muted && sounding.all { it.muted }) sounding.forEach { add(Commands.updateClip(it.id, JSONObject().put("muted", false))) }
        }
        if (commands.isEmpty()) return
        change(t(if (muted) R.string.studio_mute else R.string.phoneEditor_unmute)) { apply(commands.singleOrNull() ?: Commands.batch(commands)) }
    }

    /** The selected clip's file made a template's slot, or back: the file a person's own replaces when the template is used. */
    fun toggleSlot() {
        val clip = selectedClip() ?: return
        val media = _ui.value.view?.media?.firstOrNull { it.id == clip.mediaId } ?: return
        change(t(R.string.phoneTemplates_slot)) { apply(Commands.setMediaPlaceholder(media.id, !media.placeholder)) }
    }

    fun flip() {
        val clip = selectedClip() ?: return
        change(t(R.string.motion_flip)) { apply(Commands.updateClip(clip.id, JSONObject().put("flipH", !clip.flipH))) }
    }

    /** Half a frame, as a share of [clip]: how near the playhead a keyframe is the one it is on. */
    private fun reach(clip: Clip): Double = 0.5 / ((_ui.value.view?.fps ?: 30.0) * clip.duration.coerceAtLeast(1e-6))

    /**
     * What puts [values] on [clip] with the playhead where it is. A number
     * that has keyframes takes one here, since the number under them is not
     * what shows; so does every number while keyframes are automatic. The
     * rest are the clip's own numbers, for all of its length.
     */
    private fun placing(clip: Clip, values: Map<Placed, Double>): List<JSONObject> {
        val at = clip.shareAt(position)
        val near = reach(clip)
        val commands = mutableListOf<JSONObject>()
        val still = linkedMapOf<String, Double>()
        for ((what, wanted) in values) {
            val value = wanted.coerceIn(what.least, what.most)
            val keys = clip.tracks[what.id].orEmpty()
            when {
                keys.isNotEmpty() || AppSettings.autoKey -> {
                    val held = keys.firstOrNull { kotlin.math.abs(it.at - at) <= near }
                    commands += Commands.setClipKey(clip.id, what.id, held?.at ?: at, value, held?.ease ?: KeyEase.LINEAR)
                }
                what == Placed.Opacity -> commands += Commands.updateClip(clip.id, JSONObject().put("opacity", value))
                else -> still[what.id] = value
            }
        }
        if (still.isNotEmpty()) commands += Commands.setClipTransform(clip.id, still)
        return commands
    }

    private fun send(label: String, commands: List<JSONObject>) {
        if (commands.isEmpty()) return
        change(label) { apply(if (commands.size == 1) commands[0] else Commands.batch(commands)) }
    }

    /**
     * A picture's placement changed by a gesture on the preview or a slider,
     * one undo step: only what changed is written.
     */
    fun place(clipId: String, values: Map<Placed, Double>) {
        val clip = _ui.value.view?.clip(clipId) ?: return
        send(t(R.string.phoneEditor_move), placing(clip, values))
    }

    /**
     * The anchor put somewhere else on the picture, which stays where it is
     * now. One whose offset is keyed keeps its keyframes, and moves.
     */
    fun setAnchor(clipId: String, x: Double, y: Double) {
        val view = _ui.value.view ?: return
        val clip = view.clip(clipId) ?: return
        val from = Placement.of(clip, position)
        val fitted = fittedSize(view, clip, view.width.toFloat(), view.height.toFloat())
        val to = from.anchoredAt(x, y, fitted.width.toDouble(), fitted.height.toDouble(), view.width.toDouble(), view.height.toDouble())
        val commands = mutableListOf(Commands.setAnchor(clip.id, to.anchorX, to.anchorY))
        if (clip.tracks[Placed.X.id].isNullOrEmpty() && clip.tracks[Placed.Y.id].isNullOrEmpty() && (to.offsetX != from.offsetX || to.offsetY != from.offsetY)) {
            commands += Commands.setClipTransform(clip.id, mapOf(Placed.X.id to to.offsetX, Placed.Y.id to to.offsetY))
        }
        send(t(R.string.phoneMove_anchor), commands)
    }

    /** The picture back where it was laid, its keyframes with it. */
    fun resetTransform() {
        val clip = selectedClip() ?: return
        val moves = Placed.entries.filter { it != Placed.Opacity }
        val commands = moves.filter { !clip.tracks[it.id].isNullOrEmpty() }.map { Commands.clearClipKeys(clip.id, it.id) }.toMutableList()
        commands += Commands.setClipTransform(clip.id, moves.associate { it.id to it.rest })
        if (clip.anchorX != 0.0 || clip.anchorY != 0.0) commands += Commands.setAnchor(clip.id, 0.0, 0.0)
        send(t(R.string.phoneCommon_reset), commands)
    }

    /**
     * The keyframe diamond: the selected clip's placement and opacity as
     * they are at the playhead, keyed there, or those keys taken off when
     * it already sits on one.
     */
    fun toggleKeyframe() {
        val clip = selectedClip() ?: return
        if (clip.duration <= 0) return
        val at = clip.shareAt(position)
        if (clip.keyedAt(at, reach(clip))) {
            send(t(R.string.phoneEditor_keyframe), clip.seenTracks.flatMap { (property, keys) -> keys.filter { kotlin.math.abs(it.at - at) <= reach(clip) }.flatMap { off(clip, property, it, at) } })
        } else {
            // A stretch nobody has touched is not worth a keyframe.
            val worth = Placed.entries.filter { it != Placed.Opacity || clip.kind != ClipKind.Camera }.filter { it != Placed.Wide && it != Placed.Tall || clip.placed(it, at) != 1.0 || !clip.tracks[it.id].isNullOrEmpty() }
            send(t(R.string.phoneEditor_keyframe), worth.map { Commands.setClipKey(clip.id, it.id, at, clip.placed(it, at)) })
        }
    }

    /** One number's keyframe at the playhead put on or taken off. */
    fun toggleKey(what: Placed) {
        val clip = selectedClip() ?: return
        val at = clip.shareAt(position)
        val held = clip.tracks[what.id].orEmpty().firstOrNull { kotlin.math.abs(it.at - at) <= reach(clip) }
        send(
            t(R.string.phoneEditor_keyframe),
            if (held != null) off(clip, what.id, held, at) else listOf(Commands.setClipKey(clip.id, what.id, at, clip.placed(what, at))),
        )
    }

    /** [key] taken off; when it is the last of its number, the number stays as it showed. */
    private fun off(clip: Clip, property: String, key: ClipKey, at: Double): List<JSONObject> {
        val clear = Commands.clearClipKey(clip.id, property, key.at)
        val what = Placed.entries.firstOrNull { it.id == property }
        if (what == null || clip.tracks[property].orEmpty().size > 1) return listOf(clear)
        val value = clip.placed(what, at)
        return listOf(clear, if (what == Placed.Opacity) Commands.updateClip(clip.id, JSONObject().put("opacity", value)) else Commands.setClipTransform(clip.id, mapOf(property to value)))
    }

    /** The playhead to the selected clip's next keyframe, or the one before. */
    fun seekKey(forward: Boolean) {
        val clip = selectedClip() ?: return
        val at = clip.shareAt(position)
        val all = clip.seenTracks.values.flatten().map { it.at }.distinct().sorted()
        val next = if (forward) all.firstOrNull { it > at + reach(clip) } else all.lastOrNull { it < at - reach(clip) }
        // The clip's last instant belongs to the next clip: a hair inside it.
        next?.let { scrubTo((clip.start + it * clip.duration).coerceAtMost(clip.end - 1e-3)) }
    }

    /** How the picture comes to the keyframe at the playhead, or to the next one when it is between two. */
    fun setEase(ease: KeyEase) {
        val clip = selectedClip() ?: return
        val keys = easedKeys(clip)
        if (keys.isNotEmpty()) send(t(R.string.phoneMove_ease), listOf(Commands.setEase(clip.id, keys, ease)))
    }

    /**
     * [setEase] as a finger pulls the curve: the picture follows, and all
     * of one [gesture] is one undo step. [keys] are the ones it began
     * with, so a playhead that moves meanwhile does not change them.
     */
    fun pullEase(clipId: String, keys: List<Pair<String, ClipKey>>, ease: KeyEase, gesture: String) {
        if (keys.isNotEmpty()) liveCommands.trySend(Commands.setEase(clipId, keys, ease) to gesture)
    }

    /** The keyframe of each number that [setEase] changes with the playhead where it is. */
    fun easedKeys(clip: Clip): List<Pair<String, ClipKey>> = clip.seenTracks.keys.mapNotNull { property -> easedKey(clip, property)?.let { property to it } }

    private var watching: Job? = null

    /**
     * Plays the way from [from] to [to], shares of [clip], and stops on the
     * keyframe there; anything that stops the preview sooner ends it.
     */
    fun playWay(clip: Clip, from: Double, to: Double) {
        val shown = preview ?: return
        // Past the keyframe it starts from, which would otherwise be the one shown.
        val start = clip.start + (from.coerceAtLeast(0.0) + reach(clip) * 1.5).coerceAtMost(to) * clip.duration
        val end = (clip.start + to * clip.duration).coerceAtMost(clip.end - 1e-3)
        watching?.cancel()
        watching = viewModelScope.launch {
            withContext(Dispatchers.IO) {
                shown.pause()
                shown.seek(start)
                shown.play()
            }
            playhead.doubleValue = start
            _ui.update { it.copy(playing = true) }
            while (true) {
                delay(16)
                val (at, playing) = withContext(Dispatchers.IO) { shown.position() to shown.isPlaying() }
                if (!playing) break
                if (at >= end) {
                    scrubTo(end)
                    break
                }
            }
        }
    }

    /** The keyframe [setEase] changes for one number: the one at the playhead or after it, never the first. */
    fun easedKey(clip: Clip, property: String): ClipKey? {
        val at = clip.shareAt(position)
        return clip.tracks[property].orEmpty().drop(1).firstOrNull { it.at >= at - reach(clip) }
    }

    /** The frame's shape: `project.setVideo`, the rate kept. */
    fun setAspect(width: Int, height: Int) {
        val view = _ui.value.view ?: return
        if (view.width == width && view.height == height) return
        change(t(R.string.phoneEditor_aspect)) { api.setVideo(path, width, height, view.rateNum, view.rateDen) }
    }

    fun setBackground(background: JSONObject) {
        val view = _ui.value.view ?: return
        change(t(R.string.clipInspector_background)) { apply(Commands.setTimelineBackground(view.timelineId, background)) }
    }

    fun rename(name: String) {
        val clean = name.trim()
        if (clean.isEmpty()) return
        change(t(R.string.phoneCommon_rename)) {
            api.rename(path, clean)
            api.get(path)
        }
    }

    /** The clip under the playhead on [trackId], selected: the Edit tool. */
    fun selectAtPlayhead(trackId: String?) {
        val view = _ui.value.view ?: return
        val at = position
        val clip = view.clips.firstOrNull { (trackId == null || it.trackId == trackId) && at >= it.start && at < it.end }
            ?: view.clips.filter { trackId == null || it.trackId == trackId }.minByOrNull { kotlin.math.abs(it.start - at) }
        select(clip?.id)
    }

    /** The text studio on [clipId], or on a title not made yet. */
    fun titleStudio(clipId: String?) = TitleStudio(app, this, viewModelScope, clipId)

    /** Other words in a title, its look kept. */
    fun setWords(clipId: String, words: String) {
        val studio = titleStudio(clipId)
        if (words.isNotBlank() && words != studio.look.words) studio.change(studio.look.saying(words))
        studio.finish()
    }

    /** An edit made as a finger moves, in turn with every other, its reply shown. What fails is only written down: the next one says it all again. */
    suspend fun live(body: suspend () -> ProjectView?) = edits.withLock {
        try {
            val view = body() ?: return@withLock
            saveSoon()
            withContext(Dispatchers.IO) { preview?.refresh() }
            _ui.update { it.copy(view = view) }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            Log.w(TAG, "a live edit failed", error)
        }
    }

    /** Waits until every edit asked for so far is made, with the reverse or the slow motion one of them is waiting for. */
    suspend fun settled() {
        ui.first { it.reversing == null && it.smoothing == null }
        // The edit a finished job ends in is asked for just after the job is said to be over.
        delay(30)
        edits.withLock { }
    }

    /** Undoes back to where there were [mark] steps to undo: what a panel's cross does. */
    fun takeBack(mark: Int) = change(t(R.string.studio_undo)) {
        // Asked for again: an edit may have landed whose reply nobody waited for.
        var view = api.get(path)
        while (view.undoDepth > mark && view.canUndo) view = api.undo(path)
        view
    }

    // -- cover --

    /** The frame under the playhead as the cover. */
    fun setCoverFrame() {
        val at = position
        change(t(R.string.phoneCover_title)) { apply(Commands.setCover(time = at)) }
    }

    /** A picture from the phone as the cover, copied in so the project keeps it. */
    fun setCoverPicture(uri: Uri?) {
        if (uri == null) return
        change(t(R.string.phoneCover_title)) {
            app.storage.bring(listOf(uri)) { (file) -> apply(Commands.setCover(picture = file.absolutePath)) }
        }
    }

    /** Back to a frame early in the edit. */
    fun resetCover() {
        if (_ui.value.view?.cover == null) return
        change(t(R.string.phoneCover_title)) { apply(Commands.setCover()) }
    }

    /** A sticker from the Stickers page at the playhead, over the picture, and selected. */
    fun addSticker(card: ShapeCard, name: String) {
        change(t(R.string.phoneEditor_sticker)) {
            val view = apply(Commands.addShapeClip(position, card.style, name))
            view.createdId?.let { id -> _ui.update { it.copy(selected = id) } }
            view
        }
    }

    /**
     * Picked files copied into the app's storage (the engine reads paths),
     * imported one by one in the order picked, then laid down as one run:
     * pictures after the last picture, sound at the playhead.
     */
    fun import(uris: List<Uri>, audio: Boolean) {
        if (uris.isEmpty()) return
        change(t(R.string.mediaPane_import)) {
            app.storage.bring(uris) { files ->
                var view: ProjectView? = null
                val ids = mutableListOf<String>()
                eachOpened(files) { file ->
                    val after = api.import(path, file.absolutePath)
                    view = after
                    val id = after.createdId ?: after.media.firstOrNull { it.path == file.absolutePath || File(it.path).name == file.name }?.id
                    if (id != null) ids += id
                }
                if (ids.isEmpty()) return@bring view
                val start = if (audio) position else view?.pictureEnd ?: 0.0
                apply(Commands.addClipsInSequence(ids, start))
            }
        }
    }

    /**
     * [take] on each of the picked [files]. One the engine refuses - a broken
     * video among thirty good ones - is passed over and said, and does not
     * keep the others out; when it refuses them all, its reason is thrown.
     */
    private suspend fun eachOpened(files: List<File>, take: suspend (File) -> Unit) {
        var refused = 0
        for (file in files) {
            try {
                take(file)
            } catch (error: ApiException) {
                Log.w(TAG, "a picked file was not taken", error)
                refused++
                if (refused == files.size) throw error
            }
        }
        if (refused > 0) say(t(R.string.phoneEditor_importSkipped, refused.toString(), files.size.toString()))
    }

    /**
     * Picked pictures over the main track: each onto a new lane on top, at
     * the playhead.
     */
    fun importOverlay(uris: List<Uri>) {
        if (uris.isEmpty()) return
        change(t(R.string.phoneEditor_overlay)) {
            app.storage.bring(uris) { files ->
                var view: ProjectView? = null
                eachOpened(files) { file ->
                    val after = api.import(path, file.absolutePath)
                    val id = after.createdId ?: after.media.firstOrNull { it.path == file.absolutePath || File(it.path).name == file.name }?.id
                        ?: return@eachOpened
                    val lane = apply(Commands.addTrack(bottom = false))
                    val trackId = lane.createdId ?: lane.tracks.last().id
                    val laid = apply(Commands.addClip(id, trackId, position, ripple = false))
                    laid.createdId?.let { created -> _ui.update { it.copy(selected = created) } }
                    view = laid
                }
                view
            }
        }
    }

    /** A picked SubRip file's subtitles as captions where it times them, one undo step (#918). */
    /** A SubRip file as captions, low on the frame at the middle size. */
    fun importSubtitles(uri: Uri) {
        change(t(R.string.captions_captions)) {
            app.storage.bring(listOf(uri)) { (file) ->
                try {
                    api.captionsImport(path, file.absolutePath, "bottom", "medium")
                } finally {
                    file.delete()
                }
            }
        }
    }

    // -- export --

    /** [span] is the stretch to write, in seconds, or all of it; a frame is the one at [at]. */
    fun export(choice: ExportChoice, span: ClosedFloatingPointRange<Double>?, at: Double) {
        val view = _ui.value.view ?: return
        pause()
        viewModelScope.launch {
            // The document on disk first: what renders is what was saved.
            try {
                api.save(path)
            } catch (error: Exception) {
                Log.w(TAG, "save before export failed", error)
            }
            exports.start(path, view.name.ifBlank { "OverFlow" }, view.width, view.height, choice, span, at)
                .onFailure { say(it.message ?: t(R.string.phoneEditor_exportNotStarted)) }
        }
    }

    // -- lifecycle --

    /**
     * The app gone out of sight (ON_STOP): the project written now, not
     * after the edits' pause. Once out of sight the process may be frozen
     * or killed at any moment - swiped away in the recent apps, or for
     * memory - so this may be the last write there is. It does not wait
     * for an edit still on its way (a file being copied in can take
     * seconds): that edit writes itself when it lands.
     */
    fun stopped() {
        hidden = true
        saving?.cancel()
        save()
    }

    /** The app back in sight (ON_START): edits are written at the next stop again. */
    fun started() {
        hidden = false
    }

    /**
     * An edit landed: written once the edits pause for [SAVE_PAUSE_MS], so
     * a crash with the app in use loses a moment's work and not everything
     * since it was last put away, and a slider dragged writes once; at once
     * when the app is out of sight.
     */
    private fun saveSoon() {
        edited = true
        saving?.cancel()
        if (hidden) return save()
        saving = viewModelScope.launch {
            delay(SAVE_PAUSE_MS)
            save()
        }
    }

    /**
     * Writes the project as the engine holds it, at once: straight onto an
     * IO thread, on the application's scope, so the screen going with the
     * app cannot cancel it. The engine writes before it replies, and keeps
     * the newest of two writes that cross.
     */
    private fun save() {
        if (closed) return
        app.scope.launch(Dispatchers.IO) {
            try {
                api.save(path)
                unsaved = false
            } catch (error: Exception) {
                Log.w(TAG, "save failed", error)
                // Said once, and again after one that went well.
                if (!unsaved) say(t(R.string.phoneEditor_notSaved))
                unsaved = true
            }
        }
    }

    /** The last write failed, and the person was told. */
    @Volatile private var unsaved = false

    /** The project is being written before it closes. */
    private var closing = false

    /**
     * Back: save, close the project, let the preview go, then [done]. An edit
     * that would not be written is not closed over in silence: the person is
     * told and stays; asked once more, it closes.
     */
    fun close(done: () -> Unit) {
        if (closed || unsaved || _ui.value.view == null) return shut(done)
        if (closing) return
        closing = true
        viewModelScope.launch {
            try {
                api.save(path)
                shut(done)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "save before closing failed", error)
                unsaved = true
                say(t(R.string.phoneEditor_notSaved))
            } finally {
                closing = false
            }
        }
    }

    private fun shut(done: () -> Unit) {
        if (closed) return done()
        closed = true
        left = true
        val shown = preview
        preview = null
        viewModelScope.launch {
            withContext(NonCancellable + Dispatchers.IO) {
                try {
                    shown?.pause()
                    shown?.release()
                    // A project opens on its own timeline, not in the group it was left in.
                    var view = _ui.value.view
                    while (true) view = api.apply(path, Commands.selectTimeline(view?.outerId ?: break))
                    writeCard()
                    api.close(path, save = true)
                    app.storage.files.closed(path)
                } catch (error: Exception) {
                    Log.w(TAG, "close failed", error)
                }
            }
            done()
        }
    }

    /**
     * The projects screen's card for this project: a frame from the edit
     * (`preview.frame` to a PNG in the folder) and its length, written as
     * the editor closes.
     */
    private suspend fun writeCard() {
        val view = _ui.value.view ?: return
        val folder = File(path)
        // Only looked at: the card it has is the one it would get, and painting it can take seconds.
        if (!edited && File(folder, CARD).exists() && (File(folder, THUMBNAIL).exists() || view.clips.isEmpty())) return
        try {
            File(folder, CARD).writeText(
                JSONObject().put("duration", view.duration).put("clips", view.clips.size)
                    .put("savedAt", System.currentTimeMillis()).toString(),
            )
        } catch (error: Exception) {
            Log.w(TAG, "no card for $path", error)
        }
        if (view.clips.isEmpty()) {
            File(folder, THUMBNAIL).delete()
            return
        }
        val tall = view.height >= view.width
        val width = if (tall) 270 else 480
        val height = (width * view.height.toDouble() / view.width.coerceAtLeast(1)).toInt()
        try {
            api.projectCover(path, File(folder, THUMBNAIL).absolutePath, width, height)
        } catch (error: Exception) {
            Log.w(TAG, "no thumbnail for $path: ${error.message}")
        }
    }

    /**
     * The screen is gone for good, closed or with another project opened
     * over it. This model stays until the activity goes, so what the
     * preview holds goes now: its surface, its sound stream and threads.
     */
    fun leave() {
        left = true
        // Edits waiting for their pause are written now: nothing waits for them after this.
        if (saving?.isActive == true) save()
        val shown = preview ?: return
        preview = null
        // At once: the surface goes with the screen.
        shown.detachSurface()
        app.scope.launch(Dispatchers.IO) { shown.release() }
    }

    override fun onCleared() = leave()

    fun dismissMessage() = _ui.update { it.copy(message = null, offer = null) }
    fun t(@StringRes id: Int, vararg args: Any): String = getApplication<Application>().getString(id, *args)
    fun say(message: String, offer: Offer? = null) = _ui.update { it.copy(message = message, offer = offer) }

    /** Says what was done to the edit, now [view], and offers to undo it for as long as nothing was done after. */
    private fun sayDone(message: String, view: ProjectView) = say(message, Offer(R.string.studio_undo) { if (_ui.value.view?.undoDepth == view.undoDepth) undo() })

    /** Says why a job of the engine's failed, and offers to try it again. */
    private fun sayFailed(event: JSONObject, again: () -> Unit) = say(event.errorMessage(t(R.string.phoneJobs_didNotWork)), Offer(R.string.phoneTasks_retry, again))

    /** A job's clip chosen again, if it is still there, and the job [start]ed on it. */
    private fun again(clipId: String?, start: () -> Unit): () -> Unit = {
        if (clipId != null && _ui.value.view?.clip(clipId) != null) {
            select(clipId)
            start()
        }
    }
    private fun selectedClip() = _ui.value.view?.clip(_ui.value.selected)

    companion object {
        private const val TAG = "concat-editor"
        /** Vulkan, falling back to OpenGL ES inside the engine. */
        private const val MODE = "vulkan"
        /** The projects screen's card for a project: its frame and its facts, in its folder. */
        const val THUMBNAIL = ".concat-thumb.png"
        const val CARD = ".concat-card.json"
        /** The timeline's cover square, painted at this many pixels a side. */
        private const val COVER_SIDE = 160
        /** How long the edits pause before they are written, as on the desktop. */
        private const val SAVE_PAUSE_MS = 1500L
    }
}

/** [more] at the end of a chain, but before the motion blur, which has to see what they move. */
private fun beforeBlur(held: List<JSONObject>, more: List<JSONObject>): List<JSONObject> =
    if (held.lastOrNull()?.optString("id") == LIVE_BLUR && more.none { it.optString("id") == LIVE_BLUR }) held.dropLast(1) + more + held.last() else held + more
