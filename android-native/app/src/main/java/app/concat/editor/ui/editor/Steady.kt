// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import android.util.Log
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.ApiException
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Commands
import app.concat.editor.api.Steadies
import app.concat.editor.api.Steady
import app.concat.editor.api.SteadyClip
import app.concat.editor.api.errorMessage
import app.concat.editor.api.wasCancelled
import app.concat.editor.concat
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.Switch
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

data class SteadyUi(
    /** How far the measuring is; none when nothing is measured. */
    val fraction: Float? = null,
    /** How each stabilized clip stands, by its id. */
    val clips: Map<String, SteadyClip> = emptyMap(),
    /** Stopped by the person, or it failed: nothing is measured until they ask again. */
    val held: Boolean = false,
)

/**
 * The shake of the stabilized clips, measured as soon as there is some to
 * measure: a clip turned steady, or a steady one made longer. The engine
 * measures; this asks it to, says how far it is and shows what came of it.
 */
class SteadyViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(SteadyUi())
    val ui: StateFlow<SteadyUi> = _ui
    private val nudges = Channel<Unit>(Channel.CONFLATED)
    private var job: String? = null
    /** Asked for by hand: a clip the app once closed on is tried again. */
    private var retry = false

    private fun t(@StringRes id: Int): String = getApplication<Application>().getString(id)

    /** Runs while the editor is open; leaving it stops the measuring, which goes on from there the next time. */
    suspend fun watch(editor: EditorViewModel) = coroutineScope {
        val events = Channel<JSONObject>(Channel.UNLIMITED)
        // Listening before anything starts, so its first words are not missed.
        launch(start = CoroutineStart.UNDISPATCHED) {
            api.rawEvents.collect { if (it.optString("event").startsWith("stabilize.")) events.trySend(it) }
        }
        launch {
            editor.ui.map { Steadies.asked(it.view) }.distinctUntilChanged().collectLatest { asked ->
                if (asked.isEmpty()) {
                    // Whatever is being measured is for nothing now.
                    job?.let { stop(it) }
                    _ui.update { it.copy(clips = emptyMap()) }
                } else {
                    // Several edits in a row are looked at once.
                    delay(SETTLE_MS)
                    // How far each is enlarged changes with its settings, also while another is measured.
                    look()
                    nudges.trySend(Unit)
                }
            }
        }
        for (nudge in nudges) settle(editor, events)
    }

    private suspend fun look(): List<SteadyClip>? = try {
        api.stabilizeStatus(path).also { clips -> _ui.update { it.copy(clips = clips.associateBy(SteadyClip::clipId)) } }
    } catch (error: CancellationException) {
        throw error
    } catch (error: Exception) {
        Log.w(TAG, "no stabilization status", error)
        null
    }

    /** Measures until every clip is, or it is stopped. */
    private suspend fun settle(editor: EditorViewModel, events: Channel<JSONObject>) {
        while (!_ui.value.held) {
            val asked = Steadies.asked(editor.ui.value.view)
            val wanted = Steadies.wanted(look() ?: return, retry)
            if (wanted.isEmpty()) return
            if (!measure(editor, events)) continue
            val left = Steadies.wanted(look() ?: return, false)
            // Nothing came of it and nothing was edited since: once more would be the same.
            if (left == wanted && asked == Steadies.asked(editor.ui.value.view)) hold()
        }
    }

    /** One job of the engine's from its start to its end; false when another was in its way. */
    private suspend fun measure(editor: EditorViewModel, events: Channel<JSONObject>): Boolean {
        var mine: String? = null
        try {
            // Its name is waited for even when the editor closes meanwhile:
            // without it the engine could not be told to stop.
            withContext(NonCancellable) { mine = api.stabilizePrepare(path, retry).also { job = it } }
            retry = false
            _ui.update { it.copy(fraction = 0f) }
            // Stopped before the job had a name.
            if (_ui.value.held) mine?.let { stop(it) }
            for (event in events) {
                if (event.optString("job") != mine) continue
                when (event.optString("event")) {
                    "stabilize.progress" -> _ui.update { it.copy(fraction = event.optDouble("fraction", 0.0).toFloat().coerceIn(0f, 1f)) }
                    "stabilize.done" -> break
                    "stabilize.failed" -> {
                        if (!event.wasCancelled()) {
                            hold()
                            editor.say(event.errorMessage(t(R.string.phoneJobs_didNotWork)))
                        }
                        break
                    }
                }
            }
            // The preview draws the clip anew, steadied.
            editor.edit(t(R.string.clipInspector_stabilize)) { api.get(path) }
            return true
        } catch (error: CancellationException) {
            mine?.let { withContext(NonCancellable) { stop(it) } }
            throw error
        } catch (error: Exception) {
            if ((error as? ApiException)?.code == "busy") {
                // An export measures, or the last job is still stopping.
                delay(BUSY_MS)
                return false
            }
            hold()
            editor.say(error.message ?: t(R.string.phoneJobs_didNotWork))
            return true
        } finally {
            if (job == mine) {
                job = null
                _ui.update { it.copy(fraction = null) }
            }
        }
    }

    private suspend fun stop(running: String) {
        try {
            api.stabilizeCancel(running)
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            Log.w(TAG, "stabilize cancel failed", error)
        }
    }

    private fun hold() = _ui.update { it.copy(held = true) }

    /** Stops the measuring; what is measured stays, and asking again goes on from there. */
    fun cancel() {
        hold()
        viewModelScope.launch { job?.let { stop(it) } }
    }

    /** Measures what is missing, also after it was stopped. */
    fun again() {
        retry = true
        _ui.update { it.copy(held = false) }
        nudges.trySend(Unit)
    }

    /** [clip] steadied by [steady], or as it was shot for none. */
    fun set(editor: EditorViewModel, clip: Clip, steady: Steady?) {
        // Turned on by hand, it is measured whatever happened before.
        if (clip.steady == null && steady != null) {
            retry = true
            _ui.update { it.copy(held = false) }
        }
        editor.edit(t(R.string.clipInspector_stabilize)) { api.apply(path, Commands.setClipStabilize(clip.id, steady)) }
    }

    private companion object {
        const val TAG = "concat-steady"
        const val SETTLE_MS = 300L
        const val BUSY_MS = 1500L
    }
}

