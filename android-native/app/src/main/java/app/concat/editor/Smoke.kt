// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor

import android.util.Log
import app.concat.editor.api.AppliedEffect
import app.concat.editor.api.CaptionEdits
import app.concat.editor.api.CaptionSegment
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.ClipMask
import app.concat.editor.api.Commands
import app.concat.editor.api.Drums
import app.concat.editor.api.Hearing
import app.concat.editor.api.KeyEase
import app.concat.editor.api.MaskNumber
import app.concat.editor.api.PauseLength
import app.concat.editor.api.React
import app.concat.editor.api.Reframe
import app.concat.editor.api.TRICKS
import app.concat.editor.api.Steady
import app.concat.editor.api.captions
import app.concat.editor.api.captionsEdit
import app.concat.editor.api.transcript
import app.concat.editor.api.transcriptFind
import app.concat.editor.export.ExportChoice
import app.concat.editor.export.ExportCodec
import app.concat.editor.export.ExportKind
import app.concat.editor.export.ExportQuality
import app.concat.editor.export.ExportTarget
import app.concat.editor.export.ExportState
import app.concat.editor.ui.editor.Ramps
import java.io.File
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject

/**
 * The export CI's emulators drive (scripts/ci/smoke-android.sh --export):
 * only in a build made with `-Psmoke=true`, and only when a clip named
 * `smoke-export.*` waits in the app's files folder or its media folder.
 * It makes a project, imports the clip, puts it on the timeline and exports
 * it through the same calls the screens make, then says how it ended in
 * the log under the tag the script reads.
 */
object Smoke {
    private const val TAG = "concat"
    private var ran = false

    /** The project and the tool the activity is to open; none closes the editor. */
    val show = MutableStateFlow<Pair<String, String>?>(null)

    /** Whether the activity is to hold the screen on its side. */
    val sideways = MutableStateFlow(false)

    /** Once a process, from the activity's first start. */
    fun run(app: ConcatApplication) {
        if (!BuildConfig.SMOKE || ran) return
        ran = true
        // Asking for the files folder makes it, which the script waits for.
        val files = app.getExternalFilesDir(null)
        val folders = listOfNotNull(files, app.externalMediaDirs.firstOrNull())
        val clip = folders.firstNotNullOfOrNull { folder ->
            folder.listFiles()?.firstOrNull { it.isFile && it.nameWithoutExtension == "smoke-export" }
        }
        if (clip == null) {
            Log.i(TAG, "smoke: no smoke-export clip in ${folders.joinToString()}; an ordinary launch")
            return
        }
        app.scope.launch {
            try {
                Log.i(TAG, "smoke: exporting ${clip.absolutePath}")
                SmokeStorage.run(app, clip)
                File(app.projectsDir, "smoke").deleteRecursively()
                val path = app.api.createProject(app.projectsDir.absolutePath, "smoke", 1080, 1920, 30)
                val imported = app.api.import(path, clip.absolutePath)
                val media = imported.media.firstOrNull { it.path == clip.absolutePath } ?: imported.media.first()
                val placed = app.api.apply(path, Commands.addClipsInSequence(listOf(media.id), 0.0))
                // OverFlow's own effects, drawn on the way.
                val clipId = placed.clips.first().id
                val effects = listOf("overflow.block-glitch", "overflow.shake-in", "overflow.dream-glow", "overflow.card", "overflow.cube", "overflow.grid")
                app.api.apply(path, Commands.setChain(clipId, "videoEffects", effects.map(AppliedEffect::fresh)))
                app.api.clipsShapeSpeed(path, listOf(clipId), Ramps.velocity)
                copies(app, path, placed.clips.first())
                app.api.save(path)
                app.exports.start(path, "smoke", 1080, 1920, ExportChoice(720, null, ExportQuality.Smaller)).getOrThrow()
                when (val end = app.exports.state.first { it is ExportState.Done || it is ExportState.Failed }) {
                    is ExportState.Done -> {
                        formats(app, path)
                        nod(app, path, clipId)
                        // The clip is black all through: a title says in the pictures that the preview draws.
                        app.api.apply(path, Commands.addTextClip(0.0, Commands.textStyle("OverFlow", 0.12, "#ffb020")))
                        panels(app, path)
                        light(app, end)
                        Log.i(TAG, "smoke: export finished: ${end.file} (${end.bytes} bytes)")
                    }
                    is ExportState.Failed -> Log.e(TAG, "smoke: the export run failed: ${end.message}")
                    else -> Unit
                }
            } catch (error: Exception) {
                Log.e(TAG, "smoke: the export run failed: ${error.message}", error)
            }
        }
    }

