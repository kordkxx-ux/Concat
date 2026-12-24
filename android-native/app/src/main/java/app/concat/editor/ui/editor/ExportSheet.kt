// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.editor

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.ApiException
import app.concat.editor.api.ExportPlan
import app.concat.editor.api.PhoneCodecs
import app.concat.editor.api.ProjectView
import app.concat.editor.export.EXPORT_MBPS
import app.concat.editor.export.EXPORT_RATES
import app.concat.editor.export.EXPORT_SIDES
import app.concat.editor.export.ExportChoice
import app.concat.editor.export.ExportCodec
import app.concat.editor.export.ExportItem
import app.concat.editor.export.ExportKind
import app.concat.editor.export.ExportPhase
import app.concat.editor.export.ExportQuality
import app.concat.editor.export.ExportTarget
import app.concat.editor.export.GIF_RATES
import app.concat.editor.export.GIF_SIDES
import app.concat.editor.export.stageLabel
import app.concat.editor.models.sizeLabel
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ValueSlider
import app.concat.editor.ui.glass.Button
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.glass.LinearProgressIndicator
import app.concat.editor.ui.glass.ModalBottomSheet
import app.concat.editor.ui.glass.OutlinedButton
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.secondsLabel
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

/** How long a GIF is offered of a longer edit, in seconds: it is some thirty times a video's size. */
private const val GIF_SECONDS = 4.0
/** The shortest stretch the two ends may leave between them. */
private const val SHORTEST = 0.1f

/** The settings, and above them the exports asked for: the one that renders, those behind it, and how the others ended. */
@Composable
fun ExportSheet(model: EditorViewModel, onDismiss: () -> Unit) {
    val items by model.exports.items.collectAsStateWithLifecycle()
    val editor by model.ui.collectAsStateWithLifecycle()
    // Where the playhead was as the sheet came up: the frame a picture is taken of.
    val at = remember { model.ui.value.position }
    var another by remember { mutableStateOf(false) }
    val close = {
        model.exports.dismiss()
        onDismiss()
    }
    ModalBottomSheet(onDismissRequest = close, tall = true) {
        Column(Modifier.fillMaxWidth().padding(Spacing.lg), verticalArrangement = Arrangement.spacedBy(Spacing.md)) {
            val view = editor.view
            if (items.isEmpty() || another) {
                if (view != null) {
                    ExportSettings(model, view, at, waits = items.any { !it.phase.ended }) { choice, span ->
                        another = false
                        model.export(choice, span, at)
                    }
                }
            } else {
                Text(stringResource(R.string.common_export), style = ConcatType.title, color = ConcatColors.fg)
                Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    for (item in items) ExportRow(model, item)
                }
                if (items.any { !it.phase.ended }) Text(stringResource(R.string.phoneSheets_carriesOn), style = ConcatType.label, color = ConcatColors.fgMuted)
                Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                    OutlinedButton(onClick = { another = true }, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.phoneExport_another), maxLines = 1) }
                    Button(onClick = close, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.phoneCommon_done), maxLines = 1) }
                }
            }
        }
    }
}

/** One export of the line. */
@Composable
private fun ExportRow(model: EditorViewModel, item: ExportItem) {
    val context = LocalContext.current
    val phase = item.phase
    val kind = when (item.kind) {
        ExportKind.Video -> stringResource(R.string.common_video)
        ExportKind.Gif -> "GIF"
        ExportKind.Frame -> stringResource(R.string.common_frame)
    }
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radii.lg)).background(ConcatColors.panel).padding(start = Spacing.md, top = Spacing.sm, bottom = Spacing.sm, end = Spacing.xs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Spacing.xs)) {
            Text("$kind · ${item.title}", style = ConcatType.heading, color = ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
            when (phase) {
                ExportPhase.Waiting -> Small(stringResource(R.string.phoneExport_waiting))
                is ExportPhase.Running -> {
                    LinearProgressIndicator(progress = { phase.fraction }, modifier = Modifier.fillMaxWidth())
                    Small(stringResource(R.string.phoneSheets_progress, (phase.fraction * 100).toInt(), stringResource(stageLabel(phase.stage))))
                }
                ExportPhase.Saving -> {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                    Small(stringResource(R.string.phoneExport_saving))
                }
                is ExportPhase.Done -> {
                    val saved = phase.note ?: stringResource(if (item.kind == ExportKind.Video) R.string.phoneExport_savedToMovies else R.string.phoneExport_savedToPictures)
                    Small("$saved · ${sizeLabel(phase.bytes)}")
                    if (item.fellBack && item.codec != null) Small(stringResource(R.string.phoneExport_fellBack, item.codec.title))
                }
                is ExportPhase.Failed -> {
                    Small(stringResource(if (phase.cancelled) R.string.phoneSheets_cancelled else R.string.phoneSheets_failed))
                    if (!phase.cancelled) Small(phase.message)
                }
            }
        }
        when {
            phase is ExportPhase.Done -> IconAction(ConcatIcons.Export, stringResource(R.string.phoneSheets_share), { context.startActivity(model.exports.shareIntent(item)) })
            !phase.ended && phase != ExportPhase.Saving -> IconAction(ConcatIcons.Close, stringResource(R.string.common_cancel), { model.exports.cancel(item.job) })
        }
    }
}

