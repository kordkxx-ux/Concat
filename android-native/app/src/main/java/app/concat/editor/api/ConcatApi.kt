// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.api

import android.util.Log
import app.concat.editor.engine.EngineBridge
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** A file's sound outline: `media.peaks`. */
class Peaks(val min: FloatArray, val max: FloatArray, val perSecond: Float)

/** A refusal from the API: its `code` ("refused", "notOpen", ...) and the sentence to show. */
class ApiException(val code: String, override val message: String) : Exception(message)

/**
 * The API's requests as Kotlin calls, each one JSON object through
 * [EngineBridge.call] on the IO dispatcher. The request shapes are
 * concat-api's `Request` (tagged by `method`, camelCase fields), and an
 * edit is concat-api's wire `Command` (tagged by `op`, times in seconds),
 * as [Commands] builds them.
 */
class ConcatApi(val engine: EngineBridge) {
    val events: Flow<ApiEvent> = engine.events.mapNotNull { ApiEvent.parse(it) }

    /** Every event as its JSON object: captions, models and speech read these. */
    val rawEvents: Flow<JSONObject> = engine.events.mapNotNull {
        try {
            JSONObject(it)
        } catch (_: Exception) {
            null
        }
    }

    /** Sends one request; its `result`, or the error thrown. */
    suspend fun request(request: JSONObject): Any = withContext(Dispatchers.IO) {
        val text = request.toString()
        val reply = JSONObject(engine.call(text))
        reply.optJSONObject("error")?.let { error ->
            Log.w(TAG, "${request.optString("method")} refused: $error")
            throw ApiException(error.optString("code", "failed"), error.optString("message", "the editor said no"))
        }
        reply.opt("result") ?: JSONObject()
    }

    /** The project a reply carries, read off the main thread: a long edit is a lot of it. */
    private suspend fun view(request: JSONObject): ProjectView {
        val reply = request(request) as JSONObject
        return withContext(Dispatchers.Default) { ProjectView.from(reply) }
    }

    suspend fun listProjects(): List<ProjectInfo> =
        (request(method("project.list")) as? JSONArray)?.objects()?.map(ProjectInfo::from) ?: emptyList()

    /** Makes a project folder named after [name] under [location], opens it and says where it is. */
    suspend fun createProject(location: String, name: String, width: Int, height: Int, fps: Int): String {
        request(
            method("project.create")
                .put("location", location)
                .put("name", name)
                .put("video", JSONObject().put("width", width).put("height", height).put("rateNum", fps).put("rateDen", 1)),
        )
        // The reply is the editor view, which names no folder; recents put
        // the new project first.
        return listProjects().firstOrNull()?.path ?: throw ApiException("failed", "the new project is not in recents")
    }

    suspend fun open(path: String) = view(method("project.open").put("path", path))

    // -- templates --

    /** `template.list`: the template library, the same one the window's Templates tab shows. */
    suspend fun templates(): List<TemplateCard> =
        (request(method("template.list")) as? JSONArray)?.objects()?.map(TemplateCard::from) ?: emptyList()

    /** A new project under [location] from [template], each slot filled by its file ([fills]: slot media id to path); where it is. */
    suspend fun useTemplate(template: String, location: String, name: String, fills: List<Pair<String, String>>): String {
        request(
            method("template.instantiate").put("template", template).put("location", location).put("name", name)
                .put("fills", JSONArray().apply { fills.forEach { (id, file) -> put(JSONObject().put("mediaId", id).put("file", file)) } }),
        )
        // The reply is the new project's view, which names no folder; recents put it first.
        return listProjects().firstOrNull()?.path ?: throw ApiException("failed", "the new project is not in recents")
    }

    /** `template.save`: an open project packed into a new template. */
    suspend fun saveTemplate(path: String, name: String) =
        TemplateCard.from(request(method("template.save").put("path", path).put("name", name)) as JSONObject)
    suspend fun get(path: String) = view(method("project.get").put("path", path))
    suspend fun save(path: String) = request(method("project.save").put("path", path))

    /** Writes the document under a new name: `project.save` with `name`. */
    suspend fun rename(path: String, name: String) = request(method("project.save").put("path", path).put("name", name))

    /** Sets the active timeline's frame and rate, one undo step: `project.setVideo`. */
    suspend fun setVideo(path: String, width: Int, height: Int, rateNum: Long, rateDen: Long) = view(
        method("project.setVideo").put("path", path)
            .put("video", JSONObject().put("width", width).put("height", height).put("rateNum", rateNum).put("rateDen", rateDen)),
    )

    // -- pictures and sound outlines for the timeline --
    //
    // Plain JSON requests like every other, so both bridges carry them
    // without a binding of their own.