    /**
     * What this device's encoders say they write, and the other files an
     * export makes: a frame, a GIF, and a video in HEVC with leave to fall
     * back, asked for all at once so that they wait for each other. A tenth
     * of a second each, since an emulator draws two frames in five seconds.
     * Said, never a failure of the run.
     */
    private suspend fun formats(app: ConcatApplication, path: String) {
        try {
            var codecs = app.exports.codecs(720, 1280, 30)
            withTimeoutOrNull(20_000) {
                while (!codecs.ready) {
                    delay(500)
                    codecs = app.exports.codecs(720, 1280, 30)
                }
            }
            Log.i(TAG, "smoke: note: codecs: $codecs")
            app.exports.dismiss()
            val small = ExportChoice(480, null, ExportQuality.Smaller)
            for (choice in listOf(small.copy(kind = ExportKind.Frame), small.copy(kind = ExportKind.Gif, gifSide = 320), small.copy(codec = ExportCodec.Hevc))) {
                app.exports.start(path, "smoke", 1080, 1920, choice, span = 0.2..0.3, at = 0.2).getOrThrow()
            }
            val ended = withTimeoutOrNull(90_000) { app.exports.items.first { items -> items.size == 3 && items.all { it.phase.ended } } }
            for (item in ended ?: app.exports.items.value) Log.i(TAG, "smoke: note: ${item.kind} ended in ${item.phase}, h264 instead: ${item.fellBack}")
            if (ended == null) app.exports.items.value.filter { !it.phase.ended }.forEach { app.exports.cancel(it.job) }
        } catch (error: Exception) {
            Log.w(TAG, "smoke: note: the other formats did not work: ${error.message}")
        } finally {
            app.exports.lastChoice = ExportChoice(1080, null, ExportQuality.Recommended)
        }
    }