@Composable
private fun ColumnScope.ExportSettings(model: EditorViewModel, view: ProjectView, at: Double, waits: Boolean, onStart: (ExportChoice, ClosedFloatingPointRange<Double>?) -> Unit) {
    val context = LocalContext.current
    var choice by remember { mutableStateOf(model.exports.lastChoice) }
    val end = view.duration.toFloat().coerceAtLeast(SHORTEST)
    var part by remember { mutableStateOf(false) }
    var touched by remember { mutableStateOf(false) }
    var from by remember { mutableFloatStateOf(0f) }
    var to by remember { mutableFloatStateOf(end) }
    // A GIF of a long edit is offered a few seconds of it, from the playhead on.
    LaunchedEffect(choice.kind) {
        if (touched) return@LaunchedEffect
        part = choice.kind == ExportKind.Gif && end > GIF_SECONDS * 1.5
        from = if (part) at.toFloat().coerceIn(0f, end - GIF_SECONDS.toFloat()) else 0f
        to = if (part) from + GIF_SECONDS.toFloat() else end
    }
    val span = if (part && choice.kind != ExportKind.Frame) from.toDouble()..to.toDouble() else null
    val codecs = phoneCodecs(model, view, choice)
    val (plan, refusal) = planned(model, view, choice, span, at)

    // The progress notification needs the permission from API 33; the
    // export runs either way.
    val askNotifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { onStart(choice, span) }
    fun start() {
        val needs = Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        if (needs) askNotifications.launch(Manifest.permission.POST_NOTIFICATIONS) else onStart(choice, span)
    }

    Text(stringResource(R.string.common_export), style = ConcatType.title, color = ConcatColors.fg)
    GlassTabs(
        listOf(stringResource(R.string.common_video), "GIF", stringResource(R.string.common_frame)),
        picked = choice.kind.ordinal,
        onPick = { choice = choice.copy(kind = ExportKind.entries[it]) },
    )
    Column(Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(Spacing.md)) {
        when (choice.kind) {
            ExportKind.Video -> VideoSettings(choice, codecs) { choice = it }
            ExportKind.Gif -> {
                Setting(stringResource(R.string.export_resolution)) {
                    ChoiceChips(GIF_SIDES, choice.gifSide, { "${it}p" }) { choice = choice.copy(gifSide = it) }
                }
                Setting(stringResource(R.string.common_frameRate)) {
                    ChoiceChips(GIF_RATES, choice.gifFps, { "$it" }) { choice = choice.copy(gifFps = it) }
                }
            }
            ExportKind.Frame -> Small(stringResource(R.string.phoneExport_frameAt, secondsLabel(at)))
        }
        if (choice.kind != ExportKind.Frame) {
            Setting(stringResource(R.string.motion_length)) {
                ChoiceChips(listOf(false, true), part, { stringResource(if (it) R.string.phoneExport_part else R.string.phoneExport_whole) }) {
                    part = it
                    touched = true
                }
            }
            if (part) {
                ValueSlider(stringResource(R.string.shapePanel_from), from, 0f..end, { secondsLabel(it.toDouble()) }, {
                    touched = true
                    from = it.coerceAtMost(end - SHORTEST).coerceAtLeast(0f)
                    to = to.coerceAtLeast(from + SHORTEST).coerceAtMost(end)
                })
                ValueSlider(stringResource(R.string.shapePanel_to), to, 0f..end, { secondsLabel(it.toDouble()) }, {
                    touched = true
                    to = it.coerceIn(SHORTEST, end)
                    from = from.coerceAtMost(to - SHORTEST).coerceAtLeast(0f)
                })
            }
        }
    }
    if (plan != null) PlanLines(plan, choice)
    if (refusal != null) Text(refusal, style = ConcatType.label, color = ConcatColors.warn)
    if (waits) Small(stringResource(R.string.phoneExport_goesInLine))
    Button(onClick = ::start, enabled = refusal == null, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.common_export)) }
}

