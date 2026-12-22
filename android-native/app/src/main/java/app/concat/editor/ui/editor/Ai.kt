// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.BuildConfig
import app.concat.editor.R
import app.concat.editor.api.ClipKind
import app.concat.editor.api.PackageInfo
import app.concat.editor.api.SpeedPoint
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
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * The person's own Claude key: kept on this phone only, under a key of the
 * phone's keystore, sent to nobody but Anthropic's API, and never logged.
 */
private object KeySafe {
    private const val PREFS = "ai"
    private const val HELD = "key"
    private const val ALIAS = "overflow-ai"

    private fun secret(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(
                KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build(),
            )
        }.generateKey()
    }

    fun put(context: Context, key: String?) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
        if (key.isNullOrBlank()) return prefs.remove(HELD).apply()
        val cipher = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, secret()) }
        val sealed = cipher.iv + cipher.doFinal(key.trim().toByteArray())
        prefs.putString(HELD, Base64.encodeToString(sealed, Base64.NO_WRAP)).apply()
    }

    fun get(context: Context): String? = try {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(HELD, null)?.let { held ->
            val sealed = Base64.decode(held, Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, secret(), GCMParameterSpec(128, sealed, 0, 12))
            String(cipher.doFinal(sealed, 12, sealed.size - 12))
        }
    } catch (_: Exception) {
        // Another phone's backup, or a keystore that was wiped: asked for again.
        null
    }
}

/** The models a request may go to: the quick, cheap one and the cleverer one. */
private val MODELS = listOf("claude-haiku-5-5" to "Haiku 5.5", "claude-sonnet-5-6" to "Sonnet 5.6")

data class AiUi(
    val hasKey: Boolean = false,
    val model: String = MODELS.first().first,
    val busy: Boolean = false,
    /** What it said it did. */
    val said: String? = null,
    val error: String? = null,
)

/**
 * An edit asked for in words: the request and what is on the timeline go to
 * Claude, which answers with a list of the app's own actions, and only those
 * are done. It never sees the footage and never runs code.
 */
class AiViewModel(application: Application) : AndroidViewModel(application) {
    private val prefs = application.getSharedPreferences("ai", Context.MODE_PRIVATE)
    private val _ui = MutableStateFlow(
        AiUi(model = prefs.getString("model", null)?.takeIf { held -> MODELS.any { it.first == held } } ?: MODELS.first().first),
    )
    val ui: StateFlow<AiUi> = _ui
    private var packages: List<PackageInfo> = emptyList()

    init {
        viewModelScope.launch {
            val has = BuildConfig.SMOKE || withContext(Dispatchers.IO) { KeySafe.get(application) != null }
            _ui.update { it.copy(hasKey = has) }
        }
    }

    private fun t(@StringRes id: Int, vararg args: Any): String = getApplication<Application>().getString(id, *args)

    fun setKey(key: String?) {
        viewModelScope.launch {
            val kept = withContext(Dispatchers.IO) {
                runCatching { KeySafe.put(getApplication(), key) }
                KeySafe.get(getApplication()) != null
            }
            _ui.update { it.copy(hasKey = kept, error = null, said = null) }
        }
    }

    fun setModel(model: String) {
        prefs.edit().putString("model", model).apply()
        _ui.update { it.copy(model = model) }
    }

