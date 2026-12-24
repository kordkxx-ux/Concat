// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONArray
import org.json.JSONObject

/** Smart Reframe: which clips it is for, and the engine's `reframe` action. */
object Reframe {
    /** Turned, now or by keys: the engine follows people only in an upright picture. */
    fun turned(clip: Clip): Boolean = clip.rotation != 0.0 || clip.tracks["rotation"].orEmpty().isNotEmpty()

    /**
     * The videos it is asked for: the [selected] one, or the one at
     * [position] when none is; with [everywhere] every one that is not made
     * smaller than the frame, which is a picture laid over another.
     */
    fun clips(view: ProjectView, selected: String?, position: Double, everywhere: Boolean): List<Clip> {
        val videos = view.clips.filter { it.kind == ClipKind.Video }
        if (everywhere) return videos.filter { it.scale > 0.999 || it.tracks["scale"].orEmpty().isNotEmpty() }
        if (selected != null) return videos.filter { it.id == selected }
        return videos.filter { position >= it.start && position < it.end }.take(1)
    }

    /** How far along the whole look is, [fraction] of the way through clip [index] of [count]. */
    fun along(index: Int, count: Int, fraction: Float): Float = ((index + fraction.coerceIn(0f, 1f)) / count.coerceAtLeast(1)).coerceIn(0f, 1f)

    /** The one action that gives the timeline its frame and every clip its crop. */
    fun action(clips: List<String>, width: Int, height: Int): JSONObject =
        JSONObject().put("do", "reframe").put("clips", JSONArray(clips)).put("width", width).put("height", height)
}
