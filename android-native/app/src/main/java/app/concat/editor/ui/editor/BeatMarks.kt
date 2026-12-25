// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import android.util.Log
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.JobTracker
import app.concat.editor.api.Marker
import app.concat.editor.api.ProjectView
import app.concat.editor.api.SoundPart
import app.concat.editor.api.errorMessage
import app.concat.editor.api.objects
import app.concat.editor.concat
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.AlertDialog
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.OutlinedTextField
import app.concat.editor.ui.glass.TextButton
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.json.JSONObject

data class HeardUi(
    /** Every beat of each file listened to, by the file's id; none for one without a beat. */
    val beats: Map<String, List<Beat>> = emptyMap(),
    /** The file being listened to, and how far. */
    val listening: Pair<String, Float>? = null,
    /** What went wrong with a file, by its id. It is tried again when its marks are chosen again. */
    val failed: Map<String, String> = emptyMap(),
)

/**
 * The beats the timeline draws and holds on to: each file whose beats are
 * marked in the project is listened to once while it is open, one at a time.
 */
class BeatMarksViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(HeardUi())
    val ui: StateFlow<HeardUi> = _ui
    private val tracker = JobTracker("beats", ::handle)
    private var view: ProjectView? = null

    init {
        viewModelScope.launch { api.rawEvents.collect { tracker.offer(it) } }
    }

    /** The project as it stands: listens to what is marked in it and not heard yet. */
    fun follow(view: ProjectView?) {
        this.view = view
        next()
    }

    /** Tries a file again that could not be listened to. */
    fun retry(mediaId: String) {
        _ui.update { it.copy(failed = it.failed - mediaId) }
        next()
    }

    private fun next() {
        val now = _ui.value
        val view = view ?: return
        if (now.listening != null) return
        val marked = view.media.filter { it.beats != null && it.id !in now.beats && it.id !in now.failed }.map { it.id }.toSet()
        val clip = view.clips.firstOrNull { it.mediaId in marked && it.kind.hasSound } ?: return
        _ui.update { it.copy(listening = clip.mediaId to 0f) }
        tracker.expect()
        viewModelScope.launch {
            try {
                tracker.start(api.beatsFind(path, clip.id, watch = false))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w("concat-beats", "beats.find failed", error)
                fail(clip.mediaId, error.message)
            }
        }
    }

    private fun fail(mediaId: String, message: String?) {
        tracker.stop()
        val said = message ?: getApplication<Application>().getString(R.string.phoneJobs_didNotWork)
        _ui.update { it.copy(listening = null, failed = it.failed + (mediaId to said)) }
        next()
    }

    private fun handle(event: JSONObject) {
        val mediaId = _ui.value.listening?.first ?: return
        when (event.optString("event")) {
            "beats.progress" -> _ui.update { it.copy(listening = mediaId to event.optDouble("fraction", 0.0).toFloat().coerceIn(0f, 1f)) }
            "beats.done" -> {
                tracker.stop()
                val beats = event.optJSONArray("beats")?.objects().orEmpty().map { Beat(it.optDouble("time", 0.0), it.optBoolean("bar")) }.sortedBy { it.time }
                _ui.update { it.copy(listening = null, beats = it.beats + (mediaId to beats)) }
                next()
            }
            "beats.failed" -> fail(mediaId, event.errorMessage(getApplication<Application>().getString(R.string.phoneJobs_didNotWork)))
        }
    }
}

private val CHOICES = listOf(
    BeatMarks.Zoom to R.string.beats_marksZoom,
    BeatMarks.Every to R.string.beats_marksEvery,
    BeatMarks.Second to R.string.beats_marksSecond,
    BeatMarks.Bar to R.string.beats_marksBar,
)

