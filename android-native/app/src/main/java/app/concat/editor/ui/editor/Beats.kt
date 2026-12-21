// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import androidx.annotation.StringRes
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.JobTracker
import app.concat.editor.api.ProjectView
import app.concat.editor.api.errorMessage
import app.concat.editor.api.wasCancelled
import app.concat.editor.concat
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** How often the picture changes, as `beats.lay`'s `pace`. */
private val PACES: List<Pair<String, Int>> = listOf(
    "auto" to R.string.phoneBeats_auto,
    "bar" to R.string.beats_marksBar,
    "second" to R.string.beats_marksSecond,
    "beat" to R.string.beats_marksEvery,
    "half" to R.string.phoneBeats_half,
)

data class BeatsUi(
    val listening: Boolean = false,
    val songId: String? = null,
    val pace: String = "beat",
    val velocity: Float = 60f,
    val hit: String? = "overflow.cut-hit",
    val hitAmount: Float = 60f,
    val tempo: Double? = null,
    val error: String? = null,
)

/**
 * The edit to the beat of a song: `beats.find` as a job, then `beats.lay`
 * through the editor, one undo step. The beats of a file are heard once.
 */
class BeatsViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(BeatsUi())
    val ui: StateFlow<BeatsUi> = _ui
    private val tracker = JobTracker("beats", ::handle)

    /** What was heard, by the file's id in the bin. */
    private val heard = HashMap<String, Pair<JSONArray, Double?>>()
    private var pending: Pending? = null

    /** The project as the last edit here left it: another go replaces that edit. */
    private var last: ProjectView? = null
    private var seed = 0

    private class Pending(val clip: Clip, val editor: EditorViewModel, val shuffle: Boolean)

    init {
        viewModelScope.launch { api.rawEvents.collect { tracker.offer(it) } }
    }

    private fun t(@StringRes id: Int): String = getApplication<Application>().getString(id)

    fun chooseSong(id: String) = _ui.update { it.copy(songId = id, error = null) }
    fun choosePace(value: String) = _ui.update { it.copy(pace = value) }
    fun setVelocity(value: Float) = _ui.update { it.copy(velocity = value) }
    fun chooseHit(id: String?) = _ui.update { it.copy(hit = id) }
    fun setHitAmount(value: Float) = _ui.update { it.copy(hitAmount = value) }

    /** Makes the edit, hearing the song first when it has not been; [shuffle] deals the moments out again. */
    fun make(clip: Clip, editor: EditorViewModel, shuffle: Boolean) {
        if (_ui.value.listening) return
        _ui.update { it.copy(error = null) }
        val known = heard[clip.mediaId]
        if (known != null) return lay(clip, editor, shuffle, known.first)
        pending = Pending(clip, editor, shuffle)
        _ui.update { it.copy(listening = true) }
        tracker.expect()
        viewModelScope.launch {
            try {
                tracker.start(api.beatsFind(path, clip.id))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                tracker.stop()
                _ui.update { it.copy(listening = false, error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    private fun handle(event: JSONObject) {
        when (event.optString("event")) {
            "beats.done" -> {
                tracker.stop()
                val beats = event.optJSONArray("beats") ?: JSONArray()
                val tempo = event.optDouble("tempo").takeIf { !it.isNaN() }
                val wanted = pending
                pending = null
                val none = beats.length() < 2
                _ui.update { it.copy(listening = false, tempo = tempo, error = if (none) t(R.string.beats_none) else null) }
                if (none || wanted == null) return
                heard[wanted.clip.mediaId] = beats to tempo
                lay(wanted.clip, wanted.editor, wanted.shuffle, beats)
            }
            "beats.failed" -> {
                tracker.stop()
                pending = null
                _ui.update { it.copy(listening = false, error = if (event.wasCancelled()) null else event.errorMessage(t(R.string.phoneJobs_didNotWork))) }
            }
        }
    }

    private fun lay(clip: Clip, editor: EditorViewModel, shuffle: Boolean, beats: JSONArray) {
        if (shuffle) seed += 1
        val now = _ui.value
        val plan = JSONObject()
            .put("pace", now.pace)
            .put("shuffle", seed)
            .put("velocity", now.velocity.toDouble())
        now.hit?.let { plan.put("hit", it).put("hitAmount", now.hitAmount.toDouble()) }
        editor.edit(t(R.string.beats_title)) {
            // Nothing done since the last one: this one takes its place,
            // rather than cutting its pieces up again.
            val before = last
            if (before != null && editor.ui.value.view === before) api.undo(path)
            last = null
            val made = api.beatsLay(path, clip.id, beats, plan)
            last = made
            made
        }
    }
}

@Composable
fun BeatsPanel(beats: BeatsViewModel, editor: EditorViewModel, preferClip: String?, onAddSong: () -> Unit, onClose: () -> Unit) {
    val ui by beats.ui.collectAsStateWithLifecycle()
    val editorUi by editor.ui.collectAsStateWithLifecycle()
    val view = editorUi.view
    // Songs before videos, the longest first.
    val songs = view?.clips?.filter { it.kind.hasSound }
        ?.sortedWith(compareBy<Clip> { it.kind != ClipKind.Audio }.thenByDescending { it.duration })
        ?.distinctBy { it.mediaId }.orEmpty()
    val music = songs.any { it.kind == ClipKind.Audio }
    LaunchedEffect(preferClip, songs.size) {
        val wanted = preferClip?.takeIf { id -> songs.any { it.id == id && it.kind == ClipKind.Audio } }
            ?: ui.songId?.takeIf { id -> songs.any { it.id == id } }
            ?: songs.firstOrNull()?.id
        if (wanted != null) beats.chooseSong(wanted)
    }
    val song = songs.firstOrNull { it.id == ui.songId } ?: songs.firstOrNull()

    ToolPanel(stringResource(R.string.beats_title), onClose = onClose, onConfirm = onClose) {
        ui.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        if (!music) {
            PanelLabel(stringResource(R.string.phoneBeats_needSong))
            GhostButton(stringResource(R.string.phoneBeats_addSong), onAddSong, icon = ConcatIcons.Music, modifier = Modifier.fillMaxWidth())
        } else {
            if (songs.size > 1) {
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    for (clip in songs) ChoiceChip(clip.name.take(24), selected = clip.id == song?.id, onClick = { beats.chooseSong(clip.id) })
                }
            }
            PanelLabel(stringResource(R.string.phoneBeats_pace))
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                for ((value, name) in PACES) ChoiceChip(stringResource(name), selected = ui.pace == value, onClick = { beats.choosePace(value) })
            }
            ValueSlider("Velocity", ui.velocity, 0f..100f, { "%.0f%%".format(it) }, onChange = beats::setVelocity)
            PanelLabel(stringResource(R.string.phoneBeats_hit))
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                ChoiceChip(stringResource(R.string.phoneCommon_none), selected = ui.hit == null, onClick = { beats.chooseHit(null) })
                for (hit in HITS.filter { it.onCuts }) ChoiceChip(hit.name, selected = ui.hit == hit.id, onClick = { beats.chooseHit(hit.id) })
            }
            if (ui.hit != null) {
                ValueSlider(stringResource(R.string.phoneHits_strength), ui.hitAmount, 0f..100f, { "%.0f%%".format(it) }, onChange = beats::setHitAmount)
            }
            if (ui.listening) {
                PanelLabel(stringResource(R.string.beats_listening))
                LinearProgressIndicator(Modifier.fillMaxWidth(), color = ConcatColors.accent, trackColor = ConcatColors.fieldActive)
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    AccentButton(
                        stringResource(R.string.phoneBeats_make),
                        onClick = { song?.let { beats.make(it, editor, shuffle = false) } },
                        enabled = song != null && !editorUi.busy,
                        icon = ConcatIcons.Wand,
                        modifier = Modifier.weight(1f),
                    )
                    GhostButton(
                        stringResource(R.string.phoneBeats_shuffle),
                        onClick = { song?.let { beats.make(it, editor, shuffle = true) } },
                        enabled = song != null && !editorUi.busy,
                        icon = ConcatIcons.Reset,
                    )
                }
                ui.tempo?.let { PanelLabel(stringResource(R.string.beats_bpm, "%.0f".format(it))) }
            }
        }
    }
}
