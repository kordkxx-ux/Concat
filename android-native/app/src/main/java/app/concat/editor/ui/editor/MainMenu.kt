// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.annotation.StringRes
import androidx.compose.ui.graphics.vector.ImageVector
import app.concat.editor.R
import app.concat.editor.ui.icons.ConcatIcons

/** What a person came to do: the main menu's pages, in their order. */
enum class Section(@StringRes val label: Int) {
    Media(R.string.common_media),
    Beat(R.string.phoneMenu_beat),
    Effects(R.string.common_effects),
    Text(R.string.common_text),
    Sound(R.string.common_audio),
    Frame(R.string.phoneMenu_frame),
    Ai(R.string.phoneAi_title),
}

/** One tool of the menu shown while nothing is selected; [id] is what the person's order names it by. Each is on one page only. */
class MainTool(val id: String, val icon: ImageVector, @StringRes val label: Int, val section: Section)

/** The main menu, in the order it comes in. */
val MAIN_TOOLS: List<MainTool> = listOf(
    MainTool("media", ConcatIcons.Import, R.string.phoneTimeline_addMedia, Section.Media),
    MainTool("overlay", ConcatIcons.Image, R.string.phoneEditor_overlay, Section.Media),
    MainTool("edit", ConcatIcons.Split, R.string.titleBar_edit, Section.Media),
    MainTool("pick", ConcatIcons.Pointer, R.string.phoneTimeline_pick, Section.Media),
    MainTool("marker", ConcatIcons.Tag, R.string.phoneTimeline_marker, Section.Media),
    MainTool("versions", ConcatIcons.Clock, R.string.phoneVersions_title, Section.Media),
    MainTool("beats", ConcatIcons.Wand, R.string.beats_title, Section.Beat),
    MainTool("mixtape", ConcatIcons.Meter, R.string.phoneMixtape_title, Section.Beat),
    MainTool("football", ConcatIcons.Reverse, R.string.phoneFootball_title, Section.Beat),
    MainTool("repeat", ConcatIcons.Copy, R.string.phoneRepeat_title, Section.Beat),
    MainTool("headbump", ConcatIcons.MirrorRotate, R.string.phoneHead_title, Section.Beat),
    MainTool("hits", ConcatIcons.Curves, R.string.phoneHits_title, Section.Beat),
    MainTool("react", ConcatIcons.Meter, R.string.phoneReact_title, Section.Beat),
    MainTool("effects", ConcatIcons.Brush, R.string.common_effects, Section.Effects),
    MainTool("presets", ConcatIcons.Sun, R.string.phoneLibrary_presets, Section.Effects),
    MainTool("transitions", ConcatIcons.Transition, R.string.mediaPane_transitions, Section.Effects),
    MainTool("filters", ConcatIcons.Filter, R.string.mediaPane_filters, Section.Effects),
    MainTool("colour", ConcatIcons.Pipette, R.string.phoneLibrary_colour, Section.Effects),
    MainTool("motionblur", ConcatIcons.Waveform, R.string.phoneBlur_title, Section.Effects),
    MainTool("livephoto", ConcatIcons.Image, R.string.phoneLive_title, Section.Effects),
    MainTool("clones", ConcatIcons.Group, R.string.phoneClones_title, Section.Effects),
    MainTool("text", ConcatIcons.TextMark, R.string.phonePanels_addText, Section.Text),
    MainTool("captions", ConcatIcons.Rows, R.string.mediaPane_autoCaptions, Section.Text),
    MainTool("captionlist", ConcatIcons.Search, R.string.captions_captionList, Section.Text),
    MainTool("script", ConcatIcons.AlignLeft, R.string.phoneScript_title, Section.Text),
    MainTool("stickers", ConcatIcons.Sticker, R.string.mediaPane_stickers, Section.Text),
    MainTool("doodle", ConcatIcons.Brush, R.string.phoneDoodle_title, Section.Text),
    MainTool("sounds", ConcatIcons.Music, R.string.sounds_sounds, Section.Sound),
    MainTool("fromphone", ConcatIcons.Import, R.string.phoneSound_fromPhone, Section.Sound),
    MainTool("voiceover", ConcatIcons.Mic, R.string.voiceover_title, Section.Sound),
    MainTool("speech", ConcatIcons.Waveform, R.string.speech_textToSpeech, Section.Sound),
    MainTool("soundstyles", ConcatIcons.Sparkle, R.string.phoneSound_styles, Section.Sound),
    MainTool("equalizer", ConcatIcons.Sliders, R.string.phoneSound_equalizer, Section.Sound),
    MainTool("process", ConcatIcons.Waveform, R.string.phoneSound_process, Section.Sound),
    MainTool("voice", ConcatIcons.Sliders, R.string.voice_title, Section.Sound),
    MainTool("duck", ConcatIcons.Meter, R.string.phoneSound_duck, Section.Sound),
    MainTool("volume", ConcatIcons.Volume, R.string.phoneCommon_volume, Section.Sound),
    MainTool("aspect", ConcatIcons.Fit, R.string.phoneEditor_aspect, Section.Frame),
    MainTool("background", ConcatIcons.Slot, R.string.clipInspector_background, Section.Frame),
    MainTool("collage", ConcatIcons.Rows, R.string.phoneCollage_title, Section.Frame),
    MainTool("reframe", ConcatIcons.Frame, R.string.phoneReframe_title, Section.Frame),
    MainTool("cutout", ConcatIcons.Razor, R.string.phoneCutout_title, Section.Frame),
    MainTool("track", ConcatIcons.Pointer, R.string.phoneTrack_title, Section.Frame),
    MainTool("stabilize", ConcatIcons.Hand, R.string.clipInspector_stabilize, Section.Frame),
    MainTool("camera", ConcatIcons.Camera, R.string.phoneRig_camera, Section.Frame),
    MainTool("ai", ConcatIcons.Sparkle, R.string.phoneAi_title, Section.Ai),
    MainTool("critic", ConcatIcons.Eye, R.string.phoneCheck_title, Section.Ai),
)

