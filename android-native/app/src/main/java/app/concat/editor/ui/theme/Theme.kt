// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.theme

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.concat.editor.R
import app.concat.editor.api.ClipKind
import app.concat.editor.ui.glass.LocalGlassLook
import app.concat.editor.ui.glass.nightPage
import app.concat.editor.ui.glass.rememberGlassLook

/*
 * Concat's identity on the phone: the desktop's dark theme
 * (src/crates/concat/ui/theme/dark.slint) as Compose tokens. One accent,
 * lime, for every primary action, the selection and the playhead.
 */

/** Surfaces, text, accent and status: dark.slint's values. */
object ConcatColors {
    /** Night: everything lies on it, and the lights shine through it. */
    val page = Color(0xFF05060F)
    /** Solid surfaces, for what can lie on no glass: another window, a picture's place. */
    val launchPanel = Color(0xFF0F1329)
    val launchRaised = Color(0xFF191E3D)
    /** Fills on glass and on the page: light let through, never a colour of their own. */
    val panel = Color(0x12FFFFFF)
    val launchField = Color(0x14FFFFFF)
    val raised = Color(0x1FFFFFFF)
    val fieldActive = Color(0x2EFFFFFF)
    /** A place pressed into the surface. */
    val well = Color(0x5C02030A)
    val line = Color(0x1FFFFFFF)
    val lineStrong = Color(0x3DFFFFFF)

    val fg = Color(0xFFF4F5FF)
    val fgMuted = Color(0xFFC3C9E8)
    val fgDim = Color(0xFF949DC8)
    val fgHot = Color(0xFFFFFFFF)

    val accent get() = Look.theme.accent
    val accentHover get() = Look.theme.bright
    val accentSoft get() = Look.theme.accent.copy(alpha = 0.24f)
    /** Ink on the accent. */
    val onAccent get() = Look.theme.ink

    val green = Color(0xFF7CF5C4)
    val warn = Color(0xFFFFB340)
    val danger = Color(0xFFFF6B8B)
    val meterLow = Color(0xFF34C759)
    val meterMid = Color(0xFFFFD60A)
    val meterHigh = Color(0xFFFF453A)
}

/** Smart Cut's lights: what the primary buttons and the page glow with. */
object Glow {
    val violet get() = Look.theme.first
    val magenta get() = Look.theme.second
    val blue get() = Look.theme.third
    val button get() = Brush.linearGradient(listOf(violet, magenta))
}

/** One of the app's colours: its accent and the three lights behind the glass. */
data class ColourTheme(val id: String, val name: String, val accent: Color, val bright: Color, val ink: Color, val first: Color, val second: Color, val third: Color)

val COLOUR_THEMES = listOf(
    ColourTheme("violet", "Violet", Color(0xFFB49BFF), Color(0xFFCDBBFF), Color(0xFF160B38), Color(0xFF7D4DFF), Color(0xFFC247E8), Color(0xFF2D7DFF)),
    ColourTheme("ice", "Ice", Color(0xFF7FD6FF), Color(0xFFB4E8FF), Color(0xFF04202E), Color(0xFF1E7BFF), Color(0xFF23C6E8), Color(0xFF4B5BFF)),
    ColourTheme("rose", "Rose", Color(0xFFFF9CC2), Color(0xFFFFC4DB), Color(0xFF3A0A1E), Color(0xFFF0447F), Color(0xFFFF7A59), Color(0xFF9B3DFF)),
    ColourTheme("ember", "Ember", Color(0xFFFFB46B), Color(0xFFFFD2A3), Color(0xFF331800), Color(0xFFFF6A2B), Color(0xFFFF3D6E), Color(0xFFB03BFF)),
    ColourTheme("toxic", "Toxic", Color(0xFFB8F55C), Color(0xFFD5FF97), Color(0xFF172600), Color(0xFF3FAE2A), Color(0xFF12B39A), Color(0xFF2D7DFF)),
    ColourTheme("mono", "Mono", Color(0xFFE6E9F5), Color(0xFFFFFFFF), Color(0xFF11131C), Color(0xFF5C6484), Color(0xFF8A92B4), Color(0xFF3A4263)),
)

