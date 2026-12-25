// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.glass

import android.os.Build
import android.view.WindowManager
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Glow
import app.concat.editor.ui.theme.Motion
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/*
 * The controls, by the names Material gives them and with the same slots,
 * so a screen takes them by its imports alone.
 */

/** Gives a little under the finger, on a spring. Goes before the shape it moves. */
@Composable
fun Modifier.givesWay(touches: InteractionSource, by: Float = 0.94f): Modifier {
    val held by touches.collectIsPressedAsState()
    val scale by animateFloatAsState(if (held) by else 1f, Motion.press(), label = "press")
    return graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

@Composable
private fun Pill(onClick: () -> Unit, modifier: Modifier, enabled: Boolean, ink: Color, fill: Brush, glossy: Boolean, content: @Composable RowScope.() -> Unit) {
    val touches = remember { MutableInteractionSource() }
    val shape = CircleShape
    Row(
        modifier.givesWay(touches).height(46.dp).alpha(if (enabled) 1f else 0.4f).clip(shape).background(fill)
            .gloss(shape, if (glossy) 0.55f else 0.2f)
            .clickable(touches, ripple(color = Color.White), enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = Spacing.lg),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(LocalContentColor provides ink) {
            ProvideTextStyle(ConcatType.label.copy(fontSize = 14.sp)) { content() }
        }
    }
}

/** The one thing a panel is for. */
@Composable
fun Button(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) =
    Pill(onClick, modifier, enabled, Color.White, Glow.button, true, content)

/** What else it can do. */
@Composable
fun OutlinedButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) =
    Pill(onClick, modifier, enabled, ConcatColors.fg, SolidColor(ConcatColors.raised), false, content)

/** An answer in a dialog. */
@Composable
fun TextButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) =
    Pill(onClick, modifier, enabled, ConcatColors.accent, SolidColor(ConcatColors.panel), false, content)

private val KNOB_WIDTH = 32.dp
private val KNOB_HEIGHT = 22.dp

/** A thin rail under a drop of glass, which swells while it is held. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Slider(
    value: Float,
    onValueChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    onValueChangeFinished: (() -> Unit)? = null,
    valueRange: ClosedFloatingPointRange<Float> = 0f..1f,
    steps: Int = 0,
) {
    val touches = remember { MutableInteractionSource() }
    val pressed by touches.collectIsPressedAsState()
    val dragged by touches.collectIsDraggedAsState()
    val swell by animateFloatAsState(if (pressed || dragged) 1f else 0f, Motion.press(), label = "knob")
    androidx.compose.material3.Slider(
        value = value,
        onValueChange = onValueChange,
        modifier = modifier,
        enabled = enabled,
        onValueChangeFinished = onValueChangeFinished,
        interactionSource = touches,
        steps = steps,
        valueRange = valueRange,
        thumb = {
            Box(
                Modifier.size(KNOB_WIDTH, KNOB_HEIGHT)
                    .graphicsLayer {
                        scaleX = 1f + 0.22f * swell
                        scaleY = 1f + 0.22f * swell
                    }
                    .shadow(6.dp, CircleShape)
                    .drawBehind { knob(swell) },
            )
        },
        track = { state ->
            val span = state.valueRange.endInclusive - state.valueRange.start
            val share = if (span > 0f) ((state.value - state.valueRange.start) / span).coerceIn(0f, 1f) else 0f
            Canvas(Modifier.fillMaxWidth().height(6.dp).alpha(if (enabled) 1f else 0.4f)) {
                val round = CornerRadius(size.height / 2)
                drawRoundRect(ConcatColors.fieldActive, cornerRadius = round)
                val filled = Size(size.width * share, size.height)
                val from = if (layoutDirection == LayoutDirection.Rtl) size.width - filled.width else 0f
                drawRoundRect(Brush.horizontalGradient(listOf(Glow.violet, ConcatColors.accent)), Offset(from, 0f), filled, round)
            }
        },
    )
}

/** The drop itself: white at rest, clearer the harder it is held, so the rail shows through. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.knob(held: Float) {
    val round = CornerRadius(size.height / 2)
    drawRoundRect(if (held > 0.02f) ConcatColors.accent else Color.White, cornerRadius = round)
    val body = 0.94f - 0.34f * held.coerceIn(0f, 1f)
    drawRoundRect(Brush.verticalGradient(listOf(Color.White, Color.White.copy(alpha = body))), cornerRadius = round)
    drawRoundRect(Color.White, style = Stroke(1.dp.toPx()), cornerRadius = round)
}

/** On or off, by a drop that slides across. */
@Composable
fun Switch(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier) {
    val touches = remember { MutableInteractionSource() }
    val held by touches.collectIsPressedAsState()
    val across by animateFloatAsState(if (checked) 1f else 0f, Motion.glide(), label = "switch")
    val swell by animateFloatAsState(if (held) 1f else 0f, Motion.press(), label = "knob")
    Box(
        modifier.size(58.dp, 32.dp).clip(CircleShape)
            .toggleable(checked, touches, indication = null, role = Role.Switch, onValueChange = onCheckedChange)
            .drawBehind {
                val round = CornerRadius(size.height / 2)
                drawRoundRect(ConcatColors.fieldActive, cornerRadius = round)
                drawRoundRect(Glow.button, cornerRadius = round, alpha = across.coerceIn(0f, 1f))
                drawRoundRect(rim(size, 0.5f), style = Stroke(1.dp.toPx()), cornerRadius = round)
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            Modifier.padding(horizontal = 3.dp).offset(x = 20.dp * across.coerceIn(-0.05f, 1.05f)).size(32.dp, 24.dp)
                .graphicsLayer {
                    scaleX = 1f + 0.1f * swell
                    scaleY = 1f + 0.1f * swell
                }
                .shadow(4.dp, CircleShape).drawBehind { knob(swell) },
        )
    }
}

