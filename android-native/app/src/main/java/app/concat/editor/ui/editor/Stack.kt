// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.AppliedEffect
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.PackageInfo
import app.concat.editor.api.ParamInfo
import app.concat.editor.api.Tied
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.glass.AlertDialog
import app.concat.editor.ui.glass.DropdownMenu
import app.concat.editor.ui.glass.OutlinedTextField
import app.concat.editor.ui.glass.Slider
import app.concat.editor.ui.glass.Switch
import app.concat.editor.ui.glass.TextButton
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.abs
import kotlin.math.roundToInt
import org.json.JSONObject

/**
 * What is on the clip, in the order it is drawn, the last on top: each
 * link's switch, place and knobs, a knob's keyframes at the playhead, and
 * the whole stack kept as a preset, sent, or laid on every clip.
 */
@Composable
fun LayerStack(clip: Clip?, catalogue: CatalogueViewModel, editor: EditorViewModel, beats: BeatsViewModel, onReact: (Clip, Tied, ParamInfo) -> Unit, library: Library, opened: String?, modifier: Modifier = Modifier, foot: Dp = 0.dp) {
    val context = LocalContext.current
    val ui by editor.ui.collectAsStateWithLifecycle()
    var open by remember(clip?.id, opened) { mutableStateOf(clip?.videoEffects?.indexOfLast { it.id == opened }?.takeIf { it >= 0 }?.let { "videoEffects/$it" }) }
    var naming by remember { mutableStateOf(false) }
    var said by remember { mutableStateOf<String?>(null) }
    val badPaste = stringResource(R.string.phoneLibrary_noPresetInText)
    val putAway = stringResource(R.string.phoneLibrary_saved)

    fun paste() {
        val text = context.getSystemService(ClipboardManager::class.java)?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
        val taken = library.take(text)
        if (taken == null) {
            said = badPaste
        } else {
            said = "$putAway: ${taken.name}"
            if (clip != null) editor.addChain(taken.name, taken.links(), everywhere = false)
        }
    }

    if (clip == null || clip.kind == ClipKind.Transition) {
        Column(modifier.fillMaxWidth().padding(Spacing.lg), verticalArrangement = Arrangement.spacedBy(Spacing.md)) {
            PanelLabel(stringResource(R.string.phoneCatalogue_selectToAdjust))
        }
        return
    }
    // The newest is drawn last, over the rest: it is first in the list.
    val links = buildList {
        clip.filters.forEachIndexed { i, link -> add(Triple("filters", i, link)) }
        clip.videoEffects.forEachIndexed { i, link -> add(Triple("videoEffects", i, link)) }
    }.reversed()
    val list = rememberLazyListState()
    LaunchedEffect(open) {
        val at = links.indexOfFirst { "${it.first}/${it.second}" == open }
        if (at >= 0) list.animateScrollToItem(at + 1)
    }
    LazyColumn(modifier.fillMaxWidth(), state = list, contentPadding = PaddingValues(start = Spacing.md, end = Spacing.md, top = Spacing.sm, bottom = Spacing.sm + foot), verticalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        item(key = "actions") {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    val any = clip.videoEffects.isNotEmpty()
                    GhostButton(stringResource(R.string.phoneLibrary_savePreset), { naming = true }, enabled = any, icon = ConcatIcons.Plus, height = 32.dp)
                    GhostButton(stringResource(R.string.phoneHits_allClips), { editor.copyChainToAll(clip.id) }, enabled = any, icon = ConcatIcons.Copy, height = 32.dp)
                    GhostButton(stringResource(R.string.phoneLibrary_share), { share(context, library.asText(Preset("shared", clip.name.ifBlank { "Preset" }.take(40), "Own", clip.videoEffects.map { it.raw }))) }, enabled = any, icon = ConcatIcons.Export, height = 32.dp)
                    GhostButton(stringResource(R.string.phoneLibrary_paste), ::paste, icon = ConcatIcons.Import, height = 32.dp)
                    GhostButton(stringResource(R.string.phoneLibrary_clear), { editor.removeLinks(clip.id, links.map { it.first to it.second }) }, enabled = links.isNotEmpty(), icon = ConcatIcons.Trash, height = 32.dp)
                }
                said?.let { PanelLabel(it) }
                if (links.isEmpty()) PanelLabel(stringResource(R.string.phoneCatalogue_nothingApplied), Modifier.padding(vertical = Spacing.lg))
            }
        }
        items(links, key = { "${clip.id}/${it.first}/${it.second}/${it.third.id}" }) { (field, index, link) ->
            val key = "$field/$index"
            val size = if (field == "filters") clip.filters.size else clip.videoEffects.size
            StackCard(
                clip, field, index, size, link, catalogue.find(link.id), editor,
                position = editor.position,
                open = open == key,
                onOpen = { open = if (open == key) null else key },
                onPulse = { knob -> beats.pulse(editor, clip.id, index, knob) },
                onReact = { knob -> onReact(clip, Tied.at(clip, index, knob.key), knob) },
            )
        }
    }
    if (naming) {
        var name by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { naming = false },
            title = { Text(stringResource(R.string.phoneLibrary_savePreset), style = ConcatType.title) },
            text = { OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true, label = { Text(stringResource(R.string.common_name)) }) },
            confirmButton = {
                TextButton(enabled = name.isNotBlank(), onClick = {
                    library.save(name, clip.videoEffects.map { it.raw })?.let { said = "$putAway: ${it.name}" }
                    naming = false
                }) { Text(stringResource(R.string.phoneCommon_done)) }
            },
            dismissButton = { TextButton(onClick = { naming = false }) { Text(stringResource(R.string.common_cancel)) } },
        )
    }
}

