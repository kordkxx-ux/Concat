// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.graphics.Bitmap
import android.util.Log
import app.concat.editor.R
import app.concat.editor.api.AutoColour
import app.concat.editor.api.Clip
import app.concat.editor.api.Commands
import app.concat.editor.api.Glance
import app.concat.editor.api.Loudness
import app.concat.editor.api.ProjectView
import app.concat.editor.api.SoundStyle
import app.concat.editor.api.SoundStyles
import app.concat.editor.api.Sounding
import java.io.IOException
import java.util.UUID
import kotlin.math.sqrt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import org.json.JSONObject

/*
 * The edits that look or listen before they change anything: colour put
 * right, clips brought to one look, sound brought to one loudness. Each is
 * one undo step whatever it took.
 */

/** The pixels of a small frame, read off the main thread. */
private suspend fun Bitmap.glance(): Glance = withContext(Dispatchers.Default) {
    val pixels = IntArray(width * height)
    getPixels(pixels, 0, width, 0, 0, width, height)
    Glance(pixels, width, height)
}

/** The frame at the playhead small enough to count, for the scopes; null when there is none to be had. */
internal suspend fun EditorViewModel.glance(at: Double = position): Glance? = try {
    val view = ui.value.view
    // About fifteen thousand pixels whichever way the picture stands.
    frameAt(at, sqrt(15_000.0 * (view?.height ?: 16) / (view?.width ?: 9).coerceAtLeast(1)).toInt().coerceIn(64, 400))?.glance()
} catch (error: CancellationException) {
    throw error
} catch (error: Exception) {
    Log.w("concat", "no frame to measure", error)
    null
}

/**
 * Runs [work] with the links of packages [without] off [clips], and its
 * answer as the chains they get, all one undo step. Should it fail, the
 * clips are as they were.
 */
private suspend fun EditorViewModel.bared(clips: List<Clip>, without: Set<String>, work: suspend () -> List<JSONObject>): ProjectView {
    val gesture = "measure-${UUID.randomUUID()}"
    suspend fun send(commands: List<JSONObject>) = apply(if (commands.size == 1) commands[0] else Commands.batch(commands), gesture)
    val worn = clips.filter { clip -> clip.videoEffects.any { it.id in without } }
    if (worn.isNotEmpty()) send(worn.map { clip -> Commands.setChain(clip.id, "videoEffects", clip.videoEffects.filter { it.id !in without }.map { it.raw }) })
    try {
        return send(work())
    } catch (error: Throwable) {
        if (worn.isNotEmpty()) withContext(NonCancellable) { send(worn.map { clip -> Commands.setChain(clip.id, "videoEffects", clip.videoEffects.map { it.raw }) }) }
        throw error
    }
}

/** What auto colour sets, and so what it takes the place of; curves, wheels and the rest of the panel stay. */
private val AUTO = setOf("exposure", "brightness", "contrast", "highlights", "shadows", "whites", "blacks", "saturation", "temperature", "tint")

/** Light, contrast and white balance put right by the clip's own frame; [everywhere] for each clip of its track by its own. */
internal fun EditorViewModel.autoColour(everywhere: Boolean) {
    val clips = pictures(everywhere)
    if (clips.isEmpty()) return say(t(R.string.phoneEditor_selectClipFirst))
    edit(t(R.string.phoneColour_auto)) {
        var found = 0
        val after = bared(clips, setOf(ADJUST)) {
            clips.map { clip ->
                val knobs = frameAt(if (everywhere) clip.start + clip.duration / 2 else within(clip), 180)?.glance()?.let { AutoColour.of(it) }.orEmpty()
                if (knobs.isNotEmpty()) found++
                val kept = clip.videoEffects.firstOrNull { it.id == ADJUST }?.params.orEmpty().filterKeys { it !in AUTO || knobs.isEmpty() }
                val params = JSONObject()
                (kept + knobs).forEach { (key, value) -> params.put(key, value) }
                val rest = clip.videoEffects.filter { it.id != ADJUST }.map { it.raw }
                Commands.setChain(clip.id, "videoEffects", if (params.length() == 0) rest else graded(rest, again(clip, ADJUST, params)))
            }
        }
        say(if (found == 0) t(R.string.phoneColour_autoNone) else t(R.string.phoneColour_autoDone, found))
        after
    }
}

/** [link] of [ADJUST] put where the panel's own would go: under everything but the match to another picture. */
private fun graded(rest: List<JSONObject>, link: JSONObject): List<JSONObject> {
    val at = rest.indexOfLast { it.optString("id") == MATCH } + 1
    return rest.take(at) + link + rest.drop(at)
}