/** How far along something is. */
@Composable
fun LinearProgressIndicator(progress: () -> Float, modifier: Modifier = Modifier) {
    val shown by animateFloatAsState(progress().let { if (it.isNaN()) 0f else it.coerceIn(0f, 1f) }, Motion.tweenMedium(), label = "progress")
    Canvas(modifier.height(6.dp).semantics { progressBarRangeInfo = ProgressBarRangeInfo(progress().let { if (it.isNaN()) 0f else it.coerceIn(0f, 1f) }, 0f..1f) }) {
        lit(0f, shown)
    }
}

/** Something is going on, nobody knows how long. */
@Composable
fun LinearProgressIndicator(modifier: Modifier = Modifier) {
    val turn by rememberInfiniteTransition(label = "busy").animateFloat(0f, 1f, infiniteRepeatable(tween(1300, easing = LinearEasing), RepeatMode.Restart), label = "busy")
    Canvas(modifier.height(6.dp).semantics { progressBarRangeInfo = ProgressBarRangeInfo.Indeterminate }) {
        lit((turn * 1.4f - 0.4f).coerceIn(0f, 1f), (turn * 1.4f).coerceIn(0f, 1f))
    }
}

private fun androidx.compose.ui.graphics.drawscope.DrawScope.lit(from: Float, to: Float) {
    val round = CornerRadius(size.height / 2)
    val mirrored = layoutDirection == LayoutDirection.Rtl
    scale(if (mirrored) -1f else 1f, 1f) {
        drawRoundRect(ConcatColors.fieldActive, cornerRadius = round)
        if (to > from) drawRoundRect(Brush.horizontalGradient(listOf(Glow.violet, Glow.magenta)), Offset(size.width * from, 0f), Size(size.width * (to - from), size.height), round)
    }
}

