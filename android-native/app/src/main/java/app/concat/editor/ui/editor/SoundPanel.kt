// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.ProjectView
import app.concat.editor.api.ShelfSound
import app.concat.editor.api.Sounding
import app.concat.editor.api.VoiceMix
import app.concat.editor.api.shareAt
import app.concat.editor.api.volumeAt
import app.concat.editor.api.volumeKeys
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.AlertDialog
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.TextButton
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.secondsLabel
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs

/** The pages of the sound screen. */
enum class SoundTab(@StringRes val label: Int) {
    Shelf(R.string.sounds_sounds),
    Styles(R.string.phoneSound_styles),
    Voice(R.string.voice_voiceLevel),
    Volume(R.string.phoneCommon_volume),
    Equalizer(R.string.phoneSound_equalizer),
    Process(R.string.phoneSound_process),
    Duck(R.string.phoneSound_duck),
}

/** Everything that is heard: the shelf of sounds, a clip's voice, its volume over time, and music under speech. */
@Composable
fun SoundPanel(sound: SoundViewModel, editor: EditorViewModel, tab: SoundTab, onTab: (SoundTab) -> Unit, onImport: () -> Unit, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val now by sound.ui.collectAsStateWithLifecycle()
    // Nothing plays on once the screen is away.
    DisposableEffect(tab) { onDispose { sound.hush() } }
    LaunchedEffect(tab, ui.view != null) { if (tab != SoundTab.Shelf && tab != SoundTab.Duck) editor.chooseSound() }

    ToolPanel(stringResource(R.string.common_audio), onClose = onClose, scroll = tab != SoundTab.Shelf) {
        GlassTabs(SoundTab.entries.map { stringResource(it.label) }, tab.ordinal, { onTab(SoundTab.entries[it]) }, Modifier.fillMaxWidth())
        val clip = ui.view?.clip(ui.selected)?.takeIf { it.hasSound }
        if (clip == null && tab != SoundTab.Shelf && tab != SoundTab.Duck) return@ToolPanel PanelLabel(stringResource(R.string.phoneSound_choose))
        if (tab != SoundTab.Shelf && tab != SoundTab.Duck && tab != SoundTab.Voice) LevelMeter(editor, ui.playing)
        when (tab) {
            SoundTab.Shelf -> ShelfPage(sound, now, editor, onImport)
            SoundTab.Voice -> clip?.let { VoicePage(sound, now, editor, ui, it) }
            SoundTab.Volume -> clip?.let { VolumePage(editor, ui, it) }
            SoundTab.Styles -> clip?.let { StylesPage(editor, ui, it) }
            SoundTab.Equalizer -> clip?.let { EqualizerPage(editor, ui, it) }
            SoundTab.Process -> clip?.let { ProcessPage(editor, ui, it) }
            SoundTab.Duck -> DuckPage(sound, now, editor, ui)
        }
    }
}

@Composable
private fun Chips(content: @Composable () -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) { content() }

private fun percent(value: Float) = "${Math.round(value * 100)}%"

// -- the shelf --

private const val MINE = "mine"

/** The kinds the app's own sounds are known to come in; another shows as its list names it. */
@Composable
private fun categoryName(category: String): String = when (category.lowercase()) {
    "whoosh" -> stringResource(R.string.sounds_catWhoosh)
    "impact" -> stringResource(R.string.sounds_catImpact)
    "riser" -> stringResource(R.string.sounds_catRiser)
    "ambience" -> stringResource(R.string.sounds_catAmbience)
    "music" -> stringResource(R.string.sounds_catMusic)
    else -> category
}

