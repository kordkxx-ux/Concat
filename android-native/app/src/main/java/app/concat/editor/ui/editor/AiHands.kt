// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.annotation.StringRes
import app.concat.editor.ConcatApplication
import app.concat.editor.R
import app.concat.editor.ai.EditTools
import app.concat.editor.ai.Plan
import app.concat.editor.ai.Seen
import app.concat.editor.ai.Spoken
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Commands
import app.concat.editor.api.Follow
import app.concat.editor.api.Hearing
import app.concat.editor.api.PackageInfo
import app.concat.editor.api.PauseLength
import app.concat.editor.api.PieceKind
import app.concat.editor.api.ProjectView
import app.concat.editor.api.Script
import app.concat.editor.api.ScriptCut
import app.concat.editor.api.Shelf
import app.concat.editor.api.Sounding
import app.concat.editor.api.SpeedPoint
import app.concat.editor.api.Steady
import app.concat.editor.api.Suggestion
import app.concat.editor.api.VoiceMix
import app.concat.editor.api.objects
import app.concat.editor.api.transcript
import app.concat.editor.api.transcriptCancel
import app.concat.editor.api.transcriptCut
import app.concat.editor.api.transcriptFind
import app.concat.editor.api.volumeKeys
import app.concat.editor.settings.AppSettings
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** The editor's parts an edit asked for in words is done with. */
class AiDesk(val editor: EditorViewModel, val beats: BeatsViewModel, val bridge: BridgeViewModel, val sound: SoundViewModel)

/**
 * What a service asked for, done: its looks answered, and the app's own
 * actions carried out one at a time. Everything it names is checked against
 * what there is, and every number held to its range.
 */
class AiHands(private val app: ConcatApplication, private val path: String) {
    private val api = app.api
    var packages: List<PackageInfo> = emptyList()
        private set

    /** What the check said last: its edits are asked for by number. */
    private var checked: List<Suggestion> = emptyList()

    /** The text as it was last told, and who listened for it: cuts are asked for by its numbers. */
    private var told: Pair<Script, Hearing>? = null
    private var shelf: Shelf = Shelf.EMPTY

    private fun t(@StringRes id: Int, vararg args: Any): String = app.getString(id, *args)
    private val library get() = Library.of(app)

    suspend fun prepare() {
        if (packages.isEmpty()) packages = api.catalogue()
    }

    // -- looks --

    /** Answers one look; [seer] is whether the person let what is said be sent. */
    suspend fun look(name: String, input: JSONObject, desk: AiDesk, seer: Boolean): String = when (name) {
        EditTools.CHECK -> {
            checked = api.projectCheck(path)
            JSONArray().apply {
                checked.forEachIndexed { index, one ->
                    put(
                        JSONObject().put("number", index + 1).put("time", one.time).put("end", one.end).put("clips", JSONArray(one.clipIds)).put("problem", one.problem)
                            .put("explanation", one.explanation).put("suggestion", one.suggestion).put("confidence", one.confidence).put("canFix", one.fix != null),
                    )
                }
            }.toString()
        }
        EditTools.LISTEN -> {
            val heard = desk.bridge.listen(desk.editor.ui.value.view, watch = true)
            if (heard == null) "There is no song on the timeline." else JSONObject().put("tempo", heard.opt("tempo")).put("beats", heard.optJSONArray("beats")?.length() ?: 0).put("next", "get_audio_beat_map has every beat and the drop in the timeline's seconds").toString()
        }
        EditTools.HEADS -> JSONObject().put("heads", JSONArray(desk.bridge.heads(clip(input, desk)))).toString()
        EditTools.WATCH -> JSONObject().put("shots", desk.bridge.watch(clip(input, desk))).toString()
        EditTools.FOLLOW -> follow(clip(input, desk), input, desk)
        EditTools.SPEECH -> Spoken.told(script(desk), words = seer)
        EditTools.SOUNDS -> {
            shelf = api.sounds()
            if (shelf.sounds.isEmpty()) "There are no sounds yet: the person can add their own under Sounds." else JSONArray().apply {
                for (one in shelf.sounds.take(150)) put(JSONObject().put("id", one.id).put("name", one.name).put("category", one.category).put("seconds", one.duration))
            }.toString()
        }
        else -> api.projectLook(path, name, input.optString("id").ifBlank { null })
    }

