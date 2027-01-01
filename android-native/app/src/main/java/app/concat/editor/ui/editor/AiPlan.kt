// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.concat.editor.R
import app.concat.editor.ai.Plan
import app.concat.editor.ai.PlanStep
import app.concat.editor.api.ProjectView
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import java.util.Locale
import kotlin.math.roundToInt
import org.json.JSONObject

/** How a step of a plan went; [why] when it did not. */
sealed interface StepState {
    data object Doing : StepState
    data object Done : StepState
    data class Failed(val why: String?) : StepState
}

/** A line of the card: what is done, to what and how, and where on the timeline that is. */
data class PlanLine(val ids: List<Int>, val title: String, val detail: String, val at: Double?)

/**
 * A plan in the person's words. They are the app's own, made of what will be
 * done, and not the service's: so the card cannot say one thing and the edit
 * do another. [named] knows the packages by id.
 */
class PlanTeller(private val t: (Int, Array<out Any>) -> String, private val view: ProjectView?, private val named: (String) -> String?) {
    private fun say(@StringRes id: Int, vararg args: Any) = t(id, args)

    fun lines(plan: Plan): List<PlanLine> = plan.rows.map { row ->
        val first = row.first()
        val title = title(first)
        PlanLine(row.map { it.id }, if (row.size > 1) "$title ×${row.size}" else title, if (row.size > 1) places(row) else listOf(where(first), how(first.action)).filter { it.isNotEmpty() }.joinToString(" · "), row.firstNotNullOfOrNull(::at))
    }

    private fun title(step: PlanStep): String = step.action.let { action ->
        when (step.what) {
            "add_effect" -> named(action.optString("effect").ifEmpty { action.optString("id") }) ?: say(R.string.phoneLibrary_effect)
            "add_preset", "place_sound" -> action.optString("name").ifEmpty { say(R.string.phoneLibrary_preset) }
            "add_transition" -> named(action.optString("transition").ifEmpty { action.optString("id") }) ?: say(R.string.mediaPane_transitions)
            "attach_effect" -> named(action.optString("effect")) ?: say(R.string.phoneLibrary_effect)
            "voice" -> say(if (action.optString("sound") == "vocals") R.string.phoneSound_vocals else R.string.phoneSound_speech)
            else -> TITLES[step.what]?.let { say(it) } ?: step.what
        }
    }

    /** What it is done to. */
    private fun where(step: PlanStep): String {
        val action = step.action
        val ids = action.optJSONArray("clips")
        return when {
            step.what in Plan.WHOLE || step.what in setOf("beat_edit", "cut_speech", "duck", "apply_fix") -> ""
            step.what == "add_text" || step.what == "doodle" -> clock(action.optDouble("start", 0.0))
            step.what == "place_sound" -> clock(action.optDouble("time", 0.0))
            action.optString("clip").isNotEmpty() -> clip(action.optString("clip"))
            ids != null && ids.length() == 1 -> clip(ids.optString(0))
            ids != null && ids.length() > 1 -> say(R.string.phoneAi_clips, ids.length().toString())
            else -> say(R.string.phoneHits_allClips)
        }
    }

    private fun clip(id: String): String = view?.clip(id)?.let { say(R.string.phoneAi_clipAt, clock(it.start)) } ?: say(R.string.phoneAi_newClip)

    private fun places(row: List<PlanStep>): String {
        val all = row.map { it.action.optString("clip") }.distinct()
        return if (all.size == 1) clip(all.single()) else say(R.string.phoneAi_clips, all.size.toString())
    }

    private fun at(step: PlanStep): Double? = when (step.what) {
        "add_text", "doodle" -> step.action.optDouble("start")
        "place_sound", "apply_fix" -> step.action.optDouble("time")
        else -> (view?.clip(step.action.optString("clip")) ?: view?.clip(step.action.optJSONArray("clips")?.optString(0)))?.start
    }?.takeIf { !it.isNaN() }