    /**
     * The bridge on a real device: the clip looked through for heads, and a
     * head bump put on it by hand, which the screens after this show. Said,
     * never a failure of the run.
     */
    private suspend fun nod(app: ConcatApplication, path: String, clipId: String) {
        try {
            val begun = System.currentTimeMillis()
            coroutineScope {
                val ended = async(start = CoroutineStart.UNDISPATCHED) { withTimeoutOrNull(60_000) { app.api.rawEvents.first { it.optString("event") in setOf("heads.done", "heads.failed") } } }
                app.api.clipsHeads(path, clipId)
                val event = ended.await()
                Log.i(TAG, "smoke: note: heads ended in ${event?.optString("event")} after ${System.currentTimeMillis() - begun} ms: ${event?.optJSONArray("heads") ?: event?.optJSONObject("error")}")
            }
            val framed = app.api.bridgeRun(path, JSONArray().put(Reframe.action(listOf(clipId), 1080, 1920)))
            Log.i(TAG, "smoke: note: reframe: $framed")
            app.api.apply(path, Commands.setChain(clipId, "videoEffects", emptyList()))
            val place = JSONObject().put("x", 0.5).put("y", 0.4).put("size", 0.35)
            val report = app.api.bridgeRun(path, JSONArray().put(JSONObject().put("do", "head_bump").put("clip", clipId).put("preset", "aggressive_mixtape").put("place", place)).put(JSONObject().put("do", "motion_blur")))
            Log.i(TAG, "smoke: note: head bump: $report")
            val whole = app.api.get(path).clip(clipId)
            if (whole != null && whole.duration > 0.8) {
                val cut = app.api.bridgeRun(path, JSONArray().put(JSONObject().put("do", "split_clip").put("clip", clipId).put("times", JSONArray().put(whole.start + whole.duration / 2))))
                val second = cut.optJSONArray("actions")?.optJSONObject(0)?.optJSONArray("clips")?.optString(0)
                val layers = app.api.bridgeRun(path, JSONArray().put(JSONObject().put("do", "cutout_in").put("clip", second).put("seconds", 0.3)).put(JSONObject().put("do", "duplicate_over").put("clip", clipId).put("cutout", false)))
                Log.i(TAG, "smoke: note: layers: $layers")
            }
            // Only asked for: measuring it is the editor's to do, once it opens.
            app.api.apply(path, Commands.setClipStabilize(clipId, Steady()))
            // Two keyframes, for the curve between them to be shown.
            app.api.apply(path, Commands.batch(listOf(0.0 to 1.0, 1.0 to 1.4).map { (at, scale) -> Commands.setClipKey(clipId, "scale", at, scale, KeyEase.OVERSHOOT) }))
            // A soft oval that cuts nothing, for its handles to be shown on the preview.
            val oval = ClipMask.of("circle").set(mapOf(MaskNumber.Feather to 0.3), 0.0, 0.0).with { put("mode", "none").put("name", ClipMask.AREA) }
            app.api.apply(path, Commands.updateClip(clipId, JSONObject().put("masks", JSONArray().put(oval.raw))))
            // A title in a font with Russian letters, for the text studio.
            app.api.apply(path, Commands.addTextClip(0.0, JSONObject().put("content", "Качаем бит").put("fontFamily", "Russo One").put("fontSize", 0.06).put("strokeWidth", 0.004)))
            app.api.save(path)
        } catch (error: Exception) {
            Log.w(TAG, "smoke: note: the head bump did not work: ${error.message}")
        }
    }

    /**
     * Each of OverFlow's screens up for a moment: one that cannot be drawn
     * takes the app down with it. The script takes a picture at each line.
     */
    private suspend fun panels(app: ConcatApplication, path: String) {
        spoken(app, path)
        for (tool in listOf("transform", "curve", "library", "presets", "layer", "transitions", "colour", "curves", "wheels", "mixer", "cutout", "headbump", "mixtape", "football", "repeat", "livephoto", "clones", "collage", "doodle", "versions", "motionblur", "reframe", "sounds", "voice", "volume", "soundstyles", "equalizer", "process", "duck", "track", "stabilize", "mask", "brush", "beats", "ai", "critic", "script", "captionlist", "remap", "hits", "speed", "text", "export.line", "export", "export.own", "before", "editor", "marks", "react", "export.gif", "pick", "rig", "camera", "ai.plan", "ai.done")) {
            if (tool == "marks") song(app, path)
            if (tool == "react") struck(app, path)
            // The line as the exports before left it, then the settings three
            // ways; the GIF's after the song, which makes the edit long
            // enough to be offered a part of.
            when (tool) {
                "export" -> {
                    app.exports.dismiss()
                    app.exports.lastChoice = ExportChoice(1080, null, ExportQuality.Recommended, target = ExportTarget.TikTok)
                }
                "export.own" -> app.exports.lastChoice = ExportChoice(1080, null, ExportQuality.Recommended, mbps = 12)
                "export.gif" -> app.exports.lastChoice = ExportChoice(1080, null, ExportQuality.Recommended, kind = ExportKind.Gif)
            }
            show.value = path to tool
            delay(3_500)
            Log.i(TAG, "smoke: shot: $tool")
            delay(4_000)
            if (tool == "stabilize") Log.i(TAG, "smoke: note: stabilized: ${runCatching { app.api.stabilizeStatus(path) }}")
        }
        shapes(path)
        for (page in listOf("settings", "settings.Ai", "settings.Look", "settings.Editing", "settings.Tools", "settings.Storage")) {
            show.value = "" to page
            delay(2_000)
            Log.i(TAG, "smoke: shot: $page")
            delay(4_000)
        }
        show.value = null
        delay(1_000)
    }

