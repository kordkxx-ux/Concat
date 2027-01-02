// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import androidx.annotation.StringRes
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.ProjectView
import app.concat.editor.api.Reframe
import app.concat.editor.api.errorMessage
import app.concat.editor.api.objects
import app.concat.editor.concat
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Motion blur that follows what moved: `overflow.live-blur`. */
const val LIVE_BLUR = "overflow.live-blur"

/** The effect that nods a head: `overflow.head-bump`. */
const val HEAD_BUMP = "overflow.head-bump"

data class BridgeUi(
    /** What is being waited for, and how far along it is; none when nothing is. */
    val stage: Int? = null,
    val fraction: Float = 0f,
    /** Which clip of how many is being looked through, counted from 0; none when it is about one. */
    val part: Pair<Int, Int>? = null,
    /** What came of the last one. */
    val said: String? = null,
    val error: String? = null,
    /** Clips whose head was put in its place by hand: that place is kept when anything else changes. */
    val placed: Map<String, JSONObject> = emptyMap(),
)

/**
 * The engine's named actions for the screens: what they need first - the
 * song listened to, a video looked through for heads - is done before they
 * are, off the screen's thread, once for each file, and can be stopped.
 */
class BridgeViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(BridgeUi())
    val ui: StateFlow<BridgeUi> = _ui
    private var work: Job? = null
    /** Songs heard and clips looked through since the editor opened; the engine keeps them for longer. */
    private val heard = HashSet<String>()
    /** The timeline as the last mixtape left it. */
    private var made: ProjectView? = null
    /** The same of the last football edit. */
    private var kicked: ProjectView? = null
    /** The same of the last edit repeated, and the video it was repeated after. */
    private var repeated: Pair<ProjectView, String>? = null

    private fun t(@StringRes id: Int, vararg args: Any): String = getApplication<Application>().getString(id, *args)

    fun stop() {
        work?.cancel()
    }

    /** Waits for what is being done to be over; what went wrong with it, or nothing. */
    suspend fun settled(): String? {
        work?.join()
        return _ui.value.error
    }

    /** A job of the engine's from its start to its end: what it ended with. */
    suspend fun ended(prefix: String, stage: Int, cancel: (suspend (String) -> Unit)?, part: Pair<Int, Int>? = null, start: suspend () -> String): JSONObject = coroutineScope {
        val events = Channel<JSONObject>(Channel.UNLIMITED)
        // Listening before it starts, so its first words are not missed.
        val ear = launch(start = CoroutineStart.UNDISPATCHED) {
            api.rawEvents.collect { if (it.optString("event").startsWith("$prefix.")) events.trySend(it) }
        }
        fun along(fraction: Float) = if (part == null) fraction.coerceIn(0f, 1f) else Reframe.along(part.first, part.second, fraction)
        _ui.update { it.copy(stage = stage, fraction = along(0f), part = part) }
        var job: String? = null
        try {
            // Its name is waited for even when stopped meanwhile: without it
            // the engine could not be told to stop.
            withContext(NonCancellable) { job = start() }
            for (event in events) {
                if (event.optString("job") != job) continue
                when (event.optString("event").substringAfterLast('.')) {
                    "progress" -> _ui.update { it.copy(fraction = along(event.optDouble("fraction", 0.0).toFloat())) }
                    "done" -> return@coroutineScope event
                    "failed" -> throw IOException(event.errorMessage(t(R.string.phoneJobs_didNotWork)))
                }
            }
            throw IOException(t(R.string.phoneJobs_didNotWork))
        } catch (error: CancellationException) {
            val running = job
            if (running != null && cancel != null) withContext(NonCancellable) { runCatching { cancel(running) } }
            throw error
        } finally {
            ear.cancel()
            _ui.update { it.copy(stage = null, part = null) }
        }
    }

    /** The song the edit goes by, listened to; with [watch] the videos looked through as well. None when there is no song. */
    suspend fun listen(view: ProjectView?, watch: Boolean): JSONObject? {
        val song = view?.clips?.filter { it.kind == ClipKind.Audio }?.maxByOrNull { it.duration } ?: return null
        return ended("beats", R.string.beats_listening, null) { api.beatsFind(path, song.id, watch) }
    }

    /** The heads in a clip, the largest first. A video is looked through once. */
    suspend fun heads(clip: Clip): List<JSONObject> =
        ended("heads", R.string.phoneHead_looking, { api.headsCancel(it) }) { api.clipsHeads(path, clip.id) }.optJSONArray("heads")?.objects().orEmpty()

    /**
     * Smart Reframe: each of [clips] looked through for its people, then the
     * frame and every crop in one edit, which one undo takes back. Stopped
     * on the way, nothing has changed.
     */
    fun reframe(editor: EditorViewModel, clips: List<Clip>, width: Int, height: Int) = run {
        if (clips.isEmpty()) throw IOException(t(R.string.phoneCatalogue_selectToApply))
        val upright = clips.filterNot(Reframe::turned)
        if (upright.isEmpty()) throw IOException(t(R.string.phoneReframe_turned))
        upright.forEachIndexed { index, clip ->
            ended("heads", R.string.phoneReframe_looking, { api.headsCancel(it) }, index to upright.size) { api.clipsHeads(path, clip.id) }
        }
        // What was deleted while it looked is no longer asked for.
        val left = upright.map { it.id }.filter { editor.ui.value.view?.clip(it) != null }
        if (left.isEmpty()) return@run null
        val report = editor.bridge(JSONArray().put(Reframe.action(left, width, height)))
        errorsOf(report).firstOrNull()?.let { throw IOException(it) }
        val framed = report.optJSONArray("actions")?.optJSONObject(0)?.optJSONArray("clips")?.length() ?: 0
        when {
            framed == 0 -> t(R.string.phoneReframe_already)
            upright.size < clips.size -> t(R.string.phoneReframe_some, framed.toString(), clips.size.toString())
            else -> t(R.string.phoneReframe_done, framed.toString())
        }
    }

    private fun run(body: suspend () -> String?) {
        if (work?.isActive == true) return
        _ui.update { it.copy(said = null, error = null) }
        work = viewModelScope.launch {
            try {
                val said = body()
                _ui.update { it.copy(said = said) }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    private fun errorsOf(report: JSONObject): List<String> = report.optJSONArray("actions")?.objects().orEmpty().filter { !it.optBoolean("ok") }.map { it.optString("error") }

    /** The head bump on [clips]: how, in [ask], as the engine's `head_bump` takes it. */
    fun headBump(editor: EditorViewModel, clips: List<Clip>, ask: JSONObject) = run {
        val view = editor.ui.value.view
        val song = view?.clips?.filter { it.kind == ClipKind.Audio }?.maxByOrNull { it.duration }
        if (song != null && !ask.optBoolean("free") && heard.add("song ${song.mediaId}")) listen(view, watch = false)
        val actions = JSONArray()
        for (clip in clips) {
            val place = _ui.value.placed[clip.id]
            if (place == null && clip.kind == ClipKind.Video && "${clip.id} ${clip.start} ${clip.duration}" !in heard) {
                heads(clip)
                heard.add("${clip.id} ${clip.start} ${clip.duration}")
            }
            val action = JSONObject(ask.toString()).put("do", "head_bump").put("clip", clip.id)
            if (place != null) action.put("place", place)
            actions.put(action)
        }
        if (actions.length() == 0) throw IOException(t(R.string.phoneCatalogue_selectToApply))
        val failed = errorsOf(editor.bridge(actions))
        when {
            failed.size == actions.length() && failed.any { "no head was found" in it } -> throw IOException(t(R.string.phoneHead_none))
            failed.size == actions.length() -> throw IOException(failed.first())
            failed.isNotEmpty() -> t(R.string.phoneHead_some, (actions.length() - failed.size).toString(), actions.length().toString())
            song == null && !ask.optBoolean("free") -> t(R.string.phoneHead_noSong)
            else -> null
        }
    }

    /** Knobs of the head bumps already on a clip; those the other way round stay so. */
    fun turnHead(editor: EditorViewModel, clip: Clip, knob: String, value: Double) = run {
        val actions = JSONArray()
        clip.videoEffects.forEachIndexed { index, effect ->
            if (effect.id != HEAD_BUMP) return@forEachIndexed
            val other = knob in listOf("tilt", "sway") && (effect.params[knob] ?: 0.0) < 0
            actions.put(JSONObject().put("do", "set_effect").put("clip", clip.id).put("index", index).put("params", JSONObject().put(knob, if (other) -value else value)))
        }
        if (actions.length() > 0) errorsOf(editor.bridge(actions)).firstOrNull()?.let { throw IOException(it) }
        null
    }

    /** A head put in its place by hand: shares of the picture as it is shown. */
    fun placeHead(editor: EditorViewModel, clip: Clip, place: JSONObject, ask: JSONObject) {
        _ui.update { it.copy(placed = it.placed + (clip.id to place)) }
        val at = clip.videoEffects.indexOfFirst { it.id == HEAD_BUMP }
        if (at < 0) return headBump(editor, listOf(clip), ask)
        run {
            val params = JSONObject()
                .put("head_x", place.getDouble("x") * 100).put("head_y", place.getDouble("y") * 100).put("size", place.getDouble("size") * 100)
                .put("neck_x", place.getDouble("neckX") * 100).put("neck_y", place.getDouble("neckY") * 100)
            val action = JSONObject().put("do", "set_effect").put("clip", clip.id).put("index", at).put("params", params)
            errorsOf(editor.bridge(JSONArray().put(action))).firstOrNull()?.let { throw IOException(it) }
            null
        }
    }

    /** Back to the head the engine finds. */
    fun findAgain(editor: EditorViewModel, clip: Clip, ask: JSONObject) {
        _ui.update { it.copy(placed = it.placed - clip.id) }
        headBump(editor, listOf(clip), ask)
    }

    fun removeHead(editor: EditorViewModel, clips: List<Clip>) = run {
        val actions = JSONArray()
        for (clip in clips) actions.put(JSONObject().put("do", "remove_head_bump").put("clip", clip.id))
        if (actions.length() > 0) editor.bridge(actions)
        null
    }

    /** The clip's character first, cut out over the clip before, and their background with the cut. */
    fun cutoutIn(editor: EditorViewModel, clip: Clip, side: String, outline: Boolean, subject: String) = run {
        val action = JSONObject().put("do", "cutout_in").put("clip", clip.id).put("side", side).put("outline", outline).put("subject", subject)
        val failed = errorsOf(editor.bridge(JSONArray().put(action))).firstOrNull()
        if (failed != null) throw IOException(if ("nobody to come in over" in failed) t(R.string.phoneCutout_needsBefore) else failed)
        t(R.string.phoneCutout_inDone)
    }

    /** Motion blur on [clips], [amount] of it; none for nothing. */
    fun motionBlur(editor: EditorViewModel, clips: List<Clip>, amount: Double) = run {
        if (clips.isEmpty()) throw IOException(t(R.string.phoneCatalogue_selectToApply))
        val action = JSONObject().put("do", "motion_blur").put("clips", JSONArray(clips.map { it.id })).put("amount", amount)
        errorsOf(editor.bridge(JSONArray().put(action))).firstOrNull()?.let { throw IOException(it) }
        null
    }

    /** Into the last clip's face and out of this one's. */
    fun faceZoom(editor: EditorViewModel, clip: Clip) = run {
        val view = editor.ui.value.view
        val before = view?.clips?.firstOrNull { it.id != clip.id && it.trackId == clip.trackId && kotlin.math.abs(it.end - clip.start) < 0.02 } ?: throw IOException(t(R.string.phoneCutout_needsBefore))
        for (one in listOf(before, clip)) if (one.isPicture()) heads(one)
        val report = editor.bridge(JSONArray().put(JSONObject().put("do", "face_zoom").put("clip", clip.id)))
        errorsOf(report).firstOrNull()?.let { throw IOException(it) }
        t(if (report.optJSONArray("actions")?.optJSONObject(0)?.has("note") == true) R.string.phoneCutout_zoomBlind else R.string.phoneCutout_zoomDone)
    }

    /** The whole mixtape edit: the song heard, the videos watched and looked through for heads, then laid out. */
    fun mixtape(editor: EditorViewModel, ask: JSONObject) = run { makeMixtape(editor, ask) }

    suspend fun makeMixtape(editor: EditorViewModel, ask: JSONObject): String {
        // Straight after a football edit: out of the clips as they were before it.
        if (kicked != null && editor.ui.value.view === kicked) editor.takeBack()
        kicked = null
        val view = editor.ui.value.view
        listen(view, watch = true) ?: throw IOException(t(R.string.phoneBeats_needSong))
        // Nothing done since the last one: this one takes its place, rather
        // than cutting its pieces up again.
        val again = made != null && view === made
        val pictures = view?.clips.orEmpty().filter { it.isPicture() && !it.cutout }.sortedBy { it.start }
        // With no stills the first videos are asked about: whose heads they
        // show has to be known before the engine can nod them.
        if (!again && ask.optBoolean("cutouts")) {
            // Only somebody who is there comes in cut out.
            for (clip in pictures.distinctBy { it.mediaId }) heads(clip)
        } else if (!again && pictures.none { it.kind == ClipKind.Image } && !ask.optBoolean("no_head_bump") && (!ask.optBoolean("no_intro") || ask.optBoolean("second_wave"))) {
            // The fourth is whoever the second wave is about.
            for (clip in pictures.take(if (ask.optBoolean("second_wave")) 4 else 3)) heads(clip)
        }
        val report = editor.bridge(JSONArray().put(JSONObject(ask.toString()).put("do", "mixtape")), insteadOfLast = again)
        // Refused, the last one is still there to be replaced.
        made = editor.ui.value.view.takeIf { again }
        errorsOf(report).firstOrNull()?.let { throw IOException(it) }
        made = editor.ui.value.view
        val shots = editor.ui.value.view?.clips.orEmpty().count { it.isPicture() }
        val note = report.optJSONArray("actions")?.optJSONObject(0)?.optString("note").orEmpty()
        return listOfNotNull(
            t(R.string.phoneMixtape_done, shots.toString()),
            t(R.string.phoneMixtape_headless).takeIf { "no head was found" in note },
            t(R.string.phoneMixtape_noWave).takeIf { "no room for a second wave" in note },
        ).joinToString(" ")
    }

    /** The whole football edit: the song heard, the videos watched, the shots' ways back written, then laid out. */
    fun football(editor: EditorViewModel, ask: JSONObject) = run { makeFootball(editor, ask) }

    suspend fun makeFootball(editor: EditorViewModel, ask: JSONObject): String {
        listen(editor.ui.value.view, watch = true) ?: throw IOException(t(R.string.phoneBeats_needSong))
        // Nothing done since the last whole edit: this one takes its place.
        // It goes first, since which ways back are needed is told by the
        // clips as they were before it.
        val now = editor.ui.value.view
        val football = now != null && now === kicked
        val again = football || now != null && now === made
        if (again) editor.takeBack()
        kicked = null
        made = null
        var laid = false
        try {
            val actions = JSONArray().put(JSONObject(ask.toString()).put("do", "football"))
            if (!ask.optBoolean("no_reverse") && editor.ui.value.view?.clips.orEmpty().any { it.kind == ClipKind.Video }) {
                ended("bridge", R.string.phoneFootball_reversing, { api.bridgeCancel(it) }) { api.bridgePrepare(path, actions) }
            }
            val report = editor.bridge(actions)
            errorsOf(report).firstOrNull()?.let { throw IOException(it) }
            laid = true
            kicked = editor.ui.value.view
            val note = report.optJSONArray("actions")?.optJSONObject(0)?.optString("note").orEmpty()
            return listOfNotNull(
                t(R.string.phoneMixtape_done, note.substringBefore(" shots")),
                t(R.string.phoneFootball_early).takeIf { "nothing is shown before the drop" in note },
            ).joinToString(" ")
        } finally {
            // Stopped or refused: the edit that was there comes back.
            if (again && !laid) withContext(NonCancellable) {
                runCatching { editor.putBack() }
                // And the next one takes its place, as this one would have.
                if (football) kicked = editor.ui.value.view else made = editor.ui.value.view
            }
        }
    }

    /** Whether the edit is as the last repeat left it, so that another can take its place. */
    fun canRepeatAgain(view: ProjectView?): Boolean = view != null && repeated?.first === view

    /** The edit of the video [pattern] done again with the other clips; none for the last one's, in its place. */
    fun repeat(editor: EditorViewModel, pattern: String?, sound: Boolean, shuffle: Int) = run { makeRepeat(editor, pattern, sound, shuffle) }

    suspend fun makeRepeat(editor: EditorViewModel, pattern: String?, sound: Boolean, shuffle: Int): String {
        val view = editor.ui.value.view
        val again = pattern == null && canRepeatAgain(view)
        val after = pattern ?: repeated?.second?.takeIf { again } ?: throw IOException(t(R.string.phoneCatalogue_selectToApply))
        if (!again) {
            // The pattern for its cuts, the others for where something happens in them.
            val watched = listOfNotNull(view?.clip(after)) + view?.clips.orEmpty().filter { it.id != after && it.kind == ClipKind.Video }.distinctBy { it.mediaId }
            watched.forEachIndexed { index, clip ->
                ended("scenes", R.string.phoneRepeat_watching, null, index to watched.size) { api.clipsScenes(path, clip.id) }
            }
        }
        val action = JSONObject().put("do", "repeat_edit").put("pattern", after).put("no_sound", !sound).put("shuffle", shuffle)
        val report = editor.bridge(JSONArray().put(action), insteadOfLast = again)
        errorsOf(report).firstOrNull()?.let { why ->
            // Refused, the last one is still there.
            repeated = editor.ui.value.view?.takeIf { again }?.let { it to after }
            throw IOException(why)
        }
        repeated = editor.ui.value.view?.let { it to after }
        return t(R.string.phoneMixtape_done, editor.ui.value.view?.clips.orEmpty().count { it.isPicture() }.toString())
    }

    /** A video watched for where its shots change: how many it has. */
    suspend fun watch(clip: Clip): Int {
        val seen = ended("scenes", R.string.phoneRepeat_watchingOne, null) { api.clipsScenes(path, clip.id) }
        return (seen.optJSONArray("cuts")?.length() ?: 0) + 1
    }

    /** Photos that move as if the camera did. */
    fun livePhoto(editor: EditorViewModel, photos: List<Clip>, ask: JSONObject) = run {
        // Where the head is keeps the character whole at its edges.
        photos.forEachIndexed { index, clip ->
            ended("heads", R.string.phoneReframe_looking, { api.headsCancel(it) }, index to photos.size) { api.clipsHeads(path, clip.id) }
        }
        val report = editor.bridge(JSONArray().put(ask.put("do", "live_photo").put("clips", JSONArray(photos.map { it.id }))))
        errorsOf(report).firstOrNull()?.let { throw IOException(it) }
        t(R.string.phoneLive_done)
    }

    /** Copies of the clip's character that come after it. */
    fun clones(editor: EditorViewModel, clip: Clip, ask: JSONObject) = run {
        val report = editor.bridge(JSONArray().put(ask.put("do", "clones").put("clip", clip.id)))
        errorsOf(report).firstOrNull()?.let { throw IOException(it) }
        t(R.string.phoneLive_done)
    }

    /** Several clips on one screen. */
    fun collage(editor: EditorViewModel, ask: JSONObject) = run {
        val view = editor.ui.value.view
        if (ask.optBoolean("on_beats")) listen(view, watch = false) ?: throw IOException(t(R.string.phoneBeats_needSong))
        // A cell is cut out round a face, where it is known.
        val ids = ask.getJSONArray("clips")
        val clips = (0 until ids.length()).mapNotNull { view?.clip(ids.getString(it)) }
        clips.forEachIndexed { index, clip ->
            ended("heads", R.string.phoneReframe_looking, { api.headsCancel(it) }, index to clips.size) { api.clipsHeads(path, clip.id) }
        }
        val failed = errorsOf(editor.bridge(JSONArray().put(ask.put("do", "collage")))).firstOrNull()
        if (failed != null) throw IOException(if ("too short" in failed) t(R.string.phoneCollage_short) else failed)
        null
    }

    /** What a finger drew, laid at the playhead; [then] once it is there. */
    fun doodle(editor: EditorViewModel, ask: JSONObject, then: () -> Unit) = run {
        val report = editor.bridge(JSONArray().put(ask.put("do", "doodle").put("start", editor.position)))
        errorsOf(report).firstOrNull()?.let { throw IOException(it) }
        then()
        null
    }
}
