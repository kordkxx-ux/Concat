// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.ProjectView
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/*
 * What the timeline works out before it draws or edits: where the beats
 * fall, what an edge or a clip holds on to, how far each may go. Nothing
 * here knows about the screen or the engine, so it is tested on its own.
 */

/** A clip is never made shorter than a frame at 60. */
internal const val MIN_LENGTH = 1.0 / 60

/** One beat of a song as it was heard: seconds into its file, and whether it starts a bar. */
data class Beat(val time: Double, val bar: Boolean)

/** Which beats of a file are marked, as `setMediaBeats` names it; the same choice as on the desktop. */
enum class BeatMarks(val wire: String) {
    Zoom("zoom"), Every("every"), Second("second"), Bar("bar");

    companion object {
        /** None for a file whose beats are not marked; one this app does not know is drawn as the zoom allows. */
        fun of(wire: String?): BeatMarks? = if (wire.isNullOrEmpty()) null else entries.firstOrNull { it.wire == wire } ?: Zoom
    }
}

/**
 * The [beats] of its file that [clip] plays, in timeline seconds, those
 * [marks] asks for. None for a clip with a speed graph: no marks rather
 * than marks in the wrong place.
 */
fun beatsOn(clip: Clip, beats: List<Beat>, marks: BeatMarks): List<Beat> {
    if (!clip.kind.hasSound || clip.speedCurve.isNotEmpty() || clip.speed <= 0) return emptyList()
    val until = clip.sourceStart + clip.duration * clip.speed
    val placed = beats.filter { it.time >= clip.sourceStart && it.time < until }
        .map { Beat(clip.start + (it.time - clip.sourceStart) / clip.speed, it.bar) }
    return when (marks) {
        BeatMarks.Bar -> placed.filter { it.bar }
        BeatMarks.Second -> {
            var sinceBar = -1
            placed.filter {
                sinceBar = if (it.bar) 0 else sinceBar + 1
                sinceBar % 2 == 0
            }
        }
        else -> placed
    }
}

/**
 * Those of [placed] there is room to draw at [scale] pixels a second:
 * all while they are [apart] pixels from each other, else the bars alone,
 * else every fourth bar.
 */
fun thinned(placed: List<Beat>, scale: Double, apart: Double): List<Beat> {
    fun roomy(beats: List<Beat>): Boolean {
        val gaps = beats.zipWithNext { a, b -> b.time - a.time }.sorted()
        return gaps.isEmpty() || gaps[gaps.size / 2] * scale >= apart
    }
    if (roomy(placed)) return placed
    val bars = placed.filter { it.bar }
    return if (roomy(bars)) bars else bars.filterIndexed { i, _ -> i % 4 == 0 }
}

/** What an edge or a clip can hold on to: the playhead, the start, the other clips' ends, and [marks] (beats, the person's own). */
fun snapPoints(view: ProjectView, playhead: Double, moving: Set<String>, marks: List<Double>): List<Double> = buildList {
    add(playhead)
    add(0.0)
    for (clip in view.clips) {
        if (clip.id in moving) continue
        add(clip.start)
        add(clip.end)
    }
    addAll(marks)
}

/** The nearest of [points] to any of [times] closer than [reach] seconds: the point, and which of the times it holds. */
fun snapTo(times: List<Double>, points: List<Double>, reach: Double): Pair<Double, Int>? {
    var best: Pair<Double, Int>? = null
    var closest = reach
    times.forEachIndexed { which, time ->
        for (point in points) {
            val distance = abs(point - time)
            if (distance < closest) {
                closest = distance
                best = point to which
            }
        }
    }
    return best
}

/**
 * How far an edge may go, in signed seconds: never shorter than a frame
 * at 60, never past what the file holds, and, unless the lane follows
 * ([ripple]), never onto the neighbour.
 */