    /**
     * The same screens on other screens: a phone on its side, and a tablet
     * both ways, which the script makes of this one at its line.
     */
    private suspend fun shapes(path: String) {
        suspend fun shot(name: String, tool: String) {
            show.value = (if (tool == "home" || tool.startsWith("settings")) "" else path) to tool
            delay(3_500)
            Log.i(TAG, "smoke: shot: $name")
            delay(4_000)
        }
        shot("full", "full")
        // Turned with no preview up, so each picture is of a screen that came to rest.
        shot("home", "home")
        sideways.value = true
        delay(4_000)
        for (tool in listOf("editor", "transform", "library", "mixtape", "export", "home", "settings")) shot("side.$tool", tool)
        Log.i(TAG, "smoke: size: 1600x2560 320")
        delay(8_000)
        for (tool in listOf("editor", "transform", "library", "home")) shot("tablet.side.$tool", tool)
        sideways.value = false
        for (tool in listOf("editor", "mixtape")) shot("tablet.$tool", tool)
        show.value = "" to "home"
        delay(2_000)
        Log.i(TAG, "smoke: size: reset reset")
        delay(8_000)
    }

    /**
     * The clip listened to for its pauses, and two captions over it with a
     * keyword, for the text's two screens to show: said, never a failure of
     * the run. The words need a model, which the run does not download.
     */
    private suspend fun spoken(app: ConcatApplication, path: String) {
        try {
            coroutineScope {
                val ended = async(start = CoroutineStart.UNDISPATCHED) { withTimeoutOrNull(60_000) { app.api.rawEvents.first { it.optString("event") in setOf("transcript.done", "transcript.failed") } } }
                app.api.transcriptFind(path, Hearing())
                val event = ended.await()
                val script = app.api.transcript(path, Hearing(), PauseLength(0.2, 0.05))
                Log.i(TAG, "smoke: note: the sound ended in ${event?.optString("event")} ${event?.optJSONObject("error") ?: ""}: known ${script.soundKnown}, ${script.pauses.count} pauses")
            }
            val clip = app.api.get(path).clips.first { it.kind.hasSound }
            val from = clip.sourceStart
            val half = clip.duration * clip.speed / 2
            val said = listOf(CaptionSegment(from, from + half, "Cut the words"), CaptionSegment(from + half, from + half * 2, "and the video goes"))
            app.api.captionsPlace(path, clip.id, said, "bottom", "medium", "concat.classic", null)
            val first = app.api.captions(path).first()
            val (_, replaced) = app.api.captionsEdit(path, CaptionEdits.mark(first, 2, true, "#ffe14d") + CaptionEdits.replace("video", "picture", matchCase = false, wholeWord = true))
            Log.i(TAG, "smoke: note: captions: ${app.api.captions(path)}, $replaced replaced")
            app.api.save(path)
        } catch (error: Exception) {
            Log.w(TAG, "smoke: note: the text of the video did not work: ${error.message}")
        }
    }