    /**
     * `media.filmstrip`: [count] pictures of [file] side by side at
     * [height] pixels, evenly across [from]..[to] seconds of it, as PNG
     * bytes. The reply's picture is `png` (concat-api's `Picture`); an
     * older build's `pngBase64` is read too.
     */
    suspend fun mediaFilmstrip(file: String, from: Double, to: Double, count: Int, height: Int): ByteArray {
        val reply = request(
            method("media.filmstrip").put("file", file).put("from", from).put("to", to)
                .put("count", count.coerceIn(1, 60)).put("height", height.coerceIn(16, 240)),
        ) as JSONObject
        return decodePicture(reply)
    }

    /** `media.peaks`: the loudness outline of [file]'s sound, [perSecond] slices a second. */
    suspend fun mediaPeaks(path: String?, file: String, perSecond: Int = 20): Peaks {
        val reply = request(
            method("media.peaks").put("path", path ?: JSONObject.NULL).put("file", file)
                .put("stream", JSONObject.NULL).put("perSecond", perSecond),
        ) as JSONObject
        fun floats(name: String): FloatArray {
            val array = reply.optJSONArray(name) ?: return FloatArray(0)
            return FloatArray(array.length()) { array.optDouble(it).toFloat() }
        }
        return Peaks(floats("min"), floats("max"), reply.optDouble("perSecond", perSecond.toDouble()).toFloat())
    }

    /** `preview.frame`: the true frame at [time], written to [output] as a PNG. */
    suspend fun previewFrameTo(path: String, time: Double, output: String, width: Int, height: Int) = request(
        method("preview.frame").put("path", path).put("time", time).put("output", output).put("width", width).put("height", height),
    )

    private fun decodePicture(reply: JSONObject): ByteArray {
        val text = reply.optString("png").ifEmpty { reply.optString("pngBase64") }
        if (text.isEmpty()) throw ApiException("failed", "no picture in the reply")
        return android.util.Base64.decode(text, android.util.Base64.DEFAULT)
    }
    suspend fun close(path: String, save: Boolean) = request(method("project.close").put("path", path).put("save", save))
    suspend fun undo(path: String) = view(method("edit.undo").put("path", path))

    // -- versions --

    /** The edit as it stands, kept as [name]; every version there is now, newest first. */
    suspend fun versionsKeep(path: String, name: String): List<Version> = versions(method("versions.keep").put("path", path).put("name", name))
    suspend fun versionsList(path: String): List<Version> = versions(method("versions.list").put("path", path))
    suspend fun versionsRemove(path: String, id: String): List<Version> = versions(method("versions.remove").put("path", path).put("id", id))

    /** The edit as it was in a version, as one undo step. */
    suspend fun versionsRestore(path: String, id: String) = view(method("versions.restore").put("path", path).put("id", id))

    private suspend fun versions(ask: JSONObject): List<Version> = (request(ask) as JSONArray).objects().map(Version::from)

    suspend fun redo(path: String) = view(method("edit.redo").put("path", path))
    suspend fun import(path: String, file: String) = view(method("media.import").put("path", path).put("file", file))

    /** One edit. Those in a row with the same [gesture] are the moves of one drag, and one undo step. */
    suspend fun apply(path: String, command: JSONObject, gesture: String? = null) =
        view(method("edit.apply").put("path", path).put("command", command).apply { if (gesture != null) put("gesture", gesture) })

    suspend fun exportCancel(job: String) = request(method("export.cancel").put("job", job))

    suspend fun version(): VersionInfo {
        val json = request(method("version")) as JSONObject
        val caps = json.optJSONArray("capabilities")
        return VersionInfo(
            json.optString("apiVersion"),
            json.optString("concat"),
            caps?.let { a -> (0 until a.length()).map { a.optString(it) } } ?: emptyList(),
        )
    }

    /** The packages of one kind ("effect", "filter", "audio", "transition"), or all. */
    suspend fun catalogue(kind: String? = null): List<PackageInfo> {
        val request = method("catalogue.list").apply { if (kind != null) put("kind", kind) }
        return (request(request) as? JSONArray)?.objects()?.map(PackageInfo::from) ?: emptyList()
    }

    /** `project.cover`: the cover written to [output] as a PNG of [width] × [height]. */
    suspend fun projectCover(path: String, output: String, width: Int, height: Int) = request(
        method("project.cover").put("path", path).put("output", output).put("width", width).put("height", height),
    )

    // -- stickers and bounds --

    // -- titles --

    /** `fonts.list`: what a title can be set in, and whether each has the letters of [text]. */
    suspend fun fonts(text: String): List<FontCard> =
        (request(method("fonts.list").put("text", text)) as? JSONArray)?.objects()?.map(FontCard::from) ?: emptyList()

    /** `fonts.import`: a font file kept with the person's own; the families in it. */
    suspend fun fontsImport(file: String): List<FontCard> =
        (request(method("fonts.import").put("file", file)) as? JSONArray)?.objects()?.map(FontCard::from) ?: emptyList()

    /** `titles.presets`: the ready looks, and whether each has the letters of [text]. */
    suspend fun titlePresets(text: String): List<TitlePreset> =
        (request(method("titles.presets").put("text", text)) as? JSONArray)?.objects()?.map(TitlePreset::from) ?: emptyList()