/** A place to write, pressed into the glass. */
@Composable
fun OutlinedTextField(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    textStyle: TextStyle = LocalTextStyle.current,
    label: @Composable (() -> Unit)? = null,
    placeholder: @Composable (() -> Unit)? = null,
    visualTransformation: VisualTransformation = VisualTransformation.None,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    singleLine: Boolean = false,
    minLines: Int = 1,
    maxLines: Int = if (singleLine) 1 else Int.MAX_VALUE,
) = androidx.compose.material3.OutlinedTextField(
    value = value,
    onValueChange = onValueChange,
    modifier = modifier,
    enabled = enabled,
    textStyle = textStyle,
    label = label,
    placeholder = placeholder,
    visualTransformation = visualTransformation,
    keyboardOptions = keyboardOptions,
    singleLine = singleLine,
    minLines = minLines,
    maxLines = maxLines,
    shape = RoundedCornerShape(Radii.lg),
    colors = OutlinedTextFieldDefaults.colors(
        focusedTextColor = ConcatColors.fg,
        unfocusedTextColor = ConcatColors.fg,
        focusedContainerColor = ConcatColors.well,
        unfocusedContainerColor = ConcatColors.well,
        disabledContainerColor = ConcatColors.well,
        focusedBorderColor = ConcatColors.accent,
        unfocusedBorderColor = ConcatColors.line,
        disabledBorderColor = ConcatColors.line,
        cursorColor = ConcatColors.accent,
        focusedLabelColor = ConcatColors.accent,
        unfocusedLabelColor = ConcatColors.fgMuted,
    ),
)

/** A question over the screen, which is dimmed and, where windows can, blurred. */
@Composable
fun AlertDialog(
    onDismissRequest: () -> Unit,
    confirmButton: @Composable () -> Unit,
    dismissButton: @Composable (() -> Unit)? = null,
    title: @Composable (() -> Unit)? = null,
    text: @Composable (() -> Unit)? = null,
) {
    Dialog(onDismissRequest, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        BlurBehind()
        val up = remember { Animatable(0f) }
        LaunchedEffect(Unit) { up.animateTo(1f, Motion.sheet()) }
        Box(
            Modifier.fillMaxSize().clickable(remember { MutableInteractionSource() }, indication = null, onClick = onDismissRequest).safeDrawingPadding().padding(Spacing.xl),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                Modifier.widthIn(max = 380.dp).fillMaxWidth()
                    .graphicsLayer {
                        val size = 0.9f + 0.1f * up.value
                        scaleX = size
                        scaleY = size
                        alpha = up.value.coerceIn(0f, 1f)
                    }
                    .glass(RoundedCornerShape(Radii.glass), Glasses.thick)
                    .clickable(remember { MutableInteractionSource() }, indication = null) {}
                    .padding(Spacing.lg + Spacing.xs),
                verticalArrangement = Arrangement.spacedBy(Spacing.lg),
            ) {
                CompositionLocalProvider(LocalContentColor provides ConcatColors.fg) {
                    title?.let { ProvideTextStyle(ConcatType.title) { it() } }
                    // Weighted, so a long list scrolls and the answers under it stay in sight.
                    text?.let { Box(Modifier.weight(1f, fill = false)) { ProvideTextStyle(ConcatType.body) { it() } } }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Spacing.sm, Alignment.End)) {
                        dismissButton?.invoke()
                        confirmButton()
                    }
                }
            }
        }
    }
}

/** What is behind this dialog's window goes soft: the system does it, from Android 12, where the phone allows. */
@Composable
private fun BlurBehind() {
    val window = (LocalView.current.parent as? DialogWindowProvider)?.window ?: return
    val live = LocalGlassLook.current != GlassLook.Painted
    SideEffect {
        window.setDimAmount(0.5f)
        if (Build.VERSION.SDK_INT >= 31 && live) {
            window.addFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND)
            window.attributes = window.attributes.apply { blurBehindRadius = 48 }
        }
    }
}

