// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ProjectView
import app.concat.editor.ui.shortTimecode
import kotlin.math.floor

/** The clip [by] places from the chosen one, in the order they start; from none, the first or the last. */
internal fun neighbour(view: ProjectView, selected: String?, by: Int): Clip? {
    val clips = view.clips.sortedWith(compareBy({ it.start }, { it.trackId }))
    val at = clips.indexOfFirst { it.id == selected }
    return if (at < 0) (if (by > 0) clips.firstOrNull() else clips.lastOrNull()) else clips.getOrNull(at + by)
}

/**
 * The timeline for a person who hears the screen: it is painted, so nothing
 * of it is there for TalkBack without this. It says where the playhead is
 * and which clip is chosen, moves the playhead as a slider does, and has
 * the clips one after another among its actions.
 */
@Composable
fun Modifier.timelineSpoken(view: ProjectView, selected: String?, position: () -> Double, onScrub: (Double) -> Unit, onSelect: (String?) -> Unit): Modifier {
    val now by rememberUpdatedState(position)
    // To the second: what is said does not change with every frame that plays.
    val second by remember { derivedStateOf { floor(now()) } }
    val name = stringResource(R.string.phoneTimeline_spoken, view.clips.size.toString())
    val clip = view.clip(selected)
    val chosen = clip?.let { stringResource(R.string.phoneTimeline_spokenClip, it.name.ifBlank { it.kind.name }, shortTimecode(it.start), shortTimecode(it.end)) }
    val next = stringResource(R.string.phoneTimeline_nextClip)
    val before = stringResource(R.string.phoneTimeline_previousClip)
    fun go(by: Int): Boolean {
        val to = neighbour(view, selected, by) ?: return false
        onSelect(to.id)
        onScrub(to.start)
        return true
    }
    return semantics {
        contentDescription = name
        stateDescription = listOfNotNull(shortTimecode(second), chosen).joinToString(", ")
        val end = view.duration.toFloat().coerceAtLeast(0.01f)
        progressBarRangeInfo = ProgressBarRangeInfo(second.toFloat().coerceIn(0f, end), 0f..end)
        setProgress { to ->
            onScrub(to.toDouble().coerceIn(0.0, view.duration))
            true
        }
        customActions = listOf(CustomAccessibilityAction(next) { go(1) }, CustomAccessibilityAction(before) { go(-1) })
    }
}