    /** `titles.card`: a picture of [style] on its words, on nothing when [clear]; its file. */
    suspend fun titleCard(style: JSONObject, clear: Boolean): String =
        (request(method("titles.card").put("style", style).put("clear", clear)) as JSONObject).getString("path")

    /** `titles.beats`: when each letter or word ([by]) of a title lands, for a song that was heard before. */
    suspend fun titleBeats(path: String, clipId: String, by: String): Landing =
        (request(method("titles.beats").put("path", path).put("clipId", clipId).put("by", by)) as JSONObject).let { Landing(it.getJSONArray("words"), it.getJSONObject("wordLooks")) }

    /** `shapes.list`: the Stickers page's cards, in order. */
    suspend fun shapes(): List<ShapeCard> =
        (request(method("shapes.list")) as? JSONArray)?.objects()?.map { ShapeCard(it.getString("id"), it.getJSONObject("style")) }
            ?: emptyList()

    /** `clips.bounds`: each title's and shape's painted block, by clip id. */
    suspend fun bounds(path: String): Map<String, ClipBounds> =
        (request(method("clips.bounds").put("path", path)) as? JSONArray)?.objects()?.associate {
            it.getString("clipId") to ClipBounds(it.optDouble("width"), it.optDouble("height"), it.optDouble("offsetX", 0.0), it.optDouble("offsetY", 0.0))
        } ?: emptyMap()

    // -- speech models --

    suspend fun models(): ModelsInfo = ModelsInfo.from(request(method("models.list")) as JSONObject)

    /** Starts a download; the job's name. [kind] is "transcriber" or "speech". */
    suspend fun modelsDownload(kind: String, id: String): String =
        (request(method("models.download").put("kind", kind).put("id", id)) as JSONObject).getString("job")

    suspend fun modelsDelete(kind: String, id: String) = request(method("models.delete").put("kind", kind).put("id", id))

    // -- captions --

    /** Starts hearing [clipId]; the job's name. Its words come in `captions.done`. */
    suspend fun captionsTranscribe(path: String, clipId: String, model: String, language: String?): String {
        val request = method("captions.transcribe").put("path", path).put("clipId", clipId).put("model", model)
        if (!language.isNullOrBlank()) request.put("language", language)
        return (request(request) as JSONObject).getString("job")
    }

    /** Puts [segments] over [clipId] as titles, one undo step. */
    /** [style]: one of `captions.styles`' ids; [layout]: words on screen over the style's own, or null for the style's. */
    suspend fun captionsPlace(
        path: String, clipId: String, segments: List<CaptionSegment>, placement: String, size: String, style: String, layout: JSONObject?,
    ) = view(
        method("captions.place").put("path", path).put("clipId", clipId)
            .put("segments", JSONArray().apply { segments.forEach { put(it.toJson()) } })
            .put("placement", placement).put("size", size).put("style", style)
            .apply { if (layout != null) put("layout", layout) },
    )

    /** `captions.styles`: every caption style, the built-in ones first, each with the engine's picture of it in [language] (a tag such as "pt-BR"). */
    suspend fun captionStyles(language: String): List<CaptionStyleCard> =
        (request(method("captions.styles").put("language", language)) as? JSONArray)?.objects()?.map {
            CaptionStyleCard(
                it.getString("id"), it.optString("name"),
                it.optString("nameKey").ifBlank { null }, it.optString("preview").ifBlank { null },
                frames = it.optJSONArray("frames")?.objects()?.map { frame ->
                    CaptionCardFrame(
                        frame.getString("base"),
                        frame.optString("word").ifBlank { null },
                        frame.optJSONArray("focus")?.let { box -> List(box.length()) { at -> box.getDouble(at).toFloat() } },
                    )
                } ?: emptyList(),
                motion = it.optString("motion").ifBlank { null },
                motionSeconds = it.optDouble("motionSeconds", 0.0),
            )
        } ?: emptyList()

    /** A SubRip file's subtitles as captions where the file times them. */
    suspend fun captionsImport(path: String, file: String, placement: String, size: String) = view(
        method("captions.import").put("path", path).put("file", file).put("placement", placement).put("size", size),
    )

    suspend fun captionsCancel(job: String) = request(method("captions.cancel").put("job", job))

    // -- beats --

    /** What could be better in the edit, each with the command that puts it right where there is one. Changes nothing. */
    suspend fun projectCheck(path: String): List<Suggestion> =
        (request(method("project.check").put("path", path)) as JSONArray).objects().map(Suggestion::from)

    /** One read-only look at the edit, as text: for a service that has to understand it. */
    suspend fun projectLook(path: String, tool: String, id: String?): String =
        request(method("project.look").put("path", path).put("tool", tool).put("id", id ?: JSONObject.NULL)).toString()

