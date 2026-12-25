// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.export.ExportPhase
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.ModalBottomSheet
import app.concat.editor.ui.glass.glass
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing

/**
 * Something that takes a while: [fraction] is how far it is, none when
 * nobody knows; [stop] calls it off, none when it cannot be.
 */
class LongJob(val key: String, val icon: ImageVector, val title: String, val fraction: Float?, val stop: (() -> Unit)?)

/** Whoever in the editor has work that outlives its panel. A new one of them adds its line to [running]. */
class Workers(
    val editor: EditorViewModel,
    val captions: CaptionsViewModel,
    val script: ScriptViewModel,
    val speech: SpeechViewModel,
    val sound: SoundViewModel,
    val beats: BeatsViewModel,
    val marks: BeatMarksViewModel,
    val react: ReactViewModel,
    val bridge: BridgeViewModel,
    val steady: SteadyViewModel,
    val track: TrackViewModel,
    val ai: AiViewModel,
)

/** What is being worked on now, the exports first. */
@Composable
fun Workers.running(): List<LongJob> {
    val exports by editor.exports.items.collectAsStateWithLifecycle()
    val models by editor.models.state.collectAsStateWithLifecycle()
    val edit by editor.ui.collectAsStateWithLifecycle()
    val hearing by captions.ui.collectAsStateWithLifecycle()
    val text by script.ui.collectAsStateWithLifecycle()
    val reading by speech.ui.collectAsStateWithLifecycle()
    val sounds by sound.ui.collectAsStateWithLifecycle()
    val song by beats.ui.collectAsStateWithLifecycle()
    val marked by marks.ui.collectAsStateWithLifecycle()
    val drums by react.ui.collectAsStateWithLifecycle()
    val bridged by bridge.ui.collectAsStateWithLifecycle()
    val shake by steady.ui.collectAsStateWithLifecycle()
    val tracked by track.ui.collectAsStateWithLifecycle()
    val asked by ai.ui.collectAsStateWithLifecycle()
    val jobs = ArrayList<LongJob>()

    @Composable
    fun add(key: String, icon: ImageVector, title: Int, fraction: Float?, stop: (() -> Unit)?) {
        jobs += LongJob(key, icon, stringResource(title), fraction, stop)
    }
    for (item in exports) {
        val phase = item.phase
        if (phase.ended) continue
        add("export ${item.job}", ConcatIcons.Export, R.string.common_export, (phase as? ExportPhase.Running)?.fraction, { editor.exports.cancel(item.job) }.takeIf { phase != ExportPhase.Saving })
    }
    if (hearing.step == CaptionsStep.Hearing) add("captions", ConcatIcons.Rows, R.string.captions_captions, hearing.fraction, captions::cancel)
    if (text.stage != null) add("script", ConcatIcons.AlignLeft, R.string.phoneScript_title, text.fraction, script::cancel)
    if (reading.running) add("speech", ConcatIcons.Waveform, R.string.speech_textToSpeech, reading.fraction, speech::cancel)
    sounds.splitting?.let { (_, done) -> add("voice", ConcatIcons.Mic, R.string.voice_title, done, sound::cancelSplit) }
    sounds.listening?.let { add("duck", ConcatIcons.Meter, R.string.phoneSound_duck, it, sound::cancelDuck) }
    if (song.listening) add("beats", ConcatIcons.Wand, R.string.beats_listening, song.stage?.second, null)
    marked.listening?.let { (_, done) -> add("marks", ConcatIcons.Meter, R.string.phoneTimeline_beats, done, null) }
    drums.listening?.let { (_, done) -> add("react", ConcatIcons.Meter, R.string.phoneReact_title, done, react::cancel) }
    bridged.stage?.let { add("bridge", ConcatIcons.MirrorRotate, it, bridged.fraction, bridge::stop) }
    shake.fraction?.let { add("steady", ConcatIcons.Hand, R.string.clipInspector_stabilize, it, steady::cancel) }
    tracked.running?.let { add("track", ConcatIcons.Pointer, R.string.phoneTrack_title, it, track::stop) }
    edit.reversing?.let { (_, done) -> add("reverse", ConcatIcons.Reverse, R.string.common_reverse, done, editor::cancelReverse) }
    edit.smoothing?.let { (_, done) -> add("smooth", ConcatIcons.SpeedCurve, R.string.phoneRemap_smooth, done, editor::cancelSmooth) }
    edit.cutting?.let { (_, done) -> add("cutout", ConcatIcons.Razor, R.string.phoneCutout_title, done, editor::cancelCutouts) }
    if (edit.searching) add("scenes", ConcatIcons.Film, R.string.phoneScenes_looking, null, null)
    if (asked.busy) add("ai", ConcatIcons.Sparkle, R.string.phoneAi_title, null, ai::stop)
    for ((id, download) in models.downloads) {
        val named = (models.info.transcribers + models.info.speech).firstOrNull { it.id == id }?.label ?: id
        jobs += LongJob("model $id", ConcatIcons.Import, stringResource(R.string.phoneTasks_download, named), download.fraction.takeIf { !download.unpacking }, null)
    }
    return jobs
}

