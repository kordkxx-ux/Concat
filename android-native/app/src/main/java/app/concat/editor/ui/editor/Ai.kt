// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import android.util.Log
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.ai.Accounts
import app.concat.editor.ai.ConnectDialog
import app.concat.editor.ai.EditTools
import app.concat.editor.ai.Provider
import app.concat.editor.api.ClipKind
import app.concat.editor.api.PackageInfo
import app.concat.editor.api.SpeedPoint
import app.concat.editor.api.Suggestion
import app.concat.editor.api.objects
import app.concat.editor.concat
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.OutlinedTextField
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
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

data class AiUi(
    val busy: Boolean = false,
    /** What it said it did. */
    val said: String? = null,
    val error: String? = null,
    /** It is looking at the timeline before it answers. */
    val looking: Boolean = false,
)

/**
 * An edit asked for in words: the request and what is on the timeline go to
 * the service the person connected, which answers with a list of the app's
 * own actions, and only those are done. It may first look at the timeline,
 * one thing at a time and in numbers only: it never sees the footage and
 * never runs code.
 */
class AiViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val _ui = MutableStateFlow(AiUi())
    val ui: StateFlow<AiUi> = _ui
    val accounts = Accounts.of(application)
    private var packages: List<PackageInfo> = emptyList()

    init {
        viewModelScope.launch(Dispatchers.IO) { accounts.refresh() }
    }

    private fun t(@StringRes id: Int, vararg args: Any): String = getApplication<Application>().getString(id, *args)

    private var asking: Job? = null

    /** Stops the question; what was already done stays, and can be undone. */
    fun stop() {
        asking?.cancel()
        _ui.update { it.copy(busy = false, looking = false) }
    }

    fun ask(request: String, beats: BeatsViewModel, bridge: BridgeViewModel, editor: EditorViewModel) {
        if (_ui.value.busy || request.isBlank()) return
        _ui.update { it.copy(busy = true, error = null, said = null) }
        asking = viewModelScope.launch {
            try {
                if (packages.isEmpty()) packages = getApplication<Application>().concat.api.catalogue()
                // The model on the phone is told less, and given simpler tools.
                val small = accounts.provider == Provider.Local
                val asked = if (small) "The request" else "The request, to be carried out with the edit tool"
                val question = "The project now: ${state(beats, editor)}\n\n$asked: ${request.trim().take(2000)}"
                val told = if (small) EditTools.shortWords(Library.of(getApplication()).presets.filter { it.category != "Cutout" }.map { it.id }) else systemWords()
                val api = getApplication<Application>().concat.api
                // What the check said last: its edits are asked for by number.
                var checked: List<Suggestion> = emptyList()
                // Edits it made on the way, before its last word.
                var ran = 0
                val answer = withContext(Dispatchers.IO) { accounts.ask(
                    told,
                    question,
                    if (small) EditTools.SMALL_LOOKS else EditTools.LOOKS + EditTools.HANDS,
                    if (small) EditTools.small(STYLES.map { it.name }, packages.filter { it.kind == "transition" && it.id.startsWith("overflow.") }.map { it.id }) else listOf(EditTools.EDIT),
                    read = { name, input ->
                        if (name == EditTools.CHECK) {
                            checked = api.projectCheck(path)
                            JSONArray().apply {
                                checked.forEachIndexed { index, one ->
                                    put(
                                        JSONObject().put("number", index + 1).put("time", one.time).put("end", one.end).put("clips", JSONArray(one.clipIds)).put("problem", one.problem)
                                            .put("explanation", one.explanation).put("suggestion", one.suggestion).put("confidence", one.confidence).put("canFix", one.fix != null),
                                    )
                                }
                            }.toString()
                        } else if (name == EditTools.LISTEN) {
                            val heard = bridge.listen(editor.ui.value.view, watch = true)
                            if (heard == null) "There is no song on the timeline." else JSONObject().put("tempo", heard.opt("tempo")).put("beats", heard.optJSONArray("beats")?.length() ?: 0).put("next", "get_audio_beat_map has every beat and the drop in the timeline's seconds").toString()
                        } else if (name == EditTools.HEADS) {
                            val clip = editor.ui.value.view?.clip(input.optString("clip")) ?: throw IOException("no such clip")
                            JSONObject().put("heads", JSONArray(bridge.heads(clip))).toString()
                        } else if (name == EditTools.RUN) {
                            ran += 1
                            editor.bridge(input.optJSONArray("actions") ?: throw IOException("actions is missing")).toString()
                        } else {
                            api.projectLook(path, name, input.optString("id").ifBlank { null })
                        }
                    },
                    looked = { _ui.update { it.copy(looking = true) } },
                ) }
                val call = answer.call
                if (call == null) {
                    _ui.update { it.copy(said = answer.words.ifEmpty { t(R.string.phoneAi_nothing) }) }
                    return@launch
                }
                val done = perform(call.optJSONArray("actions")?.objects().orEmpty(), beats, bridge, editor, checked) + ran
                val said = call.optString("say").ifBlank { answer.words }
                _ui.update { it.copy(said = if (done == 0 && said.isBlank()) t(R.string.phoneAi_nothing) else said.ifBlank { t(R.string.phoneAi_done) }) }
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
            .put("playhead", editor.ui.value.position)
            .put("selected", selected?.let { JSONObject().put("kind", it.kind.name).put("seconds", it.duration).put("speed", it.speed) } ?: JSONObject.NULL)
            .put("effectsOnSelected", JSONArray(selected?.videoEffects?.map { it.id }.orEmpty()))
            .put("lastBeatEdit", now.style.toJson().put("length", now.length ?: JSONObject.NULL))
    }

    private fun systemWords(): String {
        fun named(kind: String) = packages.filter { it.kind == kind }.joinToString("; ") { "${it.id} (${it.name})" }
        return buildString {
            append("You are the hands of OverFlow, a phone video editor for fast velocity, glitch and brainrot edits. ")
            append("Turn the person's request into the app's own actions with the edit tool: call it once, with every action in order. ")
            append("Do only what was asked. Pass a field only when it matters; a beat_edit keeps the current settings for what you leave out. ")
            append("A whole montage to the music is one beat_edit, which needs a song on the timeline. ")
            append("You can look at the timeline first with the get_ tools and check_project; do it when the request needs it, and not for a plain beat_edit, effect or look on everything. ")
            append("Asked what could be better, call check_project and tell the person in `say`, with times, and change nothing unless they asked for it to be fixed. ")
            append("run_actions edits at once and tells you how it went: use it for exact work on particular clips - keys, places, an effect's knobs, shakes by name - and for head_bump, mixtape and football; then call edit with what is left, or with no actions, and say what you did. ")
            append("Mixtape, the team's first style, is one action: a question under pictures whose heads nod, the drop, then a new shot on every beat, each cut its own way, white every few beats; with second_wave a new foe appears after the drop and it drops again, with mirror the pictures turn round on every beat. Before it, or a head_bump, call listen_to_song; before a head_bump on a video, find_heads. ")
            append("Football, the second style, is one action too: the goal, or a photo a beat, before the drop, then a shot on every beat that zooms and plays there and back, and a second of black with the tag. Asked for a football or bouncy zoom reverse edit, use it; call listen_to_song first. ")
            append("duplicate_over lays a copy of a clip on a layer over it, with cutout the character alone, so each can have effects of its own. cutout_in brings a clip's character in, cut out, over the clip before, and their background appears on the cut. face_zoom flies from one face into the next; call find_heads on both clips first. ")
            append("Characters come in without an outline: ask for one only when the person did. motion_blur is real motion blur, after the shakes, on every clip or some; asked for motion blur or RSMB, use it. ")
            append("reframe keeps the people of videos in the frame when the project is another shape than the footage, and can give the project that shape too; call find_heads on each video first. ")
            append("The mixtape shake is the effect overflow.mixtape-shake: hard steps as the shot lands, then still. ")
            append("A head_bump to the bass: preset bass_impact, or aggressive_mixtape with bass 80. ")
            append("Do not put the hardest effect on every beat: keep it for the drop and the strong ones. ")
            append("If the app cannot do something, say so in `say` and do the rest. `say` is one or two short sentences in the person's language about what you did.\n\n")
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

    // -- what it asked for --

    /** Does the actions this build knows, in order; how many. */
    private suspend fun perform(actions: List<JSONObject>, beats: BeatsViewModel, bridge: BridgeViewModel, editor: EditorViewModel, checked: List<Suggestion>): Int {
        var done = 0
        for (action in actions.take(24)) {
            // One clip by its id, as the looks give it; else the chosen one or all.
            val named = action.optString("clip").takeIf { id -> editor.ui.value.view?.clip(id) != null }
            if (action.optString("clip").isNotEmpty() && named == null) continue
            named?.let(editor::select)
            val all = named == null && action.optString("scope", "all") != "selected"
            fun number(name: String) = action.optDouble(name).takeIf { !it.isNaN() && !it.isInfinite() }
            when (action.optString("do")) {
                "beat_edit" -> {
                    val song = beats.songOf(editor.ui.value.view) ?: throw IOException(t(R.string.phoneBeats_needSong))
                    STYLES.plus(beats.ui.value.own).firstOrNull { it.name.equals(action.optString("style"), ignoreCase = true) }?.let(beats::chooseStyle)
                    beats.changeStyle { held -> changed(held, action) }
                    number("strength")?.let { beats.setStrength(it.toFloat().coerceIn(0f, 150f)) }
                    if (action.has("length")) beats.setLength(number("length")?.takeIf { it >= 1 }?.coerceAtMost(600.0))
                    if (action.has("start_near_drop")) beats.setLeadToDrop(action.optBoolean("start_near_drop"))
                    beats.make(song, editor, shuffle = action.optBoolean("shuffle"))
                }
                "add_effect" -> {
                    val found = packages.firstOrNull { it.id == action.optString("id") && it.kind == "effect" } ?: continue
                    val amount = number("amount")?.takeIf { found.params.any { knob -> knob.key == "amount" } }
                    editor.addEffect(found.id, found.name, amount?.let { mapOf("amount" to it.coerceIn(0.0, 200.0)) }.orEmpty(), all)
                }
                "add_transition" -> {
                    val found = packages.firstOrNull { it.id == action.optString("id") && it.kind == "transition" } ?: continue
                    editor.addTransitions(found.id, found.name, (number("seconds") ?: 0.36).coerceIn(0.1, 2.0), all)
                }
                "add_preset" -> {
                    val found = Library.of(getApplication()).presets.firstOrNull { it.id == action.optString("id") } ?: continue
                    if (action.optBoolean("layer")) editor.addLayer(found.name, found.links()) else editor.addChain(found.name, found.links(), all)
                }
                "colour" -> {
                    val params = JSONObject()
                    for (name in listOf("exposure", "contrast", "saturation", "highlights", "shadows", "sharpen", "fade", "vignette")) {
                        number(name)?.let { params.put(name, if (name == "exposure") it.coerceIn(-3.0, 3.0) else it.coerceIn(-100.0, 100.0)) }
                    }
                    number("warmth")?.let { params.put("temperature", 6500 - it.coerceIn(-100.0, 100.0) * WARMTH) }
                    editor.addEffect("concat.adjust", t(R.string.phoneLibrary_colour), params.keys().asSequence().associateWith { params.getDouble(it) }, all)
                }
                "cutout" -> {
                    val library = Library.of(getApplication())
                    editor.separate(if (action.optString("subject") == "object") "object" else "person", cutoutLook(action.optString("cutout_look"), library), cutoutBehind(action.optString("behind")), all)
                }
                "clear_effects" -> editor.clearEffects(all)
                "mixtape" -> bridge.makeMixtape(editor, JSONObject(action.toString()))
                "football" -> bridge.makeFootball(editor, JSONObject(action.toString()))
                "head_bump" -> {
                    val view = editor.ui.value.view
                    val clips = if (all) view?.clips.orEmpty().filter { it.isPicture() && !it.cutout } else listOfNotNull(view?.clip(editor.ui.value.selected)?.takeIf { it.isPicture() })
                    if (clips.isEmpty()) continue
                    bridge.headBump(editor, clips, JSONObject().put("preset", action.optString("preset").takeIf { it in EditTools.HEAD_BUMPS } ?: "side_to_side"))
                }
                "apply_fix" -> {
                    val one = checked.getOrNull(action.optInt("number") - 1) ?: continue
                    val command = one.fix ?: continue
                    editor.edit(t(R.string.phoneCheck_title)) { getApplication<Application>().concat.api.apply(path, command) }
                }
                "speed" -> editor.setSpeeds((number("value") ?: continue).coerceIn(0.1, 10.0), all)
                "time_remap" -> {
                    val drawn = SpeedPoint.list(action.optJSONArray("points")).filter { !it.at.isNaN() && !it.speed.isNaN() }
                    val graph = if (drawn.size >= 2) drawn.map { it.copy(slope = 0.0) } else Ramps.all.getOrNull(action.optInt("graph", 3) - 1) ?: continue
                    editor.shapeSpeeds(graph, all)
                }
                "reverse_remap" -> if (editor.chooseVideo()) editor.reverse(thereAndBack = true) else continue
                "reverse" -> if (editor.chooseVideo()) editor.reverse() else continue
                "smooth_slow_motion" -> if (editor.chooseVideo()) editor.toggleSmooth() else continue
                else -> continue
            }
            done += 1
        }
        return done
    }

    private fun changed(style: EditStyle, action: JSONObject): EditStyle {
        fun number(name: String) = action.optDouble(name).takeIf { !it.isNaN() }?.coerceIn(0.0, 100.0)
        fun picks(name: String, known: List<String>, held: List<StylePick>): List<StylePick> {
            val asked = action.optJSONArray(name) ?: return held
            return (0 until asked.length()).map { asked.optString(it).removePrefix("overflow.") }.filter { it in known }.distinct().map { short ->
                held.firstOrNull { it.id == "overflow.$short" }
                    ?: StylePick("overflow.$short", if (short in STYLE_TRANSITIONS) emptyMap() else mapOf("amount" to 65.0))
            }
        }
        return style.copy(
            pace = action.optString("pace").takeIf { it in setOf("auto", "bar", "second", "beat", "half") } ?: style.pace,
            velocity = number("velocity") ?: style.velocity,
            density = number("density") ?: style.density,
            hits = picks("hits", STYLE_HITS, style.hits),
            strong = picks("strong_hits", STYLE_HITS, style.strong),
            transitions = picks("transitions", STYLE_TRANSITIONS, style.transitions),
            look = picks("look", STYLE_LOOKS, style.look),
            buildUp = if (action.has("calm_before_drop")) action.optBoolean("calm_before_drop") else style.buildUp,
        )
    }

    private companion object {
        const val WARMTH = 35.0
    }
}

/** Asking for an edit in words, and who answers. The keys are Settings' to hold. */
@Composable
fun AiPanel(ai: AiViewModel, beats: BeatsViewModel, bridge: BridgeViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by ai.ui.collectAsStateWithLifecycle()
    val beatsUi by beats.ui.collectAsStateWithLifecycle()
    val accounts = ai.accounts
    var request by rememberSaveable { mutableStateOf("") }
    var connecting by remember { mutableStateOf<Provider?>(null) }
    ToolPanel(stringResource(R.string.phoneAi_title), onClose = onClose, onConfirm = onClose) {
        if (accounts.connected.isEmpty()) {
            PanelLabel(stringResource(R.string.phoneAi_connectNote))
            PanelLabel(stringResource(R.string.phoneLocal_offer))
            for (one in Provider.online) GhostButton(stringResource(R.string.phoneAi_connect, one.title), { connecting = one }, icon = ConcatIcons.Plus, modifier = Modifier.fillMaxWidth())
        } else {
            OutlinedTextField(
                value = request,
                onValueChange = { request = it },
                placeholder = { Text(stringResource(R.string.phoneAi_example), style = ConcatType.body, color = ConcatColors.fgDim) },
                textStyle = ConcatType.body.copy(color = ConcatColors.fg),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                minLines = 2,
                maxLines = 5,
                modifier = Modifier.fillMaxWidth(),
            )
            if (ui.busy || beatsUi.listening) {
                PanelLabel(
                    when {
                        ui.looking -> stringResource(R.string.phoneAi_looking, accounts.provider.title)
                        ui.busy -> stringResource(R.string.phoneAi_thinking, accounts.provider.title)
                        beatsUi.stage.first == "watching" -> stringResource(R.string.phoneBeats_watching)
                        else -> stringResource(R.string.beats_listening)
                    },
                )
                LinearProgressIndicator(Modifier.fillMaxWidth())
                if (ui.busy) GhostButton(stringResource(R.string.phoneAi_stop), ai::stop, icon = ConcatIcons.Stop, modifier = Modifier.fillMaxWidth())
            } else {
                AccentButton(
                    stringResource(R.string.phoneAi_go),
                    { ai.ask(request, beats, bridge, editor) },
                    enabled = request.isNotBlank(),
                    icon = ConcatIcons.Sparkle,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            ui.said?.let { Said(it) }
            (ui.error ?: beatsUi.error)?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                for (one in Provider.entries.filter { it in accounts.connected }) ChoiceChip(one.title, selected = accounts.provider == one, onClick = { accounts.choose(one) })
                ChoiceChip("+", selected = false, onClick = { connecting = Provider.online.firstOrNull { it !in accounts.connected } ?: Provider.Claude })
            }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                val known = accounts.provider.models.map { it.first }
                for (id in (known + accounts.model).filter { it.isNotEmpty() }.distinct()) {
                    ChoiceChip(accounts.modelName(accounts.provider, id), selected = accounts.model == id, onClick = { accounts.chooseModel(accounts.provider, id) })
                }
            }
            PanelLabel(stringResource(if (accounts.provider == Provider.Local) R.string.phoneLocal_note else R.string.phoneAi_note))
        }
    }
    connecting?.let { one -> ConnectDialog(accounts, one, onDismiss = { connecting = null }) }
}

@Composable
private fun Said(text: String) {
    Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.md)).background(ConcatColors.launchField).padding(Spacing.md)) {
        Text(text, style = ConcatType.body, color = ConcatColors.fg)
    }
}