    /** Starts hearing the beats of [clipId]'s file; the job's name. They come in `beats.done`. */
    suspend fun beatsFind(path: String, clipId: String, watch: Boolean = false): String =
        (request(method("beats.find").put("path", path).put("clipId", clipId).put("watch", watch)) as JSONObject).getString("job")

    /** Starts listening for a clip's kicks, snares and bands; the job's name. What was heard before comes at once. */
    suspend fun hitsFind(path: String, clipId: String): String =
        (request(method("hits.find").put("path", path).put("clipId", clipId)) as JSONObject).getString("job")

    suspend fun hitsCancel(job: String) = request(method("hits.cancel").put("job", job))

    /** The pictures over the song [clipId] edited to its [beats] as [plan] says, one undo step. */
    suspend fun beatsLay(path: String, clipId: String, beats: JSONArray, plan: JSONObject) = view(
        method("beats.lay").put("path", path).put("clipId", clipId).put("beats", beats).put("plan", plan),
    )

    // -- reading aloud --

    /** Starts reading [text] into a file in the project; the job's name. */
    suspend fun speechSpeak(path: String, text: String, model: String, voice: Int, speed: Double): String =
        (request(
            method("speech.speak").put("path", path).put("text", text).put("model", model)
                .put("voice", voice).put("speed", speed),
        ) as JSONObject).getString("job")

    suspend fun speechCancel(job: String) = request(method("speech.cancel").put("job", job))

    // -- sound --

    /** Splits the sound of every clip that asks for its voice apart; the job's name. `voice.done` says it can be heard. */
    suspend fun voicePrepare(path: String): String = job(method("voice.prepare").put("path", path))

    suspend fun voiceCancel(job: String) = request(method("voice.cancel").put("job", job))

    /** `sounds.list`: the sounds on offer, nothing downloaded. */
    suspend fun sounds() = Shelf.from(request(method("sounds.list")) as JSONObject)

    /** Fetches the list of the app's own sounds; the job's name. */
    suspend fun soundsRefresh(): String = job(method("sounds.refresh"))

    /** Downloads one sound, or says at once where it is; the job's name. */
    suspend fun soundsFetch(id: String): String = job(method("sounds.fetch").put("id", id))

    suspend fun soundsCancel(job: String) = request(method("sounds.cancel").put("job", job))

    /** A sound file copied to the person's own shelf as [name]. */
    suspend fun soundsKeep(file: String, name: String) = Shelf.from(request(method("sounds.keep").put("file", file).put("name", name)) as JSONObject)

    suspend fun soundsDrop(id: String) = Shelf.from(request(method("sounds.drop").put("id", id)) as JSONObject)

    /** A sound that is on this phone laid at [start], one undo step. */
    suspend fun soundsPlace(path: String, id: String, start: Double) =
        view(method("sounds.place").put("path", path).put("id", id).put("start", start))

    /** Listens for speech over the music [clipIds]; the job's name. `duck.done` says where. */
    suspend fun duckFind(path: String, clipIds: List<String>): String =
        job(method("duck.find").put("path", path).put("clipIds", JSONArray(clipIds)))

    suspend fun duckCancel(job: String) = request(method("duck.cancel").put("job", job))

    /** The music turned down to [level] of itself where [duckFind] heard speech, [fade] seconds down and back. */
    suspend fun duckLay(path: String, clipIds: List<String>, level: Double, fade: Double) = view(
        method("duck.lay").put("path", path).put("clipIds", JSONArray(clipIds)).put("level", level).put("fade", fade),
    )

    /** `clips.loudness`: how loud each of these clips is heard, its volume and its effects in it. */
    suspend fun clipsLoudness(path: String, clipIds: List<String>): List<Loudness> =
        (request(method("clips.loudness").put("path", path).put("clipIds", JSONArray(clipIds))) as JSONArray).objects().map(Loudness::from)

    private suspend fun job(request: JSONObject): String = (request(request) as JSONObject).getString("job")

    // -- clip operations that need the host: a frame grabbed, a file probed or written --

    /** The picture at [time] held for [duration] seconds: split, hold, ripple, one undo step. */
    suspend fun clipsFreeze(path: String, clipId: String, time: Double, duration: Double = 1.0) = view(
        method("clips.freeze").put("path", path).put("clipId", clipId).put("time", time).put("duration", duration),
    )

    /** The clip pointed at [file], keeping its place, length and look. */
    suspend fun clipsReplace(path: String, clipId: String, file: String) = view(
        method("clips.replace").put("path", path).put("clipId", clipId).put("file", file),
    )

    /** Starts writing the clip's span backwards; the job's name. `reverse.done` then says where. */
    suspend fun clipsReverse(path: String, clipId: String): String =
        (request(method("clips.reverse").put("path", path).put("clipId", clipId)) as JSONObject).getString("job")

