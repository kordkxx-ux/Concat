// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.export

import android.net.Uri
import androidx.annotation.StringRes
import app.concat.editor.R
import app.concat.editor.api.ApiEvent
import java.io.File

/** Where one export of the line has got to. */
sealed interface ExportPhase {
    /** Behind another. */
    data object Waiting : ExportPhase
    data class Running(val stage: String, val fraction: Float) : ExportPhase
    /** Written, and being put in the gallery. */
    data object Saving : ExportPhase
    data class Done(val bytes: Long, val published: Uri?, val note: String?) : ExportPhase
    data class Failed(val message: String, val cancelled: Boolean) : ExportPhase

    val ended get() = this is Done || this is Failed
}

/** One export asked for, from the asking until the sheet puts it away. */
data class ExportItem(
    val job: String,
    val title: String,
    val kind: ExportKind,
    /** The codec asked for; none for a GIF or a frame. */
    val codec: ExportCodec?,
    val file: File,
    val phase: ExportPhase = ExportPhase.Waiting,
    /** The phone would not write [codec], and the file is H.264. */
    val fellBack: Boolean = false,
) {
    /** This after one more word from the engine. An ended one hears nothing more. */
    fun heard(event: ApiEvent): ExportItem {
        if (event.job != job || phase.ended || phase == ExportPhase.Saving) return this
        val before = (phase as? ExportPhase.Running)?.fraction ?: 0f
        return when (event) {
            is ApiEvent.Progress -> copy(
                phase = ExportPhase.Running(event.stage, if (event.total > 0) (event.frame.toFloat() / event.total).coerceIn(0f, 1f) else before),
            )
            is ApiEvent.Analysing -> copy(phase = ExportPhase.Running(event.what, event.fraction.toFloat().coerceIn(0f, 1f)))
            is ApiEvent.Done -> copy(phase = ExportPhase.Saving, fellBack = codec != null && event.codec.isNotEmpty() && event.codec != codec.id)
            is ApiEvent.Failed -> copy(phase = ExportPhase.Failed(event.message, cancelled = event.code == "cancelled"))
        }
    }
}

/** The engine's word for what it is at, in the person's. */
@StringRes
fun stageLabel(stage: String): Int = when (stage) {
    "starting", "cutout", "stabilize", "voice" -> R.string.export_preparing
    "rendering in software" -> R.string.export_renderingInSoftware
    "mixing audio" -> R.string.export_mixingAudio
    "muxing" -> R.string.export_finalisingFile
    "saving" -> R.string.phoneExport_saving
    else -> R.string.export_renderingVideo
}

/** The one of the line to speak of: what renders, else what is being put away, else what waits. */
fun List<ExportItem>.current(): ExportItem? =
    firstOrNull { it.phase is ExportPhase.Running } ?: firstOrNull { it.phase == ExportPhase.Saving } ?: firstOrNull { !it.phase.ended }

/** The line said in one word: running while any of it is, then how the last of it ended. */
fun List<ExportItem>.state(): ExportState {
    current()?.let { item ->
        val running = item.phase as? ExportPhase.Running
        return ExportState.Running(item.job, item.title, running?.stage ?: if (item.phase == ExportPhase.Saving) "saving" else "starting", running?.fraction ?: if (item.phase == ExportPhase.Saving) 1f else 0f)
    }
    val last = lastOrNull() ?: return ExportState.Idle
    return when (val phase = last.phase) {
        is ExportPhase.Done -> ExportState.Done(last.title, last.file, phase.bytes, phase.published, phase.note)
        is ExportPhase.Failed -> ExportState.Failed(last.title, phase.message, phase.cancelled)
        else -> ExportState.Idle
    }
}