@Composable
private fun VideoSettings(choice: ExportChoice, codecs: PhoneCodecs?, onChange: (ExportChoice) -> Unit) {
    val own = stringResource(R.string.phoneExport_own)
    Setting(stringResource(R.string.phoneExport_madeFor)) {
        ChoiceChips(listOf<ExportTarget?>(null) + ExportTarget.entries, choice.target, { it?.title ?: own }) { onChange(choice.copy(target = it)) }
    }
    if (choice.target == null) {
        Setting(stringResource(R.string.export_resolution)) {
            ChoiceChips(EXPORT_SIDES.map { it.first }, choice.shortSide, { side -> EXPORT_SIDES.first { it.first == side }.second }) { onChange(choice.copy(shortSide = it)) }
        }
        val same = stringResource(R.string.export_asTheTimeline)
        Setting(stringResource(R.string.common_frameRate)) {
            ChoiceChips(listOf<Int?>(null) + EXPORT_RATES, choice.fps, { it?.toString() ?: same }) { onChange(choice.copy(fps = it)) }
        }
        // The three qualities, and a bitrate of one's own as the fourth.
        val bitrate = stringResource(R.string.export_bitrate)
        Setting(stringResource(R.string.phoneExport_quality)) {
            ChoiceChips(ExportQuality.entries + null, choice.quality.takeIf { choice.mbps == null }, { it?.let { quality -> stringResource(quality.label) } ?: bitrate }) {
                onChange(if (it == null) choice.copy(mbps = choice.mbps ?: 12) else choice.copy(quality = it, mbps = null))
            }
        }
        if (choice.mbps != null) {
            ValueSlider(bitrate, choice.mbps.toFloat(), EXPORT_MBPS, { "${it.roundToInt()} Mb/s" }, { onChange(choice.copy(mbps = it.roundToInt())) })
        }
    }
    // Only what this phone is known to write, AV1 only on a chip: its
    // software takes a minute for a second. The one chosen stays, and the
    // plan says what becomes of it.
    val offered = ExportCodec.entries.filter {
        it == ExportCodec.H264 || it == choice.codec || codecs != null && it.id in codecs.written && (it != ExportCodec.Av1 || it.id in codecs.onChip)
    }
    if (offered.size > 1) {
        Setting(stringResource(R.string.export_codec)) {
            ChoiceChips(offered, choice.codec, { it.title }) { onChange(choice.copy(codec = it)) }
        }
        Small(stringResource(choice.codec.hint))
    }
}

/** What the file comes to, and what stands in its way. */
@Composable
private fun PlanLines(plan: ExportPlan, choice: ExportChoice) {
    val facts = buildList {
        add("${plan.width} × ${plan.height}")
        if (choice.kind != ExportKind.Frame) {
            add("${plan.fps.roundToInt()} fps")
            add(secondsLabel(plan.duration))
        }
        plan.videoKbps?.let { add("%.1f Mb/s".format(it / 1000.0)) }
        plan.bytes?.let { add(stringResource(R.string.phoneExport_estimate, sizeLabel(it))) }
    }
    Column(verticalArrangement = Arrangement.spacedBy(Spacing.xs)) {
        Small(facts.joinToString(" · "))
        for (code in plan.notes) {
            noteLabel(code, choice)?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        }
    }
}

/** The engine's note in the person's language; null for one this app has no words for. */
@Composable
private fun noteLabel(code: String, choice: ExportChoice): String? {
    val place = choice.target?.title.orEmpty()
    return when (code) {
        "codecFallback" -> stringResource(R.string.phoneExport_fellBack, choice.codec.title)
        "tooLong" -> stringResource(R.string.phoneExport_tooLong, place)
        "tooShort" -> stringResource(R.string.phoneExport_tooShort, place)
        "longForReach" -> stringResource(R.string.phoneExport_longForReach, place)
        "tooLarge" -> stringResource(R.string.phoneExport_tooLarge, place)
        "shape" -> stringResource(R.string.phoneExport_shape, place)
        else -> null
    }
}

/** What [choice] comes to, asked once it has held still a moment; or why it cannot be had. */
@Composable
private fun planned(model: EditorViewModel, view: ProjectView, choice: ExportChoice, span: ClosedFloatingPointRange<Double>?, at: Double): Pair<ExportPlan?, String?> {
    var said by remember { mutableStateOf<Pair<ExportPlan?, String?>>(null to null) }
    LaunchedEffect(choice, span, view.width, view.height, view.duration) {
        delay(120)
        said = try {
            model.exports.plan(model.path, view.width, view.height, choice, span, at) to null
        } catch (stop: CancellationException) {
            throw stop
        } catch (error: ApiException) {
            null to error.message
        }
    }
    return said
}

/** What this phone writes at the size chosen: asked again, ever less often, until its chip has answered. */
@Composable
private fun phoneCodecs(model: EditorViewModel, view: ProjectView, choice: ExportChoice): PhoneCodecs? {
    var known by remember { mutableStateOf<PhoneCodecs?>(null) }
    val (width, height) = ExportChoice.sized(view.width, view.height, if (choice.target != null) 1080 else choice.shortSide)
    val fps = choice.fps.takeIf { choice.target == null } ?: view.fps.roundToInt().coerceIn(1, 60)
    LaunchedEffect(width, height, fps, choice.kind) {
        if (choice.kind != ExportKind.Video) return@LaunchedEffect
        var wait = 500L
        repeat(12) {
            try {
                known = model.exports.codecs(width, height, fps)
            } catch (_: ApiException) {
                return@LaunchedEffect
            }
            if (known?.ready == true) return@LaunchedEffect
            delay(wait)
            wait = (wait * 2).coerceAtMost(8_000L)
        }
    }
    return known
}

@Composable
private fun Setting(name: String, content: @Composable () -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(Spacing.xs)) {
    PanelLabel(name)
    content()
}

@Composable
private fun Small(text: String) = Text(text, style = ConcatType.label, color = ConcatColors.fgMuted)