    private fun clip(input: JSONObject, desk: AiDesk): Clip = desk.editor.ui.value.view?.clip(input.optString("clip")) ?: throw IOException("no such clip")

    private suspend fun follow(film: Clip, input: JSONObject, desk: AiDesk): String {
        if (film.kind != ClipKind.Video) throw IOException("only a video can be followed in")
        fun number(name: String) = input.optDouble(name).takeIf { it.isFinite() }
        val x = number("x")
        val y = number("y")
        val head = input.optString("what") != "point"
        if (!head && (x == null || y == null)) throw IOException("a point needs x and y")
        var aim = Follow.Aim(head = head)
        if (x != null && y != null) aim = aim.at(x, y)
        number("size")?.let { aim = aim.copy(size = it.coerceIn(Follow.SIZES)) }
        val now = desk.editor.position
        val at = (number("time") ?: if (now > film.start && now < film.end) now else (film.start + film.end) / 2).coerceIn(film.start, maxOf(film.start, film.end - 0.05))
        val done = desk.bridge.ended("track", R.string.phoneTrack_title, { api.trackCancel(it) }) { api.clipsTrack(Follow.request(path, film.id, aim, at, emptyList())) }
        val found = Follow.found(done, aim, at, emptyList(), "")
        val step = maxOf(1, found.path.size / 10)
        return JSONObject().put("track", found.id).put("seen", found.seen)
            .put("lost", JSONArray(found.lost.map { JSONArray(listOf(round(it.from), round(it.to))) }))
            .put("path", JSONArray(found.path.filterIndexed { index, _ -> index % step == 0 }.map { JSONObject().put("time", round(it.time)).put("x", round(it.x)).put("y", round(it.y)).put("height", round(it.height)) }))
            .toString()
    }

    private fun round(value: Double) = if (value.isFinite()) (value * 1000).roundToInt() / 1000.0 else 0.0

    /** The text of the edit, listened to first when nobody has. */
    private suspend fun script(desk: AiDesk): Script {
        val ready = api.models().transcribers.filter { it.downloaded }
        val hearing = Hearing((ready.firstOrNull { it.id == AppSettings.scriptModel } ?: ready.firstOrNull())?.id, AppSettings.scriptLanguage.ifEmpty { null })
        var script = api.transcript(path, hearing, PauseLength())
        if (!script.soundKnown || (hearing.model != null && script.unheard > 0)) {
            desk.bridge.ended("transcript", R.string.phoneAi_listening, { api.transcriptCancel(it) }) { api.transcriptFind(path, hearing) }
            script = api.transcript(path, hearing, PauseLength())
        }
        told = script to hearing
        return script
    }

    /** The edit as it is at [times], small. */
    suspend fun frames(times: List<Double>, view: ProjectView): Seen = withContext(Dispatchers.IO) {
        val share = SIDE.toDouble() / maxOf(view.width, view.height, 1)
        fun side(of: Int) = ((of * share / 2).roundToInt() * 2).coerceAtLeast(2)
        val (width, height) = side(view.width) to side(view.height)
        val at = times.filter { it.isFinite() }.map { it.coerceIn(0.0, maxOf(0.0, view.duration - 0.02)) }.distinct().take(EditTools.FRAMES_AT_ONCE)
        if (at.isEmpty()) return@withContext Seen("times is missing: the timeline's seconds.")
        val pictures = at.map { time ->
            val file = File.createTempFile("ai-frame", ".png", app.cacheDir)
            try {
                api.previewFrameTo(path, time, file.absolutePath, width, height)
                val frame = BitmapFactory.decodeFile(file.absolutePath) ?: throw IOException("the frame did not draw")
                ByteArrayOutputStream().also { frame.compress(Bitmap.CompressFormat.JPEG, 80, it) }.toByteArray().also { frame.recycle() }
            } finally {
                file.delete()
            }
        }
        Seen("The edit at ${at.joinToString { String.format(Locale.ROOT, "%.2f s", it) }}, in this order, each $width by $height. Places in it are x / $width and y / $height.", pictures)
    }

    // -- what it asked for --