    /** The clip shown from the copy a `reverse.done` [event] named. */
    suspend fun clipsUseReversed(path: String, event: JSONObject) = view(
        method("clips.useReversed").put("path", path).put("clipId", event.getString("clipId"))
            .put("file", event.getString("file")).put("sourceStart", event.getDouble("sourceStart"))
            .put("covered", event.getDouble("covered")),
    )

    /** The clip there and back in the time it had: the copy a `reverse.done` [event] named is the way back. */
    suspend fun clipsBoomerang(path: String, event: JSONObject, out: List<SpeedPoint>, back: List<SpeedPoint>) = view(
        method("clips.boomerang").put("path", path).put("clipId", event.getString("clipId"))
            .put("file", event.getString("file")).put("sourceStart", event.getDouble("sourceStart"))
            .put("covered", event.getDouble("covered")).put("out", SpeedPoint.array(out)).put("back", SpeedPoint.array(back)),
    )

    /** The clips' speed graphs set by shape: each keeps its length and what it shows. */
    suspend fun clipsShapeSpeed(path: String, clipIds: List<String>, curve: List<SpeedPoint>) = view(
        method("clips.shapeSpeed").put("path", path).put("clipIds", JSONArray(clipIds)).put("curve", SpeedPoint.array(curve)),
    )

    /** Starts writing the clip's span with the frames between its frames; the job's name. */
    suspend fun clipsSmooth(path: String, clipId: String): String =
        (request(method("clips.smooth").put("path", path).put("clipId", clipId)) as JSONObject).getString("job")

    /** The clip shown from the copy a `smooth.done` [event] named. */
    suspend fun clipsUseSmooth(path: String, event: JSONObject) = view(
        method("clips.useSmooth").put("path", path).put("clipId", event.getString("clipId"))
            .put("file", event.getString("file")).put("sourceStart", event.getDouble("sourceStart"))
            .put("covered", event.getDouble("covered")),
    )

    /** Looks for where the clip's footage changes shot, as a job. */
    suspend fun clipsScenes(path: String, clipId: String): String =
        (request(method("clips.scenes").put("path", path).put("clipId", clipId)) as JSONObject).getString("job")

    /** Looks for whose head is where in the clip, as a job; what it finds is kept with the file. */
    suspend fun clipsHeads(path: String, clipId: String): String =
        (request(method("clips.heads").put("path", path).put("clipId", clipId)) as JSONObject).getString("job")

    suspend fun headsCancel(job: String) = request(method("heads.cancel").put("job", job))

    /** Follows a point or a head through the clip, as a job; `track.done` says where it went. See [Follow.request]. */
    suspend fun clipsTrack(request: JSONObject): String = (request(request) as JSONObject).getString("job")

    suspend fun trackCancel(job: String) = request(method("track.cancel").put("job", job))

    /** The engine's own named actions, tried one by one and done together; how each went. With [dry] only how each would go. */
    suspend fun bridgeRun(path: String, actions: JSONArray, dry: Boolean = false): JSONObject =
        request(method("bridge.run").put("path", path).put("actions", actions).put("dryRun", dry)) as JSONObject

    /** Starts writing the files [actions] would use if they were there, as a football edit's ways back; the job's name. It ends in `bridge.done`. */
    suspend fun bridgePrepare(path: String, actions: JSONArray): String =
        (request(method("bridge.prepare").put("path", path).put("actions", actions)) as JSONObject).getString("job")

    suspend fun bridgeCancel(job: String) = request(method("bridge.cancel").put("job", job))

    suspend fun smoothCancel(job: String) = request(method("smooth.cancel").put("job", job))

    /** A filter made of a `.cube` table from a PC, kept from now on. */
    suspend fun looksImport(file: String) = request(method("looks.import").put("file", file))

    /** Finds the masks the timeline's cutouts are missing; the job's name. `cutout.done` says they are there. */
    suspend fun cutoutPrepare(path: String): String = (request(method("cutout.prepare").put("path", path)) as JSONObject).getString("job")

    /**
     * A brush stroke over the clip's cutout, which is made when there is
     * none: [tool] is `smartBrush`, `brush`, `smartEraser` or `eraser`,
     * [size] a share of the frame's width, [points] shares of the frame,
     * [at] the timeline's second it was painted at.
     */
    suspend fun cutoutPaint(path: String, clipId: String, tool: String, size: Double, points: List<Pair<Double, Double>>, at: Double, subject: String) = view(
        method("cutout.paint").put("path", path).put("clipId", clipId).put("tool", tool).put("size", size).put("at", at).put("subject", subject)
            .put("points", JSONArray().apply { points.forEach { (x, y) -> put(JSONArray().put(x).put(y)) } }),
    )

    /** Part of a cutout changed: only its first [strokes] kept, its edge, what it keeps by itself. What is left out stays. */
    suspend fun cutoutTune(path: String, clipId: String, strokes: Int? = null, feather: Double? = null, subject: String? = null) = view(
        method("cutout.tune").put("path", path).put("clipId", clipId).apply {
            if (strokes != null) put("strokes", strokes)
            if (feather != null) put("feather", feather)
            if (subject != null) put("subject", subject)
        },
    )