    fun ask(request: String, beats: BeatsViewModel, editor: EditorViewModel) {
        if (_ui.value.busy || request.isBlank()) return
        _ui.update { it.copy(busy = true, error = null, said = null) }
        viewModelScope.launch {
            try {
                if (packages.isEmpty()) packages = getApplication<Application>().concat.api.catalogue()
                val key = withContext(Dispatchers.IO) { KeySafe.get(getApplication()) } ?: throw IOException(t(R.string.phoneAi_noKey))
                val answer = withContext(Dispatchers.IO) { send(key, body(request, beats, editor)) }
                val content = answer.optJSONArray("content")?.objects().orEmpty()
                val call = content.firstOrNull { it.optString("type") == "tool_use" }?.optJSONObject("input")
                val words = content.filter { it.optString("type") == "text" }.joinToString("\n") { it.optString("text") }.trim()
                if (call == null) {
                    _ui.update { it.copy(said = words.ifEmpty { t(R.string.phoneAi_nothing) }) }
                    return@launch
                }
                val done = perform(call.optJSONArray("actions")?.objects().orEmpty(), beats, editor)
                val said = call.optString("say").ifBlank { words }
                _ui.update { it.copy(said = if (done == 0 && said.isBlank()) t(R.string.phoneAi_nothing) else said.ifBlank { t(R.string.phoneAi_done) }) }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                // The message only: a request holds the key.
                Log.w("overflow-ai", "the request failed: ${error.javaClass.simpleName}")
                _ui.update { it.copy(error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            } finally {
                _ui.update { it.copy(busy = false) }
            }
        }
    }

    /** One request to the Messages API; its answer, or an exception with words for the screen. */
    private fun send(key: String, body: JSONObject): JSONObject {
        val connection = URL("https://api.anthropic.com/v1/messages").openConnection() as HttpURLConnection
        try {
            connection.requestMethod = "POST"
            connection.connectTimeout = 20_000
            connection.readTimeout = 120_000
            connection.doOutput = true
            connection.setRequestProperty("content-type", "application/json")
            connection.setRequestProperty("x-api-key", key)
            connection.setRequestProperty("anthropic-version", "2023-06-01")
            connection.outputStream.use { it.write(body.toString().toByteArray()) }
            val code = connection.responseCode
            val text = (if (code in 200..299) connection.inputStream else connection.errorStream)?.bufferedReader()?.use { it.readText() }.orEmpty()
            if (code in 200..299) return JSONObject(text)
            val why = runCatching { JSONObject(text).optJSONObject("error")?.optString("message") }.getOrNull().orEmpty()
            throw IOException(
                when (code) {
                    401, 403 -> t(R.string.phoneAi_badKey)
                    429 -> t(R.string.phoneAi_tooMany)
                    else -> t(R.string.phoneAi_failed, code) + if (why.isEmpty()) "" else " $why"
                },
            )
        } catch (_: java.net.UnknownHostException) {
            throw IOException(t(R.string.phoneAi_offline))
        } catch (_: java.net.SocketTimeoutException) {
            throw IOException(t(R.string.phoneAi_offline))
        } finally {
            connection.disconnect()
        }
    }

    // -- what it is told --

    private fun body(request: String, beats: BeatsViewModel, editor: EditorViewModel): JSONObject {
        val view = editor.ui.value.view
        val now = beats.ui.value
        val selected = view?.clip(editor.ui.value.selected)
        val state = JSONObject()
            .put("frame", "${view?.width}x${view?.height}")
            .put("seconds", view?.duration ?: 0.0)
            .put("videos", view?.clips.orEmpty().count { it.kind == ClipKind.Video })
            .put("pictures", view?.clips.orEmpty().count { it.kind == ClipKind.Image })
            .put("song", BeatsViewModel.songsOf(view).any { it.kind == ClipKind.Audio })
            .put("playhead", editor.ui.value.position)
            .put("selected", selected?.let { JSONObject().put("kind", it.kind.name).put("seconds", it.duration).put("speed", it.speed) } ?: JSONObject.NULL)
            .put("lastBeatEdit", now.style.toJson().put("length", now.length ?: JSONObject.NULL))
        fun named(kind: String) = packages.filter { it.kind == kind }.joinToString("; ") { "${it.id} (${it.name})" }
        val system = buildString {
            append("You are the hands of OverFlow, a phone video editor for fast velocity, glitch and brainrot edits. ")
            append("Turn the person's request into the app's own actions with the edit tool: call it once, with every action in order. ")
            append("Do only what was asked. Pass a field only when it matters; a beat_edit keeps the current settings for what you leave out. ")
            append("A whole montage to the music is one beat_edit, which needs a song on the timeline. ")
            append("If the app cannot do something, say so in `say` and do the rest. `say` is one or two short sentences in the person's language about what you did.\n\n")
            append("Styles for beat_edit: ").append(STYLES.joinToString { it.name }).append(".\n")
            append("Hits: ").append(STYLE_HITS.joinToString()).append(".\nTransitions for beat_edit: ").append(STYLE_TRANSITIONS.joinToString()).append(".\nLooks: ").append(STYLE_LOOKS.joinToString()).append(".\n")
            append("Speed graphs: 1 fast to slow, 2 slow to fast, 3 fast-slow-fast (velocity), 4 slow-fast-slow, 5 even.\n\n")
            append("Every effect by id, for add_effect: ").append(named("effect")).append(".\n\n")
            append("Every transition by id, for add_transition: ").append(named("transition")).append(".")
        }
        return JSONObject()
            .put("model", _ui.value.model)
            .put("max_tokens", 8000)
            .put("system", system)
            .put("tools", JSONArray().put(TOOL))
            .put(
                "messages",
                JSONArray().put(
                    JSONObject().put("role", "user").put("content", "The project now: $state\n\nThe request, to be carried out with the edit tool: ${request.trim().take(2000)}"),
                ),
            )
    }

    // -- what it asked for --

    /** Does the actions this build knows, in order; how many. */
    private fun perform(actions: List<JSONObject>, beats: BeatsViewModel, editor: EditorViewModel): Int {
        var done = 0
        for (action in actions.take(24)) {
            val all = action.optString("scope", "all") != "selected"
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
                "clear_effects" -> editor.clearEffects(all)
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

        val TOOL: JSONObject = JSONObject()
            .put("name", "edit")
            .put("description", "Carries out actions in the editor, in order.")
            .put(
                "input_schema",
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
                                        .put("do", one(listOf("beat_edit", "add_effect", "add_transition", "clear_effects", "speed", "time_remap", "reverse_remap", "reverse", "smooth_slow_motion"), "The action."))
                                        .put("scope", one(listOf("selected", "all"), "Which clips, for add_effect, add_transition, clear_effects, speed and time_remap. all when left out."))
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
                                        .put("id", kind("string", "add_effect and add_transition: the exact id."))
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
                ),
            )
    }
}

/** Asking for an edit in words, and the key that pays for it. */
@Composable
fun AiPanel(ai: AiViewModel, beats: BeatsViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by ai.ui.collectAsStateWithLifecycle()
    val beatsUi by beats.ui.collectAsStateWithLifecycle()
    var request by rememberSaveable { mutableStateOf("") }
    // Never saved with the screen's state: it is a secret.
    var key by remember { mutableStateOf("") }
    var changing by remember { mutableStateOf(false) }
    ToolPanel(stringResource(R.string.phoneAi_title), onClose = onClose, onConfirm = onClose) {
        if (!ui.hasKey || changing) {
            PanelLabel(stringResource(R.string.phoneAi_keyNote))
            OutlinedTextField(
                value = key,
                onValueChange = { key = it },
                singleLine = true,
                label = { Text(stringResource(R.string.phoneAi_key)) },
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                modifier = Modifier.fillMaxWidth(),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                AccentButton(stringResource(R.string.phoneAi_keepKey), {
                    ai.setKey(key)
                    key = ""
                    changing = false
                }, enabled = key.trim().length > 20, modifier = Modifier.weight(1f))
                if (ui.hasKey) {
                    GhostButton(stringResource(R.string.common_delete), {
                        ai.setKey(null)
                        key = ""
                        changing = false
                    })
                    GhostButton(stringResource(R.string.common_cancel), {
                        key = ""
                        changing = false
                    })
                }
            }
            return@ToolPanel
        }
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
                stringResource(
                    when {
                        ui.busy -> R.string.phoneAi_thinking
                        beatsUi.stage.first == "watching" -> R.string.phoneBeats_watching
                        else -> R.string.beats_listening
                    },
                ),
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
            for ((id, name) in MODELS) ChoiceChip(name, selected = ui.model == id, onClick = { ai.setModel(id) })
            ChoiceChip(stringResource(R.string.phoneAi_key), selected = false, onClick = { changing = true })
        }
        PanelLabel(stringResource(R.string.phoneAi_note))
    }
}

@Composable
private fun Said(text: String) {
    Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.md)).background(ConcatColors.launchField).padding(Spacing.md)) {
        Text(text, style = ConcatType.body, color = ConcatColors.fg)
    }
}