/** The main menu in the person's [order]; tools newer than the order come after it. */
fun orderedTools(order: List<String>): List<MainTool> {
    val placed = order.mapNotNull { id -> MAIN_TOOLS.firstOrNull { it.id == id } }.distinct()
    return placed + MAIN_TOOLS.filter { it !in placed }
}

/** One page of the main menu: its [label], and what is on it; the first can be what was last used, of no [section]. */
class MenuPage(val section: Section?, @StringRes val label: Int, val tools: List<MainTool>)

/** The menu's pages: the last used tools, then each section in the person's order. Tools put away are on none, and a page left empty is not there. */
fun menuPages(order: List<String>, hidden: Set<String>, recent: List<String>): List<MenuPage> {
    val shown = orderedTools(order).filter { it.id !in hidden }
    val last = recent.mapNotNull { id -> shown.firstOrNull { it.id == id } }
    return buildList {
        if (last.isNotEmpty()) add(MenuPage(null, R.string.phoneLibrary_recent, last))
        for (section in Section.entries) {
            shown.filter { it.section == section }.takeIf { it.isNotEmpty() }?.let { add(MenuPage(section, section.label, it)) }
        }
    }
}

/** [order] with the tool [id] put [by] places on among those of its section. */
fun movedTool(order: List<String>, id: String, by: Int): List<String> {
    val all = orderedTools(order)
    val tool = all.firstOrNull { it.id == id } ?: return order
    val peers = all.filter { it.section == tool.section }
    val other = peers.getOrNull(peers.indexOf(tool) + by) ?: return order
    return all.map {
        when (it) {
            tool -> other.id
            other -> tool.id
            else -> it.id
        }
    }
}

/** What was used, [id] now the last: the newest first, and no more than one row holds. */
fun usedTool(recent: List<String>, id: String): List<String> = (listOf(id) + recent.filter { it != id }).take(6)