    /**
     * A song under the picture, its beats marked, with two marks of the
     * person's own and the top lane hidden: what the timeline
     * shows of all that. The song is a kick and a snare in turn, one every half
     * second.
     */
    private suspend fun song(app: ConcatApplication, path: String) {
        try {
            val rate = 22_050
            val sound = java.nio.ByteBuffer.allocate(44 + rate * 12 * 2).order(java.nio.ByteOrder.LITTLE_ENDIAN)
            sound.put("RIFF".toByteArray()).putInt(36 + rate * 12 * 2).put("WAVEfmt ".toByteArray()).putInt(16)
                .putShort(1).putShort(1).putInt(rate).putInt(rate * 2).putShort(2).putShort(16).put("data".toByteArray()).putInt(rate * 12 * 2)
            val noise = kotlin.random.Random(7)
            for (i in 0 until rate * 12) {
                val into = (i % (rate / 2)) / rate.toDouble()
                val beat = i / (rate / 2) % 4
                val sounded = if (beat % 2 == 0) {
                    // A kick: a low tone that falls.
                    kotlin.math.sin(2 * Math.PI * (50 * into + 4 * (1 - kotlin.math.exp(-into * 30)))) * kotlin.math.exp(-into * 12)
                } else {
                    // A snare: noise over a short body.
                    (noise.nextDouble(-1.0, 1.0) * 0.8 + kotlin.math.sin(2 * Math.PI * 190 * into) * 0.4) * kotlin.math.exp(-into * 18)
                }
                sound.putShort((sounded * (if (beat == 0) 30_000 else 24_000)).toInt().coerceIn(-32_000, 32_000).toShort())
            }
            val file = File(app.filesDir, "smoke-song.wav").apply { writeBytes(sound.array()) }
            val media = app.api.import(path, file.absolutePath).media.first { it.path == file.absolutePath }
            app.api.apply(path, Commands.addClipsInSequence(listOf(media.id), 0.0))
            app.api.apply(path, Commands.setMediaBeats(media.id, "zoom"))
            app.api.apply(path, Commands.addMarker(0.5, "drop", "#ff6b8b"))
            app.api.apply(path, Commands.addMarker(1.6))
            val top = app.api.get(path).tracks.last().id
            val view = app.api.apply(path, Commands.setTrackFlag(top, "visible", false))
            app.api.save(path)
            Log.i(TAG, "smoke: note: song: ${view.markers.size} marks, beats ${view.media.first { it.id == media.id }.beats}, top lane shown: ${view.tracks.last().visible}")
        } catch (error: Exception) {
            Log.w(TAG, "smoke: note: the song did not work: ${error.message}")
        }
    }

    /**
     * The first picture under the song's drums, as the panel's one tap does
     * it: listened to, then its size on the kick and a flash on the snare.
     * Said, never a failure of the run.
     */
    private suspend fun struck(app: ConcatApplication, path: String) {
        try {
            val view = app.api.get(path)
            val song = view.clips.first { it.kind == ClipKind.Audio }
            val clip = view.clips.first { it.kind == ClipKind.Video && it.start < song.end }
            val event = coroutineScope {
                val ended = async(start = CoroutineStart.UNDISPATCHED) { withTimeoutOrNull(60_000) { app.api.rawEvents.first { it.optString("event") in setOf("hits.done", "hits.failed") } } }
                app.api.hitsFind(path, song.id)
                ended.await()
            }
            val drums = Drums.from(event ?: JSONObject())
            for (trick in TRICKS.filter { it.name == "Zoom" || it.name == "Flash" }) {
                val report = app.api.bridgeRun(path, React.actions(listOf(app.api.get(path).clip(clip.id)!!), trick.tied, song.id, trick.ask, trick.with))
                Log.i(TAG, "smoke: note: ${trick.name} on ${drums.kicks.size} kicks and ${drums.snares.size} snares: $report, ${React.keysOf(app.api.get(path).clip(clip.id)!!, trick.tied).size} keys")
            }
            // The panel opens knowing whose hits the timeline shows.
            app.getSharedPreferences("drums", android.content.Context.MODE_PRIVATE).edit().putStringSet(path, setOf(song.mediaId)).apply()
            app.api.save(path)
        } catch (error: Exception) {
            Log.w(TAG, "smoke: note: the drums did not work: ${error.message}")
        }
    }