/** A sheet that floats over the screen's foot; a [tall] one comes up whole, with what is at its own foot in sight. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ModalBottomSheet(onDismissRequest: () -> Unit, tall: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    androidx.compose.material3.ModalBottomSheet(
        onDismissRequest = onDismissRequest,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = tall),
        containerColor = Color.Transparent,
        contentColor = ConcatColors.fg,
        scrimColor = Color.Black.copy(alpha = 0.5f),
        dragHandle = null,
        contentWindowInsets = { WindowInsets(0) },
    ) {
        Column(
            Modifier.navigationBarsPadding().padding(start = Spacing.sm, end = Spacing.sm, top = Spacing.xl, bottom = Spacing.sm).fillMaxWidth()
                .glass(RoundedCornerShape(Radii.glass), Glasses.thick),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(Modifier.padding(top = Spacing.sm).size(36.dp, 4.dp).clip(CircleShape).background(ConcatColors.lineStrong))
            content()
        }
    }
}

/** A short list of what can be done, by the thing it is done to. */
@Composable
fun DropdownMenu(expanded: Boolean, onDismissRequest: () -> Unit, content: @Composable ColumnScope.() -> Unit) = androidx.compose.material3.DropdownMenu(
    expanded = expanded,
    onDismissRequest = onDismissRequest,
    shape = RoundedCornerShape(Radii.lg),
    containerColor = ConcatColors.launchRaised.copy(alpha = 0.97f),
    shadowElevation = 16.dp,
    border = BorderStroke(1.dp, ConcatColors.lineStrong),
    content = content,
)

/**
 * A few pages by name, the open one under a spot of light. The spot goes to
 * the next with its front edge first, stretched on the way as a drop is.
 */
@Composable
fun GlassTabs(names: List<String>, picked: Int, onPick: (Int) -> Unit, modifier: Modifier = Modifier, height: Dp = 34.dp, inset: Dp = 14.dp, scroll: ScrollState = rememberScrollState()) {
    val places = remember(names) { mutableStateMapOf<Int, Pair<Float, Float>>() }
    val left = remember { Animatable(0f) }
    val right = remember { Animatable(0f) }
    val place = places[picked]
    val mirrored = LocalLayoutDirection.current == LayoutDirection.Rtl
    LaunchedEffect(place) {
        val (from, to) = place ?: return@LaunchedEffect
        launch {
            val middle = ((from + to - scroll.viewportSize) / 2).roundToInt()
            scroll.animateScrollTo((if (mirrored) scroll.maxValue - middle else middle).coerceIn(0, scroll.maxValue))
        }
        if (right.value == 0f) {
            left.snapTo(from)
            right.snapTo(to)
            return@LaunchedEffect
        }
        val onward = from > left.value
        launch { left.animateTo(from, if (onward) Motion.trail() else Motion.glide()) }
        launch { right.animateTo(to, if (onward) Motion.glide() else Motion.trail()) }
    }
    Row(modifier.horizontalScroll(scroll)) {
        Row(
            Modifier.height(height).drawBehind {
                if (picked !in names.indices || right.value <= left.value) return@drawBehind
                val round = CornerRadius(size.height / 2)
                val spot = Size(right.value - left.value, size.height)
                val at = Offset(left.value, 0f)
                drawRoundRect(Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.30f), Color.White.copy(alpha = 0.13f))), at, spot, round)
                drawRoundRect(Color.White.copy(alpha = 0.34f), at, spot, round, style = Stroke(1.dp.toPx()))
            },
        ) {
            names.forEachIndexed { index, name ->
                val on = index == picked
                Box(
                    Modifier.fillMaxHeight()
                        .onPlaced { spot ->
                            val x = spot.positionInParent().x
                            places[index] = x to x + spot.size.width
                        }
                        .clip(CircleShape).semantics { selected = on }
                        .clickable(remember { MutableInteractionSource() }, ripple(color = Color.White), role = Role.Tab) { onPick(index) }
                        .padding(horizontal = inset),
                    contentAlignment = Alignment.Center,
                ) { Text(name, style = ConcatType.label.copy(fontSize = 13.sp), color = if (on) ConcatColors.fgHot else ConcatColors.fgMuted, maxLines = 1) }
            }
        }
    }
}