    /**
     * [action] as it will be done, with what the card says of it; none when
     * it names something that is not there. Whatever is chosen now is what
     * "selected" means, however long the person thinks about it. [made] are
     * clips that steps before it make.
     */
    fun fit(given: JSONObject, view: ProjectView?, selected: String?, made: Set<String>): JSONObject? {
        val action = JSONObject(given.toString())
        Plan.SHOWN.forEach(action::remove)
        val what = action.optString("do")
        if (what !in EditTools.OWN && what !in SMALL) return null
        val id = action.optString("clip")
        if (id.isNotEmpty() && view?.clip(id) == null && id !in made) return null
        if (id.isEmpty() && action.optString("scope") == "selected" && view?.clip(selected) != null) action.put("clip", selected)
        fun has(name: String) = action.optDouble(name).isFinite()
        fun known(kind: String) = packages.any { it.id == action.optString("id") && it.kind == kind }
        val fits = when (what) {
            "add_effect" -> known("effect")
            "add_transition" -> known("transition")
            "add_preset" -> library.presets.firstOrNull { it.id == action.optString("id") }?.also { action.put("name", it.name) } != null
            "colour" -> COLOURS.any(::has) || has("warmth")
            "speed", "volume" -> has("value")
            "apply_fix" -> checked.getOrNull(action.optInt("number") - 1)?.takeIf { it.fix != null }?.also { one ->
                action.put("name", problemOf(one)?.let { t(it) } ?: one.problem).put("time", one.time)
            } != null
            "place_sound" -> has("time") && shelf.sounds.firstOrNull { it.id == action.optString("id") }?.also { action.put("name", it.name) } != null
            "cut_speech" -> {
                val script = told?.first
                val cuts = script?.let { Spoken.ranges(action.optJSONArray("cuts"), it) }.orEmpty()
                if (script != null && cuts.isNotEmpty()) action.put("words", cuts.joinToString(", ") { range -> script.pieces.slice(range).filter { it.kind == PieceKind.Word }.joinToString(" ") { it.text }.let { if (it.length > 60) it.take(59) + "…" else it } }.trim(',', ' '))
                cuts.isNotEmpty() || action.optBoolean("pauses") || fillers(action).isNotEmpty()
            }
            else -> true
        }
        return action.takeIf { fits }
    }

    private fun fillers(action: JSONObject): Set<String> = EditTools.FILLERS.filter { kind -> action.optJSONArray("fillers")?.let { all -> (0 until all.length()).any { all.optString(it) == kind } } == true }.toSet()

    /** Does one action and waits until it is done; says why when nothing came of it. */
    suspend fun perform(action: JSONObject, desk: AiDesk) {
        val editor = desk.editor
        editor.settled()
        val before = editor.ui.value.view
        editor.dismissMessage()
        var refused: String? = null
        try {
            ask(action, desk)
            refused = desk.bridge.settled().takeIf { action.optString("do") == "head_bump" }
            desk.beats.ui.first { !it.listening }
            desk.sound.ui.first { it.listening == null }
            editor.settled()
        } catch (error: CancellationException) {
            desk.beats.forget()
            desk.bridge.stop()
            desk.sound.cancelDuck()
            editor.cancelReverse()
            editor.cancelSmooth()
            throw error
        }
        if (editor.ui.value.view !== before) return
        val why = refused ?: editor.ui.value.message ?: when (action.optString("do")) {
            "beat_edit" -> desk.beats.ui.value.error
            "duck" -> desk.sound.ui.value.duckSaid
            else -> null
        }
        editor.dismissMessage()
        throw IOException(why ?: t(R.string.phoneAi_noChange))
    }