/** The colour the app wears, changed in Settings and seen at once. */
object Look {
    var theme by mutableStateOf(COLOUR_THEMES.first())
}

/** The page: night, with three soft lights far behind the glass. */
fun Modifier.nightLights(): Modifier = drawBehind { nightPage() }

/** A clip kind's colour and the darker well its body sits in. */
data class KindColor(val color: Color, val well: Color)

object KindColors {
    val video = KindColor(Color(0xFF3373D1), Color(0xFF142238))
    val audio = KindColor(Color(0xFF34C46F), Color(0xFF12301C))
    val image = KindColor(Color(0xFF9F63D6), Color(0xFF2A1E34))
    val text = KindColor(Color(0xFFCF5A99), Color(0xFF321C29))
    val filter = KindColor(Color(0xFF6D63E8), Color(0xFF23204A))
    val effect = KindColor(Color(0xFFF2674F), Color(0xFF3D1913))
    val adjustment = KindColor(Color(0xFFD153E0), Color(0xFF36173B))
    val transition = KindColor(Color(0xFF8FC23A), Color(0xFF24300F))
    val shape = KindColor(Color(0xFFD4A24B), Color(0xFF3A2D14))
    val group = KindColor(Color(0xFF35B5B0), Color(0xFF12302F))
    val camera = KindColor(Color(0xFFAAB2C5), Color(0xFF262A34))

    fun of(kind: ClipKind): KindColor = when (kind) {
        ClipKind.Video -> video
        ClipKind.Audio -> audio
        ClipKind.Image -> image
        ClipKind.Text -> text
        ClipKind.Shape -> shape
        ClipKind.Layer -> adjustment
        ClipKind.SoundLayer -> filter
        ClipKind.Transition -> transition
        ClipKind.Group -> group
        ClipKind.Camera -> camera
        ClipKind.Other -> shape
    }
}

/** The bundled UI face: Inter, as the desktop ships it. */
val Inter = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_regular, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold),
)