/** The jobs' mark in the top bar, there while something runs: a ring that fills, and how many. A tap lists them. */
@Composable
fun JobsMark(workers: Workers) {
    val jobs = workers.running()
    var open by remember { mutableStateOf(false) }
    // The list goes with the last of them, and does not come back with the next.
    LaunchedEffect(jobs.isEmpty()) { if (jobs.isEmpty()) open = false }
    if (jobs.isEmpty()) return
    JobsRing(jobs) { open = true }
    if (open) ModalBottomSheet(onDismissRequest = { open = false }) { JobsList(jobs) }
}

/** How far all of [jobs] are together; none when nobody knows of any. */
fun together(jobs: List<LongJob>): Float? = jobs.mapNotNull { it.fraction }.takeIf { it.isNotEmpty() }?.average()?.toFloat()?.coerceIn(0f, 1f)

@Composable
internal fun JobsRing(jobs: List<LongJob>, onOpen: () -> Unit) {
    val done = together(jobs)
    val label = stringResource(R.string.phoneTasks_title) + ": ${jobs.size}" + (done?.let { ", ${(it * 100).toInt()}%" } ?: "")
    Box(
        Modifier.size(44.dp).glass(CircleShape).clickable(onClick = onOpen).clearAndSetSemantics {
            contentDescription = label
            role = Role.Button
            onClick {
                onOpen()
                true
            }
        },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.fillMaxSize().padding(5.dp)) {
            val line = Stroke(3.dp.toPx(), cap = StrokeCap.Round)
            val inset = line.width / 2
            val at = Offset(inset, inset)
            val within = Size(size.width - line.width, size.height - line.width)
            drawArc(ConcatColors.fieldActive, 0f, 360f, false, at, within, style = line)
            drawArc(ConcatColors.accent, -90f, 360f * (done ?: 0.12f).coerceAtLeast(0.02f), false, at, within, style = line)
        }
        Text("${jobs.size}", style = ConcatType.label, color = ConcatColors.fg)
    }
}

@Composable
internal fun JobsList(jobs: List<LongJob>) {
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = Spacing.lg, vertical = Spacing.md),
        verticalArrangement = Arrangement.spacedBy(Spacing.sm),
    ) {
        Text(stringResource(R.string.phoneTasks_title), style = ConcatType.title, color = ConcatColors.fg)
        Text(stringResource(R.string.phoneTasks_about), style = ConcatType.label, color = ConcatColors.fgMuted)
        for (job in jobs) {
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Spacing.md)) {
                ConcatIcon(job.icon, tint = ConcatColors.accent)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row {
                        Text(job.title, style = ConcatType.body, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        job.fraction?.let { Text("${(it.coerceIn(0f, 1f) * 100).toInt()}%", style = ConcatType.timecode, color = ConcatColors.accent) }
                    }
                    val done = job.fraction
                    if (done != null) LinearProgressIndicator({ done }, Modifier.fillMaxWidth()) else LinearProgressIndicator(Modifier.fillMaxWidth())
                }
                val stop = job.stop
                if (stop != null) IconAction(ConcatIcons.Close, stringResource(R.string.common_cancel) + ": " + job.title, stop, size = 20.dp, box = 48.dp)
            }
        }
    }
}
