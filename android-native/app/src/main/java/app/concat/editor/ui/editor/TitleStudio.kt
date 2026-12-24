// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.net.Uri
import android.provider.OpenableColumns
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.concat.editor.ConcatApplication
import app.concat.editor.R
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Commands
import app.concat.editor.api.FontCard
import app.concat.editor.api.JobTracker
import app.concat.editor.api.Landing
import app.concat.editor.api.TitleLook
import app.concat.editor.api.TitlePreset
import app.concat.editor.api.dressTitle
import app.concat.editor.api.errorMessage
import java.io.File
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * One title at work in the text studio: a new one, made with its first
 * letter, or [clip] restyled. Every change is on the preview at once, the
 * newest standing for those before it, and all of them are one step to
 * undo; [takeBack] leaves the project as it was when this began.
 *
 * Used from the main thread.
 */
class TitleStudio(private val app: ConcatApplication, private val editor: EditorViewModel, private val scope: CoroutineScope, clip: String?) {
    private val api = app.api
    private val gesture = "title-${count.incrementAndGet()}"
    private val lane = editor.ui.value.view?.let { view -> view.clip(clip)?.let { chosen -> view.tracks.firstOrNull { it.id == chosen.trackId } } }

    /** Whether it is a caption: its look is its lane's, and so every caption's there. */
    val caption = lane?.captions != null

    /** The title; none until a new one has a letter. */
    var clipId by mutableStateOf(clip)
        private set
    var look by mutableStateOf(editor.ui.value.view?.clip(clip)?.let { TitleLook.of(it, caption) } ?: TitleLook.fresh)
        private set

    /** The song is being heard for its beats. */
    var listening by mutableStateOf(false)
        private set

    /** Why the letters did not land. */
    var note by mutableStateOf<String?>(null)
        private set
    var fonts by mutableStateOf<List<FontCard>>(emptyList())
        private set
    var presets by mutableStateOf<List<TitlePreset>>(emptyList())
        private set

    private val mark = editor.ui.value.view?.undoDepth ?: 0
    private val wake = Channel<Unit>(Channel.CONFLATED)

    /** Which words landed by what, and when each does. */
    private var landed: Triple<String, String, Landing>? = null
    private var landing: Job? = null

    init {
        // One that lands already keeps its times until its words change.
        val style = editor.ui.value.view?.clip(clip)?.text
        val words = style?.optJSONArray("words")
        val looks = style?.optJSONObject("wordLooks")
        look.by?.let { by -> if (words != null && looks != null) landed = Triple(look.words.trimEnd(), by, Landing(words, looks)) }
    }

    private val work = scope.launch {
        for (change in wake) {
            send()
            if (look.by != null && landedNow() == null) land()
        }
    }

    fun change(next: TitleLook) {
        look = next
        note = null
        wake.trySend(Unit)
    }

    /** Puts the studio away with everything as it is; what is still on its way arrives. */
    fun finish() {
        wake.close()
    }

    /** Puts it away with the project as it was. */
    fun takeBack() {
        scope.launch {
            landing?.cancelAndJoin()
            work.cancelAndJoin()
            editor.takeBack(mark)
        }
    }

    private fun landedNow(): Landing? = landed?.takeIf { it.first == look.words.trimEnd() && it.second == look.by }?.third

    private suspend fun send() {
        if (look.words.isBlank()) return
        val id = clipId
        editor.live {
            if (id == null) {
                val made = api.apply(editor.path, Commands.addTextClip(editor.ui.value.position, look.style.let { it.put("content", look.words.trimEnd()) }))
                clipId = made.createdId
                made
            } else {
                val clip = editor.ui.value.view?.clip(id) ?: return@live null
                val captions = editor.ui.value.view?.tracks?.firstOrNull { it.id == clip.trackId }?.captions
                api.apply(editor.path, Commands.dressTitle(clip, look, landedNow(), captions), gesture)
            }
        }
        if (id == null) {
            clipId?.let(editor::select)
            // What the new title's first step could not carry: a font of the person's own, a move, what changed meanwhile.
            wake.trySend(Unit)
        }
    }

    // -- landing on the beats --

    private fun land() {
        landing?.cancel()
        landing = scope.launch {
            // While somebody types, only the last letter's go is worth it.
            delay(300)
            val by = look.by ?: return@launch
            val id = clipId ?: return@launch
            val words = look.words.trimEnd()
            try {
                listening = true
                hear(id)
                val times = api.titleBeats(editor.path, id, by)
                landed = Triple(words, by, times)
                send()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "the letters did not land", error)
                look = look.copy(by = null)
                note = error.message ?: app.getString(R.string.beats_none)
            } finally {
                listening = false
            }
        }
    }

    /** Has the song over the title heard; one heard before answers at once. */
    private suspend fun hear(id: String) = coroutineScope {
        val view = editor.ui.value.view
        val title = view?.clip(id)
        val over = view?.clips.orEmpty().filter { title != null && it.id != id && it.start < title.end && it.end > title.start }
        val song = over.firstOrNull { it.kind == ClipKind.Audio } ?: over.firstOrNull { it.kind == ClipKind.Video }
            ?: throw IllegalStateException(app.getString(R.string.phoneText_needSong))
        val heard = CompletableDeferred<Unit>()
        val tracker = JobTracker("beats") { event ->
            when (event.optString("event")) {
                "beats.done" -> heard.complete(Unit)
                "beats.failed" -> heard.completeExceptionally(IllegalStateException(event.errorMessage(app.getString(R.string.beats_none))))
            }
        }
        tracker.expect()
        val feed = launch(start = CoroutineStart.UNDISPATCHED) { api.rawEvents.collect { tracker.offer(it) } }
        try {
            tracker.start(api.beatsFind(editor.path, song.id))
            heard.await()
        } finally {
            feed.cancel()
        }
    }

    // -- what there is to pick from --

    /** The fonts and the ready looks, those that can write the title's words first. */
    suspend fun load() {
        try {
            val words = look.words
            fonts = api.fonts(words).sortedBy { !it.covers }
            presets = api.titlePresets(words).sortedBy { !it.covers }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            Log.w(TAG, "the fonts did not come", error)
        }
    }

    /** The engine's picture of [style], as a file. */
    suspend fun cardFile(style: JSONObject, clear: Boolean): String = api.titleCard(style, clear)

    /** A font file from the phone: kept for every project, and the title set in it. */
    fun importFont(uri: Uri?) {
        if (uri == null) return
        scope.launch {
            val name = withContext(Dispatchers.IO) {
                app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
            }.let { File(it ?: "").name.ifBlank { "font.ttf" } }
            val copy = File(File(app.cacheDir, "fonts"), name)
            try {
                withContext(Dispatchers.IO) {
                    copy.parentFile?.mkdirs()
                    app.contentResolver.openInputStream(uri)?.use { from -> copy.outputStream().use { from.copyTo(it) } }
                }
                val font = api.fontsImport(copy.absolutePath).first()
                load()
                change(look.setIn(font))
                editor.say(app.getString(R.string.studio_fontImported, font.family))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "a font was not read", error)
                editor.say(app.getString(R.string.studio_notAFont, name))
            } finally {
                withContext(Dispatchers.IO) { copy.delete() }
            }
        }
    }

    private companion object {
        const val TAG = "overflow-title"
        val count = AtomicInteger()
    }
}