@Composable
private fun ColumnScope.ShelfPage(sound: SoundViewModel, now: SoundUi, editor: EditorViewModel, onImport: () -> Unit) {
    // None picked is all of them.
    var picked by rememberSaveable { mutableStateOf<String?>(null) }
    var leaving by remember { mutableStateOf<ShelfSound?>(null) }
    val pickOwn = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { sound.keep(it) }
    LaunchedEffect(Unit) { sound.look() }

    Chips {
        ChoiceChip(stringResource(R.string.common_all), picked == null, { picked = null })
        ChoiceChip(stringResource(R.string.sounds_mine), picked == MINE, { picked = MINE })
        for (category in now.shelf.categories) ChoiceChip(categoryName(category), picked == category, { picked = category })
    }
    now.shelfError?.let { why ->
        Text(why, style = ConcatType.label, color = ConcatColors.warn)
        if (!now.shelf.listed) GhostButton(stringResource(R.string.phoneSound_again), { sound.look(again = true) }, height = 34.dp)
    }
    if (now.looking) LinearProgressIndicator(Modifier.fillMaxWidth())
    val shown = now.shelf.sounds.filter {
        when (picked) {
            null -> true
            MINE -> it.own
            else -> !it.own && it.category == picked
        }
    }
    if (shown.isEmpty() && !now.looking) {
        PanelLabel(stringResource(if (now.unpublished && picked != MINE) R.string.phoneSound_noneYet else R.string.sounds_noSoundsYet))
    }
    // Weighted, so the buttons under the list stay in sight.
    LazyColumn(Modifier.weight(1f, fill = false).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        items(shown, key = { it.id }) { one ->
            SoundRow(
                one,
                playing = now.playing == one.id,
                coming = now.coming?.takeIf { it.first == one.id }?.second,
                onListen = { sound.listen(one, editor) },
                onLay = { sound.place(one, editor) },
                onDrop = if (one.own) ({ leaving = one }) else null,
            )
        }
    }
    Chips {
        GhostButton(stringResource(R.string.phoneSound_toShelf), { pickOwn.launch(arrayOf("audio/*")) }, icon = ConcatIcons.Plus, height = 36.dp)
        GhostButton(stringResource(R.string.phoneSound_straight), onImport, icon = ConcatIcons.Import, height = 36.dp)
    }

    leaving?.let { one ->
        AlertDialog(
            onDismissRequest = { leaving = null },
            title = { Text(one.name) },
            text = { Text(stringResource(R.string.phoneSound_dropAsk)) },
            confirmButton = {
                TextButton(onClick = {
                    sound.drop(one)
                    leaving = null
                }) { Text(stringResource(R.string.common_remove)) }
            },
            dismissButton = { TextButton(onClick = { leaving = null }) { Text(stringResource(R.string.common_cancel)) } },
        )
    }
}

/** One sound: a tap listens, the plus lays it at the playhead. */
@Composable
private fun SoundRow(sound: ShelfSound, playing: Boolean, coming: Float?, onListen: () -> Unit, onLay: () -> Unit, onDrop: (() -> Unit)?) {
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.md)).background(if (playing) ConcatColors.accentSoft else ConcatColors.panel)
            .clickable(onClickLabel = stringResource(if (playing) R.string.previewPane_pause else R.string.previewPane_play), onClick = onListen)
            .padding(horizontal = Spacing.xs, vertical = 2.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconAction(
                if (playing) ConcatIcons.Stop else ConcatIcons.Play, stringResource(if (playing) R.string.previewPane_pause else R.string.previewPane_play), onListen,
                tint = if (playing) ConcatColors.accentHover else ConcatColors.fg, size = 18.dp,
            )
            Column(Modifier.weight(1f).padding(horizontal = Spacing.xs)) {
                Text(sound.name, style = ConcatType.label, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val kind = if (sound.own) stringResource(R.string.sounds_mine) else categoryName(sound.category)
                Text(listOf(kind, secondsLabel(sound.duration)).filter { it.isNotBlank() }.joinToString(" · "), style = ConcatType.caption, color = ConcatColors.fgDim, maxLines = 1)
            }
            if (onDrop != null) IconAction(ConcatIcons.Trash, stringResource(R.string.common_remove), onDrop, tint = ConcatColors.fgMuted, size = 18.dp)
            IconAction(ConcatIcons.Plus, stringResource(R.string.phoneSound_lay), onLay, tint = ConcatColors.accentHover)
        }
        if (coming != null) LinearProgressIndicator(progress = { coming }, modifier = Modifier.fillMaxWidth().padding(bottom = 4.dp))
    }
}

// -- the voice --