/** A clip's shake taken out: on or off, how much of it, how far the picture may be enlarged for it, and how the measuring goes. */
@Composable
fun SteadyPanel(model: SteadyViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by model.ui.collectAsStateWithLifecycle()
    val clip = ui.view?.clip(ui.selected)?.takeIf { it.kind == ClipKind.Video }
    val steady = clip?.steady
    val title = stringResource(R.string.clipInspector_stabilize)
    ToolPanel(title, onClose = onClose, onConfirm = onClose, actions = {
        if (clip != null) Switch(steady != null, { on -> model.set(editor, clip, if (on) Steady() else null) }, Modifier.semantics { contentDescription = title })
    }) {
        if (clip == null) PanelLabel(stringResource(R.string.phoneCatalogue_selectToApply))
        if (clip != null && steady != null) {
            SteadyState(now, clip.id, model)
            var smoothness by remember(clip.id, steady) { mutableFloatStateOf(steady.smoothness.toFloat()) }
            var zoom by remember(clip.id, steady) { mutableFloatStateOf(steady.maxZoom.toFloat()) }
            // Held still, there is no movement left to smooth.
            if (!steady.tripod) {
                ValueSlider(
                    stringResource(R.string.clipInspector_smoothness), smoothness, 0f..1f, { "${(it * 100).roundToInt()}%" },
                    onChange = { smoothness = it },
                    onDone = { model.set(editor, clip, steady.copy(smoothness = hundredths(smoothness))) },
                )
            }
            ValueSlider(
                stringResource(R.string.clipInspector_maxZoom), zoom, 1f..Steady.MOST_ZOOM.toFloat(), { "${(it * 100).roundToInt()}%" },
                onChange = { zoom = it },
                onDone = { model.set(editor, clip, steady.copy(maxZoom = hundredths(zoom))) },
            )
            ChoiceChip(stringResource(R.string.clipInspector_tripod), steady.tripod, { model.set(editor, clip, steady.copy(tripod = !steady.tripod)) })
        }
        PanelLabel(stringResource(R.string.clipInspector_stabilizeHelp))
    }
}

/** How the clip stands: being measured, left unmeasured, or how far it is enlarged. */
@Composable
private fun SteadyState(now: SteadyUi, clipId: String, model: SteadyViewModel) {
    val stands = now.clips[clipId]
    val fraction = now.fraction
    if (fraction != null) {
        PanelLabel(stringResource(R.string.clipInspector_measuringShake, (fraction * 100).toInt()))
        LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
        GhostButton(stringResource(R.string.common_cancel), model::cancel, height = 34.dp)
    } else if (stands != null && !stands.measured && (now.held || stands.skipped)) {
        PanelLabel(stringResource(R.string.phoneSteady_unmeasured))
        GhostButton(stringResource(R.string.phoneSteady_measure), model::again, height = 34.dp)
    }
    val zoom = stands?.zoom ?: return
    val needed = stands.needed
    when {
        needed != null && stands.eased -> PanelLabel(stringResource(R.string.clipInspector_stabilizeEased, SteadyClip.percent(zoom), SteadyClip.percent(needed)))
        SteadyClip.percent(zoom) > 100 -> PanelLabel(stringResource(R.string.clipInspector_stabilizeZoom, SteadyClip.percent(zoom)))
    }
}

private fun hundredths(value: Float): Double = (value * 100).roundToInt() / 100.0
