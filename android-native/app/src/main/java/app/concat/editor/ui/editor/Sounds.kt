// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Log
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.Commands
import app.concat.editor.api.JobTracker
import app.concat.editor.api.Shelf
import app.concat.editor.api.ShelfSound
import app.concat.editor.api.VoiceMix
import app.concat.editor.api.errorMessage
import app.concat.editor.api.wasCancelled
import app.concat.editor.concat
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

data class SoundUi(
    val shelf: Shelf = Shelf.EMPTY,
    /** The shelf is being read or fetched. */
    val looking: Boolean = false,
    /** The app's own list was asked for, and there is none yet. */
    val unpublished: Boolean = false,
    val shelfError: String? = null,
    /** The sound on its way here, and how far it is. */
    val coming: Pair<String, Float>? = null,
    /** The sound being listened to. */
    val playing: String? = null,
    /** Voices being set apart: whether the model is still being fetched, and how far it is. */
    val splitting: Pair<Boolean, Float>? = null,
    /** A clip asks for its voice apart and the splitting was stopped or failed. */
    val unsplit: Boolean = false,
    val voiceError: String? = null,
    /** How far the listening for speech is. */
    val listening: Float? = null,
    val duckSaid: String? = null,
)

/**
 * The sound screen's jobs, which outlive it: the shelf and what is
 * downloaded from it, voices set apart, music turned down under speech.
 */
class SoundViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val app = application.concat
    private val api = app.api
    private val _ui = MutableStateFlow(SoundUi())
    val ui: StateFlow<SoundUi> = _ui

    private val lists = JobTracker("sounds", ::onList)
    private val fetches = JobTracker("sounds", ::onFetch)
    private val voices = JobTracker("voice", ::onVoice)
    private val ducks = JobTracker("duck", ::onDuck)

    init {
        viewModelScope.launch {
            api.rawEvents.collect {
                lists.offer(it)
                fetches.offer(it)
                voices.offer(it)
                ducks.offer(it)
            }
        }
    }

    private fun t(id: Int, vararg with: Any) = getApplication<Application>().getString(id, *with)
    private fun JSONObject.said() = errorMessage(t(R.string.phoneJobs_didNotWork))

    /** Starts a job; a refusal to start it goes to [refused]. */
    private fun begin(tracker: JobTracker, start: suspend () -> String, refused: (String) -> Unit) {
        tracker.expect()
        viewModelScope.launch {
            try {
                tracker.start(start())
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                tracker.stop()
                refused(error.message ?: t(R.string.phoneJobs_didNotWork))
            }
        }
    }

    private fun stop(tracker: JobTracker, cancel: suspend (String) -> Unit) {
        val job = tracker.job ?: return
        viewModelScope.launch {
            try {
                cancel(job)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "a job would not stop", error)
            }
        }
    }

    // -- the shelf --

    /** Reads the shelf, and fetches the app's own list when it was never fetched, or [again]. */
    fun look(again: Boolean = false) {
        if (_ui.value.looking) return
        _ui.update { it.copy(looking = true, shelfError = null) }
        viewModelScope.launch {
            try {
                val shelf = api.sounds()
                _ui.update { it.copy(shelf = shelf) }
                if (shelf.listed && !again || _ui.value.unpublished && !again) return@launch _ui.update { it.copy(looking = false) }
                begin(lists, api::soundsRefresh) { why -> _ui.update { it.copy(looking = false, shelfError = why) } }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(looking = false, shelfError = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    private fun onList(event: JSONObject) {
        lists.stop()
        when (event.optString("event")) {
            "sounds.listed" -> viewModelScope.launch {
                val shelf = runCatching { api.sounds() }.getOrNull()
                _ui.update { it.copy(shelf = shelf ?: it.shelf, looking = false, unpublished = !event.optBoolean("published")) }
            }
            "sounds.failed" -> _ui.update { it.copy(looking = false, shelfError = t(R.string.sounds_offline)) }
        }
    }

    /** What to do with the sound on its way once it is here: lay it, or only listen to it. */
    private class Wanted(val toLay: Boolean, val use: (ShelfSound) -> Unit)

    private var wanted: Wanted? = null

    /** The sound handed to [use], downloaded first when it is not on this phone. */
    private fun having(sound: ShelfSound, toLay: Boolean, use: (ShelfSound) -> Unit) {
        if (sound.file != null) return use(sound)
        wanted = Wanted(toLay, use)
        if (_ui.value.coming?.first == sound.id) return
        // Only the last one asked for is waited for.
        stop(fetches, api::soundsCancel)
        _ui.update { it.copy(coming = sound.id to 0f, shelfError = null) }
        begin(fetches, { api.soundsFetch(sound.id) }) { why -> _ui.update { it.copy(coming = null, shelfError = why) } }
    }

    private fun onFetch(event: JSONObject) {
        val id = event.optString("id")
        when (event.optString("event")) {
            "sounds.progress" -> {
                val total = event.optDouble("total", 0.0)
                if (total > 0) _ui.update { it.copy(coming = id to (event.optDouble("received", 0.0) / total).toFloat()) }
            }
            "sounds.done" -> {
                fetches.stop()
                val file = event.optString("file")
                val shelf = _ui.value.shelf.let { all -> all.copy(sounds = all.sounds.map { if (it.id == id) it.copy(file = file) else it }) }
                _ui.update { it.copy(shelf = shelf, coming = null) }
                val use = wanted?.use
                wanted = null
                if (use != null) shelf.sounds.firstOrNull { it.id == id }?.let(use)
            }
            "sounds.failed" -> {
                fetches.stop()
                wanted = null
                _ui.update { it.copy(coming = null, shelfError = if (event.wasCancelled()) null else event.said()) }
            }
        }
    }

    private var player: MediaPlayer? = null

    /** Plays the sound, or stops it when it is the one playing; the edit falls silent meanwhile. */
    fun listen(sound: ShelfSound, editor: EditorViewModel) {
        val same = _ui.value.playing == sound.id
        hush()
        if (same) return
        having(sound, toLay = false) { here ->
            hush()
            editor.pause()
            val made = MediaPlayer()
            player = made
            _ui.update { it.copy(playing = here.id) }
            try {
                made.setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                made.setOnPreparedListener { it.start() }
                made.setOnCompletionListener { hush() }
                made.setOnErrorListener { _, what, extra ->
                    Log.w(TAG, "a sound did not play: $what $extra")
                    hush()
                    _ui.update { it.copy(shelfError = t(R.string.phoneJobs_didNotWork)) }
                    true
                }
                made.setDataSource(here.file)
                made.prepareAsync()
            } catch (error: Exception) {
                Log.w(TAG, "a sound did not play", error)
                hush()
                _ui.update { it.copy(shelfError = t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    /** Whatever is listened to stops, and what was to be listened to once it came is not. */
    fun hush() {
        if (wanted?.toLay == false) wanted = null
        player?.release()
        player = null
        _ui.update { it.copy(playing = null) }
    }

    /** The sound laid at the playhead as it is now. */
    fun place(sound: ShelfSound, editor: EditorViewModel) {
        val at = editor.ui.value.position
        hush()
        having(sound, toLay = true) { here ->
            editor.edit(here.name) {
                val view = api.soundsPlace(path, here.id, at)
                view.createdId?.let(editor::select)
                view
            }
        }
    }

    /** Files from the phone onto the person's own shelf. */
    fun keep(uris: List<Uri>) {
        if (uris.isEmpty()) return
        viewModelScope.launch {
            try {
                val names = withContext(Dispatchers.IO) { uris.map(::nameOf) }
                app.storage.bring(uris) { files ->
                    for ((file, name) in files.zip(names)) {
                        try {
                            val shelf = api.soundsKeep(file.absolutePath, name ?: file.nameWithoutExtension)
                            _ui.update { it.copy(shelf = shelf, shelfError = null) }
                        } finally {
                            // The shelf has its own copy.
                            file.delete()
                        }
                    }
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(shelfError = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    private fun nameOf(uri: Uri): String? = runCatching {
        app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }?.substringBeforeLast('.')?.ifBlank { null }
    }.getOrNull()

    /** One of the person's own off their shelf; projects it is in keep their copy. */
    fun drop(sound: ShelfSound) {
        if (_ui.value.playing == sound.id) hush()
        viewModelScope.launch {
            try {
                val shelf = api.soundsDrop(sound.id)
                _ui.update { it.copy(shelf = shelf) }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(shelfError = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    // -- the voice --

    private var splitFor: EditorViewModel? = null

    /** Another clip asked while a splitting ran, which knows only those there when it began. */
    private var splitMore = false

    /** The clips' voices at the levels of [mix], or their whole sound: one undo step, then the splitting it needs. */
    fun setVoice(editor: EditorViewModel, clips: List<Clip>, mix: VoiceMix?) {
        if (clips.isEmpty()) return
        editor.edit(t(R.string.voice_title)) {
            val commands = clips.map { Commands.setClipVoice(it.id, mix) }
            val view = api.apply(path, commands.singleOrNull() ?: Commands.batch(commands))
            if (mix != null) split(editor)
            view
        }
    }

    /** Sets apart what is not yet; quick when all of it is. */
    fun split(editor: EditorViewModel) {
        splitFor = editor
        if (_ui.value.splitting != null) {
            splitMore = true
            return
        }
        splitMore = false
        _ui.update { it.copy(splitting = false to 0f, unsplit = false, voiceError = null) }
        begin(voices, { api.voicePrepare(path) }) { why -> _ui.update { it.copy(splitting = null, unsplit = true, voiceError = why) } }
    }

    fun cancelSplit() {
        splitMore = false
        stop(voices, api::voiceCancel)
    }

    private fun onVoice(event: JSONObject) {
        when (event.optString("event")) {
            "voice.progress" -> _ui.update { it.copy(splitting = event.optBoolean("fetching") to event.optDouble("fraction", 0.0).toFloat()) }
            "voice.done" -> {
                voices.stop()
                _ui.update { it.copy(splitting = null) }
                splitFor?.hearAgain()
                if (splitMore) splitFor?.let(::split)
            }
            "voice.failed" -> {
                voices.stop()
                _ui.update { it.copy(splitting = null, unsplit = true, voiceError = if (event.wasCancelled()) null else event.said()) }
            }
        }
    }

    // -- music under speech --

    private var lay: ((Int) -> Unit)? = null

    /** Listens for speech over [music], then turns it down there: one undo step, whatever was laid before replaced. */
    fun duck(editor: EditorViewModel, music: List<String>, level: Double, fade: Double) {
        if (_ui.value.listening != null || music.isEmpty()) return
        _ui.update { it.copy(listening = 0f, duckSaid = null) }
        lay = { times ->
            editor.edit(t(R.string.phoneSound_duck)) {
                val view = api.duckLay(path, music, level, fade)
                _ui.update { it.copy(duckSaid = t(R.string.phoneSound_ducked, times)) }
                view
            }
        }
        begin(ducks, { api.duckFind(path, music) }) { why -> _ui.update { it.copy(listening = null, duckSaid = why) } }
    }

    fun cancelDuck() = stop(ducks, api::duckCancel)

    private fun onDuck(event: JSONObject) {
        when (event.optString("event")) {
            "duck.progress" -> _ui.update { it.copy(listening = event.optDouble("fraction", 0.0).toFloat()) }
            "duck.done" -> {
                ducks.stop()
                val times = event.optJSONArray("speech")?.length() ?: 0
                _ui.update { it.copy(listening = null, duckSaid = if (times == 0) t(R.string.phoneSound_noSpeech) else null) }
                if (times > 0) lay?.invoke(times)
                lay = null
            }
            "duck.failed" -> {
                ducks.stop()
                lay = null
                _ui.update { it.copy(listening = null, duckSaid = if (event.wasCancelled()) null else event.said()) }
            }
        }
    }

    override fun onCleared() {
        player?.release()
        player = null
    }

    private companion object {
        const val TAG = "overflow-sound"
    }
}