    /** The numbers that matter to somebody who is to say yes or no. */
    private fun how(action: JSONObject): String {
        fun number(key: String) = action.optDouble(key).takeIf { !it.isNaN() }
        fun percent(key: String) = number(key)?.let { "${it.roundToInt()}%" }
        fun plain(value: Double) = if (value % 1.0 == 0.0) value.toInt().toString() else String.format(Locale.ROOT, "%.2f", value).trimEnd('0')
        fun long() = number("length")?.takeIf { it > 0 }?.let { say(R.string.phoneMixtape_seconds, plain(it)) }
        fun preset() = action.optString("preset").replace('_', ' ').ifEmpty { null }
        val parts: List<String?> = when (action.optString("do")) {
            "speed" -> listOf(number("value")?.let { "×${plain(it)}" })
            "set_speed" -> listOf(number("speed")?.let { "×${plain(it)}" })
            "shake", "head_bump" -> listOf(preset())
            "add_text" -> listOf("«${action.optString("text")}»")
            "beat_edit" -> listOf(action.optString("style").ifEmpty { null }, long())
            "mixtape" -> listOf(action.optString("question").ifEmpty { null }, long())
            "football" -> listOf(action.optString("caption").ifEmpty { null }, long())
            "clones" -> listOf(number("count")?.let { "×${plain(it)}" })
            "reframe" -> listOf(number("width")?.let { wide -> number("height")?.let { "${plain(wide)}×${plain(it)}" } })
            "stabilize" -> listOf(
                when {
                    action.optBoolean("off") -> say(R.string.common_off)
                    action.optBoolean("tripod") -> say(R.string.clipInspector_tripod)
                    else -> percent("smoothness")
                },
            )
            "volume" -> listOf(percent("value"))
            "duck" -> listOf(say(R.string.phoneSound_left) + " " + (percent("level") ?: "$DUCKED%"))
            "voice" -> listOf(
                when {
                    action.optBoolean("off") -> say(R.string.phoneSound_whole)
                    number("voice_level") == 0.0 -> say(R.string.voice_remove)
                    (number("rest_level") ?: 0.0) == 0.0 -> say(R.string.voice_keepOnly)
                    else -> "${say(R.string.voice_voiceLevel)} ${percent("voice_level") ?: "100%"}, ${say(R.string.voice_backgroundLevel)} ${percent("rest_level")}"
                },
            )
            "cut_speech" -> listOf(
                say(R.string.phoneScript_pauses).takeIf { action.optBoolean("pauses") },
                *FILLERS.filter { (kind, _) -> action.optJSONArray("fillers")?.toString().orEmpty().contains("\"$kind\"") }.map { say(it.second) }.toTypedArray(),
                action.optString("words").ifEmpty { null },
            )
            "colour" -> COLOURS.map { (key, name) -> number(key)?.takeIf { it != 0.0 }?.let { "${say(name)} ${if (it > 0) "+" else ""}${plain(it)}" } }
            "apply_fix" -> listOf(action.optString("name").ifEmpty { null })
            else -> emptyList()
        }
        return parts.filterNotNull().joinToString(", ")
    }

    companion object {
        /** How loud the music stays under speech when nobody says, in hundredths. */
        const val DUCKED = 25

        private val FILLERS = listOf("hesitation" to R.string.transcript_hesitations, "repeat" to R.string.transcript_repeats, "phrase" to R.string.transcript_phrases)
        private val COLOURS = listOf(
            "exposure" to R.string.phoneColour_exposure, "contrast" to R.string.phoneColour_contrast, "saturation" to R.string.phoneColour_saturation, "warmth" to R.string.phoneColour_warmth,
            "highlights" to R.string.phoneColour_highlights, "shadows" to R.string.phoneColour_shadows, "sharpen" to R.string.phoneColour_sharpen, "fade" to R.string.phoneColour_fade, "vignette" to R.string.phoneColour_vignette,
        )
        private val TITLES = mapOf(
            "move_clip" to R.string.phoneEditor_move, "trim_clip" to R.string.phoneEditor_trim, "split_clip" to R.string.phoneEditor_split, "remove_clips" to R.string.phoneAi_removeClips,
            "set_speed" to R.string.common_speed, "speed" to R.string.common_speed, "time_remap" to R.string.phoneAi_ramp, "reverse_remap" to R.string.phoneAi_thereAndBack, "reverse" to R.string.common_reverse,
            "smooth_slow_motion" to R.string.phoneRemap_smooth, "set_transform" to R.string.phoneAi_place, "set_keys" to R.string.common_keyframes, "move_key" to R.string.common_keyframes, "remove_keys" to R.string.phoneAi_removeKeys,
            "set_effect" to R.string.phoneAi_tuneEffect, "set_effect_keys" to R.string.phoneAi_tuneEffect, "move_effect" to R.string.phoneAi_tuneEffect, "remove_effect" to R.string.phoneAi_removeEffect, "clear_effects" to R.string.phoneAi_clearEffects,
            "shake" to R.string.phoneAi_shake, "head_bump" to R.string.phoneHead_title, "remove_head_bump" to R.string.phoneAi_removeHead, "duplicate_over" to R.string.phoneAi_copyOver,
            "cutout_in" to R.string.phoneCutout_in, "face_zoom" to R.string.phoneCutout_zoom, "cutout" to R.string.phoneCutout_title, "motion_blur" to R.string.phoneBlur_title, "reframe" to R.string.phoneReframe_title,
            "add_text" to R.string.common_text, "mixtape" to R.string.phoneMixtape_title, "football" to R.string.phoneFootball_title, "attach" to R.string.phoneAi_attach,
            "repeat_edit" to R.string.phoneRepeat_title, "live_photo" to R.string.phoneLive_title, "clones" to R.string.phoneClones_title, "collage" to R.string.phoneCollage_title, "doodle" to R.string.phoneDoodle_title,
            "beat_edit" to R.string.phoneAi_beatEdit, "colour" to R.string.phoneLibrary_colour, "apply_fix" to R.string.phoneAi_fix,
            "stabilize" to R.string.clipInspector_stabilize, "cut_speech" to R.string.phoneAi_cutSpeech, "volume" to R.string.phoneCommon_volume, "duck" to R.string.phoneSound_duckGo,
        )

        /** `0:04.2`. */
        fun clock(seconds: Double): String = String.format(Locale.ROOT, "%d:%04.1f", (seconds / 60).toInt(), seconds % 60)
    }
}