    suspend fun cutoutCancel(job: String) = request(method("cutout.cancel").put("job", job))

    /**
     * Measures the shake of the stabilized clips that is not known yet; the
     * job's name. With [retry] also of those the app once closed on.
     */
    suspend fun stabilizePrepare(path: String, retry: Boolean): String =
        (request(method("stabilize.prepare").put("path", path).put("retry", retry)) as JSONObject).getString("job")

    suspend fun stabilizeCancel(job: String) = request(method("stabilize.cancel").put("job", job))

    /** How each stabilized clip stands. */
    suspend fun stabilizeStatus(path: String): List<SteadyClip> =
        SteadyClip.list(request(method("stabilize.status").put("path", path)) as JSONObject)

    /** The clips' subjects on a track above, cut out, with [front] on them and [back] on the clips beneath. */
    suspend fun clipsSeparate(path: String, clipIds: List<String>, subject: String, front: JSONArray, back: JSONArray) = view(
        method("clips.separate").put("path", path).put("clipIds", JSONArray(clipIds)).put("subject", subject).put("front", front).put("back", back),
    )

    suspend fun reverseCancel(job: String) = request(method("reverse.cancel").put("job", job))

    private fun method(name: String) = JSONObject().put("method", name)

    private companion object {
        const val TAG = "concat-api"
    }
}

/** The edit commands as `edit.apply` carries them (concat-api's wire.rs): `{"op": ..., camelCase fields}`. */
object Commands {
    private fun op(name: String) = JSONObject().put("op", name)
    private fun ids(ids: List<String>) = JSONArray().apply { ids.forEach { put(it) } }

    fun addClipsInSequence(mediaIds: List<String>, start: Double, trackId: String? = null) =
        op("addClipsInSequence").put("mediaIds", ids(mediaIds)).put("start", start)
            .put("trackId", trackId ?: JSONObject.NULL).put("ripple", trackId != null)

    fun addClip(mediaId: String, trackId: String, start: Double, ripple: Boolean) =
        op("addClip").put("mediaId", mediaId).put("trackId", trackId).put("start", start).put("ripple", ripple)

    fun addTextClip(start: Double, style: JSONObject, duration: Double? = null, trackId: String? = null) =
        op("addTextClip").put("trackId", trackId ?: JSONObject.NULL).put("above", true).put("start", start)
            .put("style", style).apply { if (duration != null) put("duration", duration) }

    /** A font file the project's titles can name by [family]. */
    fun addFont(family: String, file: String) = op("addFont").put("family", family).put("path", file)

    /** A caption lane's look ([look] is `{style, offsetY}`), every caption on it restyled to match, words kept. */
    fun setCaptionLook(trackId: String, look: JSONObject) = op("setCaptionLook").put("trackId", trackId).put("look", look)

    /** The project's cover: a frame at [time], a picture at [picture], or with neither back to a frame early in. */
    fun setCover(time: Double? = null, picture: String? = null) = op("setCover").put(
        "cover",
        when {
            picture != null -> JSONObject().put("kind", "picture").put("path", picture)
            time != null -> JSONObject().put("kind", "frame").put("time", time)
            else -> JSONObject.NULL
        },
    )

    /** A sticker over the picture, on the first free lane above it: [style] is the card's, [name] what the lane calls it. */
    fun addShapeClip(start: Double, style: JSONObject, name: String, duration: Double? = null) =
        op("addShapeClip").put("trackId", JSONObject.NULL).put("above", true).put("start", start)
            .put("style", style).put("name", name).apply { if (duration != null) put("duration", duration) }

    fun splitClips(clipIds: List<String>, time: Double) = op("splitClips").put("clipIds", ids(clipIds)).put("time", time)

    fun duplicateClips(clipIds: List<String>) = op("duplicateClips").put("clipIds", ids(clipIds))

    fun removeClips(clipIds: List<String>, ripple: Boolean = true) =
        op("removeClips").put("clipIds", ids(clipIds)).put("ripple", ripple)

    fun setClipSpeed(clipId: String, speed: Double) =
        op("setClipSpeed").put("clipId", clipId).put("speed", speed).put("ripple", true)

    /** A speed curve over the clip: (place 0..1, speed) pairs, each bent through with a flat slope as the desktop's presets are. */
    fun setClipSpeedCurve(clipId: String, points: List<Pair<Double, Double>>) =
        op("setClipSpeedCurve").put("clipId", clipId).put("ripple", true).put(
            "curve",
            JSONArray().apply { points.forEach { (at, speed) -> put(JSONObject().put("at", at).put("speed", speed).put("slope", 0.0)) } },
        )

    /** The clip's background taken away, or given back for none. */
    fun setClipCutout(clipId: String, subject: String?) = op("setClipCutout").put("clipId", clipId).put(
        "cutout",
        if (subject == null) JSONObject.NULL else JSONObject().put("mode", "auto").put("subject", subject).put("feather", 0.006),
    )

