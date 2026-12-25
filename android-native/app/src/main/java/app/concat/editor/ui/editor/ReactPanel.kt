// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import android.content.Context
import android.util.Log
import androidx.annotation.StringRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.DrumHit
import app.concat.editor.api.Drums
import app.concat.editor.api.JobTracker
import app.concat.editor.api.OwnNumber
import app.concat.editor.api.PackageInfo
import app.concat.editor.api.ParamInfo
import app.concat.editor.api.ProjectView
import app.concat.editor.api.React
import app.concat.editor.api.ReactAsk
import app.concat.editor.api.SoundPart
import app.concat.editor.api.TRICKS
import app.concat.editor.api.Tied
import app.concat.editor.api.Trick
import app.concat.editor.api.errorMessage
import app.concat.editor.api.objects
import app.concat.editor.api.valueAt
import app.concat.editor.api.wasCancelled
import app.concat.editor.concat
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray
import org.json.JSONObject

data class ReactUi(
    /** What was heard in each file, by its id. */
    val heard: Map<String, Drums> = emptyMap(),
    /** The file being listened to, and how far. */
    val listening: Pair<String, Float>? = null,
    /** The files whose hits show on the timeline. */
    val marked: Set<String> = emptySet(),
    /** The file followed; none for the first there is under the clip. */
    val song: String? = null,
    /** What is being tied, and how. */
    val tied: Tied? = null,
    val ask: ReactAsk = ReactAsk(),
    /** Every clip of the lane, not the chosen one alone. */
    val everywhere: Boolean = false,
    val error: String? = null,
) {
    /** The hits the timeline draws, by the file's id. */
    val drawn: Map<String, Drums> = heard.filterKeys { it in marked }
}

/**
 * Effects tied to a song's drums and bands: `hits.find` as a job, once for
 * a file, then the bridge's `react`. While one tie is being set, each
 * change takes the place of the last, so there is one step to undo.
 */
class ReactViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    /** Which files' hits are shown, by project: the document has no place for it. */
    private val kept = application.getSharedPreferences("drums", Context.MODE_PRIVATE)
    private val _ui = MutableStateFlow(ReactUi(marked = kept.getStringSet(path, null).orEmpty().toSet()))
    val ui: StateFlow<ReactUi> = _ui
    private val tracker = JobTracker("hits", ::handle)
    private var then: (() -> Unit)? = null
    private var laying: Job? = null
    private val failed = HashSet<String>()

    /** How each tie was set while the editor is open: the keys do not tell. */
    private val asks = HashMap<Pair<String, Tied>, ReactAsk>()

    /** The last step made here: what it was for, the project before it and after it. */
    private class Step(val of: String, val before: ProjectView, val after: ProjectView)

    private var last: Step? = null
    /** One after another: each looks at what the one before left. */
    private val turns = Mutex()

    init {
        viewModelScope.launch { api.rawEvents.collect { tracker.offer(it) } }
    }

    private fun t(@StringRes id: Int): String = getApplication<Application>().getString(id)

    // -- listening --

    /** The project as it stands: listens to the files whose hits are shown and that were not heard since the editor opened. */
    fun follow(view: ProjectView?) {
        val now = _ui.value
        if (view == null || now.listening != null) return
        view.clips.firstOrNull { it.mediaId in now.marked && it.mediaId !in now.heard && it.mediaId !in failed && it.kind.hasSound }?.let { hear(it) }
    }

    fun mark(song: Clip, on: Boolean) {
        show(song.mediaId, on)
        failed -= song.mediaId
        if (on && song.mediaId !in _ui.value.heard) hear(song)
    }

    private fun show(mediaId: String, on: Boolean) {
        val marked = if (on) _ui.value.marked + mediaId else _ui.value.marked - mediaId
        if (marked == _ui.value.marked) return
        _ui.update { it.copy(marked = marked) }
        kept.edit().putStringSet(path, marked).apply()
    }

    /** Listens to [song]'s file, then does [then]; one at a time. */
    fun hear(song: Clip, then: (() -> Unit)? = null) {
        if (song.mediaId in _ui.value.heard) return then?.invoke() ?: Unit
        if (_ui.value.listening != null) return
        this.then = then
        failed -= song.mediaId
        _ui.update { it.copy(listening = song.mediaId to 0f, error = null) }
        tracker.expect()
        viewModelScope.launch {
            try {
                tracker.start(api.hitsFind(path, song.id))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w("concat-react", "hits.find failed", error)
                stopped(song.mediaId, error.message ?: t(R.string.phoneJobs_didNotWork))
            }
        }
    }

    fun cancel() {
        val job = tracker.job ?: return
        viewModelScope.launch { runCatching { api.hitsCancel(job) } }
    }

    private fun stopped(mediaId: String, message: String?) {
        tracker.stop()
        then = null
        failed += mediaId
        _ui.update { it.copy(listening = null, error = message) }
    }

    private fun handle(event: JSONObject) {
        val mediaId = _ui.value.listening?.first ?: return
        when (event.optString("event")) {
            "hits.progress" -> _ui.update { it.copy(listening = mediaId to event.optDouble("fraction", 0.0).toFloat().coerceIn(0f, 1f)) }
            "hits.done" -> {
                tracker.stop()
                _ui.update { it.copy(listening = null, heard = it.heard + (mediaId to Drums.from(event))) }
                then.also { then = null }?.invoke()
            }
            "hits.failed" -> stopped(mediaId, if (event.wasCancelled()) null else event.errorMessage(t(R.string.phoneJobs_didNotWork)))
        }
    }

    // -- tying --

    fun chooseSong(mediaId: String) = _ui.update { it.copy(song = mediaId, error = null) }
    fun setEverywhere(on: Boolean) = _ui.update { it.copy(everywhere = on) }

    /** The clip whose sound is followed under [clip]. */
    fun songOf(view: ProjectView, clip: Clip): Clip? = React.songs(view, clip).let { all -> all.firstOrNull { it.mediaId == _ui.value.song } ?: all.firstOrNull() }

    /** Opens [tied] on [clip] as it was last set, or from the value it has to the far end of [knob]'s way. */
    fun choose(clip: Clip, tied: Tied, knob: ParamInfo?) {
        val own = OwnNumber.of(tied.key).takeIf { tied.effect == null }
        val ask = asks[clip.id to tied] ?: if (own != null) {
            val from = own.of(clip)
            ReactAsk(from = from, to = (from + own.reach).coerceIn(own.least, own.most))
        } else {
            val low = knob?.min ?: 0.0
            val high = knob?.max ?: 100.0
            val from = clip.videoEffects.getOrNull(tied.entry(clip))?.params?.get(tied.key) ?: knob?.default ?: low
            ReactAsk(from = from, to = if (high - from >= from - low) high else low)
        }
        _ui.update { it.copy(tied = tied, ask = ask, error = null) }
    }

    /** One tap: ties [trick], or takes it off where it is. */
    fun toggle(editor: EditorViewModel, clip: Clip, trick: Trick) {
        if (React.rides(clip, trick.tied)) return untie(editor, clip, trick.tied, whole = trick.tied.effect != null)
        // The clip's own size is told as a factor on what it is.
        val ask = if (trick.tied.effect == null) trick.ask.copy(from = trick.ask.from * clip.scale, to = trick.ask.to * clip.scale) else trick.ask
        _ui.update { it.copy(tied = trick.tied, ask = ask, error = null) }
        lay(editor, clip.id, soon = false)
    }

    /** The tie set otherwise, and laid again once the finger rests. */
    fun change(editor: EditorViewModel, clip: Clip, soon: Boolean = true, change: (ReactAsk) -> ReactAsk) {
        _ui.update { it.copy(ask = change(it.ask), error = null) }
        lay(editor, clip.id, soon)
    }

    private fun clips(view: ProjectView, clip: Clip, tied: Tied): List<Clip> =
        if (_ui.value.everywhere) listOf(clip) + view.clips.filter { it.trackId == clip.trackId && it.id != clip.id && React.takes(it, tied) } else listOf(clip)

    fun lay(editor: EditorViewModel, clipId: String, soon: Boolean) {
        laying?.cancel()
        laying = viewModelScope.launch {
            if (soon) delay(SETTLE_MS)
            val shown = editor.ui.value.view ?: return@launch
            val clip = shown.clip(clipId) ?: return@launch
            val song = songOf(shown, clip) ?: return@launch _ui.update { it.copy(error = t(R.string.phoneReact_noSong)) }
            if (song.mediaId !in _ui.value.heard) return@launch hear(song) { lay(editor, clipId, soon = false) }
            // Once it is on its way it is finished: stopped between the undo
            // and the edit, neither would be there.
            viewModelScope.launch { turns.withLock { made(editor, clipId, song) } }
        }
    }

    private suspend fun made(editor: EditorViewModel, clipId: String, song: Clip) {
        val now = _ui.value
        val tied = now.tied ?: return
        val drums = now.heard[song.mediaId] ?: return
        val shown = editor.ui.value.view ?: return
        val of = "$clipId $tied"
        // Nothing done since: worked out on the project as it was before.
        val again = last?.takeIf { it.of == of && it.after === shown }
        val view = again?.before ?: shown
        val clip = view.clip(clipId) ?: return
        val moved = clips(view, clip, tied).filter { React.moves(view, it, song.mediaId, drums, now.ask) }
        if (moved.isEmpty()) return _ui.update { it.copy(error = t(R.string.phoneReact_nothing)) }
        asks[clipId to tied] = now.ask
        try {
            val with = TRICKS.firstOrNull { it.tied == tied }?.with.orEmpty()
            val report = editor.bridge(React.actions(moved, tied, song.id, now.ask, with), insteadOfLast = again != null)
            val wrong = report.optJSONArray("actions")?.objects().orEmpty().firstOrNull { !it.optBoolean("ok") }?.optString("error")
            last = editor.ui.value.view?.takeIf { report.optBoolean("changed") }?.let { Step(of, view, it) }
            show(song.mediaId, true)
            _ui.update { it.copy(error = wrong) }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            last = null
            _ui.update { it.copy(error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
        }
    }

    /** The keys taken off again, the number left where it rests; with [whole] its effect goes too. */
    fun untie(editor: EditorViewModel, clip: Clip, tied: Tied, whole: Boolean) {
        laying?.cancel()
        val view = editor.ui.value.view ?: return
        val actions: JSONArray = React.untie(clips(view, clip, tied).filter { React.rides(it, tied) }, tied, whole)
        if (actions.length() == 0) return
        last = null
        _ui.update { it.copy(tied = if (whole) null else tied, error = null) }
        viewModelScope.launch {
            try {
                editor.bridge(actions)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    private companion object {
        const val SETTLE_MS = 220L
    }
}

/** The colours a part of the sound has here and on the timeline. */
internal fun partColour(part: SoundPart): Color = when (part) {
    SoundPart.Kick -> Color(0xFFFF9F45)
    SoundPart.Snare -> Color(0xFF4FD8EB)
    SoundPart.Low -> Color(0xFFFF6B8B)
    SoundPart.Mid -> Color(0xFF7CF5C4)
    SoundPart.High -> Color(0xFFB78BFF)
}

@StringRes
private fun nameOf(part: SoundPart): Int = when (part) {
    SoundPart.Kick -> R.string.phoneReact_kick
    SoundPart.Snare -> R.string.phoneReact_snare
    SoundPart.Low -> R.string.phoneReact_bass
    SoundPart.Mid -> R.string.phoneReact_mid
    SoundPart.High -> R.string.phoneReact_high
}

@StringRes
private fun nameOf(own: OwnNumber): Int = when (own) {
    OwnNumber.Scale -> R.string.common_scale
    OwnNumber.Turn -> R.string.common_rotation
    OwnNumber.Across -> R.string.phoneReact_across
    OwnNumber.Down -> R.string.phoneReact_down
    OwnNumber.Opacity -> R.string.common_opacity
}

/** What the panel can ask for. */
class ReactActions(
    val onSong: (Clip) -> Unit,
    val onHear: () -> Unit,
    val onCancel: () -> Unit,
    val onTrick: (Trick) -> Unit,
    val onChoose: (Tied, ParamInfo?) -> Unit,
    val onAsk: (soon: Boolean, change: (ReactAsk) -> ReactAsk) -> Unit,
    val onEverywhere: (Boolean) -> Unit,
    val onUntie: () -> Unit,
    val onAddSong: () -> Unit,
)

/** Effects under the kick, the snare and the bass: one tap, or any knob, its strength, threshold, attack and release. */
@Composable
fun ReactPanel(model: ReactViewModel, editor: EditorViewModel, catalogue: CatalogueViewModel, position: () -> Double, onAddSong: () -> Unit, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by model.ui.collectAsStateWithLifecycle()
    val view = ui.view
    val clip = view?.clip(ui.selected)
    ToolPanel(stringResource(R.string.phoneReact_title), onClose = onClose, onConfirm = onClose) {
        if (view == null || clip == null || !React.takes(clip, Tied("", ""))) {
            PanelLabel(stringResource(R.string.phoneCatalogue_selectToApply))
            return@ToolPanel
        }
        val song = model.songOf(view, clip)
        // Heard as the panel opens: it is quick, and known at once the next time.
        LaunchedEffect(clip.id, song?.mediaId) { song?.let { model.hear(it) } }
        val actions = ReactActions(
            onSong = { chosen ->
                model.chooseSong(chosen.mediaId)
                if (now.tied != null && React.rides(clip, now.tied!!)) model.lay(editor, clip.id, soon = false)
            },
            onHear = { song?.let { model.hear(it) } },
            onCancel = model::cancel,
            onTrick = { model.toggle(editor, clip, it) },
            onChoose = { tied, knob -> model.choose(clip, tied, knob) },
            onAsk = { soon, change -> model.change(editor, clip, soon, change) },
            onEverywhere = { on ->
                model.setEverywhere(on)
                if (on && now.tied != null && React.rides(clip, now.tied!!)) model.lay(editor, clip.id, soon = false)
            },
            onUntie = { now.tied?.let { model.untie(editor, clip, it, whole = false) } },
            onAddSong = onAddSong,
        )
        ReactBody(now, view, clip, song, catalogue::find, position, actions)
    }
}

/** The panel's body, out of plain state. */
@Composable
fun ColumnScope.ReactBody(now: ReactUi, view: ProjectView, clip: Clip, song: Clip?, find: (String) -> PackageInfo?, position: () -> Double, actions: ReactActions) {
    if (song == null) {
        PanelLabel(stringResource(R.string.phoneReact_noSong))
        GhostButton(stringResource(R.string.phoneBeats_addSong), actions.onAddSong, icon = ConcatIcons.Music, modifier = Modifier.fillMaxWidth())
        return
    }
    val songs = React.songs(view, clip)
    if (songs.size > 1) Chips { for (one in songs) ChoiceChip(one.name.take(24), selected = one.mediaId == song.mediaId, onClick = { actions.onSong(one) }) }
    now.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
    val drums = now.heard[song.mediaId]
    if (drums == null) {
        val going = now.listening
        if (going != null) {
            PanelLabel(stringResource(R.string.phoneReact_listening))
            LinearProgressIndicator(progress = { going.second }, modifier = Modifier.fillMaxWidth())
            GhostButton(stringResource(R.string.common_cancel), actions.onCancel, height = 34.dp)
        } else {
            GhostButton(stringResource(R.string.phoneReact_listen), actions.onHear, icon = ConcatIcons.Meter, modifier = Modifier.fillMaxWidth())
        }
        return
    }

    for (row in TRICKS.filter { React.takes(clip, it.tied) }.chunked(4)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            for (trick in row) TrickCard(trick, lit = React.rides(clip, trick.tied), Modifier.weight(1f)) { actions.onTrick(trick) }
            repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
    ChoiceChip(stringResource(R.string.phoneHits_allClips), selected = now.everywhere, onClick = { actions.onEverywhere(!now.everywhere) })

    // What is tied: the clip itself or one of its effects, then the knob.
    val tied = now.tied?.takeIf { one -> one.effect == null && React.takes(clip, one) || one.entry(clip) >= 0 }
    PanelLabel(stringResource(R.string.phoneReact_what))
    Chips {
        val own = Tied(null, OwnNumber.Scale.key)
        if (React.takes(clip, own)) ChoiceChip(stringResource(R.string.phoneReact_clip), selected = tied != null && tied.effect == null, onClick = { actions.onChoose(own, null) })
        for (id in clip.videoEffects.map { it.id }.distinct()) {
            val pkg = find(id)
            val knobs = knobsOf(pkg)
            val first = knobs.firstOrNull { it.key == pkg?.intensity } ?: knobs.firstOrNull() ?: continue
            ChoiceChip(pkg?.name ?: id, selected = tied?.effect == id, onClick = { actions.onChoose(Tied(id, first.key), first) })
        }
    }
    if (tied == null) {
        PanelLabel(stringResource(R.string.phoneReact_hint))
        return
    }
    val own = OwnNumber.of(tied.key).takeIf { tied.effect == null }
    val knobs = knobsOf(tied.effect?.let(find))
    val knob = knobs.firstOrNull { it.key == tied.key }
    Chips {
        if (own != null) for (one in OwnNumber.entries) {
            val to = Tied(null, one.key)
            ChoiceChip(mark(clip, to) + stringResource(nameOf(one)), selected = one == own, onClick = { actions.onChoose(to, null) })
        } else for (one in knobs) {
            val to = tied.copy(key = one.key)
            ChoiceChip(mark(clip, to) + one.label, selected = one.key == tied.key, onClick = { actions.onChoose(to, one) })
        }
    }
    val least = own?.least ?: knob?.min ?: 0.0
    val most = own?.most ?: knob?.max ?: 100.0
    val ask = now.ask
    Chips {
        for (part in SoundPart.entries) {
            val count = if (part.drum) " ${React.over(view, clip, song.mediaId, drums.hits(part)).size}" else ""
            ChoiceChip(stringResource(nameOf(part)) + count, selected = part == ask.part, onClick = { actions.onAsk(false) { it.copy(part = part) } })
        }
    }
    ReactGraph(view, clip, song, drums, ask, tied, position)
    val whole: (Float) -> String = { "%.0f%%".format(it) }
    ValueSlider(stringResource(R.string.phoneHits_strength), ask.strength.toFloat(), 0f..100f, whole, onChange = { to -> actions.onAsk(true) { it.copy(strength = Math.round(to).toDouble()) } })
    ValueSlider(stringResource(R.string.phoneReact_threshold), ask.threshold.toFloat(), 0f..95f, whole, onChange = { to -> actions.onAsk(true) { it.copy(threshold = Math.round(to).toDouble()) } })
    val seconds: (Float) -> String = { "%.2fs".format(it) }
    ValueSlider(stringResource(R.string.phoneReact_attack), ask.attack.toFloat(), 0f..1f, seconds, onChange = { to -> actions.onAsk(true) { it.copy(attack = hundredth(to)) } })
    ValueSlider(stringResource(R.string.phoneReact_release), ask.release.toFloat(), 0.02f..2f, seconds, onChange = { to -> actions.onAsk(true) { it.copy(release = hundredth(to)) } })

    var fine by rememberSaveable { mutableStateOf(false) }
    Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
        ChoiceChip(stringResource(R.string.phoneBeats_fine), selected = fine, onClick = { fine = !fine })
        Spacer(Modifier.weight(1f))
        if (React.rides(clip, tied)) {
            GhostButton(stringResource(R.string.phoneReact_untie), actions.onUntie, icon = ConcatIcons.Trash, height = 34.dp)
        } else {
            GhostButton(stringResource(R.string.phoneReact_tie), { actions.onAsk(false) { it } }, icon = ConcatIcons.Link, height = 34.dp)
        }
    }
    if (fine && most > least) {
        val range = least.toFloat()..most.toFloat()
        val wide = most - least >= 50
        val step = if (knob?.type == "int") 1.0 else if (wide) 1.0 else 0.01
        fun even(value: Float) = (Math.round(value / step) * step).coerceIn(least, most)
        val told: (Float) -> String = { (if (step >= 1) "%.0f" else "%.2f").format(it) + knob?.unit.orEmpty() }
        ValueSlider(stringResource(R.string.phoneReact_rest), ask.from.toFloat(), range, told, onChange = { to -> actions.onAsk(true) { it.copy(from = even(to)) } })
        ValueSlider(stringResource(R.string.phoneReact_peak), ask.to.toFloat(), range, told, onChange = { to -> actions.onAsk(true) { it.copy(to = even(to)) } })
    }
    PanelLabel(stringResource(R.string.phoneReact_note))
}

private fun hundredth(value: Float) = Math.round(value * 100) / 100.0

/** The knobs of a package that can ride: numbers, not switches or choices. */
private fun knobsOf(pkg: PackageInfo?): List<ParamInfo> = pkg?.params?.filter { it.type == "float" || it.type == "int" }.orEmpty()

/** A diamond before the name of what has keys. */
private fun mark(clip: Clip, tied: Tied): String = if (React.rides(clip, tied)) "\u25C6 " else ""

@Composable
private fun Chips(content: @Composable () -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) { content() }

@Composable
private fun TrickCard(trick: Trick, lit: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(Radii.md)
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(1.5f).clip(shape)
                .border(if (lit) 2.dp else 1.dp, if (lit) ConcatColors.accent else ConcatColors.line, shape)
                .clickable(onClick = onClick),
        ) { PackagePicture(trick.card, trick.name, Modifier.fillMaxSize()) }
        Row(Modifier.padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("\u25CF ", style = ConcatType.caption, color = partColour(trick.ask.part))
            Text(trick.name, style = ConcatType.caption, color = if (lit) ConcatColors.accent else ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Seconds of the clip the picture shows, around the playhead. */
private const val SHOWN = 6.0

/** What is followed and what comes of it: the hits (or the loudness), the threshold across them, and the number's own line over it all. */
@Composable
private fun ReactGraph(view: ProjectView, clip: Clip, song: Clip, drums: Drums, ask: ReactAsk, tied: Tied, position: () -> Double) {
    val keys = remember(clip, tied) { React.keysOf(clip, tied) }
    val hits: List<DrumHit> = remember(view, clip, song, drums, ask.part) { React.over(view, clip, song.mediaId, drums.hits(ask.part)) }
    val songs = view.clips.filter { it.mediaId == song.mediaId && it.speedCurve.isEmpty() }
    val colour = partColour(ask.part)
    val line = ConcatColors.fgHot
    val faint = ConcatColors.fgDim
    Canvas(Modifier.fillMaxWidth().height(72.dp).clip(RoundedCornerShape(Radii.md)).background(ConcatColors.page.copy(alpha = 0.55f))) {
        val long = min(SHOWN, clip.duration)
        val now = position().coerceIn(clip.start, clip.end)
        val from = (now - long / 2).coerceIn(clip.start, max(clip.start, clip.end - long))
        val scale = size.width / long.coerceAtLeast(1e-3)
        fun x(time: Double) = ((time - from) * scale).toFloat()
        val pad = 6.dp.toPx()
        val room = size.height - pad * 2
        fun y(share: Double) = size.height - pad - (share.coerceIn(0.0, 1.0) * room).toFloat()
        val step = 2.dp.toPx()
        val least = ask.threshold / 100
        if (ask.part.drum) {
            for (hit in hits) {
                if (hit.time < from || hit.time > from + long) continue
                val heard = hit.force >= least
                drawLine(colour.copy(alpha = if (heard) 0.9f else 0.25f), Offset(x(hit.time), y(0.0)), Offset(x(hit.time), y(hit.force)), strokeWidth = 4.dp.toPx(), cap = StrokeCap.Round)
            }
        } else {
            var at = 0f
            while (at < size.width) {
                val time = from + at / scale
                val under = songs.firstOrNull { time >= it.start && time < it.end }
                val level = under?.let { drums.level(ask.part, it.sourceStart + (time - it.start) * it.speed) } ?: 0.0
                drawLine(colour.copy(alpha = if (level > least) 0.65f else 0.2f), Offset(at, y(0.0)), Offset(at, y(level)), strokeWidth = step)
                at += step
            }
        }
        drawLine(faint, Offset(0f, y(least)), Offset(size.width, y(least)), strokeWidth = 1.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(8f, 8f)))
        val way = ask.to - ask.from
        if (keys.isNotEmpty() && abs(way) > 1e-9) {
            fun share(time: Double) = (time - clip.start) / clip.duration.coerceAtLeast(1e-6)
            // Of a long clip's thousand keys only those in sight, and one to each side.
            val first = (keys.indexOfFirst { it.at > share(from) }.let { if (it < 0) keys.size else it } - 1).coerceAtLeast(0)
            val end = keys.indexOfFirst { it.at > share(from + long) }.let { if (it < 0) keys.size else it + 1 }
            val seen = keys.subList(first, max(first + 1, end))
            val path = Path()
            var at = 0f
            while (at <= size.width) {
                val value = seen.valueAt(share(from + at / scale), ask.from)
                val high = y((value - ask.from) / way)
                if (at == 0f) path.moveTo(at, high) else path.lineTo(at, high)
                at += step
            }
            drawPath(path, line, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round))
        }
        drawLine(ConcatColors.accent, Offset(x(now), 0f), Offset(x(now), size.height), strokeWidth = 1.5.dp.toPx())
    }
}
