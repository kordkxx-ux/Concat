// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import kotlin.math.abs
import org.json.JSONArray
import org.json.JSONObject

/** One sound on offer (`sounds.list`): [file] once it is on this phone, [own] for one of the person's. */
data class ShelfSound(val id: String, val name: String, val category: String, val duration: Double, val own: Boolean, val file: String?) {
    companion object {
        fun from(json: JSONObject) = ShelfSound(
            id = json.optString("id"),
            name = json.optString("name"),
            category = json.optString("category"),
            duration = json.optDouble("duration", 0.0),
            own = json.optBoolean("own"),
            file = json.optString("file").ifEmpty { null },
        )
    }
}

/** `sounds.list`: both shelves; [listed] is false until the app's own was ever fetched. */
data class Shelf(val listed: Boolean, val sounds: List<ShelfSound>) {
    /** The kinds the app's own sounds come in, as they come. */
    val categories: List<String> get() = sounds.filter { !it.own && it.category.isNotBlank() }.map { it.category }.distinct()

    companion object {
        val EMPTY = Shelf(false, emptyList())

        fun from(json: JSONObject) = Shelf(json.optBoolean("listed"), (json.optJSONArray("sounds") ?: JSONArray()).objects().map(ShelfSound::from))
    }
}

/** The voice and all else in a clip's sound, each at a level of its own: `setClipVoice`. */
data class VoiceMix(val kind: String, val voice: Double, val background: Double) {
    fun toJson(): JSONObject = JSONObject().put("kind", kind).put("voice", voice).put("background", background)

    companion object {
        const val VOCALS = "vocals"
        const val SPEECH = "speech"

        fun from(json: JSONObject?): VoiceMix? =
            json?.let { VoiceMix(it.optString("kind", SPEECH), it.optDouble("voice", 1.0), it.optDouble("background", 1.0)) }
    }
}

/** The volume's name among a clip's keyframes. */
const val VOLUME = "volume"

val Clip.volumeKeys: List<ClipKey> get() = tracks[VOLUME].orEmpty()

/** How loud the clip is at [at] of its length: its keyframes' line, or the number it is set to. */
fun Clip.volumeAt(at: Double): Double = volumeKeys.valueAt(at, volume)

/** What each part of the sound screen works on, found in the project as it stands. */
object Sounding {
    /** The clip the voice and the volume are for: the chosen one when it has sound, else one under the playhead, a picture's before a song's, else the nearest. */
    fun clip(view: ProjectView, selected: String?, position: Double): Clip? {
        view.clip(selected)?.takeIf { it.hasSound }?.let { return it }
        val heard = view.clips.filter { it.hasSound }
        val under = heard.filter { position >= it.start && position < it.end }
        return under.firstOrNull { it.kind == ClipKind.Video && !it.muted } ?: under.firstOrNull { !it.muted } ?: under.firstOrNull()
            ?: heard.minByOrNull { minOf(abs(it.start - position), abs(it.end - position)) }
    }

    /** Every clip on [clip]'s track that has sound, itself among them. */
    fun row(view: ProjectView, clip: Clip): List<Clip> = view.clips.filter { it.trackId == clip.trackId && it.hasSound }

    /**
     * The songs that could go down under speech, by the file they are cut
     * from: a song is all of its pieces, since whoever sings in one that is
     * left out would pass for the speaker. The longest first; a sound taken
     * off a video after those.
     */
    fun songs(view: ProjectView): List<List<Clip>> = view.clips
        .filter { it.kind == ClipKind.Audio && it.hasSound && it.mediaId.isNotEmpty() }
        .groupBy { it.mediaId }.values
        .sortedWith(compareBy<List<Clip>> { song -> song.any { it.soundOf != null } }.thenByDescending { song -> song.sumOf { it.duration } })

    /** Which of [songs] to begin with: the chosen clip's, or the longest. */
    fun first(songs: List<List<Clip>>, selected: String?): String? =
        (songs.firstOrNull { song -> song.any { it.id == selected && it.soundOf == null } } ?: songs.firstOrNull())?.first()?.mediaId
}
