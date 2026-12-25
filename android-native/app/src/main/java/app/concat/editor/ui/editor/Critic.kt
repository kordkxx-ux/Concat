// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.ClipKind
import app.concat.editor.api.Suggestion
import app.concat.editor.concat
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class CriticUi(
    val busy: Boolean = false,
    /** What was found; none before the first look. */
    val found: List<Suggestion>? = null,
    val error: String? = null,
)

/**
 * What could be better in the edit, as `project.check` finds it: the
 * engine's own arithmetic over the timeline, the beats and what moves in the
 * footage. It works with no network and no key, and changes nothing: an
 * edit is made only by the button under a suggestion, one undo step each.
 */
class CriticViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(CriticUi())
    val ui: StateFlow<CriticUi> = _ui

    /** Looks the edit over; the song is heard and the footage watched first, when they have not been. */
    fun look(beats: BeatsViewModel, editor: EditorViewModel) {
        check()
        val song = beats.songOf(editor.ui.value.view) ?: return
        beats.hear(song, editor) { check() }
    }

    fun check() {
        _ui.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            try {
                val found = api.projectCheck(path)
                _ui.update { it.copy(found = found) }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(error = error.message) }
            } finally {
                _ui.update { it.copy(busy = false) }
            }
        }
    }

    /** Puts one right, and looks again at what is left. */
    fun fix(one: Suggestion, label: String, editor: EditorViewModel) {
        val command = one.fix ?: return
        editor.edit(label) { api.apply(path, command).also { check() } }
    }
}

/** A suggestion's words: what is wrong, why it matters and what to do. */
private class Words(@param:StringRes val problem: Int, @param:StringRes val why: Int, @param:StringRes val fix: Int)

/** What is wrong, in the person's words; none for a kind this build does not know. */
@StringRes
fun problemOf(one: Suggestion): Int? = WORDS[one.kind]?.problem

private val WORDS = mapOf(
    "gap" to Words(R.string.phoneCheck_gap, R.string.phoneCheck_gapWhy, R.string.phoneCheck_gapFix),
    "offBeat" to Words(R.string.phoneCheck_offBeat, R.string.phoneCheck_offBeatWhy, R.string.phoneCheck_offBeatFix),
    "otherShot" to Words(R.string.phoneCheck_otherShot, R.string.phoneCheck_otherShotWhy, R.string.phoneCheck_otherShotFix),
    "tooShort" to Words(R.string.phoneCheck_tooShort, R.string.phoneCheck_tooShortWhy, R.string.phoneCheck_tooShortFix),
    "songOver" to Words(R.string.phoneCheck_songOver, R.string.phoneCheck_songOverWhy, R.string.phoneCheck_songOverFix),
    "noSound" to Words(R.string.phoneCheck_noSound, R.string.phoneCheck_noSoundWhy, R.string.phoneCheck_noSoundFix),
    "bars" to Words(R.string.phoneCheck_bars, R.string.phoneCheck_barsWhy, R.string.phoneCheck_barsFix),
    "enlarged" to Words(R.string.phoneCheck_enlarged, R.string.phoneCheck_enlargedWhy, R.string.phoneCheck_enlargedFix),
    "choppy" to Words(R.string.phoneCheck_choppy, R.string.phoneCheck_choppyWhy, R.string.phoneCheck_choppyFix),
    "emptyDrop" to Words(R.string.phoneCheck_emptyDrop, R.string.phoneCheck_emptyDropWhy, R.string.phoneCheck_emptyDropFix),
    "quiet" to Words(R.string.phoneCheck_quiet, R.string.phoneCheck_quietWhy, R.string.phoneCheck_quietFix),
    "repeated" to Words(R.string.phoneCheck_repeated, R.string.phoneCheck_repeatedWhy, R.string.phoneCheck_repeatedFix),
    "crowded" to Words(R.string.phoneCheck_crowded, R.string.phoneCheck_crowdedWhy, R.string.phoneCheck_crowdedFix),
    "sameCut" to Words(R.string.phoneCheck_sameCut, R.string.phoneCheck_sameCutWhy, R.string.phoneCheck_sameCutFix),
    "allLoud" to Words(R.string.phoneCheck_allLoud, R.string.phoneCheck_allLoudWhy, R.string.phoneCheck_allLoudFix),
    "missing" to Words(R.string.phoneCheck_missing, R.string.phoneCheck_missingWhy, R.string.phoneCheck_missingFix),
    "readFast" to Words(R.string.phoneCheck_readFast, R.string.phoneCheck_readFastWhy, R.string.phoneCheck_readFastFix),
)

