// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.concat.editor.R
import app.concat.editor.ui.glass.Backdrop
import app.concat.editor.ui.glass.Glasses
import app.concat.editor.ui.glass.LocalBackdrop
import app.concat.editor.ui.glass.Slider
import app.concat.editor.ui.glass.givesWay
import app.concat.editor.ui.glass.glass
import app.concat.editor.ui.glass.gloss
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Dimens
import app.concat.editor.ui.theme.Glow
import app.concat.editor.ui.theme.Motion
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing

/** One of the desktop's glyphs, tinted. */
@Composable
fun ConcatIcon(icon: ImageVector, modifier: Modifier = Modifier, tint: Color = ConcatColors.fg, size: Dp = 22.dp, label: String? = null) {
    Icon(icon, contentDescription = label, tint = tint, modifier = modifier.size(size))
}

/** A round icon button: 44dp to touch, the glyph at 22. */
@Composable
fun IconAction(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    tint: Color = ConcatColors.fg,
    size: Dp = 22.dp,
    box: Dp = 44.dp,
) {
    val touches = remember { MutableInteractionSource() }
    Box(
        modifier
            .size(box)
            .givesWay(touches, 0.88f)
            .clip(CircleShape)
            .clickable(touches, ripple(color = Color.White), enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick)
            .alpha(if (enabled) 1f else 0.35f),
        contentAlignment = Alignment.Center,
    ) { ConcatIcon(icon, tint = tint, size = size, label = label) }
}

/** A round button floating on its own piece of glass. */
@Composable
fun GlassIconButton(icon: ImageVector, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, box: Dp = 44.dp, over: Backdrop? = LocalBackdrop.current) {
    val touches = remember { MutableInteractionSource() }
    Box(
        modifier.size(box).givesWay(touches, 0.9f).glass(CircleShape, over = over)
            .clickable(touches, ripple(color = Color.White), role = Role.Button, onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { ConcatIcon(icon, size = 20.dp, label = label) }
}

/** The primary action: glass in the app's own colour. */
@Composable
fun AccentButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    icon: ImageVector? = null,
    height: Dp = 42.dp,
) = Capsule(text, onClick, modifier, enabled, icon, height, if (enabled) Glow.button else SolidColor(ConcatColors.raised), if (enabled) Color.White else ConcatColors.fgDim, if (enabled) 0.55f else 0.15f)

/** A quiet action: a lighter patch of the glass it lies on. */
@Composable
fun GhostButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, icon: ImageVector? = null, height: Dp = 42.dp) =
    Capsule(text, onClick, modifier.alpha(if (enabled) 1f else 0.4f), enabled, icon, height, SolidColor(ConcatColors.raised), ConcatColors.fg, 0.2f)

@Composable
private fun Capsule(text: String, onClick: () -> Unit, modifier: Modifier, enabled: Boolean, icon: ImageVector?, height: Dp, fill: Brush, ink: Color, light: Float) {
    val touches = remember { MutableInteractionSource() }
    Row(
        modifier
            .givesWay(touches)
            // However small a panel asks for it, a finger has to find it.
            .height(height.coerceAtLeast(Dimens.chip))
            .clip(CircleShape)
            .background(fill)
            .gloss(CircleShape, light)
            .clickable(touches, ripple(color = Color.White), enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = Spacing.lg),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            ConcatIcon(icon, tint = ink, size = 18.dp)
            Spacer(Modifier.width(Spacing.xs + 2.dp))
        }
        Text(text, style = ConcatType.label.copy(fontSize = 14.sp), color = ink, maxLines = 1)
    }
}

/** A choice among a few: lit in the app's colour when picked. */
@Composable
fun ChoiceChip(text: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val touches = remember { MutableInteractionSource() }
    val lit by animateFloatAsState(if (selected) 1f else 0f, Motion.tweenShort(), label = "chip")
    Box(
        modifier
            .givesWay(touches)
            .height(Dimens.chip)
            .clip(CircleShape)
            .background(lerp(ConcatColors.launchField, ConcatColors.accentSoft, lit))
            .gloss(CircleShape, 0.1f + 0.35f * lit)
            .border(1.dp, ConcatColors.accent.copy(alpha = 0.7f * lit), CircleShape)
            .clickable(touches, ripple(color = Color.White), enabled = enabled, role = Role.RadioButton, onClick = onClick)
            .semantics { this.selected = selected }
            .padding(horizontal = 14.dp)
            .alpha(if (enabled) 1f else 0.4f),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = ConcatType.label.copy(fontSize = 13.sp), color = lerp(ConcatColors.fg, ConcatColors.accentHover, lit), maxLines = 1)
    }
}

/** A labelled slider with its value on the right. */
@Composable
fun ValueSlider(
    label: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    describe: (Float) -> String,
    onChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    steps: Int = 0,
    onDone: () -> Unit = {},
) {
    Column(modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(label, style = ConcatType.label.copy(fontSize = 13.sp), color = ConcatColors.fgMuted, modifier = Modifier.weight(1f))
            Text(describe(value), style = ConcatType.timecode, color = ConcatColors.accent)
        }
        Slider(
            value = value.coerceIn(range),
            onValueChange = onChange,
            onValueChangeFinished = onDone,
            valueRange = range,
            steps = steps,
            modifier = Modifier.height(44.dp),
        )
    }
}