private fun share(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    context.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}

@Composable
private fun StackCard(
    clip: Clip,
    field: String,
    index: Int,
    size: Int,
    link: AppliedEffect,
    pkg: PackageInfo?,
    editor: EditorViewModel,
    position: Double,
    open: Boolean,
    onOpen: () -> Unit,
    onPulse: (ParamInfo) -> Unit,
    onReact: (ParamInfo) -> Unit,
) {
    var menu by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(Radii.lg)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(ConcatColors.panel)
            .border(1.dp, if (open) ConcatColors.accent.copy(alpha = 0.6f) else ConcatColors.line, shape),
    ) {
        Row(Modifier.fillMaxWidth().clickable(onClick = onOpen).padding(6.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(42.dp).clip(RoundedCornerShape(Radii.md)).alpha(if (link.enabled) 1f else 0.35f)) { PackagePicture(link.id, pkg?.name ?: link.id, Modifier.fillMaxSize()) }
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(pkg?.name ?: link.id, style = ConcatType.heading, color = if (link.enabled) ConcatColors.fg else ConcatColors.fgDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val keyed = link.keys.size
                Text(
                    categoryLabel(pkg?.category ?: "") + if (keyed > 0) "  \u25C6 $keyed" else "",
                    style = ConcatType.caption, color = if (keyed > 0) ConcatColors.accent else ConcatColors.fgDim, maxLines = 1,
                )
            }
            IconAction(ConcatIcons.ChevronUp, stringResource(R.string.phoneLibrary_up), { editor.moveLink(clip.id, field, index, index + 1) }, enabled = index < size - 1, size = 18.dp, box = 34.dp)
            IconAction(ConcatIcons.ChevronDown, stringResource(R.string.phoneLibrary_down), { editor.moveLink(clip.id, field, index, index - 1) }, enabled = index > 0, size = 18.dp, box = 34.dp)
            IconAction(
                if (link.enabled) ConcatIcons.Eye else ConcatIcons.EyeOff, stringResource(R.string.phoneLibrary_onOff),
                { editor.setLink(clip.id, field, index, JSONObject(link.raw.toString()).put("enabled", !link.enabled)) },
                tint = if (link.enabled) ConcatColors.fg else ConcatColors.fgDim, size = 20.dp, box = 34.dp,
            )
            Box {
                IconAction(ConcatIcons.More, stringResource(R.string.trackHeader_more), { menu = true }, size = 18.dp, box = 34.dp)
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.studio_duplicate)) }, leadingIcon = { ConcatIcon(ConcatIcons.Copy, size = 18.dp) }, onClick = {
                        menu = false
                        editor.duplicateLink(clip.id, field, index)
                    })
                    DropdownMenuItem(text = { Text(stringResource(R.string.phoneCommon_reset)) }, leadingIcon = { ConcatIcon(ConcatIcons.Reset, size = 18.dp) }, onClick = {
                        menu = false
                        editor.setLink(clip.id, field, index, AppliedEffect.fresh(link.id))
                    })
                    DropdownMenuItem(text = { Text(stringResource(R.string.common_remove), color = ConcatColors.danger) }, leadingIcon = { ConcatIcon(ConcatIcons.Trash, tint = ConcatColors.danger, size = 18.dp) }, onClick = {
                        menu = false
                        editor.removeLink(clip.id, field, index)
                    })
                }
            }
        }
        if (open) {
            Column(Modifier.fillMaxWidth().padding(horizontal = Spacing.md, vertical = Spacing.xs)) {
                val about = pkg?.description.orEmpty()
                if (about.isNotBlank()) Text(about, style = ConcatType.caption, color = ConcatColors.fgDim)
                val knobs = pkg?.params?.filter { it.sliderable }.orEmpty()
                if (knobs.isEmpty()) PanelLabel(stringResource(R.string.phoneCatalogue_nothingToAdjust), Modifier.padding(vertical = Spacing.sm))
                for (knob in knobs) KnobRow(clip, field, index, link, knob, editor, position, compact = false, onPulse = if (field == "videoEffects") onPulse else null, onReact = if (field == "videoEffects") onReact else null)
                Spacer(Modifier.height(6.dp))
            }
        }
    }
}

