// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import androidx.annotation.StringRes
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.Follow
import app.concat.editor.api.JobTracker
import app.concat.editor.api.ProjectView
import app.concat.editor.api.errorMessage
import app.concat.editor.api.objects
import app.concat.editor.api.wasCancelled
import app.concat.editor.concat
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** What the finger on the preview does while the tracking panel is open. */
enum class Pointing { Aim, Fix, Rest }

data class TrackUi(
    /** The clip looked at; what is attached lies over it. */
    val film: String? = null,
    val aim: Follow.Aim = Follow.Aim(),
    val pointing: Pointing = Pointing.Aim,
    /** How far a following is; none when none runs. */
    val running: Float? = null,
    /** What was found in each clip since the editor opened. */
    val found: Map<String, Follow.Found> = emptyMap(),
    val ride: Follow.Ride = Follow.Ride(),
    val cast: Follow.Cast? = null,
    val said: String? = null,
    val error: String? = null,
)

/**
 * Motion tracking for the screens: a point or a head followed as a job
 * that outlives the panel, and what goes along with it.
 */
class TrackViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val app = application.concat
    private val api = app.api
    private val _ui = MutableStateFlow(TrackUi())
    val ui: StateFlow<TrackUi> = _ui

    private class Asked(val film: String, val aim: Follow.Aim, val at: Double, val fixes: List<Follow.Fix>, val shape: String)
    private var asked: Asked? = null
    private var stopping = false
    /** The timeline as this panel's last edit left it, and the edit. */
    private var made: ProjectView? = null
    private var last: (() -> JSONObject?)? = null
    private var again = false
    private val jobs = JobTracker("track", ::onEvent)

    init {
        viewModelScope.launch { api.rawEvents.collect(jobs::offer) }
    }

    private fun t(@StringRes id: Int, vararg args: Any): String = getApplication<Application>().getString(id, *args)

    /** The panel is opened: the lowest picture at [position] is looked at, unless one is being already. */
    fun open(view: ProjectView, position: Double) {
        made = null
        last = null
        _ui.update { now ->
            val here = Follow.films(view, position)
            val film = if (now.running != null) now.film else (here.firstOrNull { it.id == now.film } ?: here.firstOrNull())?.id ?: now.film?.takeIf { view.clip(it) != null }
            now.copy(film = film, pointing = resting(now, film), said = null, error = null, cast = null)
        }
    }

    private fun resting(now: TrackUi, film: String?) = if (film in now.found) Pointing.Rest else Pointing.Aim

    fun choose(film: String) = _ui.update { it.copy(film = film, pointing = resting(it, film), aim = it.aim.copy(placed = false), said = null, error = null) }

    fun aim(aim: Follow.Aim) = _ui.update { it.copy(aim = aim) }

    /** Something else in the same clip. */
    fun afresh() = _ui.update { it.copy(pointing = Pointing.Aim, aim = it.aim.copy(placed = false), said = null, error = null) }

    /** Begins or gives up putting it right at [position]. */
    fun fixing(on: Boolean, position: Double) = _ui.update { now ->
        val found = now.found[now.film]
        val spot = found?.let { it.spotAt(position) ?: it.nearest(position) }
        when {
            found == null -> now
            !on || spot == null -> now.copy(pointing = Pointing.Rest)
            else -> now.copy(pointing = Pointing.Fix, aim = found.aim.at(spot.x, spot.y), said = null, error = null)
        }
    }

    fun follow(film: Clip, position: Double) {
        val now = _ui.value
        if (now.running != null) return
        val before = now.found[film.id].takeIf { now.pointing == Pointing.Fix }
        val ask = if (before == null) {
            Asked(film.id, now.aim, position, emptyList(), Follow.shapeOf(film))
        } else {
            Asked(film.id, before.aim, before.at, before.fixed(Follow.Fix(position, now.aim.x, now.aim.y)), before.shape)
        }
        asked = ask
        stopping = false
        jobs.expect()
        _ui.update { it.copy(running = 0f, said = null, error = null) }
        viewModelScope.launch {
            try {
                val job = api.clipsTrack(Follow.request(path, ask.film, ask.aim, ask.at, ask.fixes))
                jobs.start(job)
                if (stopping) cancel(job)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                over(error.message ?: t(R.string.phoneJobs_didNotWork))
            }
        }
    }

    fun stop() {
        stopping = true
        jobs.job?.let(::cancel)
    }

    /** From the app's own scope, so it is told even as the editor closes. */
    private fun cancel(job: String) {
        app.scope.launch { runCatching { api.trackCancel(job) } }
    }

    private fun over(error: String?) {
        jobs.stop()
        asked = null
        _ui.update { it.copy(running = null, error = error) }
    }

    private fun onEvent(event: JSONObject) {
        when (event.optString("event")) {
            "track.progress" -> _ui.update { it.copy(running = event.optDouble("fraction", 0.0).toFloat().coerceIn(0f, 1f)) }
            "track.failed" -> over(if (event.wasCancelled()) null else event.errorMessage(t(R.string.phoneJobs_didNotWork)).let(::told))
            "track.done" -> {
                val ask = asked ?: return
                val found = Follow.found(event.optJSONObject("found") ?: JSONObject(), ask.aim, ask.at, ask.fixes, ask.shape)
                over(null)
                if (found.path.isEmpty()) return _ui.update { it.copy(error = t(R.string.phoneTrack_never)) }
                _ui.update { it.copy(found = it.found + (ask.film to found), pointing = if (it.film == ask.film) Pointing.Rest else it.pointing) }
            }
        }
    }

    /** What the engine says of a place that will not do, in the person's words. */
    private fun told(error: String) = when {
        "no head" in error -> t(R.string.phoneTrack_noHead)
        "nothing to hold on to" in error -> t(R.string.phoneTrack_bare)
        else -> error
    }

    /** [clip] goes along with what was found in [film], from where it is at [position]. */
    fun attach(editor: EditorViewModel, clip: String, film: Clip, position: Double) {
        val found = _ui.value.found[film.id] ?: return
        val rider = editor.ui.value.view?.clip(clip) ?: return
        val at = position.takeIf { it >= film.start && it < film.end && it >= rider.start && it < rider.end }
        put(editor, R.string.phoneTrack_attached) { _ui.value.ride.action(clip, film.id, found.id, at) }
    }

    /** Words made over the thing, going along with it. */
    fun attachWords(editor: EditorViewModel, film: Clip) = edit {
        val found = _ui.value.found[film.id] ?: return@edit
        val report = editor.bridge(JSONArray().put(Follow.words(t(R.string.phoneTrack_words), film)))
        firstError(report)?.let { throw IOException(it) }
        val words = report.optJSONArray("actions")?.optJSONObject(0)?.optJSONArray("clips")?.optString(0).orEmpty()
        if (words.isEmpty()) throw IOException(t(R.string.phoneJobs_didNotWork))
        editor.select(words)
        made = null
        send(editor, R.string.phoneTrack_attached) { _ui.value.ride.action(words, film.id, found.id, null, over = true) }
    }

    fun cast(editor: EditorViewModel, film: Clip, cast: Follow.Cast) {
        val found = _ui.value.found[film.id] ?: return
        _ui.update { it.copy(cast = cast) }
        put(editor, R.string.phoneTrack_cast) { _ui.value.cast?.action(film.id, found.id) }
    }

    /** How a clip goes along, changed; one that goes along since the last edit goes the new way at once. */
    fun ride(editor: EditorViewModel, ride: Follow.Ride) {
        _ui.update { it.copy(ride = ride) }
        val repeat = last ?: return
        if (_ui.value.cast == null && held(editor)) put(editor, R.string.phoneTrack_attached, repeat)
    }

    private fun held(editor: EditorViewModel) = made != null && editor.ui.value.view === made

    /** The next edit stands by itself instead of taking the last one's place. */
    fun settle() {
        made = null
        last = null
        _ui.update { it.copy(cast = null, said = null) }
    }

    private var busy = false

    private fun put(editor: EditorViewModel, @StringRes done: Int, action: () -> JSONObject?) {
        // A choice made while the last is being put in is put in after it.
        if (busy) {
            last = action
            again = true
            return
        }
        edit { send(editor, done, action) }
    }

    private suspend fun send(editor: EditorViewModel, @StringRes done: Int, action: () -> JSONObject?) {
        last = action
        do {
            again = false
            val one = last?.invoke() ?: return
            val instead = held(editor)
            val report = editor.bridge(JSONArray().put(one), insteadOfLast = instead)
            // Refused, the last one is still there to be replaced.
            made = editor.ui.value.view.takeIf { instead }
            firstError(report)?.let { throw IOException(it) }
            made = editor.ui.value.view
        } while (again)
        _ui.update { it.copy(said = t(done)) }
    }

    private fun edit(body: suspend () -> Unit) {
        if (busy) return
        busy = true
        _ui.update { it.copy(said = null, error = null) }
        viewModelScope.launch {
            try {
                body()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            } finally {
                busy = false
                again = false
            }
        }
    }

    private fun firstError(report: JSONObject): String? = report.optJSONArray("actions")?.objects().orEmpty().firstOrNull { !it.optBoolean("ok") }?.optString("error")

    override fun onCleared() = stop()
}