    /** The clip's shake taken out, or left in for none. */
    fun setClipStabilize(clipId: String, steady: Steady?) =
        op("setClipStabilize").put("clipId", clipId).put("stabilize", steady?.json() ?: JSONObject.NULL)

    /** The clip's voice and all else at levels of their own, or its whole sound for none. */
    fun setClipVoice(clipId: String, voice: VoiceMix?) =
        op("setClipVoice").put("clipId", clipId).put("voice", voice?.toJson() ?: JSONObject.NULL)

    /** A video's sound onto a track of its own, tied to it. */
    fun detachAudio(clipId: String) = op("detachAudio").put("clipId", clipId)

    /** The sound taken off a video back into it: [clipId] is either of the two. */
    fun reattachAudio(clipId: String) = op("reattachAudio").put("clipId", clipId)

    /** One knob of the clip's [entry]th effect keyed at a share of the clip. */
    fun setEffectKey(clipId: String, entry: Int, key: String, at: Double, value: Double) =
        op("setEffectKey").put("clipId", clipId).put("entry", entry).put("key", key).put("at", at).put("value", value)

    fun clearEffectKey(clipId: String, entry: Int, key: String, at: Double) =
        op("clearEffectKey").put("clipId", clipId).put("entry", entry).put("key", key).put("at", at)

    fun clearEffectKeys(clipId: String, entry: Int, key: String) =
        op("clearEffectKeys").put("clipId", clipId).put("entry", entry).put("key", key)

    /** A layer over everything beneath it, whose effects treat it all. */
    fun addLayerClip(effectId: String, name: String, start: Double, duration: Double) =
        op("addLayerClip").put("effectId", effectId).put("name", name).put("start", start).put("duration", duration)

    /** The clip's enhanced copy shown, or its own file. */
    fun setClipEnhanced(clipId: String, on: Boolean) = op("setClipEnhanced").put("clipId", clipId).put("on", on)

    /** A speed graph at the speeds it says; the clip's length follows. */
    fun setClipSpeedGraph(clipId: String, points: List<SpeedPoint>) =
        op("setClipSpeedCurve").put("clipId", clipId).put("curve", SpeedPoint.array(points)).put("ripple", true)

    fun trimClip(clipId: String, edge: String, delta: Double, ripple: Boolean) =
        op("trimClip").put("clipId", clipId).put("edge", edge).put("delta", delta).put("ripple", ripple)

    /** The clip stays where it is and shows its file [by] seconds later on, or earlier below zero. */
    fun slipClip(clipId: String, by: Double) = op("slipClip").put("clipId", clipId).put("by", by)

    /** Copies of the clips, the earliest at [time] and the rest as far from it as they were; what is there already stays. */
    fun copyClips(clipIds: List<String>, time: Double) = op("copyClips").put("clipIds", ids(clipIds)).put("time", time)

    /** What the clip [fromId] looks and sounds like put on the others; with [placement] where it sits in the frame too. */
    fun copyLook(fromId: String, clipIds: List<String>, placement: Boolean) =
        op("copyLook").put("fromId", fromId).put("clipIds", ids(clipIds)).put("placement", placement)

    /** A lane's [flag], `visible` or `muted`. */
    fun setTrackFlag(trackId: String, flag: String, value: Boolean) =
        op("setTrackFlag").put("trackId", trackId).put("flag", flag).put("value", value)

    /** Which of a file's beats are marked on the timeline, or none of them. */
    fun setMediaBeats(mediaId: String, marks: String?) =
        op("setMediaBeats").put("mediaId", mediaId).put("marks", marks ?: JSONObject.NULL)

    fun addMarker(time: Double, name: String = "", color: String = "") =
        op("addMarker").put("time", time).put("name", name).put("color", color)

    /** What is left out stays as it is; an empty [color] is the app's own. */
    fun setMarker(markerId: String, time: Double? = null, name: String? = null, color: String? = null) =
        op("setMarker").put("markerId", markerId).apply {
            if (time != null) put("time", time)
            if (name != null) put("name", name)
            if (color != null) put("color", color)
        }

    fun removeMarkers(markerIds: List<String>) = op("removeMarkers").put("markerIds", ids(markerIds))

    fun updateClip(clipId: String, patch: JSONObject) = op("updateClip").put("clipId", clipId).put("patch", patch)

    /**
     * The picture's placement: concat-doc's `SetClipTransform` (the
     * transform is not in `ClipPatch`). Scale over the fitted size,
     * offsets as fractions of the frame (positive right and down),
     * clockwise degrees.
     */
    fun setClipTransform(clipId: String, values: Map<String, Double>) =
        op("setClipTransform").put("clipId", clipId).apply { values.forEach { (name, value) -> put(name, value) } }

    /** Clips moved by [parent] from here on, or on their own without one; at [time] nothing jumps. */
    fun setClipParent(clipIds: List<String>, parent: String?, time: Double) =
        op("setClipParent").put("clipIds", ids(clipIds)).put("parent", parent ?: JSONObject.NULL).put("time", time)

