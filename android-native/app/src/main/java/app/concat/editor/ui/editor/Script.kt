// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.Hearing
import app.concat.editor.api.JobTracker
import app.concat.editor.api.PauseLength
import app.concat.editor.api.Piece
import app.concat.editor.api.PieceKind
import app.concat.editor.api.ProjectView
import app.concat.editor.api.Script
import app.concat.editor.api.ScriptCut
import app.concat.editor.api.ScriptLine
import app.concat.editor.api.errorMessage
import app.concat.editor.api.transcript
import app.concat.editor.api.transcriptCancel
import app.concat.editor.api.transcriptCut
import app.concat.editor.api.transcriptFind
import app.concat.editor.api.wasCancelled
import app.concat.editor.concat
import app.concat.editor.models.ModelsState
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.shortTimecode
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.json.JSONObject

/** A cut just made: the seconds that went, and the joins it left, [next] being the one to listen to; [rough] when it went by words timed roughly. */
data class ScriptCutDone(val seconds: Double, val joins: List<Double>, val rough: Boolean = false, val next: Int = 0, val view: ProjectView? = null)

data class ScriptUi(
    val script: Script? = null,
    /** What the listening is at, while there is one. */
    val stage: String? = null,
    val fraction: Float = 0f,
    val hearing: Hearing = Hearing(),
    val pause: PauseLength = PauseLength(),
    val cut: ScriptCut = ScriptCut(),
    /** The word a phrase is being picked from. */
    val anchor: String? = null,
    /** The models and the language are up, in place of the text. */
    val setup: Boolean = false,
    val done: ScriptCutDone? = null,
    val error: String? = null,
)

/**
 * The video's text for one project: listened to as a job that outlives the
 * panel, read again after every edit (a piece's id is of one reading only),
 * and cut through the editor, each cut one undo step.
 */
class ScriptViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(ScriptUi(hearing = Hearing(AppSettings.scriptModel.ifEmpty { null }, AppSettings.scriptLanguage.ifEmpty { null })))
    val ui: StateFlow<ScriptUi> = _ui
    private val tracker = JobTracker("transcript", ::handle)
    private var reading: Job? = null

    init {
        viewModelScope.launch { api.rawEvents.collect { tracker.offer(it) } }
    }

    private fun t(@StringRes id: Int): String = getApplication<Application>().getString(id)

    private fun handle(event: JSONObject) {
        when (event.optString("event")) {
            "transcript.progress" -> _ui.update { it.copy(stage = event.optString("stage"), fraction = event.optDouble("fraction", 0.0).toFloat()) }
            "transcript.done" -> {
                tracker.stop()
                _ui.update { it.copy(stage = null, setup = false) }
                read()
            }
            "transcript.failed" -> {
                tracker.stop()
                _ui.update { it.copy(stage = null, error = if (event.wasCancelled()) null else event.errorMessage(t(R.string.phoneJobs_didNotWork))) }
                // What was heard before it stopped is kept.
                read()
            }
        }
    }

    /** The project is now [view]: a cut's own result stays up until another edit. */
    fun shown(view: ProjectView) {
        _ui.update { if (it.done != null && it.done.view !== view) it.copy(done = null) else it }
        read()
    }

    private fun read() {
        reading?.cancel()
        reading = viewModelScope.launch {
            val now = _ui.value
            try {
                val script = api.transcript(path, now.hearing, now.pause)
                val there = script.pieces.mapTo(HashSet()) { it.id }
                _ui.update {
                    val ids = it.cut.ids.filterTo(LinkedHashSet()) { id -> id in there }
                    it.copy(script = script, cut = it.cut.copy(ids = ids), anchor = it.anchor?.takeIf { id -> id in ids })
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    /** The model kept from before while it is downloaded, the first downloaded one otherwise. */
    fun settle(models: ModelsState) {
        if (!models.loaded) return
        val ready = models.info.transcribers.filter { it.downloaded }
        val now = _ui.value.hearing.model
        if (ready.none { it.id == now }) hear(_ui.value.hearing.copy(model = ready.firstOrNull()?.id))
    }

    fun hear(hearing: Hearing) {
        if (hearing == _ui.value.hearing) return
        AppSettings.scriptModel = hearing.model.orEmpty()
        AppSettings.scriptLanguage = hearing.language.orEmpty()
        _ui.update { it.copy(hearing = hearing) }
        read()
    }

    fun setPause(pause: PauseLength) {
        _ui.update { it.copy(pause = pause) }
        read()
    }

    fun setUp(on: Boolean) = _ui.update { it.copy(setup = on) }

    /** Listens for the words, or with [words] false only for the pauses. */
    fun find(words: Boolean) {
        if (_ui.value.stage != null) return
        _ui.update { it.copy(stage = "listening", fraction = 0f, error = null, done = null) }
        tracker.expect()
        viewModelScope.launch {
            try {
                tracker.start(api.transcriptFind(path, if (words) _ui.value.hearing else Hearing()))
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                tracker.stop()
                _ui.update { it.copy(stage = null, error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    fun cancel() {
        val job = tracker.job ?: return
        viewModelScope.launch { runCatching { api.transcriptCancel(job) } }
    }

    /** The first tap picks a word, the second makes it a phrase, the third starts over. */
    fun pick(piece: Piece) = _ui.update {
        val from = it.anchor
        val ids = it.cut.ids
        when {
            from == null || ids.size != 1 -> it.copy(anchor = piece.id, cut = it.cut.copy(ids = setOf(piece.id)), done = null)
            from == piece.id -> it.copy(anchor = null, cut = it.cut.copy(ids = emptySet()))
            else -> it.copy(cut = it.cut.copy(ids = it.script?.between(from, piece.id).orEmpty()))
        }
    }

    /** A whole line, or none of it when it is all picked. */
    fun pick(line: ScriptLine) = _ui.update {
        val all = line.pieces.mapTo(LinkedHashSet()) { piece -> piece.id }
        val ids = if (it.cut.ids == all) emptySet() else all
        it.copy(anchor = null, cut = it.cut.copy(ids = ids), done = null)
    }

    fun setPauses(on: Boolean) = _ui.update { it.copy(cut = it.cut.copy(pauses = on), done = null) }

    fun setFiller(kind: String, on: Boolean) =
        _ui.update { it.copy(cut = it.cut.copy(fillers = if (on) it.cut.fillers + kind else it.cut.fillers - kind), done = null) }

    fun letGo() = _ui.update { it.copy(anchor = null, cut = ScriptCut()) }

    fun cut(editor: EditorViewModel) {
        val now = _ui.value
        val script = now.script ?: return
        if (now.cut.empty) return
        editor.edit(t(R.string.transcript_cutOut)) {
            try {
                val (view, removed) = api.transcriptCut(path, now.hearing, now.pause, now.cut)
                _ui.update { it.copy(anchor = null, cut = ScriptCut(), error = null, done = ScriptCutDone(removed.seconds, script.joins(now.cut, removed.seconds), now.cut.ids.isNotEmpty() && !script.exact, view = view)) }
                view
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(error = error.message) }
                read()
                null
            }
        }
    }

    /** Plays around the next of the cut's joins, and round to the first again. */
    fun listen(editor: EditorViewModel) {
        val done = _ui.value.done ?: return
        val at = done.joins.getOrNull(done.next) ?: return
        editor.playSpan(at - 1.2, at + 1.3)
        _ui.update { it.copy(done = done.copy(next = (done.next + 1) % done.joins.size)) }
    }
}

/** The video's text: a phrase cut here goes with its piece of the video, and so do the pauses and the fillers. */
@Composable
fun ScriptPanel(script: ScriptViewModel, editor: EditorViewModel, position: () -> Double, onClose: () -> Unit) {
    val ui by script.ui.collectAsStateWithLifecycle()
    val editorUi by editor.ui.collectAsStateWithLifecycle()
    val models by editor.models.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { editor.models.refresh() }
    LaunchedEffect(models.loaded, models.info.transcribers) { script.settle(models) }
    LaunchedEffect(editorUi.view) { editorUi.view?.let(script::shown) }
    ScriptBody(
        ui, models, position, editorUi.playing, editorUi.busy,
        remember(script, editor) {
            ScriptActions(
                find = script::find, cancel = script::cancel, setUp = script::setUp, hear = script::hear, download = editor.models::download,
                pick = { piece ->
                    script.pick(piece)
                    editor.scrubTo(piece.start)
                },
                pickLine = { line ->
                    script.pick(line)
                    editor.scrubTo(line.start)
                },
                setPauses = script::setPauses, setFiller = script::setFiller, setPause = script::setPause, letGo = script::letGo,
                play = editor::playSpan, cut = { script.cut(editor) }, listen = { script.listen(editor) }, undo = editor::undo,
            )
        },
        onClose,
    )
}

/** What the panel can ask for. */
class ScriptActions(
    val find: (words: Boolean) -> Unit,
    val cancel: () -> Unit,
    val setUp: (Boolean) -> Unit,
    val hear: (Hearing) -> Unit,
    val download: (app.concat.editor.api.ModelInfo) -> Unit,
    val pick: (Piece) -> Unit,
    val pickLine: (ScriptLine) -> Unit,
    val setPauses: (Boolean) -> Unit,
    val setFiller: (String, Boolean) -> Unit,
    val setPause: (PauseLength) -> Unit,
    val letGo: () -> Unit,
    val play: (Double, Double) -> Unit,
    val cut: () -> Unit,
    val listen: () -> Unit,
    val undo: () -> Unit,
)

@Composable
fun ScriptBody(ui: ScriptUi, models: ModelsState, position: () -> Double, playing: Boolean, busy: Boolean, actions: ScriptActions, onClose: () -> Unit) {
    val script = ui.script
    val working = ui.stage != null
    val reads = script != null && !ui.setup && (script.hasWords || script.soundKnown)
    ToolPanel(
        stringResource(R.string.phoneScript_title),
        onClose = onClose,
        scroll = false,
        actions = {
            if (!working && script != null && (reads || script.hasWords || script.soundKnown)) {
                IconAction(
                    ConcatIcons.Settings, stringResource(R.string.phoneCaptions_speechModel), { actions.setUp(!ui.setup) },
                    tint = if (ui.setup) ConcatColors.accent else ConcatColors.fg, size = 20.dp,
                )
            }
        },
    ) {
        ui.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        when {
            working -> {
                JobProgress(stringResource(stageName(ui.stage)), ui.fraction)
                PanelLabel(stringResource(R.string.phoneCaptions_carriesOn))
                GhostButton(stringResource(R.string.common_cancel), actions.cancel, Modifier.fillMaxWidth())
            }
            script == null -> Unit
            reads -> Page(script, ui, position, playing, busy, actions)
            else -> Setup(ui, models, script, actions)
        }
    }
}

@StringRes
private fun stageName(stage: String?): Int = when (stage) {
    "loading" -> R.string.captions_loadingTheModel
    "hearing" -> R.string.captions_transcribing
    else -> R.string.captions_readingTheSound
}

@Composable
private fun ColumnScope.Setup(ui: ScriptUi, models: ModelsState, script: Script, actions: ScriptActions) {
    val chosen = models.info.transcribers.firstOrNull { it.id == ui.hearing.model }
    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(Spacing.md)) {
        PanelLabel(stringResource(R.string.phoneScript_about))
        PanelLabel(stringResource(R.string.phoneCaptions_speechModel))
        ModelPicker(models.info.transcribers, ui.hearing.model, models.downloads, { actions.hear(ui.hearing.copy(model = it.id)) }, actions.download)
        if (chosen?.englishOnly != true) {
            PanelLabel(stringResource(R.string.common_language))
            ChoiceChips(CAPTION_LANGUAGES, CAPTION_LANGUAGES.firstOrNull { it.first == ui.hearing.language } ?: CAPTION_LANGUAGES.first(), { stringResource(it.second) }) {
                actions.hear(ui.hearing.copy(language = it.first))
            }
        }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        if (!script.soundKnown) GhostButton(stringResource(R.string.phoneScript_onlyPauses), { actions.find(false) }, Modifier.weight(1f))
        AccentButton(stringResource(R.string.transcript_transcribe), { actions.find(true) }, Modifier.weight(1f), enabled = chosen?.downloaded == true)
    }
}

@Composable
private fun ColumnScope.Page(script: Script, ui: ScriptUi, position: () -> Double, playing: Boolean, busy: Boolean, actions: ScriptActions) {
    if (script.unheard > 0.5 || !script.hasWords) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            val silent = script.unheard <= 0.5
            PanelLabel(stringResource(if (silent) R.string.transcript_nobodySpeaks else R.string.phoneScript_noWords), Modifier.weight(1f))
            if (!silent) {
                val ready = ui.hearing.model != null
                GhostButton(stringResource(if (script.hasWords) R.string.transcript_transcribeRest else R.string.transcript_transcribe), { if (ready) actions.find(true) else actions.setUp(true) }, height = 36.dp)
            }
        }
    }
    if (script.lines.isNotEmpty()) Lines(script, ui.cut, position, playing, actions, Modifier.weight(1f, fill = false))
    // A phrase being picked has their place, so the text stays where the finger is.
    if (ui.cut.ids.isEmpty() || ui.cut.pauses || ui.cut.fillers.isNotEmpty()) CleanUp(script, ui, actions)
    val done = ui.done
    val spans = remember(script, ui.cut) { script.spans(ui.cut) }
    when {
        spans.isNotEmpty() -> Row(verticalAlignment = Alignment.CenterVertically) {
            IconAction(ConcatIcons.Close, stringResource(R.string.common_cancel), actions.letGo, size = 18.dp, box = 36.dp)
            Text(stringResource(R.string.transcript_shorter, tenths(spans.sumOf { it.second - it.first })), style = ConcatType.label, color = ConcatColors.fgMuted, modifier = Modifier.weight(1f))
            IconAction(ConcatIcons.Play, stringResource(R.string.previewPane_play), { actions.play(spans.first().first, spans.first().second) }, size = 18.dp)
            AccentButton(stringResource(R.string.transcript_cutOut), actions.cut, enabled = !busy, icon = ConcatIcons.Razor)
        }
        done != null -> {
            if (done.rough) PanelLabel(stringResource(R.string.phoneScript_rough))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.transcript_shorter, tenths(done.seconds)), style = ConcatType.label, color = ConcatColors.green, modifier = Modifier.weight(1f).padding(start = Spacing.xs))
                IconAction(ConcatIcons.Undo, stringResource(R.string.studio_undo), actions.undo, size = 18.dp, enabled = !busy)
                if (done.joins.isNotEmpty()) {
                    GhostButton(stringResource(R.string.phoneScript_join, done.next + 1, done.joins.size), actions.listen, icon = ConcatIcons.Play)
                }
            }
        }
    }
}

private fun tenths(seconds: Double) = "%.1f".format(seconds)

/** The pauses and each kind of filler, each lit when the next cut takes them all; how long a pause has to be, while they are. */
@Composable
private fun CleanUp(script: Script, ui: ScriptUi, actions: ScriptActions) {
    val fillers = Script.FILLERS.filter { (script.fillers[it]?.count ?: 0) > 0 || it in ui.cut.fillers }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        ChoiceChip("${stringResource(R.string.phoneScript_pauses)} ${script.pauses.count}", ui.cut.pauses, { actions.setPauses(!ui.cut.pauses) }, enabled = script.soundKnown)
        for (kind in fillers) {
            val name = when (kind) {
                "hesitation" -> R.string.transcript_hesitations
                "repeat" -> R.string.transcript_repeats
                else -> R.string.transcript_phrases
            }
            // Fillers are known for good only once every word is.
            ChoiceChip("${stringResource(name)} ${script.fillers[kind]?.count ?: 0}", kind in ui.cut.fillers, { actions.setFiller(kind, kind !in ui.cut.fillers) }, enabled = script.unheard <= 0.0)
        }
    }
    if (ui.cut.pauses) {
        var shortest by remember(ui.pause) { mutableFloatStateOf(ui.pause.shortest.toFloat()) }
        var keep by remember(ui.pause) { mutableFloatStateOf(ui.pause.keep.toFloat()) }
        fun settle() = actions.setPause(PauseLength(shortest.toDouble(), keep.toDouble()))
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.lg)) {
            ValueSlider(stringResource(R.string.transcript_longerThan), shortest, 0.2f..3f, { "%.1f".format(it) }, { shortest = it }, Modifier.weight(1f), onDone = ::settle)
            ValueSlider(stringResource(R.string.phoneScript_leave), keep, 0f..0.6f, { "%.2f".format(it) }, { keep = it }, Modifier.weight(1f), onDone = ::settle)
        }
    }
}

