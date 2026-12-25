// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import androidx.annotation.StringRes
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.BuildConfig
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.JobTracker
import app.concat.editor.api.ParamInfo
import app.concat.editor.api.ProjectView
import app.concat.editor.api.errorMessage
import app.concat.editor.api.objects
import app.concat.editor.api.wasCancelled
import app.concat.editor.concat
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.AlertDialog
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.OutlinedTextField
import app.concat.editor.ui.glass.TextButton
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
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

/** Lengths one tap away, in seconds. */
private val LENGTHS = listOf(10.0, 15.0, 20.0, 30.0)

data class BeatsUi(
    val listening: Boolean = false,
    /** What the job is doing, "listening" or "watching", and how far. */
    val stage: Pair<String, Float> = "listening" to 0f,
    val songId: String? = null,
    /** The style as it stands, its lists changed by hand or not. */
    val style: EditStyle = STYLES.first(),
    val own: List<EditStyle> = emptyList(),
    /** How strong the hits are, against the style's own. */
    val strength: Float = 100f,
    /** Moments picked by what happens in them. */
    val smart: Boolean = true,
    /** Videos of another shape cover the frame. */
    val fill: Boolean = true,
    /** How long the whole edit is; none for the song as it is. */
    val length: Double? = null,
    /** Starts the song so its drop is in the edit. */
    val leadToDrop: Boolean = true,
    /** Seconds into the song's file: where it was heard to drop, or where it was put by hand. */
    val drop: Double? = null,
    val dropByHand: Boolean = false,
    val tempo: Double? = null,
    val error: String? = null,
)

/**
 * The edit to the beat of a song: `beats.find` as a job, which also looks
 * through the videos, then `beats.lay` through the editor, one undo step.
 */
class BeatsViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(
        StyleStore.own(application).let { own ->
            BeatsUi(
                own = own,
                // Where Settings say an edit starts.
                style = (STYLES + own).firstOrNull { it.name == AppSettings.beatStyle } ?: STYLES.first(),
                length = AppSettings.beatLength.takeIf { it > 0 }?.toDouble(),
                smart = AppSettings.beatSmart,
                fill = AppSettings.beatFill,
            )
        },
    )
    val ui: StateFlow<BeatsUi> = _ui
    private val tracker = JobTracker("beats", ::handle)

    private class Heard(val beats: JSONArray, val tempo: Double?, val drop: Double?)

    /** What was heard, by the song and the videos looked through with it. */
    private val heard = HashMap<String, Heard>()
    private var pending: Pending? = null

    /** The project as the last edit here left it: another go replaces that edit. */
    private var last: ProjectView? = null
    private var seed = 0

    private class Pending(val key: String, val then: (Heard) -> Unit)

    init {
        viewModelScope.launch { api.rawEvents.collect { tracker.offer(it) } }
    }

    private fun t(@StringRes id: Int): String = getApplication<Application>().getString(id)

    fun chooseSong(id: String) = _ui.update { if (it.songId == id) it else it.copy(songId = id, error = null, drop = null, dropByHand = false) }
    fun chooseStyle(style: EditStyle) = _ui.update { it.copy(style = style) }
    fun changeStyle(change: (EditStyle) -> EditStyle) = _ui.update { it.copy(style = change(it.style)) }
    fun setStrength(value: Float) = _ui.update { it.copy(strength = value) }
    fun setSmart(on: Boolean) = _ui.update { it.copy(smart = on) }
    fun setFill(on: Boolean) = _ui.update { it.copy(fill = on) }
    fun setLength(seconds: Double?) = _ui.update { it.copy(length = seconds) }
    fun setLeadToDrop(on: Boolean) = _ui.update { it.copy(leadToDrop = on) }

    /** The drop put at [seconds] of the song's file, or left to what is heard. */
    fun setDrop(seconds: Double?) = _ui.update { ui ->
        ui.copy(drop = seconds ?: heard.values.lastOrNull()?.drop, dropByHand = seconds != null)
    }

    // -- the person's own styles --

    fun saveStyle(name: String) {
        val made = _ui.value.style.copy(name = name.trim().take(40), own = true)
        if (made.name.isEmpty()) return
        keep(_ui.value.own.filter { it.name != made.name } + made)
        _ui.update { it.copy(style = made) }
    }

    fun removeStyle(style: EditStyle) = keep(_ui.value.own.filter { it.name != style.name })

    /** A style somebody sent as text, kept and chosen; false when there is none in it. */
    fun takeStyle(text: String): Boolean {
        val style = StyleStore.fromText(text) ?: return false
        keep(_ui.value.own.filter { it.name != style.name } + style)
        _ui.update { it.copy(style = style) }
        return true
    }

    private fun keep(styles: List<EditStyle>) {
        StyleStore.keep(getApplication(), styles)
        _ui.update { it.copy(own = styles) }
    }

    // -- the edit --

    /** The song an edit goes to: the one chosen, or the longest there is. */
    fun songOf(view: ProjectView?): Clip? {
        val songs = songsOf(view)
        return songs.firstOrNull { it.id == _ui.value.songId } ?: songs.firstOrNull()?.takeIf { it.kind == ClipKind.Audio }
    }

    /** Makes the edit, hearing the song first when it has not been; [shuffle] deals the moments out again. */
    fun make(clip: Clip, editor: EditorViewModel, shuffle: Boolean) {
        whenHeard(clip, editor, _ui.value.smart) { lay(clip, editor, shuffle, it) }
    }

    /** One knob of the clip's effect made to jump on every beat of the song: its own value between them, or a third of it when that is already high. */
    fun pulse(editor: EditorViewModel, clipId: String, entry: Int, knob: ParamInfo) {
        val view = editor.ui.value.view
        val song = songOf(view) ?: return editor.say(t(R.string.phoneBeats_needSong))
        val held = view?.clip(clipId)?.videoEffects?.getOrNull(entry)?.params?.get(knob.key) ?: knob.default
        val span = knob.max - knob.min
        val high = held - knob.min > span * 0.4
        val rest = if (high) knob.min + (held - knob.min) * 0.3 else held
        val peak = if (high) held else knob.min + span * 0.75
        editor.say(t(R.string.beats_listening))
        whenHeard(song, editor, smart = false) { heard ->
            val times = heard.beats.objects().map { song.start + (it.optDouble("time") - song.sourceStart) / song.speed.coerceAtLeast(1e-3) }
            editor.pulse(clipId, entry, knob.key, rest, peak, times)
        }
    }

    /** Hears the song and looks through the videos, when they have not been, then does [then]. */
    fun hear(clip: Clip, editor: EditorViewModel, then: () -> Unit) = whenHeard(clip, editor, smart = true) { then() }

    /** Does [then] with the song's beats, hearing it first when it has not been. */
    private fun whenHeard(clip: Clip, editor: EditorViewModel, smart: Boolean, then: (Heard) -> Unit) {
        if (_ui.value.listening) return
        _ui.update { it.copy(error = null) }
        val videos = editor.ui.value.view?.clips.orEmpty().filter { it.kind == ClipKind.Video }.map { it.mediaId }.distinct().sorted()
        val key = clip.mediaId + if (smart) videos.joinToString("|", "|") else ""
        val known = heard[key]
        if (known != null) return then(known)
        pending = Pending(key, then)
        _ui.update { it.copy(listening = true, stage = "listening" to 0f) }
        tracker.expect()
        viewModelScope.launch {
            try {
                tracker.start(api.beatsFind(path, clip.id, watch = smart))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                tracker.stop()
                _ui.update { it.copy(listening = false, error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    /** Whatever was to be done once the song is heard is not. */
    fun forget() {
        pending = null
    }

    private fun handle(event: JSONObject) {
        when (event.optString("event")) {
            "beats.progress" -> _ui.update { it.copy(stage = event.optString("stage") to event.optDouble("fraction", 0.0).toFloat().coerceIn(0f, 1f)) }
            "beats.done" -> {
                tracker.stop()
                val beats = event.optJSONArray("beats") ?: JSONArray()
                val found = Heard(beats, event.optDouble("tempo").takeIf { !it.isNaN() }, event.optDouble("drop").takeIf { !it.isNaN() })
                val wanted = pending
                pending = null
                val none = beats.length() < 2
                _ui.update { it.copy(listening = false, tempo = found.tempo, error = if (none) t(R.string.beats_none) else null) }
                if (none || wanted == null) return
                heard[wanted.key] = found
                wanted.then(found)
            }
            "beats.failed" -> {
                tracker.stop()
                pending = null
                _ui.update { it.copy(listening = false, error = if (event.wasCancelled()) null else event.errorMessage(t(R.string.phoneJobs_didNotWork))) }
            }
        }
    }

    private fun lay(clip: Clip, editor: EditorViewModel, shuffle: Boolean, song: Heard) {
        if (shuffle) seed += 1
        if (!_ui.value.dropByHand) _ui.update { it.copy(drop = song.drop) }
        val now = _ui.value
        // What an earlier edit put on comes off; a look stays unless this style brings its own.
        val clear = (STYLE_HITS + STYLE_TRANSITIONS + (if (now.style.look.isEmpty()) emptyList<String>() else STYLE_LOOKS)).map { "overflow.$it" }
        val plan = now.style.toJson(now.strength / 100.0)
            .put("shuffle", seed)
            .put("smart", now.smart)
            .put("fill", now.fill)
            .put("leadToDrop", now.leadToDrop)
            .put("clear", JSONArray(clear))
        plan.remove("name")
        plan.remove("card")
        now.length?.let { plan.put("length", it) }
        now.drop?.let { plan.put("drop", it) }
        editor.edit(t(R.string.beats_title)) {
            // Nothing done since the last one: this one takes its place,
            // rather than cutting its pieces up again.
            val before = last
            val again = before != null && editor.ui.value.view === before
            if (again) api.undo(path)
            val made = try {
                api.beatsLay(path, clip.id, song.beats, plan)
            } catch (error: Exception) {
                // Nothing took the last one's place: it stays.
                if (again) withContext(NonCancellable) { api.redo(path) }
                throw error
            }
            last = made
            made
        }
    }

    companion object {
        /** What can be edited to: songs before videos, the longest first. */
        fun songsOf(view: ProjectView?): List<Clip> = view?.clips?.filter { it.kind.hasSound }
            ?.sortedWith(compareBy<Clip> { it.kind != ClipKind.Audio }.thenByDescending { it.duration })
            ?.distinctBy { it.mediaId }.orEmpty()
    }
}

/** One style: its picture and its name; held, the person's own goes. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun StyleCard(style: EditStyle, selected: Boolean, onClick: () -> Unit, onHold: (() -> Unit)?) {
    val shape = RoundedCornerShape(Radii.md)
    Column(Modifier.width(76.dp).combinedClickable(onClick = onClick, onLongClick = onHold), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(76.dp, 58.dp).clip(shape).border(if (selected) 2.dp else 1.dp, if (selected) ConcatColors.accent else ConcatColors.line, shape)) {
            PackagePicture(style.card, style.name, Modifier.fillMaxSize())
        }
        Text(
            style.name,
            style = ConcatType.caption,
            color = if (selected) ConcatColors.accent else ConcatColors.fg,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 4.dp),
        )
    }
}

/** Packages to have or not, as chips. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Picks(ids: List<String>, on: List<StylePick>, onChange: (List<StylePick>) -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(Spacing.xs), verticalArrangement = Arrangement.spacedBy(Spacing.xs)) {
        for (short in ids) {
            val id = "overflow.$short"
            val held = on.any { it.id == id }
            ChoiceChip(styleName(id), selected = held, onClick = {
                onChange(if (held) on.filter { it.id != id } else on + StylePick(id, mapOf("amount" to if (short in STYLE_LOOKS || short == "shake-in") 55.0 else 70.0).filterKeys { short !in STYLE_TRANSITIONS }))
            })
        }
    }
}

private fun clock(seconds: Double): String = "%d:%02d".format((seconds / 60).toInt(), (seconds % 60).toInt())

@Composable
fun BeatsPanel(beats: BeatsViewModel, editor: EditorViewModel, preferClip: String?, onAddSong: () -> Unit, onClose: () -> Unit) {
    val ui by beats.ui.collectAsStateWithLifecycle()
    val editorUi by editor.ui.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val songs = BeatsViewModel.songsOf(editorUi.view)
    val music = songs.any { it.kind == ClipKind.Audio }
    LaunchedEffect(preferClip, songs.size) {
        val wanted = preferClip?.takeIf { id -> songs.any { it.id == id && it.kind == ClipKind.Audio } }
            ?: ui.songId?.takeIf { id -> songs.any { it.id == id } }
            ?: songs.firstOrNull()?.id
        if (wanted != null) beats.chooseSong(wanted)
    }
    val song = songs.firstOrNull { it.id == ui.songId } ?: songs.firstOrNull()
    val style = ui.style
    var fine by rememberSaveable { mutableStateOf(BuildConfig.SMOKE) }
    var naming by remember { mutableStateOf<String?>(null) }
    var wrong by remember { mutableStateOf(false) }

    ToolPanel(stringResource(R.string.beats_title), onClose = onClose, onConfirm = onClose) {
        ui.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        if (!music) {
            PanelLabel(stringResource(R.string.phoneBeats_needSong))
            GhostButton(stringResource(R.string.phoneBeats_addSong), onAddSong, icon = ConcatIcons.Music, modifier = Modifier.fillMaxWidth())
            return@ToolPanel
        }
        if (songs.size > 1) {
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                for (clip in songs) ChoiceChip(clip.name.take(24), selected = clip.id == song?.id, onClick = { beats.chooseSong(clip.id) })
            }
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            for (one in STYLES) StyleCard(one, selected = !style.own && one.name == style.name, onClick = { beats.chooseStyle(one) }, onHold = null)
            for (one in ui.own) StyleCard(one, selected = style.own && one.name == style.name, onClick = { beats.chooseStyle(one) }, onHold = { beats.removeStyle(one) })
        }
        if (ui.listening) {
            PanelLabel(stringResource(if (ui.stage.first == "watching") R.string.phoneBeats_watching else R.string.beats_listening))
            LinearProgressIndicator(progress = { ui.stage.second }, modifier = Modifier.fillMaxWidth())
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
        }

        PanelLabel(stringResource(R.string.phoneBeats_length))
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            ChoiceChip(stringResource(R.string.phoneBeats_wholeSong), selected = ui.length == null, onClick = { beats.setLength(null) })
            for (length in LENGTHS) ChoiceChip("%.0fs".format(length), selected = ui.length == length, onClick = { beats.setLength(length) })
        }
        ui.length?.let { length ->
            ValueSlider(stringResource(R.string.phoneBeats_length), length.toFloat(), 3f..60f, { "%.1fs".format(it) }, onChange = { beats.setLength(Math.round(it * 2) / 2.0) })
        }
        PanelLabel(stringResource(R.string.phoneBeats_pace))
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            for ((value, name) in PACES) ChoiceChip(stringResource(name), selected = style.pace == value, onClick = { beats.changeStyle { it.copy(pace = value) } })
        }
        ValueSlider(stringResource(R.string.phoneBeats_velocity), style.velocity.toFloat(), 0f..100f, { "%.0f%%".format(it) }, onChange = { value -> beats.changeStyle { it.copy(velocity = value.toDouble()) } })
        ValueSlider(stringResource(R.string.phoneHits_strength), ui.strength, 0f..150f, { "%.0f%%".format(it) }, onChange = beats::setStrength)
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            ChoiceChip(stringResource(R.string.phoneBeats_smart), selected = ui.smart, onClick = { beats.setSmart(!ui.smart) })
            ChoiceChip(stringResource(R.string.phoneBeats_fill), selected = ui.fill, onClick = { beats.setFill(!ui.fill) })
            ChoiceChip(stringResource(R.string.phoneBeats_buildUp), selected = style.buildUp, onClick = { beats.changeStyle { it.copy(buildUp = !it.buildUp) } })
            if (ui.length != null) ChoiceChip(stringResource(R.string.phoneBeats_leadToDrop), selected = ui.leadToDrop, onClick = { beats.setLeadToDrop(!ui.leadToDrop) })
        }
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
            val drop = ui.drop
            PanelLabel(
                if (drop != null) stringResource(R.string.phoneBeats_dropAt, clock(drop)) else stringResource(R.string.phoneBeats_noDrop),
                Modifier.weight(1f),
            )
            if (ui.dropByHand) GhostButton(stringResource(R.string.phoneBeats_auto), { beats.setDrop(null) }, height = 32.dp)
            GhostButton(stringResource(R.string.phoneBeats_dropHere), {
                song?.let { beats.setDrop(it.sourceStart + (editor.position - it.start).coerceIn(0.0, it.duration) * it.speed) }
            }, enabled = song != null, height = 32.dp)
        }
        ui.tempo?.let { PanelLabel(stringResource(R.string.beats_bpm, "%.0f".format(it))) }

        ChoiceChip(stringResource(R.string.phoneBeats_fine), selected = fine, onClick = { fine = !fine })
        if (fine) {
            PanelLabel(stringResource(R.string.phoneBeats_ordinary))
            ValueSlider(stringResource(R.string.phoneBeats_density), style.density.toFloat(), 0f..100f, { "%.0f%%".format(it) }, onChange = { value -> beats.changeStyle { it.copy(density = value.toDouble()) } })
            Picks(STYLE_HITS, style.hits) { picks -> beats.changeStyle { it.copy(hits = picks) } }
            PanelLabel(stringResource(R.string.phoneBeats_strong))
            Picks(STYLE_HITS, style.strong) { picks -> beats.changeStyle { it.copy(strong = picks) } }
            PanelLabel(stringResource(R.string.mediaPane_transitions))
            Picks(STYLE_TRANSITIONS, style.transitions) { picks -> beats.changeStyle { it.copy(transitions = picks) } }
            PanelLabel(stringResource(R.string.phoneBeats_look))
            Picks(STYLE_LOOKS, style.look) { picks -> beats.changeStyle { it.copy(look = picks) } }
            PanelLabel(stringResource(R.string.phoneBeats_dropHit))
            Picks(STYLE_HITS, listOfNotNull(style.dropHit)) { picks -> beats.changeStyle { it.copy(dropHit = picks.lastOrNull()) } }
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            GhostButton(stringResource(R.string.phoneStyle_save), { naming = if (style.own) style.name else "" }, height = 34.dp)
            GhostButton(stringResource(R.string.phoneStyle_send), {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, StyleStore.asText(style))
                context.startActivity(Intent.createChooser(send, style.name).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }, height = 34.dp)
            GhostButton(stringResource(R.string.phoneStyle_paste), {
                val held: ClipData? = context.getSystemService(ClipboardManager::class.java).primaryClip
                val text = held?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
                wrong = !beats.takeStyle(text)
            }, height = 34.dp)
        }
        if (wrong) PanelLabel(stringResource(R.string.phoneStyle_noStyle))
    }

    naming?.let { name ->
        AlertDialog(
            onDismissRequest = { naming = null },
            title = { Text(stringResource(R.string.phoneStyle_save), style = ConcatType.title) },
            text = { OutlinedTextField(value = name, onValueChange = { naming = it }, singleLine = true, label = { Text(stringResource(R.string.phoneStyle_name)) }) },
            confirmButton = {
                TextButton(enabled = name.isNotBlank(), onClick = {
                    beats.saveStyle(name)
                    naming = null
                }) { Text(stringResource(R.string.phoneCommon_ok)) }
            },
            dismissButton = { TextButton(onClick = { naming = null }) { Text(stringResource(R.string.common_cancel)) } },
        )
    }
}