    /** Clips made one, on a timeline of their own; the group's id comes back. */
    fun groupClips(clipIds: List<String>, name: String) = op("groupClips").put("clipIds", ids(clipIds)).put("name", name)

    fun ungroupClips(clipId: String) = op("ungroupClips").put("clipId", clipId)

    /** A camera over everything beneath the lane it lands on. */
    fun addCamera(start: Double, duration: Double, name: String) =
        op("addCamera").put("start", start).put("duration", duration).put("name", name)

    fun selectTimeline(timelineId: String) = op("selectTimeline").put("timelineId", timelineId)

    /** The point the scale and the turn leave where it is: shares of the fitted picture from its centre. */
    fun setAnchor(clipId: String, x: Double, y: Double) =
        updateClip(clipId, JSONObject().put("anchor", JSONObject().put("x", x).put("y", y)))

    /** One key on one property ("scale", "offsetX", "stretchX", "rotation", "opacity", "volume"...), [at] 0..1 into the clip. */
    fun setClipKey(clipId: String, property: String, at: Double, value: Double, ease: KeyEase = KeyEase.LINEAR) =
        op("setClipKey").put("clipId", clipId).put("property", property).put("at", at).put("value", value)
            .put("ease", JSONArray().put(ease.x1).put(ease.y1).put(ease.x2).put(ease.y2))

    /** [ease] as the way to each of [keys] (property, key), which stay where they are at the values they have. */
    fun setEase(clipId: String, keys: List<Pair<String, ClipKey>>, ease: KeyEase): JSONObject {
        val each = keys.map { (property, key) -> setClipKey(clipId, property, key.at, key.value, ease) }
        return each.singleOrNull() ?: batch(each)
    }

    /** Every key of one property taken off; the number it is set to is what is left. */
    fun clearClipKeys(clipId: String, property: String) =
        op("clearClipKeys").put("clipId", clipId).put("property", property)

    fun clearClipKey(clipId: String, property: String, at: Double) =
        op("clearClipKey").put("clipId", clipId).put("property", property).put("at", at)

    /** What fills the frame behind the lowest picture: `{"kind":"none"}`, `{"kind":"blur","amount":..}`, `{"kind":"color","color":"#rrggbb"}`. */
    fun setTimelineBackground(timelineId: String, background: JSONObject) =
        op("setTimelineBackground").put("timelineId", timelineId).put("background", background)

    /** Clips to new starts and lanes in one undo step: `{"op":"moveClips","moves":[{clipId,start,trackId}]}`. */
    fun moveClips(moves: List<Triple<String, Double, String>>) = op("moveClips").put(
        "moves",
        JSONArray().apply {
            moves.forEach { (clip, start, track) -> put(JSONObject().put("clipId", clip).put("start", start).put("trackId", track)) }
        },
    )

    /** Clips onto a lane made for them, on top unless [bottom]: the lane and the move are one undo step. */
    fun moveClipsToNewTrack(moves: List<Pair<String, Double>>, bottom: Boolean) = op("moveClipsToNewTrack").put(
        "moves",
        JSONArray().apply { moves.forEach { (clip, start) -> put(JSONObject().put("clipId", clip).put("start", start)) } },
    ).put("bottom", bottom)

    /** A new lane, on top of the others unless [bottom]. */
    fun addTrack(bottom: Boolean) = op("addTrack").put("bottom", bottom)

    /** A file made a template's slot, or back. */
    fun setMediaPlaceholder(mediaId: String, placeholder: Boolean) =
        op("setMediaPlaceholder").put("mediaId", mediaId).put("placeholder", placeholder)

    /** A transition as a clip of its own over the lanes beneath it. */
    fun addTransitionClip(transitionId: String, name: String, start: Double, duration: Double? = null, trackId: String? = null) =
        op("addTransitionClip").put("transitionId", transitionId).put("name", name).put("start", start)
            .put("trackId", trackId ?: JSONObject.NULL).apply { if (duration != null) put("duration", duration) }

    /** A whole chain as `updateClip` replaces it: [field] is "videoEffects" or "filters". */
    fun setChain(clipId: String, field: String, chain: List<JSONObject>) =
        updateClip(clipId, JSONObject().put(field, JSONArray().apply { chain.forEach { put(it) } }))

    fun batch(commands: List<JSONObject>) = op("batch").put("commands", JSONArray().apply { commands.forEach { put(it) } })

    /** A title's style: the document's `TextStyle`; fields left out take its defaults. */
    fun textStyle(content: String, fontSize: Double, color: String, base: JSONObject? = null, fontWeight: Double? = null): JSONObject =
        JSONObject(base?.toString() ?: "{}").put("content", content).put("fontSize", fontSize).put("color", color)
            .apply { if (fontWeight != null) put("fontWeight", fontWeight) }
}