    private suspend fun ask(action: JSONObject, desk: AiDesk) {
        val editor = desk.editor
        val view = editor.ui.value.view ?: throw IOException(t(R.string.phoneAi_noChange))
        // One clip by its id, as the looks give it; else the chosen one or all.
        val named = action.optString("clip").takeIf { it.isNotEmpty() }
        if (named != null) editor.select(view.clip(named)?.id ?: throw IOException(t(R.string.phoneAi_clipGone)))
        val all = named == null && action.optString("scope", "all") != "selected"
        val chosen = view.clip(editor.ui.value.selected)
        fun number(name: String) = action.optDouble(name).takeIf { it.isFinite() }
        fun needed(name: String) = number(name) ?: throw IOException(t(R.string.phoneAi_noChange))
        /** The clips it is about, of those [fits] says it can be about. */
        fun clips(fits: (Clip) -> Boolean): List<Clip> =
            (if (all) view.clips.filter(fits) else listOfNotNull(chosen?.takeIf(fits))).ifEmpty { throw IOException(t(R.string.phoneAi_noClips)) }
        fun video() {
            if (!editor.chooseVideo()) throw IOException(t(R.string.phoneAi_noClips))
        }
        when (action.optString("do")) {
            "beat_edit" -> {
                val beats = desk.beats
                val song = beats.songOf(view) ?: throw IOException(t(R.string.phoneBeats_needSong))
                STYLES.plus(beats.ui.value.own).firstOrNull { it.name.equals(action.optString("style"), ignoreCase = true) }?.let(beats::chooseStyle)
                beats.changeStyle { held -> changed(held, action) }
                number("strength")?.let { beats.setStrength(it.toFloat().coerceIn(0f, 150f)) }
                if (action.has("length")) beats.setLength(number("length")?.takeIf { it >= 1 }?.coerceAtMost(600.0))
                if (action.has("start_near_drop")) beats.setLeadToDrop(action.optBoolean("start_near_drop"))
                beats.make(song, editor, shuffle = action.optBoolean("shuffle"))
            }
            "add_effect" -> {
                val found = packages.first { it.id == action.optString("id") && it.kind == "effect" }
                val amount = number("amount")?.takeIf { found.params.any { knob -> knob.key == "amount" } }
                editor.addEffect(found.id, found.name, amount?.let { mapOf("amount" to it.coerceIn(0.0, 200.0)) }.orEmpty(), all)
            }
            "add_transition" -> {
                val found = packages.first { it.id == action.optString("id") && it.kind == "transition" }
                editor.addTransitions(found.id, found.name, (number("seconds") ?: 0.36).coerceIn(0.1, 2.0), all)
            }
            "add_preset" -> {
                val found = library.presets.first { it.id == action.optString("id") }
                if (action.optBoolean("layer")) editor.addLayer(found.name, found.links()) else editor.addChain(found.name, found.links(), all)
            }
            "colour" -> {
                val params = JSONObject()
                for (name in COLOURS) number(name)?.let { params.put(name, if (name == "exposure") it.coerceIn(-3.0, 3.0) else it.coerceIn(-100.0, 100.0)) }
                number("warmth")?.let { params.put("temperature", 6500 - it.coerceIn(-100.0, 100.0) * WARMTH) }
                editor.addEffect("concat.adjust", t(R.string.phoneLibrary_colour), params.keys().asSequence().associateWith { params.getDouble(it) }, all)
            }
            "cutout" -> editor.separate(if (action.optString("subject") == "object") "object" else "person", cutoutLook(action.optString("cutout_look"), library), cutoutBehind(action.optString("behind")), all)
            "clear_effects" -> editor.clearEffects(all)
            "head_bump" -> {
                val bumped = clips { it.isPicture() && !it.cutout }
                desk.bridge.headBump(editor, bumped, JSONObject().put("preset", action.optString("preset").takeIf { it in EditTools.HEAD_BUMPS } ?: "side_to_side"))
            }
            "apply_fix" -> {
                val command = checked.getOrNull(action.optInt("number") - 1)?.fix ?: throw IOException(t(R.string.phoneAi_noChange))
                editor.edit(t(R.string.phoneCheck_title)) { api.apply(path, command) }
            }
            "speed" -> editor.setSpeeds(needed("value").coerceIn(0.1, 10.0), all)
            "time_remap" -> {
                val drawn = SpeedPoint.list(action.optJSONArray("points")).filter { !it.at.isNaN() && !it.speed.isNaN() }
                val graph = if (drawn.size >= 2) drawn.map { it.copy(slope = 0.0) } else Ramps.all.getOrNull(action.optInt("graph", 3) - 1) ?: Ramps.all[2]
                editor.shapeSpeeds(graph, all)
            }
            "reverse_remap" -> video().also { editor.reverse(thereAndBack = true) }
            "reverse" -> video().also { editor.reverse() }
            "smooth_slow_motion" -> video().also { editor.toggleSmooth() }
            "stabilize" -> {
                val off = action.optBoolean("off")
                val steadied = clips { it.kind == ClipKind.Video && !(off && it.steady == null) }
                val commands = steadied.map { clip ->
                    val held = clip.steady ?: Steady()
                    Commands.setClipStabilize(clip.id, if (off) null else held.copy(smoothness = number("smoothness")?.let { it.coerceIn(0.0, 100.0) / 100 } ?: held.smoothness, tripod = action.optBoolean("tripod")))
                }
                editor.edit(t(R.string.clipInspector_stabilize)) { api.apply(path, commands.singleOrNull() ?: Commands.batch(commands)) }
            }
            "volume" -> {
                // One that goes by keys would not hear of it.
                val commands = clips { it.hasSound && it.volumeKeys.isEmpty() }.map { Commands.updateClip(it.id, JSONObject().put("volume", needed("value").coerceIn(0.0, 200.0) / 100)) }
                editor.edit(t(R.string.phoneCommon_volume)) { api.apply(path, commands.singleOrNull() ?: Commands.batch(commands)) }
            }
            "voice" -> {
                val kind = if (action.optString("sound") == VoiceMix.VOCALS) VoiceMix.VOCALS else VoiceMix.SPEECH
                val voice = (number("voice_level") ?: 100.0).coerceIn(0.0, 200.0) / 100
                // With the voice gone it is the rest that is wanted.
                val rest = (number("rest_level") ?: if (voice == 0.0) 100.0 else 0.0).coerceIn(0.0, 200.0) / 100
                val wanted = if (kind == VoiceMix.VOCALS) ClipKind.Audio else ClipKind.Video
                desk.sound.setVoice(editor, clips { it.hasSound && (!all || it.kind == wanted) }, if (action.optBoolean("off")) null else VoiceMix(kind, voice, rest))
            }
            "duck" -> {
                val music = Sounding.songs(view).firstOrNull() ?: throw IOException(t(R.string.phoneSound_noMusic))
                desk.sound.duck(editor, music.map { it.id }, (number("level") ?: PlanTeller.DUCKED.toDouble()).coerceIn(0.0, 100.0) / 100, FADE)
            }
            "place_sound" -> {
                val found = shelf.sounds.firstOrNull { it.id == action.optString("id") } ?: throw IOException(t(R.string.phoneAi_noChange))
                if (found.file == null) desk.bridge.ended("sounds", R.string.phoneAi_fetching, { api.soundsCancel(it) }) { api.soundsFetch(found.id) }
                val at = needed("time").coerceAtLeast(0.0)
                editor.edit(found.name) { api.soundsPlace(path, found.id, at) }
            }
            "cut_speech" -> cut(action, desk)
            else -> throw IOException(t(R.string.phoneAi_noChange))
        }
    }

