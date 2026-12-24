// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONObject

/** How a clip's shake is taken out: the document's `stabilize`. */
data class Steady(
    /** How much of the camera's movement is smoothed away, 0 to 1. */
    val smoothness: Double = 0.5,
    /** How far the picture may be enlarged to hide its moving edges; 1 is not at all. */
    val maxZoom: Double = 1.2,
    /** The frame held completely still. */
    val tripod: Boolean = false,
    val keepRotation: Boolean = false,
) {
    fun json(): JSONObject =
        JSONObject().put("smoothness", smoothness).put("maxZoom", maxZoom).put("tripod", tripod).put("keepRotation", keepRotation)

    companion object {
        /** The most the picture may be enlarged, as on the desktop. */
        const val MOST_ZOOM = 1.5

        fun from(json: JSONObject?): Steady? {
            if (json == null) return null
            val usual = Steady()
            return Steady(
                json.optDouble("smoothness", usual.smoothness),
                json.optDouble("maxZoom", usual.maxZoom),
                json.optBoolean("tripod"),
                json.optBoolean("keepRotation"),
            )
        }
    }
}

/** How one stabilized clip stands: a line of `stabilize.status`. */
data class SteadyClip(
    val clipId: String,
    /** Its shake is known, so it shows steadied. */
    val measured: Boolean,
    /** Left alone because the app closed while it was being measured. */
    val skipped: Boolean = false,
    /** How far it is enlarged, and how far it would have to be for no moment to be steadied less. */
    val zoom: Double? = null,
    val needed: Double? = null,
) {
    /** Some moments keep part of their shake: hiding their edges takes more than the clip may be enlarged. */
    val eased get() = zoom != null && needed != null && percent(needed) > percent(zoom)

    companion object {
        fun list(status: JSONObject): List<SteadyClip> = status.optJSONArray("clips")?.objects().orEmpty().map {
            SteadyClip(
                clipId = it.optString("clipId"),
                measured = it.optBoolean("measured"),
                skipped = it.optBoolean("skipped"),
                zoom = it.optDouble("zoom").takeUnless(Double::isNaN),
                needed = it.optDouble("needed").takeUnless(Double::isNaN),
            )
        }

        fun percent(zoom: Double): Int = Math.round(zoom * 100).toInt()
    }
}

/** What of an edit decides which shake has to be measured, and how it is shown. */
object Steadies {
    /** The stabilized clips, each cut down to what [SteadyClip] depends on: a clip moved or coloured is the same. */
    fun asked(view: ProjectView?): List<Any> = view?.clips.orEmpty().filter { it.steady != null }.map {
        listOf(it.id, it.mediaId, it.sourceStart, it.duration, it.speed, it.speedCurve, it.steady)
    }

    /** The clips still to be measured; those the app once closed on only with [retry]. */
    fun wanted(clips: List<SteadyClip>, retry: Boolean): Set<String> =
        clips.filter { !it.measured && (retry || !it.skipped) }.map { it.clipId }.toSet()
}