/** What a knob is worth at [at] of the clip: its own keys' line, or its plain value. */
private fun valueAt(link: AppliedEffect, knob: ParamInfo, at: Double): Double {
    val held = link.raw.optJSONObject("keys")?.optJSONArray(knob.key)
    if (held == null || held.length() == 0) return link.params[knob.key] ?: knob.default
    val points = (0 until held.length()).map { held.getJSONObject(it) }.map { it.optDouble("at") to it.optDouble("value") }.sortedBy { it.first }
    if (at <= points.first().first) return points.first().second
    val next = points.firstOrNull { it.first >= at } ?: return points.last().second
    val before = points.last { it.first < at }
    val part = (at - before.first) / (next.first - before.first).coerceAtLeast(1e-9)
    return before.second + (next.second - before.second) * part
}

/**
 * One knob: a slider, a switch or a choice. A slider's diamond puts a
 * keyframe at the playhead, and once a knob has one every change is a
 * keyframe; its wave ties it to the song: to its beats, or to its drums
 * and bands.
 */
@Composable
fun KnobRow(
    clip: Clip,
    field: String,
    index: Int,
    link: AppliedEffect,
    knob: ParamInfo,
    editor: EditorViewModel,
    position: Double,
    compact: Boolean,
    onPulse: ((ParamInfo) -> Unit)?,
    onReact: ((ParamInfo) -> Unit)? = null,
) {
    val at = ((position - clip.start) / clip.duration.coerceAtLeast(1e-6)).coerceIn(0.0, 1.0)
    val keys = link.keys[knob.key].orEmpty()
    val told = valueAt(link, knob, at)
    // The finger's own value while it moves: replies still on their way would pull it back.
    var value by remember(clip.id, field, index, link.id, knob.key) { mutableDoubleStateOf(told) }
    var touched by remember(clip.id, field, index, link.id, knob.key) { mutableLongStateOf(0L) }
    LaunchedEffect(told) { if (SystemClock.uptimeMillis() - touched > 700) value = told }
    val near = keys.firstOrNull { abs(it - at) * clip.duration < 0.03 }

    fun send(next: Double) {
        value = next
        touched = SystemClock.uptimeMillis()
        if (keys.isNotEmpty() && field == "videoEffects") {
            editor.setKeyLive(clip.id, index, knob.key, near ?: at, next)
        } else {
            editor.setLink(clip.id, field, index, link.withParam(knob.key, next))
        }
    }

    when (knob.type) {
        "bool" -> Row(verticalAlignment = Alignment.CenterVertically) {
            Text(knob.label, style = ConcatType.label, color = ConcatColors.fgMuted, modifier = Modifier.weight(1f))
            Switch(checked = value != 0.0, onCheckedChange = { send(if (it) 1.0 else 0.0) })
        }
        "enum" -> Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.padding(vertical = 4.dp)) {
            Text(knob.label, style = ConcatType.label, color = ConcatColors.fgMuted)
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                knob.values.forEachIndexed { i, option -> ChoiceChip(knob.labels.getOrNull(i) ?: option.toString(), value == option, { send(option) }) }
            }
        }
        else -> {
            val low = knob.min.toFloat()
            val high = knob.max.toFloat().coerceAtLeast(low + 1e-3f)
            val step = if (knob.type == "int") knob.step.coerceAtLeast(1.0) else knob.step
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(knob.label, style = ConcatType.label, color = ConcatColors.fgMuted, modifier = Modifier.width(if (compact) 72.dp else 88.dp), maxLines = 2, overflow = TextOverflow.Ellipsis)
                Slider(
                    value = value.toFloat().coerceIn(low, high),
                    onValueChange = { raw ->
                        var next = raw.toDouble()
                        if (step > 0) next = knob.min + ((next - knob.min) / step).roundToInt() * step
                        send(next.coerceIn(knob.min, knob.max))
                    },
                    valueRange = low..high,
                    modifier = Modifier.weight(1f).height(34.dp),
                )
                val shown = if (knob.type == "int" || step >= 1 || high - low >= 50) "%.0f".format(value) else "%.2f".format(value)
                Text("$shown${knob.unit}", style = ConcatType.timecode, color = ConcatColors.accent, modifier = Modifier.width(48.dp).padding(start = 6.dp), maxLines = 1)
                if (field == "videoEffects" && !compact) {
                    IconAction(
                        if (near != null) ConcatIcons.KeyframeFilled else ConcatIcons.Keyframe, stringResource(R.string.phoneLibrary_key),
                        { if (near != null) editor.clearKey(clip.id, index, knob.key, near) else editor.setKey(clip.id, index, knob.key, at, value) },
                        tint = if (keys.isNotEmpty()) ConcatColors.accent else ConcatColors.fgDim, size = 16.dp, box = 30.dp,
                    )
                    if (onPulse != null) {
                        var ways by remember { mutableStateOf(false) }
                        Box {
                            IconAction(
                                ConcatIcons.Waveform, stringResource(R.string.phoneReact_title), { ways = true },
                                tint = if (keys.size > 2) ConcatColors.accent else ConcatColors.fgDim, size = 16.dp, box = 30.dp,
                            )
                            DropdownMenu(expanded = ways, onDismissRequest = { ways = false }) {
                                @Composable
                                fun way(name: Int, icon: ImageVector, does: () -> Unit) = DropdownMenuItem(
                                    text = { Text(stringResource(name)) }, leadingIcon = { ConcatIcon(icon, size = 18.dp) },
                                    onClick = {
                                        ways = false
                                        does()
                                    },
                                )
                                if (onReact != null) way(R.string.phoneReact_way, ConcatIcons.Meter) { onReact(knob) }
                                way(R.string.phoneLibrary_pulse, ConcatIcons.Waveform) { onPulse(knob) }
                                if (keys.isNotEmpty()) way(R.string.phoneReact_untie, ConcatIcons.Trash) { editor.clearKeys(clip.id, index, knob.key) }
                            }
                        }
                    }
                }
            }
        }
    }
}
