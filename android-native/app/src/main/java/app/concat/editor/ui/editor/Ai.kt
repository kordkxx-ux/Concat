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
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedTextField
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
import app.concat.editor.ai.AiTool
import app.concat.editor.ai.ConnectDialog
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
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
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

    fun ask(request: String, beats: BeatsViewModel, editor: EditorViewModel) {
        if (_ui.value.busy || request.isBlank()) return
        _ui.update { it.copy(busy = true, error = null, said = null) }
        viewModelScope.launch {
            try {
                if (packages.isEmpty()) packages = getApplication<Application>().concat.api.catalogue()
                val question = "The project now: ${state(beats, editor)}\n\nThe request, to be carried out with the edit tool: ${request.trim().take(2000)}"
                val told = systemWords()
                val api = getApplication<Application>().concat.api
                // What the check said last: its edits are asked for by number.
                var checked: List<Suggestion> = emptyList()
                val answer = withContext(Dispatchers.IO) { accounts.ask(
                    told,
                    question,
                    LOOKS,
                    AiTool("edit", "Carries out actions in the editor, in order.", INPUT),
                    read = { name, input ->
                        if (name == CHECK) {
                            checked = api.projectCheck(path)
                            JSONArray().apply {
                                checked.forEachIndexed { index, one ->
                                    put(
                                        JSONObject().put("number", index + 1).put("time", one.time).put("end", one.end).put("clips", JSONArray(one.clipIds)).put("problem", one.problem)
                                            .put("explanation", one.explanation).put("suggestion", one.suggestion).put("confidence", one.confidence).put("canFix", one.fix != null),
                                    )
                                }
                            }.toString()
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
                val done = perform(call.optJSONArray("actions")?.objects().orEmpty(), beats, editor, checked)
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
    private fun perform(actions: List<JSONObject>, beats: BeatsViewModel, editor: EditorViewModel, checked: List<Suggestion>): Int {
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
        fun kind(type: String, about: String) = JSONObject().put("type", type).put("description", about)
        fun names(about: String) = JSONObject().put("type", "array").put("items", JSONObject().put("type", "string")).put("description", about)
        fun one(of: List<String>, about: String) = kind("string", about).put("enum", JSONArray(of))

        const val WARMTH = 35.0
        const val CHECK = "check_project"

        /** What it may look at first. Each only reads. */
        val LOOKS: List<AiTool> = run {
            fun by(id: String) = JSONObject().put("type", "object").put("required", JSONArray(listOf("id"))).put("properties", JSONObject().put("id", kind("string", id)))
            val clip = by("The clip's id, from the timeline.")
            listOf(
                AiTool("get_project_timeline", "The timeline: frame, lanes and every clip in time order with its id, place, speed, effects and which properties are keyed, all in seconds. Start here when the request is about particular clips.", null),
                AiTool("get_track_details", "One lane and its clips.", by("The track's id, from the timeline.")),
                AiTool("get_clip_properties", "One clip whole: place, footage, the stretch of its file it shows, speed along it, crop, masks.", clip),
                AiTool("get_clip_keyframes", "One clip's keyframes by property, in the timeline's seconds.", clip),
                AiTool("get_audio_beat_map", "A song clip's tempo, drop and beats with their force, in the timeline's seconds, once it has been listened to.", clip),
                AiTool("get_scene_analysis", "Where the footage of a clip changes shot by itself, once it has been watched.", clip),
                AiTool("get_motion_analysis", "How much moves in a clip along its length and where most, once it has been watched.", clip),
                AiTool("get_effect_stack", "One clip's effects in order with every knob's value.", clip),
                AiTool(CHECK, "What is wrong with the edit by the app's own check: cuts off the beat, black gaps, flashes of another shot, choppy slow motion and the like, numbered, with those the app can put right.", null),
            )
        }

        val INPUT: JSONObject =
                JSONObject().put("type", "object").put("required", JSONArray(listOf("say", "actions"))).put(
                    "properties",
                    JSONObject()
                        .put("say", kind("string", "One or two short sentences for the person, in their language."))
                        .put(
                            "actions",
                            JSONObject().put("type", "array").put(
                                "items",
                                JSONObject().put("type", "object").put("required", JSONArray(listOf("do"))).put(
                                    "properties",
                                    JSONObject()
                                        .put("do", one(listOf("beat_edit", "add_effect", "add_preset", "add_transition", "colour", "cutout", "clear_effects", "apply_fix", "speed", "time_remap", "reverse_remap", "reverse", "smooth_slow_motion"), "The action."))
                                        .put("scope", one(listOf("selected", "all"), "Which clips, for add_effect, add_preset, add_transition, colour, cutout, clear_effects, speed and time_remap. all when left out."))
                                        .put("clip", kind("string", "One clip instead of a scope: its id from the timeline."))
                                        .put("number", kind("integer", "apply_fix: the number of what check_project found, one with canFix."))
                                        .put("style", kind("string", "beat_edit: a style's name to start from."))
                                        .put("pace", one(listOf("auto", "bar", "second", "beat", "half"), "beat_edit: how often the picture changes; half is twice a beat."))
                                        .put("velocity", kind("number", "beat_edit: how strong the speed ramps are, 0 to 100."))
                                        .put("strength", kind("number", "beat_edit: how strong the hits are, 0 to 150; 100 is the style's own."))
                                        .put("density", kind("number", "beat_edit: how many of the ordinary beats get a hit, 0 to 100."))
                                        .put("length", kind("number", "beat_edit: seconds the whole edit is to be; 0 for the whole song."))
                                        .put("hits", names("beat_edit: hits for the ordinary beats."))
                                        .put("strong_hits", names("beat_edit: hits for the strong beats."))
                                        .put("transitions", names("beat_edit: transitions for some strong beats."))
                                        .put("look", names("beat_edit: effects on the whole edit."))
                                        .put("calm_before_drop", kind("boolean", "beat_edit: fewer cuts and light hits before the drop."))
                                        .put("start_near_drop", kind("boolean", "beat_edit, with a length: start the song so the drop is in the edit."))
                                        .put("shuffle", kind("boolean", "beat_edit: pick other moments than last time."))
                                        .put("id", kind("string", "add_effect, add_preset and add_transition: the exact id."))
                                        .put("layer", kind("boolean", "add_preset: on a layer over everything instead of on the clips."))
                                        .put("exposure", kind("number", "colour: -3 to 3."))
                                        .put("contrast", kind("number", "colour: -100 to 100, as are saturation, highlights, shadows and warmth."))
                                        .put("saturation", kind("number", "colour."))
                                        .put("highlights", kind("number", "colour."))
                                        .put("shadows", kind("number", "colour."))
                                        .put("warmth", kind("number", "colour: plus is warmer."))
                                        .put("sharpen", kind("number", "colour: 0 to 100, as are fade and vignette."))
                                        .put("fade", kind("number", "colour."))
                                        .put("vignette", kind("number", "colour."))
                                        .put("subject", one(listOf("person", "object"), "cutout: what is cut out."))
                                        .put("cutout_look", kind("string", "cutout: what the character wears."))
                                        .put("behind", one(CUTOUT_BEHIND, "cutout: what is done to the background."))
                                        .put("amount", kind("number", "add_effect: how much, usually 0 to 100."))
                                        .put("seconds", kind("number", "add_transition: how long."))
                                        .put("value", kind("number", "speed: 1 is normal, 0.5 half."))
                                        .put("graph", kind("integer", "time_remap: one of the speed graphs, 1 to 5."))
                                        .put(
                                            "points",
                                            JSONObject().put("type", "array").put("description", "time_remap: a graph of its own instead, 2 to 9 points in order.").put(
                                                "items",
                                                JSONObject().put("type", "object").put("required", JSONArray(listOf("at", "speed"))).put(
                                                    "properties",
                                                    JSONObject().put("at", kind("number", "Share of the clip, 0 to 1.")).put("speed", kind("number", "Speed there, 0.1 to 10.")),
                                                ),
                                            ),
                                        ),
                                ),
                            ),
                        ),
                )
    }
}

/** Asking for an edit in words, and who answers. The keys are Settings' to hold. */
@Composable
fun AiPanel(ai: AiViewModel, beats: BeatsViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by ai.ui.collectAsStateWithLifecycle()
    val beatsUi by beats.ui.collectAsStateWithLifecycle()
    val accounts = ai.accounts
    var request by rememberSaveable { mutableStateOf("") }
    var connecting by remember { mutableStateOf<Provider?>(null) }
    ToolPanel(stringResource(R.string.phoneAi_title), onClose = onClose, onConfirm = onClose) {
        if (accounts.connected.isEmpty()) {
            PanelLabel(stringResource(R.string.phoneAi_connectNote))
            for (one in Provider.entries) GhostButton(stringResource(R.string.phoneAi_connect, one.title), { connecting = one }, icon = ConcatIcons.Plus, modifier = Modifier.fillMaxWidth())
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
                LinearProgressIndicator(Modifier.fillMaxWidth(), color = ConcatColors.accent, trackColor = ConcatColors.fieldActive)
            } else {
                AccentButton(
                    stringResource(R.string.phoneAi_go),
                    { ai.ask(request, beats, editor) },
                    enabled = request.isNotBlank(),
                    icon = ConcatIcons.Sparkle,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            ui.said?.let { Said(it) }
            (ui.error ?: beatsUi.error)?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                for (one in Provider.entries.filter { it in accounts.connected }) ChoiceChip(one.title, selected = accounts.provider == one, onClick = { accounts.choose(one) })
                ChoiceChip("+", selected = false, onClick = { connecting = Provider.entries.firstOrNull { it !in accounts.connected } ?: accounts.provider })
            }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                val known = accounts.provider.models.map { it.first }
                for (id in (known + accounts.model).filter { it.isNotEmpty() }.distinct()) {
                    ChoiceChip(accounts.modelName(accounts.provider, id), selected = accounts.model == id, onClick = { accounts.chooseModel(accounts.provider, id) })
                }
            }
            PanelLabel(stringResource(R.string.phoneAi_note))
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