    private suspend fun cut(action: JSONObject, desk: AiDesk) {
        val then = told?.first
        val now = script(desk)
        val hearing = told?.second ?: Hearing()
        val ranges = then?.let { Spoken.ranges(action.optJSONArray("cuts"), it) }.orEmpty()
        val ids = if (then == null || ranges.isEmpty()) emptySet() else Spoken.again(then, now, ranges) ?: throw IOException(t(R.string.phoneAi_textChanged))
        // The numbers are those of the text the service was told, also for a cut after this one.
        if (then != null) told = then to hearing
        val cut = ScriptCut(ids, action.optBoolean("pauses"), fillers(action))
        if (now.spans(cut).isEmpty()) throw IOException(t(R.string.transcript_nothingToCut))
        desk.editor.edit(t(R.string.transcript_cutOut)) { api.transcriptCut(path, hearing, PauseLength(), cut).first }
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
        /** Seconds the music takes to go down, as the sound screen begins with. */
        const val FADE = 0.3
        /** The longer side of a frame that is sent. */
        const val SIDE = 640
        val COLOURS = listOf("exposure", "contrast", "saturation", "highlights", "shadows", "sharpen", "fade", "vignette")
        /** The engine's actions that the model on the phone asks for beside the app's own. */
        val SMALL = Plan.WHOLE - "repeat_edit" + "head_bump"
    }
}