/**
 * Leaves the project as it was when the panel opened, and closes the
 * panel: what the cross does beside a check that keeps the changes. None
 * for a panel whose work is not a setting to take back.
 */
val LocalTakeBack = compositionLocalOf<(() -> Unit)?> { null }

/**
 * A tool's options: thick glass floating over the timeline, above the
 * toolbar, so the preview stays in sight and the edit shows through. A
 * title row with a close mark and (when it confirms) a check; the body
 * scrolls when tall.
 */
@Composable
fun ToolPanel(
    title: String,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    onConfirm: (() -> Unit)? = null,
    actions: @Composable () -> Unit = {},
    scroll: Boolean = true,
    padding: PaddingValues = PaddingValues(horizontal = Spacing.lg, vertical = Spacing.xs),
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier
            .fillMaxWidth()
            .glass(RoundedCornerShape(Radii.glass), Glasses.thick, LocalBackdrop.current)
            // Taps on the panel stay on the panel, never reaching the timeline below.
            .clickable(remember { MutableInteractionSource() }, indication = null) {},
    ) {
        Row(
            Modifier.fillMaxWidth().padding(start = Spacing.sm, end = Spacing.sm, top = Spacing.sm).height(44.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // One rule for every panel: what is touched is done at once, the
            // check keeps it and closes, the cross puts it all back. So the
            // cross is there only where it does something the check does not.
            val takeBack = LocalTakeBack.current.takeIf { onConfirm === onClose }
            val cross = onConfirm != null && (onConfirm !== onClose || takeBack != null)
            if (cross) IconAction(ConcatIcons.Close, stringResource(R.string.phoneCommon_putBack), takeBack ?: onClose, size = 20.dp)
            Text(
                title,
                style = ConcatType.title,
                color = ConcatColors.fg,
                modifier = Modifier.weight(1f).padding(start = if (cross) Spacing.xs else Spacing.md, end = Spacing.sm),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            actions()
            Spacer(Modifier.width(Spacing.sm))
            DoneButton(onConfirm ?: onClose)
        }
        // Weighted, so a body taller than the room left scrolls (or clips)
        // inside it rather than pushing the header out.
        val body = Modifier.weight(1f, fill = false).fillMaxWidth().padding(padding)
        Column(
            if (scroll) body.verticalScroll(rememberScrollState()) else body,
            verticalArrangement = Arrangement.spacedBy(Spacing.md),
        ) {
            content()
            Spacer(Modifier.height(Spacing.xxs))
        }
    }
}

/** The check that puts a panel away. */
@Composable
fun DoneButton(onClick: () -> Unit, modifier: Modifier = Modifier, size: Dp = 44.dp) {
    val touches = remember { MutableInteractionSource() }
    val label = stringResource(R.string.phoneCommon_done)
    Box(
        modifier.size(size).givesWay(touches, 0.9f).clip(CircleShape).background(Glow.button).gloss(CircleShape, 0.6f)
            .clickable(touches, ripple(color = Color.White), role = Role.Button, onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { ConcatIcon(ConcatIcons.Check, tint = Color.White, size = 20.dp, label = label) }
}

/** One tool of the bottom toolbar: the glyph over its 12sp label; a [strong] one wears the app's colour, an [active] one is lit. */
@Composable
fun ToolButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
    enabled: Boolean = true,
    strong: Boolean = false,
    width: Dp = 66.dp,
) {
    val touches = remember { MutableInteractionSource() }
    Column(
        modifier
            .widthIn(min = width)
            .fillMaxHeight()
            .givesWay(touches, 0.9f)
            .clickable(touches, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .alpha(if (enabled) 1f else 0.35f)
            .padding(horizontal = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Box(
            Modifier.width(46.dp).height(34.dp).clip(CircleShape)
                .background(
                    when {
                        active -> SolidColor(ConcatColors.accentSoft)
                        strong -> Glow.button
                        else -> SolidColor(Color.Transparent)
                    },
                )
                .then(if (active || strong) Modifier.gloss(CircleShape, 0.5f) else Modifier)
                .indication(touches, ripple(color = Color.White)),
            contentAlignment = Alignment.Center,
        ) { ConcatIcon(icon, tint = if (active) ConcatColors.accentHover else ConcatColors.fg, size = 21.dp) }
        Spacer(Modifier.height(4.dp))
        Text(
            label,
            style = ConcatType.caption,
            color = if (active) ConcatColors.accentHover else ConcatColors.fgMuted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** A small label in the panels: what the next control is. */
@Composable
fun PanelLabel(text: String, modifier: Modifier = Modifier) =
    Text(text, style = ConcatType.label, color = ConcatColors.fgMuted, modifier = modifier)