/** What the plan's card can ask for. */
class PlanActions(val switch: (ids: List<Int>, on: Boolean) -> Unit, val show: (Double) -> Unit, val apply: () -> Unit, val drop: () -> Unit, val undo: () -> Unit)

/** What was proposed, line by line: what is ticked is done, and nothing before the button is pressed. */
@Composable
fun PlanCard(say: String, lines: List<PlanLine>, ui: AiUi, actions: PlanActions) {
    val proposed = ui.stage == PlanStage.Proposed
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.md)).background(ConcatColors.launchField).padding(Spacing.md),
        verticalArrangement = Arrangement.spacedBy(Spacing.sm),
    ) {
        if (say.isNotEmpty()) Text(say, style = ConcatType.body, color = ConcatColors.fg)
        val chosen = lines.sumOf { line -> line.ids.count { it !in ui.off } }
        when {
            proposed && !ui.busy -> Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                GhostButton(stringResource(R.string.common_cancel), actions.drop)
                AccentButton(stringResource(R.string.phoneAi_apply, chosen.toString()), actions.apply, Modifier.weight(1f), enabled = chosen > 0, icon = ConcatIcons.Check)
            }
            ui.stage == PlanStage.Done -> {
                val done = ui.states.values.count { it is StepState.Done }
                Text(stringResource(R.string.phoneAi_doneOf, done.toString(), chosen.toString()), style = ConcatType.label, color = if (done == chosen) ConcatColors.fgMuted else ConcatColors.warn)
                if (ui.canUndo) GhostButton(stringResource(R.string.phoneAi_undoAll), actions.undo, Modifier.fillMaxWidth(), icon = ConcatIcons.Undo)
            }
        }
        // After the buttons: on a small screen a long list would push them out of sight.
        for (line in lines) PlanRow(line, on = line.ids.any { it !in ui.off }, line.ids.mapNotNull(ui.states::get), open = proposed && !ui.busy, actions)
        if (ui.dropped > 0) PanelLabel(stringResource(R.string.phoneAi_dropped, ui.dropped.toString()))
    }
}

@Composable
private fun PlanRow(line: PlanLine, on: Boolean, states: List<StepState>, open: Boolean, actions: PlanActions) {
    val failed = states.firstNotNullOfOrNull { it as? StepState.Failed }
    val doing = states.any { it is StepState.Doing }
    val done = states.isNotEmpty() && states.all { it is StepState.Done }
    val said = stringResource(if (on) R.string.phoneAi_taken else R.string.phoneAi_left)
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.sm))
            .clickable(enabled = open, role = Role.Checkbox) { actions.switch(line.ids, !on) }
            .semantics { stateDescription = said }
            .alpha(if (on) 1f else 0.45f)
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Spacing.sm),
    ) {
        val fill = when {
            failed != null -> ConcatColors.warn
            on -> ConcatColors.accent
            else -> Color.Transparent
        }
        Box(Modifier.size(22.dp).clip(CircleShape).background(fill.copy(alpha = if (done || open || failed != null) fill.alpha else fill.alpha * 0.4f)).border(1.5.dp, if (on) fill else ConcatColors.line, CircleShape), contentAlignment = Alignment.Center) {
            if (failed != null) ConcatIcon(ConcatIcons.Close, tint = Color.White, size = 13.dp) else if (on && (open || done)) ConcatIcon(ConcatIcons.Check, tint = Color.White, size = 13.dp)
        }
        Column(Modifier.weight(1f)) {
            Text(line.title, style = ConcatType.body, color = if (doing) ConcatColors.accent else ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (line.detail.isNotEmpty()) Text(line.detail, style = ConcatType.label, color = ConcatColors.fgMuted, maxLines = 2, overflow = TextOverflow.Ellipsis)
            failed?.let { Text(it.why ?: stringResource(R.string.phoneAi_noChange), style = ConcatType.label, color = ConcatColors.warn) }
        }
        if (line.at != null) IconAction(ConcatIcons.Eye, stringResource(R.string.phoneCheck_show), { actions.show(line.at) }, tint = ConcatColors.fgMuted, size = 18.dp)
    }
}