/** Every other clip of the chosen one's track brought to its colour, each from its own frame. */
internal fun EditorViewModel.matchOthers() {
    val clip = pictures(false).firstOrNull() ?: return say(t(R.string.phoneEditor_selectClipFirst))
    select(clip.id)
    val others = pictures(true).filter { it.id != clip.id }
    if (others.isEmpty()) return say(t(R.string.phoneLibrary_onlyClip))
    edit(t(R.string.phoneColour_match)) {
        val wanted = frameAt(within(clip), 240)?.let(ColourStats::of) ?: throw IOException(t(R.string.phoneJobs_didNotWork))
        val after = bared(others, setOf(MATCH)) {
            others.map { other ->
                val now = frameAt(other.start + other.duration / 2, 240)?.let(ColourStats::of) ?: throw IOException(t(R.string.phoneJobs_didNotWork))
                Commands.setChain(other.id, "videoEffects", listOf(again(other, MATCH, now.to(wanted))) + other.videoEffects.filter { it.id != MATCH }.map { it.raw })
            }
        }
        say(t(R.string.phoneColour_matched, others.size))
        after
    }
}

/** The knobs of several of the clip's links at once, one undo step; a link left with none is taken off. */
internal fun EditorViewModel.setKnobs(clipId: String, knobs: Map<String, Map<String, Double>>) = edit(t(R.string.phoneCommon_reset)) {
    // Read once the moves before it are in: the clip on the screen may be a move behind.
    val clip = ui.value.view?.clip(clipId)
    val chain = clip?.videoEffects?.mapNotNull { link ->
        val left = knobs[link.id] ?: return@mapNotNull link.raw
        if (left.isEmpty() && link.keys.isEmpty()) return@mapNotNull null
        JSONObject(link.raw.toString()).put("params", JSONObject().apply { left.forEach { (key, value) -> put(key, value) } })
    }
    chain?.let { apply(Commands.setChain(clipId, "videoEffects", it)) }
}

// -- sound --

/** The clips a sound tool is for: the chosen one, or [everywhere] every one with sound on its track. */
private fun EditorViewModel.sounding(everywhere: Boolean): List<Clip> {
    val view = ui.value.view ?: return emptyList()
    val clip = view.clip(ui.value.selected)?.takeIf { it.hasSound } ?: return emptyList()
    return if (everywhere) Sounding.row(view, clip) else listOf(clip)
}

/** A ready sound put on, or for null taken off. */
internal fun EditorViewModel.wearSound(style: SoundStyle?, everywhere: Boolean) {
    val commands = sounding(everywhere).flatMap { SoundStyles.wear(it, style) }
    if (commands.isEmpty()) return
    edit(t(R.string.phoneSound_styles)) { apply(if (commands.size == 1) commands[0] else Commands.batch(commands)) }
}

/** The clip's own link of sound effect [id] set, or with no [link] taken off: one undo step, since the sound is worked out anew for each. */
internal fun EditorViewModel.setSound(clip: Clip, id: String, name: String, link: JSONObject?) {
    val chain = clip.filters.map { it.raw }.toMutableList()
    val at = chain.indexOfFirst { it.optString("id") == id }
    when {
        link == null -> if (at >= 0) chain.removeAt(at) else return
        at >= 0 -> chain[at] = link
        else -> chain += link
    }
    edit(name) { apply(Commands.setChain(clip.id, "filters", chain)) }
}

/** Clips brought to [wanted] LUFS by their volume, as loud as their peaks let them. */
internal fun EditorViewModel.levelSound(wanted: Double, everywhere: Boolean) {
    val clips = sounding(everywhere)
    if (clips.isEmpty()) return
    edit(t(R.string.phoneSound_level)) {
        val heard = api.clipsLoudness(path, clips.map { it.id }).associateBy { it.clipId }
        val commands = clips.flatMap { clip -> heard[clip.id]?.let { Loudness.turn(clip, it, wanted) }.orEmpty() }
        // Held back by its peaks, or by silence: said, so nobody wonders.
        val short = clips.count { clip -> heard[clip.id]?.let { one -> one.lufs != null && (one.gainTo(wanted) ?: 1.0).let { one.lufs + 20 * kotlin.math.log10(it) } < wanted - 0.5 } == true }
        say(if (short > 0) t(R.string.phoneSound_levelShort) else t(R.string.phoneSound_levelDone))
        if (commands.isEmpty()) null else apply(if (commands.size == 1) commands[0] else Commands.batch(commands))
    }
}

/** How loud the clip is heard now; null when it could not be measured. */
internal suspend fun EditorViewModel.loudnessOf(clip: Clip): Loudness? = try {
    api.clipsLoudness(path, listOf(clip.id)).firstOrNull()
} catch (error: CancellationException) {
    throw error
} catch (error: Exception) {
    Log.w("concat", "loudness was not measured", error)
    null
}