@Composable
private fun VoicePage(sound: SoundViewModel, now: SoundUi, editor: EditorViewModel, ui: EditorUi, clip: Clip) {
    val view = ui.view ?: return
    val mix = clip.voice
    var kind by remember(clip.id) { mutableStateOf(mix?.kind ?: VoiceMix.SPEECH) }
    var everywhere by rememberSaveable { mutableStateOf(false) }
    val clips = if (everywhere) Sounding.row(view, clip) else listOf(clip)
    fun set(next: VoiceMix?) = sound.setVoice(editor, clips, next)
    // A project opened again: what it asks for is set apart, at once where it already is.
    LaunchedEffect(clip.id) { if (clip.voice != null && now.splitting == null && !now.unsplit) sound.split(editor) }

    now.splitting?.let { (fetching, fraction) ->
        PanelLabel(stringResource(if (fetching) R.string.voice_downloading else R.string.voice_isolating, (fraction * 100).toInt()))
        LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
        GhostButton(stringResource(R.string.common_cancel), sound::cancelSplit, height = 34.dp)
    }
    now.voiceError?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
    if (now.unsplit && mix != null && now.splitting == null) {
        PanelLabel(stringResource(R.string.phoneSound_unsplit))
        AccentButton(stringResource(R.string.phoneSound_split), { sound.split(editor) }, height = 34.dp)
    }
    Chips {
        for ((id, name) in listOf(VoiceMix.SPEECH to R.string.phoneSound_speech, VoiceMix.VOCALS to R.string.phoneSound_vocals)) {
            ChoiceChip(stringResource(name), kind == id, {
                kind = id
                if (mix != null && mix.kind != id) set(mix.copy(kind = id))
            })
        }
    }
    PanelLabel(stringResource(if (kind == VoiceMix.VOCALS) R.string.phoneSound_vocalsNote else R.string.phoneSound_speechNote))
    val keep = mix != null && mix.background == 0.0 && mix.voice > 0.0
    val away = mix != null && mix.voice == 0.0 && mix.background > 0.0
    Chips {
        ChoiceChip(stringResource(R.string.phoneSound_whole), mix == null, { if (mix != null) set(null) }, enabled = !ui.busy)
        ChoiceChip(stringResource(R.string.voice_keepOnly), keep, { set(VoiceMix(kind, 1.0, 0.0)) }, enabled = !ui.busy)
        ChoiceChip(stringResource(R.string.voice_remove), away, { set(VoiceMix(kind, 0.0, 1.0)) }, enabled = !ui.busy)
        if (Sounding.row(view, clip).size > 1) ChoiceChip(stringResource(R.string.phoneHits_allClips), everywhere, { everywhere = !everywhere })
    }
    if (mix != null) {
        var voice by remember(mix) { mutableFloatStateOf(mix.voice.toFloat()) }
        var rest by remember(mix) { mutableFloatStateOf(mix.background.toFloat()) }
        ValueSlider(stringResource(R.string.voice_voiceLevel), voice, 0f..2f, ::percent, onChange = { voice = it }, onDone = { set(mix.copy(voice = voice.toDouble())) })
        ValueSlider(stringResource(R.string.voice_backgroundLevel), rest, 0f..2f, ::percent, onChange = { rest = it }, onDone = { set(mix.copy(background = rest.toDouble())) })
    }
}

// -- the volume --

@Composable
private fun VolumePage(editor: EditorViewModel, ui: EditorUi, clip: Clip) {
    val at = clip.shareAt(editor.position)
    val heard = clip.volumeAt(at).toFloat()
    val keys = clip.volumeKeys
    val onKey = editor.onVolumeKey(clip)
    // What the finger has the slider at, until the edit says it back or the playhead goes elsewhere.
    var held by remember(clip, if (ui.playing) -1.0 else editor.position) { mutableStateOf<Float?>(null) }
    // The number first: on a small screen the rest is a scroll away.
    ValueSlider(
        stringResource(R.string.phoneCommon_volume), (held ?: heard).coerceIn(0f, 2f), 0f..2f, ::percent,
        onChange = { held = it }, onDone = { held?.let { editor.setVolume(it.toDouble()) } },
    )
    Chips {
        for (preset in listOf(0f, 0.5f, 1f, 1.5f, 2f)) ChoiceChip(percent(preset), selected = abs(heard - preset) < 1e-3, onClick = { editor.setVolume(preset.toDouble()) })
    }
    LoudnessRow(editor, ui, clip)
    VolumeLine(clip, at) { share -> editor.scrubTo((clip.start + share * clip.duration).coerceAtMost(clip.end - 1e-3)) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        IconAction(ConcatIcons.StepBack, stringResource(R.string.phoneSound_keyBefore), { editor.seekVolumeKey(false) }, enabled = keys.isNotEmpty(), size = 20.dp)
        IconAction(
            if (onKey) ConcatIcons.KeyframeFilled else ConcatIcons.Keyframe, stringResource(R.string.phoneEditor_keyframe), editor::toggleVolumeKey,
            enabled = !ui.busy, tint = if (onKey) ConcatColors.accent else ConcatColors.fg,
        )
        IconAction(ConcatIcons.StepForward, stringResource(R.string.phoneSound_keyAfter), { editor.seekVolumeKey(true) }, enabled = keys.isNotEmpty(), size = 20.dp)
        Spacer(Modifier.weight(1f))
        if (keys.isNotEmpty()) GhostButton(stringResource(R.string.phoneSound_clearKeys), { editor.clearVolumeKeys(listOf(clip.id)) }, height = 34.dp)
    }
    if (keys.isEmpty()) PanelLabel(stringResource(R.string.phoneSound_keysNote))
    Chips {
        if (clip.kind == ClipKind.Video) {
            ChoiceChip(stringResource(if (clip.muted) R.string.phonePanels_mutedTap else R.string.phonePanels_muteClip), selected = clip.muted, onClick = editor::toggleMute)
        }
        val apart = clip.soundOf != null || ui.view?.clips.orEmpty().any { it.soundOf == clip.id }
        if (apart || clip.kind == ClipKind.Video) {
            GhostButton(stringResource(if (apart) R.string.studio_reattachAudio else R.string.studio_detachAudio), editor::toggleDetached, enabled = !ui.busy, icon = ConcatIcons.Link, height = 34.dp)
        }
    }
}