/** Which beats of the clip's file show on the timeline, for clips and edges to hold on to. */
@Composable
fun BeatMarksPanel(clip: Clip, view: ProjectView, marks: BeatMarksViewModel, drums: ReactViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val heard by marks.ui.collectAsStateWithLifecycle()
    val struck by drums.ui.collectAsStateWithLifecycle()
    val chosen = BeatMarks.of(view.mediaOf(clip)?.beats)
    ToolPanel(stringResource(R.string.phoneTimeline_beats), onClose = onClose, onConfirm = onClose) {
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            ChoiceChip(stringResource(R.string.phoneCommon_none), selected = chosen == null, onClick = { editor.markBeats(clip.mediaId, null) })
            for ((choice, name) in CHOICES) {
                ChoiceChip(stringResource(name), selected = chosen == choice, onClick = {
                    marks.retry(clip.mediaId)
                    editor.markBeats(clip.mediaId, choice)
                })
            }
        }
        val failed = heard.failed[clip.mediaId]
        when {
            heard.listening?.first == clip.mediaId -> {
                PanelLabel(stringResource(R.string.beats_listening))
                LinearProgressIndicator(progress = { heard.listening?.second ?: 0f }, modifier = Modifier.fillMaxWidth())
            }
            chosen != null && failed != null -> Text(failed, style = ConcatType.label, color = ConcatColors.warn)
            chosen != null && heard.beats[clip.mediaId]?.isEmpty() == true -> Text(stringResource(R.string.beats_none), style = ConcatType.label, color = ConcatColors.warn)
            chosen != null && clip.speedCurve.isNotEmpty() -> PanelLabel(stringResource(R.string.phoneTimeline_beatsBent))
            else -> PanelLabel(stringResource(R.string.phoneTimeline_beatsHint))
        }
        val shown = clip.mediaId in struck.marked
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.md), verticalAlignment = Alignment.CenterVertically) {
            ChoiceChip(stringResource(R.string.phoneReact_drums), selected = shown, onClick = { drums.mark(clip, !shown) })
            val hits = struck.drawn[clip.mediaId]
            if (hits != null) {
                Text("\u25CF ${stringResource(R.string.phoneReact_kick)} ${hits.kicks.size}", style = ConcatType.label, color = partColour(SoundPart.Kick))
                Text("\u25CF ${stringResource(R.string.phoneReact_snare)} ${hits.snares.size}", style = ConcatType.label, color = partColour(SoundPart.Snare))
            }
        }
        struck.listening?.takeIf { it.first == clip.mediaId }?.let { (_, fraction) -> LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth()) }
        if (shown) struck.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
    }
}

/** What a mark can be coloured; the first is the app's own. */
private val MARKER_COLOURS = listOf("", "#ff6b8b", "#ffb340", "#ffd60a", "#7cf5c4", "#5ac8fa", "#b78bff")

/** One of the person's own marks: its name, its colour, and taking it (or all of them) away. */
@Composable
fun MarkerDialog(marker: Marker, count: Int, onSave: (name: String, color: String) -> Unit, onDelete: (all: Boolean) -> Unit, onDismiss: () -> Unit) {
    var name by remember(marker.id) { mutableStateOf(marker.name) }
    var colour by remember(marker.id) { mutableStateOf(marker.color?.take(7)?.lowercase().orEmpty()) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.phoneTimeline_marker), style = ConcatType.title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(Spacing.md)) {
                OutlinedTextField(value = name, onValueChange = { name = it.take(40) }, singleLine = true, label = { Text(stringResource(R.string.common_name)) })
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    for (hex in MARKER_COLOURS) {
                        val held = hex == colour
                        Box(
                            Modifier.size(32.dp).clip(CircleShape).background(if (hex.isEmpty()) ConcatColors.accent else colourOf(hex))
                                .border(if (held) 3.dp else 1.dp, if (held) ConcatColors.fgHot else ConcatColors.line, CircleShape)
                                .clickable { colour = hex },
                        )
                    }
                }
                TextButton(onClick = { onDelete(false) }) { Text(stringResource(R.string.common_delete), color = ConcatColors.danger) }
                if (count > 1) TextButton(onClick = { onDelete(true) }) { Text(stringResource(R.string.phoneTimeline_deleteMarkers), color = ConcatColors.danger) }
            }
        },
        confirmButton = { TextButton(onClick = { onSave(name.trim(), colour) }) { Text(stringResource(R.string.phoneCommon_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.common_cancel)) } },
    )
}