@Composable
private fun Lines(script: Script, cut: ScriptCut, position: () -> Double, playing: Boolean, actions: ScriptActions, modifier: Modifier) {
    val list = rememberLazyListState()
    // Read here and not above: the playhead moves thirty times a second, the word it is on twice.
    val now by rememberUpdatedState(position)
    val said by remember(script) { derivedStateOf { script.at(now())?.id } }
    val line = remember(script, said) { script.lines.indexOfFirst { line -> line.pieces.any { it.id == said } } }
    LaunchedEffect(line, playing) {
        if (playing && line >= 0 && list.layoutInfo.visibleItemsInfo.none { it.index == line && it.offset >= 0 }) list.animateScrollToItem(line)
    }
    LazyColumn(modifier.fillMaxWidth(), list, verticalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        itemsIndexed(script.lines) { index, each -> Line(each, cut, said.takeIf { index == line }, actions) }
    }
}

/** What a piece reads as; a pause is its length. */
private fun Piece.shown(): String = if (kind == PieceKind.Pause) "… ${tenths(end - start)} …" else text.ifBlank { "~" }

@Composable
private fun Line(line: ScriptLine, cut: ScriptCut, said: String?, actions: ScriptActions) {
    // The text, and where in it each piece ends.
    val (words, ends) = remember(line, cut, said) { lettered(line, cut, said) }
    var laid by remember { mutableStateOf<TextLayoutResult?>(null) }
    Row(Modifier.fillMaxWidth()) {
        Text(
            shortTimecode(line.start),
            style = ConcatType.timecode.copy(fontSize = 11.sp),
            color = ConcatColors.fgDim,
            modifier = Modifier.clip(RoundedCornerShape(Radii.xs)).clickable { actions.pickLine(line) }.background(ConcatColors.launchField).padding(horizontal = 6.dp, vertical = 5.dp),
        )
        Text(
            words,
            style = ConcatType.body.copy(fontSize = 16.sp, lineHeight = 27.sp),
            color = ConcatColors.fg,
            onTextLayout = { laid = it },
            modifier = Modifier.weight(1f).padding(start = Spacing.sm)
                .semantics { onClick { actions.pickLine(line).let { true } } }
                .pointerInput(line) {
                    detectTapGestures { at ->
                        val offset = laid?.getOffsetForPosition(at) ?: return@detectTapGestures
                        line.pieces.getOrNull(ends.indexOfFirst { offset <= it })?.let(actions.pick)
                    }
                },
        )
    }
}