/** The type scale. Timecode uses tabular figures so it does not jitter. */
object ConcatType {
    val display = TextStyle(fontFamily = Inter, fontWeight = FontWeight.Bold, fontSize = 32.sp, letterSpacing = (-0.8).sp)
    val title = TextStyle(fontFamily = Inter, fontWeight = FontWeight.SemiBold, fontSize = 17.sp)
    val heading = TextStyle(fontFamily = Inter, fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
    val body = TextStyle(fontFamily = Inter, fontWeight = FontWeight.Normal, fontSize = 14.sp)
    val label = TextStyle(fontFamily = Inter, fontWeight = FontWeight.Medium, fontSize = 12.sp)
    val caption = TextStyle(fontFamily = Inter, fontWeight = FontWeight.Medium, fontSize = 12.sp)
    val badge = TextStyle(fontFamily = Inter, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
    val timecode = TextStyle(
        fontFamily = Inter,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        fontFeatureSettings = "tnum",
    )
}

/** Spacing on a 4dp grid. */
object Spacing {
    val xxs = 2.dp
    val xs = 4.dp
    val sm = 8.dp
    val md = 12.dp
    val lg = 16.dp
    val xl = 24.dp
    val xxl = 32.dp
}

/** Corner radii. A thing inside another is rounder by less, by the gap between them. */
object Radii {
    val xs = 6.dp
    val sm = 10.dp
    val md = 14.dp
    val lg = 20.dp
    val xl = 26.dp
    /** Floating glass: panels, the dock, dialogs. */
    val glass = 30.dp
}

/** The editor's fixed measurements. */
object Dimens {
    val topBar = 56.dp
    val transport = 56.dp
    val toolbar = 72.dp
    /** The pages of a clip's tools, on top of the toolbar in the same glass. */
    val groups = 48.dp
    /** The least a chip or a small button is high. */
    val chip = 40.dp
    /** From floating glass to the screen's sides, and between two of them. */
    val float = 10.dp
    val mainTrack = 60.dp
    val overlayLane = 34.dp
    val emptyLane = 20.dp
    val ruler = 28.dp
    const val PREVIEW_SHARE = 0.42f
}

/** What moves is on a spring: glass has weight, and what a finger lets go of settles. Colours and fades take [SHORT]. */
object Motion {
    val standard = CubicBezierEasing(0.2f, 0f, 0f, 1f)
    const val SHORT = 200
    const val MEDIUM = 240
    fun <T> tweenShort(): FiniteAnimationSpec<T> = tween(SHORT, easing = standard)
    fun <T> tweenMedium(): FiniteAnimationSpec<T> = tween(MEDIUM, easing = standard)
    fun <T> knob(): FiniteAnimationSpec<T> = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium)
    /** Under a finger: quick, with one small bounce back. */
    fun <T> press(): FiniteAnimationSpec<T> = spring(dampingRatio = 0.55f, stiffness = 700f)
    /** The light spot going from one choice to the next: its front edge, and the slower back one that stretches it. */
    fun <T> glide(): FiniteAnimationSpec<T> = spring(dampingRatio = 0.8f, stiffness = 620f)
    fun <T> trail(): FiniteAnimationSpec<T> = spring(dampingRatio = 0.9f, stiffness = 300f)
    /** A panel coming up and going. */
    fun <T> sheet(): FiniteAnimationSpec<T> = spring(dampingRatio = 0.82f, stiffness = 420f)
}

private val typography = Typography().let { base ->
    Typography(
        displaySmall = ConcatType.display,
        headlineSmall = ConcatType.title.copy(fontSize = 20.sp),
        titleLarge = ConcatType.title,
        titleMedium = ConcatType.heading,
        titleSmall = ConcatType.label.copy(fontSize = 13.sp),
        bodyLarge = ConcatType.body.copy(fontSize = 15.sp),
        bodyMedium = ConcatType.body,
        bodySmall = ConcatType.label,
        labelLarge = ConcatType.label.copy(fontSize = 14.sp, fontWeight = FontWeight.SemiBold),
        labelMedium = ConcatType.label,
        labelSmall = ConcatType.caption,
        displayLarge = base.displayLarge.copy(fontFamily = Inter),
        displayMedium = base.displayMedium.copy(fontFamily = Inter),
        headlineLarge = base.headlineLarge.copy(fontFamily = Inter),
        headlineMedium = base.headlineMedium.copy(fontFamily = Inter),
    )
}

private val shapes = Shapes(
    extraSmall = RoundedCornerShape(Radii.xs),
    small = RoundedCornerShape(Radii.sm),
    medium = RoundedCornerShape(Radii.md),
    large = RoundedCornerShape(Radii.lg),
    extraLarge = RoundedCornerShape(Radii.xl),
)

@Composable
fun ConcatTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = ConcatColors.accent,
            onPrimary = ConcatColors.onAccent,
            primaryContainer = ConcatColors.accentSoft,
            onPrimaryContainer = ConcatColors.accent,
            secondary = ConcatColors.accent,
            onSecondary = ConcatColors.onAccent,
            secondaryContainer = ConcatColors.launchRaised,
            onSecondaryContainer = ConcatColors.fg,
            tertiary = ConcatColors.accent,
            background = ConcatColors.page,
            onBackground = ConcatColors.fg,
            surface = ConcatColors.launchPanel,
            onSurface = ConcatColors.fg,
            surfaceVariant = ConcatColors.launchRaised,
            onSurfaceVariant = ConcatColors.fgMuted,
            surfaceContainerLowest = ConcatColors.page,
            surfaceContainerLow = ConcatColors.launchPanel,
            surfaceContainer = ConcatColors.launchPanel,
            surfaceContainerHigh = ConcatColors.launchRaised,
            surfaceContainerHighest = ConcatColors.launchRaised,
            outline = ConcatColors.lineStrong,
            outlineVariant = ConcatColors.line,
            error = ConcatColors.danger,
        ),
        typography = typography,
        shapes = shapes,
    ) { CompositionLocalProvider(LocalGlassLook provides rememberGlassLook(), content = content) }
}