@Composable
fun CriticPanel(critic: CriticViewModel, beats: BeatsViewModel, editor: EditorViewModel, onClose: () -> Unit) {
    val ui by critic.ui.collectAsStateWithLifecycle()
    val heard by beats.ui.collectAsStateWithLifecycle()
    val edit by editor.ui.collectAsStateWithLifecycle()
    LaunchedEffect(edit.view != null) { if (edit.view != null) critic.look(beats, editor) }
    ToolPanel(stringResource(R.string.phoneCheck_title), onClose = onClose, onConfirm = onClose) {
        if (heard.listening) {
            PanelLabel(stringResource(if (heard.stage.first == "watching") R.string.phoneBeats_watching else R.string.beats_listening))
            LinearProgressIndicator({ heard.stage.second }, Modifier.fillMaxWidth())
        }
        ui.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        val found = ui.found
        if (found != null && found.isEmpty() && !heard.listening) PanelLabel(stringResource(R.string.phoneCheck_none))
        for (one in found.orEmpty()) SuggestionCard(one, critic, editor)
        if (found != null && !heard.listening) {
            GhostButton(stringResource(R.string.phoneCheck_again), { critic.look(beats, editor) }, enabled = !ui.busy, icon = ConcatIcons.Reset, modifier = Modifier.fillMaxWidth())
        }
        PanelLabel(stringResource(R.string.phoneCheck_note))
    }
}

@Composable
private fun SuggestionCard(one: Suggestion, critic: CriticViewModel, editor: EditorViewModel) {
    val words = WORDS[one.kind]
    val problem = words?.let { stringResource(it.problem) } ?: one.problem
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.md)).background(ConcatColors.launchField).padding(Spacing.md),
        verticalArrangement = Arrangement.spacedBy(Spacing.xs),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(clock(one.time), style = ConcatType.label, color = ConcatColors.accent)
            Text(stringResource(R.string.phoneCheck_sure, "${(one.confidence * 100).toInt()}%"), style = ConcatType.label, color = ConcatColors.fgDim)
        }
        Text(problem, style = ConcatType.body, color = ConcatColors.fg)
        PanelLabel(words?.let { stringResource(it.why) } ?: one.explanation)
        PanelLabel(words?.let { stringResource(it.fix) } ?: one.suggestion)
        Row(Modifier.fillMaxWidth().padding(top = Spacing.xs), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
            GhostButton(stringResource(R.string.phoneCheck_show), {
                editor.scrubTo(one.time + 0.001)
                one.clipIds.singleOrNull()?.let(editor::select)
            }, icon = ConcatIcons.Eye)
            when {
                one.fix != null -> AccentButton(stringResource(R.string.phoneCheck_fix), { critic.fix(one, problem, editor) }, icon = ConcatIcons.Check)
                one.kind == "choppy" -> AccentButton(stringResource(R.string.phoneRemap_smooth), {
                    editor.select(one.clipIds.firstOrNull())
                    if (editor.ui.value.view?.clip(one.clipIds.firstOrNull())?.kind == ClipKind.Video) editor.toggleSmooth()
                }, icon = ConcatIcons.Check)
            }
        }
    }
}

/** `1:04.2`. */
private fun clock(seconds: Double): String = String.format(Locale.ROOT, "%d:%04.1f", (seconds / 60).toInt(), seconds % 60)