    /**
     * The light copy of a video on a real device, made while the editor
     * shows it, and gone when it is cleared: said, never a failure of the
     * run. The export is the video: the clip itself is a few pixels wide.
     */
    private suspend fun light(app: ConcatApplication, export: ExportState.Done) {
        val video = File(app.cacheDir, "smoke-light.mp4")
        try {
            // An export that is in the gallery is not kept in the app.
            val from = export.published?.let { app.contentResolver.openInputStream(it) } ?: export.file.inputStream()
            from.use { input -> video.outputStream().use { input.copyTo(it) } }
            File(app.projectsDir, "smoke-light").deleteRecursively()
            val path = app.api.createProject(app.projectsDir.absolutePath, "smoke-light", 1080, 1920, 30)
            val media = app.api.import(path, video.absolutePath).media.first()
            app.api.apply(path, Commands.addClipsInSequence(listOf(media.id), 0.0))
            app.api.save(path)
            show.value = path to "editor"
            val begun = System.currentTimeMillis()
            val kept = withTimeoutOrNull(40_000) {
                var bytes = 0L
                while (bytes == 0L) {
                    delay(500)
                    // One still being written is a ".part.mp4".
                    val files = File(path, "cache/proxy").listFiles().orEmpty()
                    if (files.isNotEmpty() && files.none { ".part." in it.name }) bytes = app.api.engine.copiesKept(path)
                }
                bytes
            }
            Log.i(TAG, "smoke: note: light copy: ${kept ?: "none"} bytes of ${video.length()} after ${System.currentTimeMillis() - begun} ms")
            show.value = null
            delay(2_000)
            Log.i(TAG, "smoke: note: light copies cleared: ${app.api.engine.clearCopies(path)} bytes, ${app.api.engine.copiesKept(path)} left")
        } catch (error: Exception) {
            Log.w(TAG, "smoke: note: the light copy did not work: ${error.message}")
        } finally {
            video.delete()
        }
    }

    /**
     * What the phone's own encoder makes of a copy with the frames between
     * its frames, and of a reverse: said, never a failure of the run. A
     * short piece of the clip, put back after.
     */
    private suspend fun copies(app: ConcatApplication, path: String, clip: Clip) {
        suspend fun ends(prefix: String, within: Long = 60_000, start: suspend () -> String): JSONObject? = coroutineScope {
            val ended = async(start = CoroutineStart.UNDISPATCHED) { withTimeoutOrNull(within) { app.api.rawEvents.first { it.optString("event").startsWith("$prefix.") && !it.optString("event").endsWith(".progress") } } }
            start()
            ended.await()
        }
        var edits = 0
        try {
            if (clip.duration > 0.5) {
                app.api.apply(path, Commands.trimClip(clip.id, "end", 0.4 - clip.duration, false))
                edits += 1
            }
            val turned = ends("reverse") { app.api.clipsReverse(path, clip.id) }
            Log.i(TAG, "smoke: note: reverse ended in ${turned?.optString("event")} ${turned?.optJSONObject("error") ?: ""}")
            if (turned?.optString("event") == "reverse.done") {
                val view = app.api.clipsBoomerang(path, turned, Ramps.fastSlow, Ramps.slowFast)
                edits += 1
                Log.i(TAG, "smoke: note: there and back in ${view.clips.size} clips, ${view.duration} s")
            }
            val smooth = ends("smooth") { app.api.clipsSmooth(path, clip.id) }
            Log.i(TAG, "smoke: note: smooth ended in ${smooth?.optString("event")} ${smooth?.optJSONObject("error") ?: ""}")
            if (smooth?.optString("event") == "smooth.done") {
                val view = app.api.clipsUseSmooth(path, smooth)
                edits += 1
                Log.i(TAG, "smoke: note: smooth shown: ${view.clip(clip.id)?.smooth}")
            }
            val lifted = app.api.clipsSeparate(path, listOf(clip.id), "person", JSONArray().put(JSONObject().put("package", "overflow.outline").put("params", JSONObject())), JSONArray())
            edits += 1
            Log.i(TAG, "smoke: note: a cutout above: ${lifted.clips.any { it.cutout }}, ${lifted.clips.size} clips")
            val masks = ends("cutout", 240_000) { app.api.cutoutPrepare(path) }
            Log.i(TAG, "smoke: note: cutout ended in ${masks?.optString("event")} ${masks?.optJSONObject("error") ?: ""}")
        } catch (error: Exception) {
            Log.w(TAG, "smoke: note: copies failed: ${error.message}")
        }
        repeat(edits) { app.api.undo(path) }
    }
}
