// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.export

import app.concat.editor.api.ApiEvent
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** The exports of a line, as the engine's words move them on. */
class ExportLineTest {
    private fun item(job: String, phase: ExportPhase = ExportPhase.Waiting, codec: ExportCodec? = ExportCodec.Hevc) =
        ExportItem(job, "title $job", ExportKind.Video, codec, File("/$job.mp4"), phase)

    private fun done(job: String, codec: String) = ApiEvent.Done(job, "/$job.mp4", 16, 9, codec)

    @Test
    fun one_waits_runs_is_put_away() {
        val waiting = item("j1")
        val running = waiting.heard(ApiEvent.Progress("j1", 30, 120, "rendering"))
        assertEquals(ExportPhase.Running("rendering", 0.25f), running.phase)
        val analysing = running.heard(ApiEvent.Analysing("j1", "cutout", 0.5))
        assertEquals(ExportPhase.Running("cutout", 0.5f), analysing.phase)
        val saving = running.heard(done("j1", "hevc"))
        assertEquals(ExportPhase.Saving, saving.phase)
        assertFalse(saving.fellBack)
        assertSame("a late word changes nothing", saving, saving.heard(ApiEvent.Progress("j1", 120, 120, "muxing")))
        assertSame("nor does another's", waiting, waiting.heard(done("j2", "hevc")))
    }

    @Test
    fun a_file_in_another_codec_than_asked_is_told_of() {
        assertTrue(item("j1").heard(done("j1", "h264")).fellBack)
        assertFalse("an older engine names none", item("j1").heard(done("j1", "")).fellBack)
        assertFalse("a GIF was asked for in none", item("j1", codec = null).heard(done("j1", "gif")).fellBack)
    }

    @Test
    fun the_line_is_running_until_the_last_of_it_has_ended() {
        val ended = item("j1", ExportPhase.Done(10, null, null))
        val saving = item("j2", ExportPhase.Saving)
        val running = item("j3", ExportPhase.Running("rendering", 0.5f))
        val waiting = item("j4")
        assertEquals("j3", (listOf(ended, saving, running, waiting).state() as ExportState.Running).job)
        assertEquals("j2", (listOf(ended, saving, waiting).state() as ExportState.Running).job)
        assertEquals("j4", (listOf(ended, waiting).state() as ExportState.Running).job)
        val failed = item("j5").heard(ApiEvent.Failed("j5", "cancelled", "stopped"))
        assertEquals(ExportState.Failed("title j5", "stopped", cancelled = true), listOf(ended, failed).state())
        assertTrue(listOf(failed, ended).state() is ExportState.Done)
        assertEquals(ExportState.Idle, emptyList<ExportItem>().state())
    }
}