/** The volume over the clip, its keyframes on it and the playhead across; a tap goes there. */
@Composable
private fun VolumeLine(clip: Clip, at: Double, onSeek: (Double) -> Unit) {
    val seek by rememberUpdatedState(onSeek)
    val keys = clip.volumeKeys
    val top = maxOf(2.0, keys.maxOfOrNull { it.value } ?: 0.0, clip.volume)
    Box(Modifier.fillMaxWidth().height(56.dp).clip(RoundedCornerShape(Radii.md)).background(ConcatColors.well)) {
        Canvas(
            Modifier.fillMaxWidth().height(56.dp)
                .pointerInput(clip.id) { detectTapGestures { seek((it.x / size.width).toDouble().coerceIn(0.0, 1.0)) } },
        ) {
            val pad = 8.dp.toPx()
            fun y(value: Double) = (size.height - pad - (value / top) * (size.height - 2 * pad)).toFloat()
            drawLine(ConcatColors.line, Offset(0f, y(1.0)), Offset(size.width, y(1.0)), 1.dp.toPx())
            val line = Path()
            val steps = 160
            for (step in 0..steps) {
                val share = step / steps.toDouble()
                val x = (share * size.width).toFloat()
                if (step == 0) line.moveTo(x, y(clip.volumeAt(share))) else line.lineTo(x, y(clip.volumeAt(share)))
            }
            drawPath(line, ConcatColors.accentHover, style = Stroke(2.dp.toPx()))
            for (key in keys) if (key.at in 0.0..1.0) drawCircle(ConcatColors.fgHot, 3.5.dp.toPx(), Offset((key.at * size.width).toFloat(), y(key.value)))
            val x = (at * size.width).toFloat()
            drawLine(ConcatColors.fg, Offset(x, 0f), Offset(x, size.height), 1.5.dp.toPx())
        }
    }
}

// -- music under speech --

@Composable
private fun DuckPage(sound: SoundViewModel, now: SoundUi, editor: EditorViewModel, ui: EditorUi) {
    val view: ProjectView = ui.view ?: return
    val songs = Sounding.songs(view)
    var picked by rememberSaveable { mutableStateOf<String?>(null) }
    var level by rememberSaveable { mutableFloatStateOf(0.25f) }
    var fade by rememberSaveable { mutableFloatStateOf(0.3f) }
    val chosen = picked?.takeIf { id -> songs.any { it.first().mediaId == id } } ?: Sounding.first(songs, ui.selected)
    val music = songs.firstOrNull { it.first().mediaId == chosen }.orEmpty()

    if (songs.isEmpty()) return PanelLabel(stringResource(R.string.phoneSound_noMusic))
    now.listening?.let { fraction ->
        PanelLabel(stringResource(R.string.phoneSound_listening, (fraction * 100).toInt()))
        LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
        GhostButton(stringResource(R.string.common_cancel), sound::cancelDuck, height = 34.dp)
        return
    }
    PanelLabel(now.duckSaid ?: stringResource(R.string.phoneSound_duckNote))
    if (songs.size > 1) {
        Chips { for (song in songs) ChoiceChip(song.first().name.take(28), song.first().mediaId == chosen, { picked = song.first().mediaId }) }
    }
    ValueSlider(stringResource(R.string.phoneSound_left), level, 0f..1f, ::percent, onChange = { level = it })
    ValueSlider(stringResource(R.string.phoneSound_fade), fade, 0.05f..1.5f, { secondsLabel(it.toDouble()) }, onChange = { fade = it })
    Chips {
        AccentButton(
            stringResource(R.string.phoneSound_duckGo), { sound.duck(editor, music.map { it.id }, level.toDouble(), fade.toDouble()) },
            enabled = !ui.busy, icon = ConcatIcons.Meter, height = 36.dp,
        )
        if (music.any { it.volumeKeys.isNotEmpty() }) GhostButton(stringResource(R.string.phoneSound_clearKeys), { editor.clearVolumeKeys(music.map { it.id }) }, height = 36.dp)
    }
}
