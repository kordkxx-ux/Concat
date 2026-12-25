// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.annotation.StringRes
import androidx.compose.ui.graphics.vector.ImageVector
import app.concat.editor.R
import app.concat.editor.ui.icons.ConcatIcons

/** One tool of the menu shown while nothing is selected; [id] is what the person's order names it by. */
class MainTool(val id: String, val icon: ImageVector, @StringRes val label: Int)

/** The main menu, in the order it comes in. */
val MAIN_TOOLS: List<MainTool> = listOf(
    MainTool("beats", ConcatIcons.Wand, R.string.beats_title),
    MainTool("mixtape", ConcatIcons.Meter, R.string.phoneMixtape_title),
    MainTool("football", ConcatIcons.Reverse, R.string.phoneFootball_title),
    MainTool("effects", ConcatIcons.Brush, R.string.common_effects),
    MainTool("presets", ConcatIcons.Sun, R.string.phoneLibrary_presets),
    MainTool("ai", ConcatIcons.Sparkle, R.string.phoneAi_title),
    MainTool("critic", ConcatIcons.Eye, R.string.phoneCheck_title),
    MainTool("colour", ConcatIcons.Pipette, R.string.phoneLibrary_colour),
    MainTool("motionblur", ConcatIcons.Waveform, R.string.phoneBlur_title),
    MainTool("headbump", ConcatIcons.MirrorRotate, R.string.phoneHead_title),
    MainTool("cutout", ConcatIcons.Razor, R.string.phoneCutout_title),
    MainTool("transitions", ConcatIcons.Transition, R.string.mediaPane_transitions),
    MainTool("media", ConcatIcons.Import, R.string.common_media),
    MainTool("audio", ConcatIcons.Music, R.string.common_audio),
    MainTool("text", ConcatIcons.TextMark, R.string.common_text),
    MainTool("captions", ConcatIcons.Rows, R.string.captions_captions),
    MainTool("script", ConcatIcons.AlignLeft, R.string.phoneScript_title),
    MainTool("overlay", ConcatIcons.Image, R.string.phoneEditor_overlay),
    MainTool("stickers", ConcatIcons.Sticker, R.string.mediaPane_stickers),
    MainTool("filters", ConcatIcons.Filter, R.string.mediaPane_filters),
    MainTool("hits", ConcatIcons.Curves, R.string.phoneHits_title),
    MainTool("track", ConcatIcons.Pointer, R.string.phoneTrack_title),
    MainTool("reframe", ConcatIcons.Frame, R.string.phoneReframe_title),
    MainTool("stabilize", ConcatIcons.Hand, R.string.clipInspector_stabilize),
    MainTool("aspect", ConcatIcons.Fit, R.string.phoneEditor_aspect),
    MainTool("background", ConcatIcons.Slot, R.string.clipInspector_background),
    MainTool("camera", ConcatIcons.Camera, R.string.phoneRig_camera),
    MainTool("marker", ConcatIcons.Tag, R.string.phoneTimeline_marker),
    MainTool("pick", ConcatIcons.Pointer, R.string.phoneTimeline_pick),
    MainTool("edit", ConcatIcons.Split, R.string.titleBar_edit),
)

/** The main menu in the person's [order]; tools newer than the order come after it. */
fun orderedTools(order: List<String>): List<MainTool> {
    val placed = order.mapNotNull { id -> MAIN_TOOLS.firstOrNull { it.id == id } }.distinct()
    return placed + MAIN_TOOLS.filter { it !in placed }
}
