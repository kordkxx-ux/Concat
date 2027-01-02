// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.Manifest
import android.app.Application
import android.content.pm.PackageManager
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.BuildConfig
import app.concat.editor.R
import app.concat.editor.ai.Accounts
import app.concat.editor.ai.ConnectDialog
import app.concat.editor.ai.Dictation
import app.concat.editor.ai.EditTools
import app.concat.editor.ai.Plan
import app.concat.editor.ai.PlanMaker
import app.concat.editor.ai.PlanNames
import app.concat.editor.ai.PlanStep
import app.concat.editor.ai.Provider
import app.concat.editor.ai.Seen
import app.concat.editor.api.ClipKind
import app.concat.editor.api.ProjectView
import app.concat.editor.api.objects
import app.concat.editor.concat
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.AlertDialog
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.OutlinedTextField
import app.concat.editor.ui.glass.Switch
import app.concat.editor.ui.glass.TextButton
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Where a plan is: shown to be said yes or no to, being done, or done. */
enum class PlanStage { Proposed, Doing, Done }

data class AiUi(
    /** Asking, or doing what was agreed on. */
    val busy: Boolean = false,
    /** What it said when there is nothing to do. */
    val said: String? = null,
    val error: String? = null,
    /** It is looking at the timeline before it answers. */
    val looking: Boolean = false,
    val plan: Plan? = null,
    /** The project the plan speaks of: some of its clips are gone once it is done. */
    val of: ProjectView? = null,
    val stage: PlanStage = PlanStage.Proposed,
    /** Steps the person left out. */
    val off: Set<Int> = emptySet(),
    /** How each step went, by its place in the plan. */
    val states: Map<Int, StepState> = emptyMap(),
    /** Things it asked for that are not there. */
    val dropped: Int = 0,
    /** Frames sent for this request. */
    val sent: Int = 0,
    /** All of it can be taken back at once: nothing was edited since. */
    val canUndo: Boolean = false,
) {
    /** How much of the plan is done, while it is being done. */
    val fraction: Float? get() = plan?.takeIf { busy && stage == PlanStage.Doing }?.let { all -> states.values.count { it !is StepState.Doing } / maxOf(1, all.steps.count { it.id !in off }).toFloat() }
}

/**
 * An edit asked for in words: the request and what is on the timeline go to
 * the service the person connected, which answers with a list of the app's
 * own actions. They are shown as a plan, of which the person takes what they
 * like, and only then done; in Settings' other way they are done at once. It
 * may first look at the timeline, in numbers only: it sees frames and reads
 * what is said only when the person let it, and it never runs code.
 */
class AiViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val _ui = MutableStateFlow(AiUi())
    val ui: StateFlow<AiUi> = _ui
    val accounts = Accounts.of(application)
    private val api = application.concat.api
    private val hands = AiHands(application.concat, path)
    private val packages get() = hands.packages

    init {
        viewModelScope.launch(Dispatchers.IO) { accounts.refresh() }
    }

    private fun t(@StringRes id: Int, vararg args: Any): String = getApplication<Application>().getString(id, *args)

    private var work: Job? = null

    /** Watches whether what was done is still the last thing done. */
    private var watch: Job? = null

    /** What was asked for, before anything was changed about it. */
    private var wanted = ""

    /** How many steps there were to undo before the first of these was done. */
    private var mark: Int? = null

    /** Stops the question or the doing; what was already done stays, and can be undone. */
    fun stop() {
        work?.cancel()
        _ui.update { it.copy(busy = false, looking = false) }
    }

    fun ask(request: String, desk: AiDesk) {
        if (_ui.value.busy || request.isBlank()) return
        wanted = request.trim().take(2000)
        begin(AiUi(busy = true)) { put(wanted, null, desk) }
    }

    /** Asks for the plan anew, with [change] in it; the one there stays until the new one comes. */
    fun refine(change: String, desk: AiDesk) {
        val now = _ui.value
        val plan = now.plan ?: return
        if (now.busy || change.isBlank()) return
        begin(now.copy(busy = true, error = null)) { put(change.trim().take(2000), plan.told(now.off), desk) }
    }

    private fun begin(ui: AiUi, body: suspend () -> Unit) {
        watch?.cancel()
        _ui.value = ui
        val earlier = work
        work = viewModelScope.launch {
            // One that was stopped may still be on its way out, with a last word of its own.
            earlier?.join()
            _ui.value = ui
            try {
                body()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                // The kind only: a request holds the key.
                Log.w("overflow-ai", "the request failed: ${error.javaClass.simpleName}")
                _ui.update { it.copy(error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            } finally {
                _ui.update { it.copy(busy = false, looking = false) }
            }
        }
    }

    private suspend fun put(request: String, before: JSONObject?, desk: AiDesk) {
        hands.prepare()
        // The model on the phone is told less, and given simpler tools.
        val small = accounts.provider == Provider.Local
        val planned = AppSettings.aiPlan
        val sees = accounts.sees(accounts.provider)
        val asked = when {
            before == null && small -> "The request: $request"
            before == null -> "The request, to be carried out with the edit tool: $request"
            small -> "The request: $wanted. And now: $request"
            else -> "The request was: $wanted\n\nYou proposed this, and nothing of it is done yet: $before\n\nThe person says: $request\n\nPropose the whole plan anew, with run_actions and edit, keeping what they did not speak of."
        }
        val told = if (small) EditTools.shortWords(Library.of(getApplication()).presets.filter { it.category != "Cutout" }.map { it.id }) else systemWords(planned, sees)
        val maker = PlanMaker()
        val start = desk.editor.ui.value.view?.undoDepth ?: 0
        mark = null
        var sent = 0
        val answer = withContext(Dispatchers.IO) {
            accounts.ask(
                told,
                "The project now: ${state(desk.beats, desk.editor)}\n\n$asked",
                if (small) EditTools.SMALL_LOOKS else EditTools.LOOKS + EditTools.HANDS + listOfNotNull(EditTools.SEE.takeIf { sees }),
                if (small) EditTools.small(STYLES.map { it.name }, packages.filter { it.kind == "transition" && it.id.startsWith("overflow.") }.map { it.id }) else listOf(EditTools.EDIT),
                read = { name, input ->
                    when (name) {
                        EditTools.RUN -> {
                            val actions = input.optJSONArray("actions") ?: throw IOException("actions is missing")
                            Seen(
                                if (planned) {
                                    maker.tried(actions, api.bridgeRun(path, maker.trial(actions), dry = true)).toString()
                                } else {
                                    if (mark == null) mark = start
                                    maker.tried(actions, desk.editor.bridge(JSONArray((0 until actions.length()).map { EditTools.engine(actions.getJSONObject(it)) })), done = true).toString()
                                },
                            )
                        }
                        EditTools.FRAMES -> {
                            val view = desk.editor.ui.value.view
                            val times = input.optJSONArray("times")?.let { all -> (0 until all.length()).map(all::optDouble) }.orEmpty().take(EditTools.FRAMES_IN_ALL - sent)
                            when {
                                view == null || view.duration <= 0 -> Seen("There is nothing on the timeline.")
                                sent >= EditTools.FRAMES_IN_ALL -> Seen("No more frames for this request.")
                                else -> hands.frames(times, view).also { seen ->
                                    sent += seen.pictures.size
                                    _ui.update { it.copy(sent = sent) }
                                }
                            }
                        }
                        else -> Seen(hands.look(name, input, desk, sees))
                    }
                },
                looked = { _ui.update { it.copy(looking = true) } },
            )
        }
        val call = answer.call
        val all = call?.optJSONArray("actions")?.objects().orEmpty()
        val edit = desk.editor.ui.value
        val own = all.take(OWN_AT_ONCE).mapNotNull { hands.fit(it, edit.view, edit.selected, maker.made) }
        val plan = maker.plan((call?.optString("say").orEmpty()).ifBlank { answer.words }, own)
        // Those done on the way are done.
        val done = if (planned) emptyMap() else plan.steps.filter { it.engine }.associate { it.id to StepState.Done }
        _ui.update { it.copy(looking = false, dropped = all.size - own.size) }
        if (plan.steps.isEmpty()) {
            _ui.update { it.copy(plan = null, said = plan.say.ifBlank { t(R.string.phoneAi_nothing) }) }
            return
        }
        _ui.update { it.copy(plan = plan, of = edit.view, said = null, off = emptySet(), states = done, stage = PlanStage.Proposed) }
        if (!planned) doIt(desk, mark ?: start)
    }

    /** Ticks steps of the plan, or leaves them out. */
    fun switch(ids: List<Int>, on: Boolean) = _ui.update { now -> if (now.busy || now.stage != PlanStage.Proposed) now else now.copy(off = now.plan?.switched(now.off, ids, on) ?: now.off) }

    /** Lets the plan go; nothing of it was done. */
    fun drop() = _ui.update { if (it.busy) it else AiUi() }

    /** Does what is ticked. */
    fun apply(desk: AiDesk) {
        val now = _ui.value
        if (now.busy || now.plan == null || now.stage != PlanStage.Proposed) return
        begin(now.copy(busy = true, error = null)) { doIt(desk, desk.editor.ui.value.view?.undoDepth ?: 0) }
    }

    /** Takes back all that was done of the plan. */
    fun undo(desk: AiDesk) {
        val back = mark ?: return
        if (_ui.value.busy) return
        watch?.cancel()
        desk.editor.takeBack(back)
        // The plan is there again, to be done otherwise.
        _ui.update { it.copy(stage = PlanStage.Proposed, states = emptyMap(), canUndo = false) }
    }

    private suspend fun doIt(desk: AiDesk, start: Int) {
        val now = _ui.value
        val plan = now.plan ?: return
        val editor = desk.editor
        mark = start
        _ui.update { it.copy(stage = PlanStage.Doing) }
        val names = PlanNames()
        fun mark(steps: List<PlanStep>, state: StepState) = _ui.update { ui -> ui.copy(states = ui.states + steps.associate { it.id to state }) }
        try {
            for (chunk in plan.chunks(now.off + now.states.keys)) {
                mark(chunk, StepState.Doing)
                try {
                    val first = chunk.first()
                    when {
                        first.what in Plan.WHOLE -> {
                            val ask = EditTools.engine(first.action)
                            when (first.what) {
                                "mixtape" -> desk.bridge.makeMixtape(editor, ask)
                                "football" -> desk.bridge.makeFootball(editor, ask)
                                else -> desk.bridge.makeRepeat(editor, ask.optString("pattern"), !ask.optBoolean("no_sound"), ask.optInt("shuffle"))
                            }
                            mark(chunk, StepState.Done)
                        }
                        first.engine -> {
                            val report = editor.bridge(renamed(chunk, names))
                            chunk.forEachIndexed { index, step ->
                                val result = report.optJSONArray("actions")?.optJSONObject(index)
                                names.learn(step, result)
                                mark(listOf(step), if (result?.optBoolean("ok") == true) StepState.Done else StepState.Failed(result?.optString("error")?.ifBlank { null }))
                            }
                        }
                        else -> {
                            hands.perform(names.of(first.action), desk)
                            mark(chunk, StepState.Done)
                        }
                    }
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Exception) {
                    mark(chunk, StepState.Failed(error.message))
                }
            }
        } finally {
            _ui.update { ui -> ui.copy(stage = PlanStage.Done, states = ui.states.mapValues { (_, state) -> if (state is StepState.Doing) StepState.Failed(t(R.string.phoneAi_stopped)) else state }) }
            follow(editor, start)
        }
    }

    /** The engine's steps with the clips called as they will be: tried until no name is news, since each can hang on one before it. */
    private suspend fun renamed(steps: List<PlanStep>, names: PlanNames): JSONArray {
        fun now() = JSONArray(steps.map { EditTools.engine(names.of(it.action)) })
        if (steps.all { it.needs.isEmpty() }) return now()
        repeat(TRIES) {
            val report = api.bridgeRun(path, now(), dry = true).optJSONArray("actions")
            var news = false
            steps.forEachIndexed { index, step -> if (names.learn(step, report?.optJSONObject(index))) news = true }
            if (!news) return now()
        }
        return now()
    }

    /** Taking it back is offered until something else is edited. */
    private fun follow(editor: EditorViewModel, start: Int) {
        watch?.cancel()
        watch = viewModelScope.launch {
            editor.settled()
            val left = editor.ui.value.view?.undoDepth ?: return@launch
            if (left <= start) return@launch
            _ui.update { it.copy(canUndo = true) }
            editor.ui.first { it.view?.undoDepth != left }
            _ui.update { it.copy(canUndo = false) }
        }
    }

    /** A plan with a bit of everything, for the pictures the smoke run takes; [done] does it too. */
    fun sample(desk: AiDesk, done: Boolean) {
        if (!BuildConfig.SMOKE || _ui.value.busy) return
        begin(AiUi(busy = true)) {
            hands.prepare()
            val view = desk.editor.ui.first { it.view != null }.view ?: return@begin
            val clip = view.clips.firstOrNull { it.kind == ClipKind.Video } ?: return@begin
            val maker = PlanMaker()
            val actions = JSONArray()
                .put(JSONObject().put("do", "shake").put("clip", clip.id).put("preset", "bass_hit"))
                .put(JSONObject().put("do", "add_text").put("text", "OverFlow").put("start", clip.start).put("end", clip.end))
            maker.tried(actions, api.bridgeRun(path, maker.trial(actions), dry = true))
            val own = listOf(
                JSONObject().put("do", "colour").put("contrast", 20).put("warmth", 15),
                JSONObject().put("do", "stabilize").put("smoothness", 60),
                JSONObject().put("do", "volume").put("value", 80),
            ).mapNotNull { hands.fit(it, view, null, maker.made) }
            _ui.update { it.copy(plan = maker.plan(t(R.string.phoneAi_sample), own), of = view) }
            if (done) doIt(desk, view.undoDepth)
            Log.i("concat-smoke", "smoke: note: ai plan: ${_ui.value.plan?.steps?.size} steps, ${_ui.value.states.values.count { it is StepState.Done }} done, ${_ui.value.states.values.filterIsInstance<StepState.Failed>()}")
        }
    }

    /** A package's name by its id, for the card. */
    fun nameOf(id: String): String? = packages.firstOrNull { it.id == id }?.name

    // -- what it is told --

    private fun state(beats: BeatsViewModel, editor: EditorViewModel): JSONObject {
        val view = editor.ui.value.view
        val now = beats.ui.value
        val selected = view?.clip(editor.ui.value.selected)
        return JSONObject()
            .put("frame", "${view?.width}x${view?.height}")
            .put("seconds", view?.duration ?: 0.0)
            .put("videos", view?.clips.orEmpty().count { it.kind == ClipKind.Video })
            .put("pictures", view?.clips.orEmpty().count { it.kind == ClipKind.Image })
            .put("song", BeatsViewModel.songsOf(view).any { it.kind == ClipKind.Audio })
            .put("playhead", editor.position)
            .put("selected", selected?.let { JSONObject().put("kind", it.kind.name).put("seconds", it.duration).put("speed", it.speed) } ?: JSONObject.NULL)
            .put("effectsOnSelected", JSONArray(selected?.videoEffects?.map { it.id }.orEmpty()))
            .put("lastBeatEdit", now.style.toJson().put("length", now.length ?: JSONObject.NULL))
    }

    private fun systemWords(planned: Boolean, sees: Boolean): String {
        fun named(kind: String) = packages.filter { it.kind == kind }.joinToString("; ") { "${it.id} (${it.name})" }
        return buildString {
            append("You are the hands of OverFlow, a phone video editor for fast velocity, glitch and brainrot edits. ")
            append("Turn the person's request into the app's own actions with the edit tool: call it once, with every action in order. ")
            append("Do only what was asked. Pass a field only when it matters; a beat_edit keeps the current settings for what you leave out. ")
            append("A whole montage to the music is one beat_edit, which needs a song on the timeline. ")
            append("You can look at the timeline first with the get_ tools and check_project; do it when the request needs it, and not for a plain beat_edit, effect or look on everything. ")
            append("Asked what could be better, call check_project and tell the person in `say`, with times, and change nothing unless they asked for it to be fixed. ")
            append("run_actions is for exact work on particular clips - keys, places, an effect's knobs, shakes by name - and for head_bump, mixtape and football; then call edit with what is left, or with no actions. It tells you how each action went: put right those that failed. ")
            if (planned) {
                append("Nothing is done until the person has seen it: run_actions only tries its actions, one after another, and keeps those that worked for the plan; edit adds the rest and hands the plan over. The person then takes all of it or some. ")
                append("So the looks and frames go on showing the edit as it was, and clips made in the plan are known only by the ids run_actions gave. Leave out of the plan whatever is not wanted: an action that worked is in it and cannot be taken out. A mixtape, a football edit or a beat_edit lays everything out anew: nothing that names a clip can come after one. ")
            } else {
                append("run_actions edits at once, as one step to undo. ")
            }
            append("Mixtape, the team's first style, is one action: a question under pictures whose heads nod, the drop, then a new shot about every beat, each cut its own way, white every few beats; with cutouts the next character rises cut out before a white cut, with pace beat or two_beats the shots are even, with second_wave a new foe appears after the drop and it drops again, with mirror the pictures turn round on every beat. Before it, or a head_bump, call listen_to_song; before a head_bump on a video, find_heads. ")
            append("Football, the second style, is one action too: the goal, or a photo a beat, before the drop, then a shot on every beat that zooms and plays there and back, and a second of black with the tag. Asked for a football or bouncy zoom reverse edit, use it; call listen_to_song first. ")
            append("repeat_edit cuts the person's clips as another edit on the timeline is cut, over that edit's sound: asked to make one like this video, call watch_video on it, then give it as pattern. live_photo brings photos to life with depth; clones puts copies of a character beside them or as a trail; collage shows several clips at once; doodle draws by hand over the picture, such as a circle round a face or an arrow, and the drawing draws itself. ")
            append("duplicate_over lays a copy of a clip on a layer over it, with cutout the character alone, so each can have effects of its own. cutout_in brings a clip's character in, cut out, over the clip before, and their background appears on the cut. face_zoom flies from one face into the next; call find_heads on both clips first. ")
            append("Characters come in without an outline: ask for one only when the person did. motion_blur is real motion blur, after the shakes, on every clip or some; asked for motion blur or RSMB, use it. ")
            append("reframe keeps the people of videos in the frame when the project is another shape than the footage, and can give the project that shape too; call find_heads on each video first. ")
            append("The mixtape shake is the effect overflow.mixtape-shake: hard steps as the shot lands, then still. ")
            append("A head_bump to the bass: preset bass_impact, or aggressive_mixtape with bass 80. ")
            append("Do not put the hardest effect on every beat: keep it for the drop and the strong ones. ")
            append("Shaky footage: stabilize, in edit. Words, a sticker or a picture that go along with somebody or something: follow it in the video, then attach in run_actions, for a title over a head with snap and dy -1; an effect only on it, as a blurred face, is attach_effect. ")
            append("Editing by what is said - pauses, um and er, a sentence to go - is cut_speech; read_speech first when words are to be cut. It moves all that comes after, so let it be the last action, or the only one. ")
            append("Noise behind speech, or a song without its singing or music: voice. Music too loud under speech: duck. Sound effects: get_sounds, then place_sound at the moment they belong to. ")
            if (sees) append("The person lets you see frames: use see_frames when what is shown matters, as for colours, where a title goes, or what to point at. ")
            else append("You cannot see the pictures. When a request cannot be done without that, say that the person can allow frames in this panel. ")
            append("If the app cannot do something, say so in `say` and do the rest. `say` is one or two short sentences in the person's language about ")
            append(if (planned) "what you propose and why, not as if it were done.\n\n" else "what you did.\n\n")
            append("Styles for beat_edit: ").append(STYLES.joinToString { it.name }).append(".\n")
            append("Hits: ").append(STYLE_HITS.joinToString()).append(".\nTransitions for beat_edit: ").append(STYLE_TRANSITIONS.joinToString()).append(".\nLooks: ").append(STYLE_LOOKS.joinToString()).append(".\n")
            append("Speed graphs: 1 fast to slow, 2 slow to fast, 3 fast-slow-fast (velocity), 4 slow-fast-slow, 5 even.\n\n")
            append("Every effect by id, for add_effect: ").append(named("effect")).append(".\n\n")
            val library = Library.of(getApplication())
            append("Presets by id, several effects at once, for add_preset: ").append(library.presets.joinToString("; ") { "${it.id} (${it.name}, ${it.category})" }).append(".\n\n")
            append("cutout puts the character on a layer of its own; its cutout_look is one of: ").append(library.presets.filter { it.category == "Cutout" }.joinToString { it.id })
            append("; behind is one of: ").append(CUTOUT_BEHIND.joinToString()).append(".\n\n")
            append("Every transition by id, for add_transition: ").append(named("transition")).append(".")
        }
    }

    private companion object {
        /** Of the app's own actions, in one plan. */
        const val OWN_AT_ONCE = 24
        /** Times a chunk is tried for the names of what it makes. */
        const val TRIES = 8
    }
}

/** Asking for an edit in words, and who answers. The keys are Settings' to hold. */
@Composable
fun AiPanel(ai: AiViewModel, desk: AiDesk, onClose: () -> Unit) {
    val ui by ai.ui.collectAsStateWithLifecycle()
    val beatsUi by desk.beats.ui.collectAsStateWithLifecycle()
    val bridgeUi by desk.bridge.ui.collectAsStateWithLifecycle()
    val accounts = ai.accounts
    var request by rememberSaveable { mutableStateOf("") }
    var change by rememberSaveable { mutableStateOf("") }
    var connecting by remember { mutableStateOf<Provider?>(null) }
    var letting by remember { mutableStateOf(false) }
    val plan = ui.plan
    val fixing = plan != null && ui.stage == PlanStage.Proposed
    // Where words said go: into the change asked of a plan, else into the request.
    val hear = rememberUpdatedState { said: String -> if (fixing) change = joined(change, said) else request = joined(request, said) }
    val dictation = rememberDictation { hear.value(it) }
    ToolPanel(stringResource(R.string.phoneAi_title), onClose = onClose, onConfirm = onClose) {
        if (accounts.connected.isEmpty()) {
            PanelLabel(stringResource(R.string.phoneAi_connectNote))
            PanelLabel(stringResource(R.string.phoneLocal_offer))
            for (one in Provider.online) GhostButton(stringResource(R.string.phoneAi_connect, one.title), { connecting = one }, icon = ConcatIcons.Plus, modifier = Modifier.fillMaxWidth())
        } else {
            val waiting = ui.busy || beatsUi.listening
            if (plan != null) {
                val context = LocalContext.current
                val lines = remember(plan) { PlanTeller({ id, args -> context.getString(id, *args) }, ui.of, ai::nameOf).lines(plan) }
                PlanCard(plan.say, lines, ui, remember(ai, desk) { PlanActions(ai::switch, { desk.editor.scrubTo(it) }, { ai.apply(desk) }, ai::drop, { ai.undo(desk) }) })
            }
            if (!waiting) {
                val done = plan != null && !fixing
                if (fixing) {
                    AskField(change, { change = it }, stringResource(R.string.phoneAi_change), 1, dictation, desk.editor::pause)
                    if (change.isNotBlank()) {
                        GhostButton(stringResource(R.string.phoneAi_again), { ai.refine(change, desk).also { change = "" } }, icon = ConcatIcons.Sparkle, modifier = Modifier.fillMaxWidth())
                    }
                } else {
                    AskField(request, { request = it }, stringResource(R.string.phoneAi_example), if (done) 1 else 2, dictation, desk.editor::pause)
                    AccentButton(
                        stringResource(if (AppSettings.aiPlan) R.string.phoneAi_propose else R.string.phoneAi_go),
                        { ai.ask(request, desk) },
                        enabled = request.isNotBlank(),
                        icon = ConcatIcons.Sparkle,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            } else {
                PanelLabel(
                    when {
                        bridgeUi.stage != null -> stringResource(bridgeUi.stage ?: R.string.beats_listening)
                        beatsUi.listening -> stringResource(if (beatsUi.stage.first == "watching") R.string.phoneBeats_watching else R.string.beats_listening)
                        ui.stage == PlanStage.Doing -> stringResource(R.string.phoneAi_doing)
                        ui.looking -> stringResource(R.string.phoneAi_looking, accounts.provider.title)
                        else -> stringResource(R.string.phoneAi_thinking, accounts.provider.title)
                    },
                )
                val along = if (bridgeUi.stage != null) bridgeUi.fraction else if (beatsUi.listening) beatsUi.stage.second else ui.fraction
                if (along != null) LinearProgressIndicator({ along }, Modifier.fillMaxWidth()) else LinearProgressIndicator(Modifier.fillMaxWidth())
                if (ui.busy) GhostButton(stringResource(R.string.phoneAi_stop), ai::stop, icon = ConcatIcons.Stop, modifier = Modifier.fillMaxWidth())
            }
            ui.said?.let { Said(it) }
            (ui.error ?: beatsUi.error)?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
            dictation.error?.let { Text(stringResource(it), style = ConcatType.label, color = ConcatColors.warn) }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                for (one in Provider.entries.filter { it in accounts.connected }) ChoiceChip(one.title, selected = accounts.provider == one, onClick = { accounts.choose(one) }, enabled = !waiting)
                ChoiceChip("+", selected = false, onClick = { connecting = Provider.online.firstOrNull { it !in accounts.connected } ?: Provider.Claude })
            }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                val known = accounts.provider.models.map { it.first }
                for (id in (known + accounts.model).filter { it.isNotEmpty() }.distinct()) {
                    ChoiceChip(accounts.modelName(accounts.provider, id), selected = accounts.model == id, onClick = { accounts.chooseModel(accounts.provider, id) }, enabled = !waiting)
                }
            }
            val local = accounts.provider == Provider.Local
            val sees = accounts.sees(accounts.provider)
            Flag(stringResource(R.string.phoneAi_planFirst), AppSettings.aiPlan, { AppSettings.aiPlan = it }, enabled = !waiting)
            if (!local) Flag(stringResource(R.string.phoneAi_see), sees, { on -> if (on) letting = true else accounts.letSee(accounts.provider, false) }, enabled = !waiting)
            if (ui.sent > 0) PanelLabel(stringResource(R.string.phoneAi_sent, ui.sent.toString()))
            PanelLabel(stringResource(if (local) R.string.phoneLocal_note else if (sees) R.string.phoneAi_noteSees else R.string.phoneAi_note))
        }
    }
    connecting?.let { one -> ConnectDialog(accounts, one, onDismiss = { connecting = null }) }
    if (letting) {
        val of = accounts.provider
        AlertDialog(
            onDismissRequest = { letting = false },
            title = { Text(stringResource(R.string.phoneAi_see)) },
            text = { Text(stringResource(R.string.phoneAi_seeAsk, if (of == Provider.Other) accounts.address else of.title, EditTools.FRAMES_IN_ALL.toString())) },
            confirmButton = { TextButton({ accounts.letSee(of, true).also { letting = false } }) { Text(stringResource(R.string.phoneAi_seeYes)) } },
            dismissButton = { TextButton({ letting = false }) { Text(stringResource(R.string.common_cancel)) } },
        )
    }
}

private fun joined(text: String, said: String) = if (text.isBlank()) said else "${text.trimEnd()} $said"

@Composable
private fun rememberDictation(heard: (String) -> Unit): Dictation {
    val context = LocalContext.current
    val made = remember { Dictation(context.applicationContext, heard) }
    DisposableEffect(Unit) { onDispose { made.close() } }
    return made
}

/** Words typed, or said into the microphone. */
@Composable
private fun AskField(value: String, onChange: (String) -> Unit, hint: String, lines: Int, dictation: Dictation, quiet: () -> Unit) {
    val context = LocalContext.current
    val language = LocalConfiguration.current.locales[0].toLanguageTag()
    fun listen() {
        // What plays would be heard too.
        quiet()
        dictation.start(language)
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted -> if (granted) listen() else dictation.refuse() }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Spacing.xs), verticalAlignment = Alignment.CenterVertically) {
        OutlinedTextField(
            value = if (dictation.listening && dictation.partial.isNotEmpty()) joined(value, dictation.partial) else value,
            onValueChange = onChange,
            enabled = !dictation.listening,
            placeholder = { Text(if (dictation.listening) stringResource(R.string.phoneAi_speak) else hint, style = ConcatType.body, color = ConcatColors.fgDim) },
            textStyle = ConcatType.body.copy(color = ConcatColors.fg),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
            minLines = lines,
            maxLines = 5,
            modifier = Modifier.weight(1f),
        )
        if (dictation.offered) {
            IconAction(
                if (dictation.listening) ConcatIcons.Stop else ConcatIcons.Mic,
                stringResource(if (dictation.listening) R.string.phoneAi_stop else R.string.phoneAi_say),
                {
                    when {
                        dictation.listening -> dictation.finish()
                        ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED -> listen()
                        else -> ask.launch(Manifest.permission.RECORD_AUDIO)
                    }
                },
                tint = if (dictation.listening) ConcatColors.warn else ConcatColors.accent,
            )
        }
    }
    if (dictation.listening && !dictation.here) PanelLabel(stringResource(R.string.phoneAi_voiceAway))
}

@Composable
private fun Flag(text: String, on: Boolean, onChange: (Boolean) -> Unit, enabled: Boolean) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        Text(text, style = ConcatType.body, color = ConcatColors.fg, modifier = Modifier.weight(1f))
        Switch(on, { if (enabled) onChange(it) })
    }
}

@Composable
private fun Said(text: String) {
    Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.md)).background(ConcatColors.launchField).padding(Spacing.md)) {
        Text(text, style = ConcatType.body, color = ConcatColors.fg)
    }
}