private fun lettered(line: ScriptLine, cut: ScriptCut, said: String?): Pair<AnnotatedString, List<Int>> {
    val ends = ArrayList<Int>()
    val text = buildAnnotatedString {
        line.pieces.forEachIndexed { index, piece ->
            val gone = cut.takes(piece)
            val style = SpanStyle(
                color = when {
                    gone -> ConcatColors.danger
                    piece.id == said -> ConcatColors.accentHover
                    piece.kind == PieceKind.Pause -> ConcatColors.fgDim
                    piece.filler != null -> ConcatColors.warn
                    else -> ConcatColors.fg
                },
                background = when {
                    gone -> ConcatColors.danger.copy(alpha = 0.2f)
                    piece.id == said -> ConcatColors.accentSoft
                    piece.kind == PieceKind.Pause -> ConcatColors.launchField
                    else -> androidx.compose.ui.graphics.Color.Unspecified
                },
                textDecoration = if (gone) TextDecoration.LineThrough else null,
            )
            withStyle(style) { append(piece.shown()) }
            ends += length
            // The space between two pieces that both go goes with them.
            val next = line.pieces.getOrNull(index + 1) ?: return@forEachIndexed
            if (gone && cut.takes(next)) withStyle(style) { append(" ") } else append(" ")
        }
    }
    return text to ends
}