fun trimRange(view: ProjectView, clip: Clip, edge: String, ripple: Boolean): Pair<Double, Double> {
    val lane = view.clips.filter { it.trackId == clip.trackId && it.id != clip.id }
    val footage = clip.kind == ClipKind.Video || clip.kind == ClipKind.Audio
    val speed = clip.speed.coerceAtLeast(1e-6)
    val shortest = max(0.0, clip.duration - MIN_LENGTH)
    return if (edge == "start") {
        val previousEnd = lane.filter { it.end <= clip.start + 1e-6 }.maxOfOrNull { it.end } ?: 0.0
        // An edge is never dragged past the start of the timeline, where no finger could follow.
        var low = if (ripple) -clip.start else previousEnd - clip.start
        if (footage) low = max(low, -clip.sourceStart / speed)
        min(low, 0.0) to shortest
    } else {
        val nextStart = if (ripple) null else lane.filter { it.start >= clip.end - 1e-6 }.minOfOrNull { it.start }
        var high = (nextStart ?: Double.MAX_VALUE) - clip.end
        val length = view.mediaOf(clip)?.duration
        if (footage && length != null) high = min(high, (length - clip.sourceStart) / speed - clip.duration)
        -shortest to max(0.0, high)
    }
}

/** How far [clip]'s footage may slide under it, in seconds of its file: earlier (below zero) and later. None when it has none to spare. */
fun slipRange(view: ProjectView, clip: Clip): Pair<Double, Double>? {
    if (clip.kind != ClipKind.Video && clip.kind != ClipKind.Audio) return null
    val length = view.mediaOf(clip)?.duration ?: return null
    val later = max(0.0, length - clip.sourceStart - clip.duration * clip.speed)
    if (clip.sourceStart < 1e-3 && later < 1e-3) return null
    return -clip.sourceStart to later
}

/** What cutting [clip] at [playhead] on one side takes: the edge and how far it moves. None when the playhead is not inside it. */
fun cutAt(clip: Clip, playhead: Double, left: Boolean): Pair<String, Double>? {
    if (playhead <= clip.start + MIN_LENGTH || playhead >= clip.end - MIN_LENGTH) return null
    return if (left) "start" to playhead - clip.start else "end" to playhead - clip.end
}

/** Several clips moved as one: how far in time, and how many lanes up (below zero, down). */
data class GroupShift(val seconds: Double, val lanes: Int)

/** [wanted] held to what the clips can do together: none before the start, none off the lanes there are. */
fun groupShift(view: ProjectView, ids: Set<String>, wanted: GroupShift): GroupShift {
    val clips = view.clips.filter { it.id in ids }
    if (clips.isEmpty()) return GroupShift(0.0, 0)
    val lanes = clips.map { clip -> view.tracks.indexOfFirst { it.id == clip.trackId } }
    return GroupShift(
        max(wanted.seconds, -clips.minOf { it.start }),
        wanted.lanes.coerceIn(-lanes.min(), view.tracks.lastIndex - lanes.max()),
    )
}

/** Where each of the clips goes under [shift], as `moveClips` takes it. */
fun groupMoves(view: ProjectView, ids: Set<String>, shift: GroupShift): List<Triple<String, Double, String>> =
    view.clips.filter { it.id in ids }.map { clip ->
        val lane = view.tracks.indexOfFirst { it.id == clip.trackId }
        Triple(clip.id, max(0.0, clip.start + shift.seconds), view.tracks[(lane + shift.lanes).coerceIn(view.tracks.indices)].id)
    }

/** What a lane's sound switch says and does: some lanes make no sound at all. */
enum class LaneSound { None, On, Off }

/** A lane is silent when it is switched off, or when every clip with a sound on it is. */
fun laneSound(view: ProjectView, trackId: String): LaneSound {
    val sounding = view.clips.filter { it.trackId == trackId && it.kind.hasSound }
    val off = view.tracks.any { it.id == trackId && it.muted }
    return when {
        sounding.isEmpty() -> if (off) LaneSound.Off else LaneSound.None
        off || sounding.all { it.muted } -> LaneSound.Off
        else -> LaneSound.On
    }
}

/** Whether a lane has a picture to hide: a lane of sounds alone has none, unless it is hidden already. */
fun laneHides(view: ProjectView, trackId: String): Boolean {
    val clips = view.clips.filter { it.trackId == trackId }
    return clips.any { it.kind != ClipKind.Audio && it.kind != ClipKind.SoundLayer } || view.tracks.any { it.id == trackId && !it.visible }
}
