// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.glass

import android.app.ActivityManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import android.os.PowerManager
import androidx.annotation.RequiresApi
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.GraphicsContext
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.node.CompositionLocalConsumerModifierNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.GlobalPositionAwareModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.currentValueOf
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.platform.InspectorInfo
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalGraphicsContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.Glow
import kotlin.math.ceil

/*
 * Liquid glass (docs/LIQUID_GLASS.md). Glass is for what floats: bars,
 * panels, dialogs. What is edited (the timeline, the pictures) is never
 * made of it.
 *
 * Three looks of one material, by what the phone can do:
 *  - Liquid, Android 13 and later: what lies under is blurred and bent
 *    along the rim by a lens;
 *  - Frosted, Android 12: blurred, not bent;
 *  - Painted, older, weak or saving power: the page's lights are painted
 *    where the glass is. They are soft already, so nothing is blurred and
 *    no layer is kept.
 */

/** How the glass is made on this phone, now. */
enum class GlassLook { Liquid, Frosted, Painted }

/** What the person asked for in Settings. */
enum class GlassChoice { Auto, Full, Plain }

/**
 * One thickness of glass. [tint] lies over what shows through, [blur] and
 * [bend] (how far the rim pushes the picture) work on it, [depth] is how
 * wide the bent rim is, [edge] and [sheen] are its lights, [lift] its shadow.
 */
@Immutable
data class GlassMaterial(
    val tint: Color,
    val blur: Dp,
    val bend: Dp,
    val depth: Dp,
    val saturation: Float = 1.6f,
    val edge: Float = 0.62f,
    val sheen: Float = 0.10f,
    val lift: Dp = 10.dp,
)

object Glasses {
    /** Bars and round buttons: a word or a glyph each. */
    val regular = GlassMaterial(Color(0x75141832), blur = 6.dp, bend = 24.dp, depth = 20.dp)

    /** Panels, sheets and dialogs: text to read, sliders to hit. */
    val thick = GlassMaterial(Color(0xBF11152C), blur = 20.dp, bend = 30.dp, depth = 24.dp, sheen = 0.07f, lift = 18.dp)
}

/** The look the glass has on this phone, kept up to date by [rememberGlassLook]. */
val LocalGlassLook = compositionLocalOf { GlassLook.Painted }

/** What floating glass on this screen sees through to; none where nothing is recorded. */
val LocalBackdrop = compositionLocalOf<Backdrop?> { null }

/** The look for this phone and [AppSettings.glass]; saving power turns the live glass off unless it was asked for. */
@Composable
fun rememberGlassLook(): GlassLook {
    val context = LocalContext.current
    val power = remember { context.getSystemService(Context.POWER_SERVICE) as PowerManager }
    val weak = remember { (context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager).isLowRamDevice }
    var saving by remember { mutableStateOf(power.isPowerSaveMode) }
    DisposableEffect(context) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(from: Context, intent: Intent) {
                saving = power.isPowerSaveMode
            }
        }
        context.registerReceiver(receiver, IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED))
        onDispose { context.unregisterReceiver(receiver) }
    }
    return glassLook(Build.VERSION.SDK_INT, GlassChoice.entries.getOrElse(AppSettings.glass) { GlassChoice.Auto }, weak, saving)
}

internal fun glassLook(sdk: Int, choice: GlassChoice, weak: Boolean, saving: Boolean): GlassLook = when {
    sdk < 31 || choice == GlassChoice.Plain -> GlassLook.Painted
    choice == GlassChoice.Auto && (weak || saving) -> GlassLook.Painted
    sdk >= 33 -> GlassLook.Liquid
    else -> GlassLook.Frosted
}

/**
 * What lies under the glass, recorded as it is drawn. One a screen: the
 * thing that slides under is marked with [backdropSource], and the glass
 * over it is told of it. Glass never goes inside its own source, and
 * neither does the video's surface, which a recording cannot hold.
 */
@Stable
class Backdrop {
    internal var layer: GraphicsLayer? = null
    internal var at = Offset.Zero
    internal var source: DrawModifierNode? = null
    private val over = LinkedHashSet<GlassNode>()

    internal val wanted get() = over.isNotEmpty()

    internal fun add(glass: GlassNode) {
        over += glass
    }

    internal fun remove(glass: GlassNode) {
        over -= glass
    }

    /** The source was drawn again: the glass over it is too, each in a layer of its own. */
    internal fun changed() = over.forEach { it.invalidateDraw() }
}

@Composable
fun rememberBackdrop(): Backdrop = remember { Backdrop() }

/** Records what this draws for the glass over it. Costs nothing while no live glass looks. */
fun Modifier.backdropSource(backdrop: Backdrop): Modifier = graphicsLayer().then(SourceElement(backdrop))

private data class SourceElement(val backdrop: Backdrop) : ModifierNodeElement<SourceNode>() {
    override fun create() = SourceNode(backdrop)
    override fun update(node: SourceNode) = node.become(backdrop)
    override fun InspectorInfo.inspectableProperties() {
        name = "backdropSource"
    }
}

private class SourceNode(private var backdrop: Backdrop) : Modifier.Node(), DrawModifierNode, GlobalPositionAwareModifierNode, CompositionLocalConsumerModifierNode {
    private var held: GraphicsLayer? = null
    private var graphics: GraphicsContext? = null

    fun become(next: Backdrop) {
        if (next === backdrop) return
        backdrop.layer = null
        backdrop.source = null
        backdrop = next
        backdrop.source = this
        invalidateDraw()
    }

    override fun onGloballyPositioned(coordinates: LayoutCoordinates) {
        val at = coordinates.positionInRoot()
        if (at == backdrop.at) return
        backdrop.at = at
        backdrop.changed()
    }

    override fun ContentDrawScope.draw() {
        // Whether anyone looks is known only once the glass is there, and it asks for this again then.
        if (!backdrop.wanted || size.minDimension < 1f) {
            backdrop.layer = null
            drawContent()
            return
        }
        val layer = held ?: currentValueOf(LocalGraphicsContext).also { graphics = it }.createGraphicsLayer().also { held = it }
        layer.record { this@draw.drawContent() }
        drawLayer(layer)
        backdrop.layer = layer
        backdrop.changed()
    }

    override fun onAttach() {
        backdrop.source = this
    }

    override fun onDetach() {
        backdrop.layer = null
        if (backdrop.source === this) backdrop.source = null
        held?.let { graphics?.releaseGraphicsLayer(it) }
        held = null
    }
}

/**
 * The glass itself, under what this is put on: the picture behind, bent and
 * tinted, then the content clipped to [shape], then the light on the rim.
 */
@Composable
fun Modifier.glass(shape: Shape, material: GlassMaterial = Glasses.regular, over: Backdrop? = null): Modifier {
    val look = LocalGlassLook.current
    return shadow(material.lift, shape, clip = false, ambientColor = Color.Black, spotColor = Color.Black)
        .graphicsLayer()
        .then(GlassElement(shape, material, over.takeIf { look != GlassLook.Painted }, look))
}

private data class GlassElement(val shape: Shape, val material: GlassMaterial, val over: Backdrop?, val look: GlassLook) : ModifierNodeElement<GlassNode>() {
    override fun create() = GlassNode(shape, material, over, look)
    override fun update(node: GlassNode) = node.become(shape, material, over, look)
    override fun InspectorInfo.inspectableProperties() {
        name = "glass"
        properties["material"] = material
    }
}

internal class GlassNode(
    private var shape: Shape,
    private var material: GlassMaterial,
    private var over: Backdrop?,
    private var look: GlassLook,
) : Modifier.Node(), DrawModifierNode, GlobalPositionAwareModifierNode, CompositionLocalConsumerModifierNode {
    private var at = Offset.Zero
    private var root = Size.Zero
    private var pane: GraphicsLayer? = null
    private var graphics: GraphicsContext? = null
    private var lens: Lens? = null
    private var effectFor: Any? = null

    fun become(shape: Shape, material: GlassMaterial, over: Backdrop?, look: GlassLook) {
        if (over !== this.over) {
            this.over?.remove(this)
            this.over = over
            watch(over)
        }
        this.shape = shape
        this.material = material
        this.look = look
        invalidateDraw()
    }

    private fun watch(backdrop: Backdrop?) {
        backdrop ?: return
        backdrop.add(this)
        // It recorded nothing while nobody looked.
        backdrop.source?.invalidateDraw()
    }

    override fun onAttach() = watch(over)

    override fun onDetach() {
        over?.remove(this)
        pane?.let { graphics?.releaseGraphicsLayer(it) }
        pane = null
        lens = null
        effectFor = null
    }

    override fun onGloballyPositioned(coordinates: LayoutCoordinates) {
        val nextAt = coordinates.positionInRoot()
        val nextRoot = coordinates.findRootCoordinates().size.toSize()
        if (nextAt == at && nextRoot == root) return
        at = nextAt
        root = nextRoot
        invalidateDraw()
    }

    override fun ContentDrawScope.draw() {
        val outline = shape.createOutline(size, layoutDirection, this)
        val path = outline.asPath()
        val page = if (root == Size.Zero) size else root
        clipPath(path) {
            val behind = over?.layer?.takeIf { !it.isReleased }
            val source = over
            if (behind != null && source != null && size.minDimension >= 1f) {
                val pane = pane ?: currentValueOf(LocalGraphicsContext).also { graphics = it }.createGraphicsLayer().also { pane = it }
                pane.record(IntSize(ceil(size.width).toInt(), ceil(size.height).toInt())) {
                    nightPage(page, at)
                    translate(source.at.x - at.x, source.at.y - at.y) { drawLayer(behind) }
                }
                bend(pane, outline)
                drawLayer(pane)
            } else {
                nightPage(page, at)
            }
            drawRect(material.tint)
            // Light falls from above and is caught again at the foot.
            drawRect(Brush.verticalGradient(0f to Color.White.copy(alpha = material.sheen), 0.42f to Color.Transparent, 1f to Color.White.copy(alpha = material.sheen * 0.35f)))
            this@draw.drawContent()
        }
        drawPath(path, rim(size, material.edge), style = Stroke(1.dp.toPx()))
    }

    private fun DrawScope.bend(pane: GraphicsLayer, outline: Outline) {
        if (Build.VERSION.SDK_INT < 31) return
        val radius = when (outline) {
            is Outline.Rounded -> outline.roundRect.topLeftCornerRadius.x
            else -> 0f
        }
        val key = listOf(size, radius, material, look)
        if (effectFor == key) return
        effectFor = key
        val soft = Soft.of(material.blur.toPx(), material.saturation)
        pane.renderEffect = if (Build.VERSION.SDK_INT >= 33 && look == GlassLook.Liquid) {
            val lens = lens ?: Lens().also { lens = it }
            // Glass thinner than its rim would be bent from both sides at once.
            val depth = material.depth.toPx().coerceAtMost(size.minDimension * 0.42f)
            lens.over(soft, size, radius.coerceAtMost(size.minDimension / 2), depth, material.bend.toPx() * depth / material.depth.toPx())
        } else {
            soft
        }.asComposeRenderEffect()
    }
}

/** The blur, with the colours a little richer, as glass gathers them. */
@RequiresApi(31)
private object Soft {
    fun of(radius: Float, saturation: Float): RenderEffect {
        val rich = ColorMatrix().apply { setToSaturation(saturation) }
        return RenderEffect.createColorFilterEffect(
            android.graphics.ColorMatrixColorFilter(rich.values),
            RenderEffect.createBlurEffect(radius, radius, Shader.TileMode.CLAMP),
        )
    }
}

/**
 * The rim as a lens: a quarter circle in section, so the picture is drawn
 * in harder the nearer the edge, red a little less and blue a little more.
 */
@RequiresApi(33)
private class Lens {
    private val shader = RuntimeShader(LENS)

    fun over(under: RenderEffect, size: Size, radius: Float, depth: Float, bend: Float): RenderEffect {
        shader.setFloatUniform("size", size.width, size.height)
        shader.setFloatUniform("radius", radius)
        shader.setFloatUniform("depth", depth)
        shader.setFloatUniform("bend", bend)
        return RenderEffect.createChainEffect(RenderEffect.createRuntimeShaderEffect(shader, "under"), under)
    }
}

private const val LENS = """
uniform shader under;
uniform float2 size;
uniform float radius;
uniform float depth;
uniform float bend;

half4 main(float2 at) {
    float2 middle = size * 0.5;
    float2 from = at - middle;
    float2 corner = abs(from) - middle + radius;
    float2 out2 = max(corner, 0.0);
    float past = length(out2);
    float inside = past + min(max(corner.x, corner.y), 0.0) - radius;
    float near = clamp(1.0 + inside / depth, 0.0, 1.0);
    if (near <= 0.0) return under.eval(at);
    float2 way;
    if (past > 0.0) way = out2 / past;
    else if (corner.x > corner.y) way = float2(1.0, 0.0);
    else way = float2(0.0, 1.0);
    way *= float2(from.x < 0.0 ? -1.0 : 1.0, from.y < 0.0 ? -1.0 : 1.0);
    float2 push = way * (1.0 - sqrt(1.0 - near * near)) * bend;
    half4 mid = under.eval(at - push);
    half red = under.eval(at - push * 0.92).r;
    half blue = under.eval(at - push * 1.08).b;
    return half4(red, mid.g, blue, mid.a);
}
"""

/** The light on the rim: bright where it comes from, gone along the sides, back at the far corner. */
fun rim(size: Size, strength: Float): Brush = Brush.linearGradient(
    0f to Color.White.copy(alpha = strength),
    0.30f to Color.White.copy(alpha = strength * 0.18f),
    0.68f to Color.White.copy(alpha = strength * 0.12f),
    1f to Color.White.copy(alpha = strength * 0.55f),
    start = Offset.Zero,
    end = Offset(size.width, size.height),
)

private fun Outline.asPath(): Path = when (this) {
    is Outline.Generic -> path
    is Outline.Rounded -> Path().apply { addRoundRect(roundRect) }
    is Outline.Rectangle -> Path().apply { addRect(rect) }
}

/** The page's night and its three lights, as a piece of it at [at] of a [page] that size shows them. */
fun DrawScope.nightPage(page: Size = size, at: Offset = Offset.Zero) {
    val far = maxOf(page.width, page.height)
    fun light(color: Color, x: Float, y: Float, reach: Float, strength: Float) = drawRect(
        Brush.radialGradient(
            listOf(color.copy(alpha = strength), color.copy(alpha = strength * 0.36f), Color.Transparent),
            center = Offset(page.width * x - at.x, page.height * y - at.y),
            radius = (far * reach).coerceAtLeast(1f),
        ),
    )
    drawRect(ConcatColors.page)
    light(Glow.violet, 0.96f, 0.03f, 0.50f, 0.46f)
    light(Glow.blue, -0.02f, 0.52f, 0.50f, 0.30f)
    light(Glow.magenta, 0.92f, 1f, 0.42f, 0.28f)
}

/** A solid thing made glossy, for buttons in the app's colour: the glass's own lights without anything behind. */
fun Modifier.gloss(shape: Shape, strength: Float = 0.5f): Modifier = drawWithCache {
    val path = shape.createOutline(size, layoutDirection, this).asPath()
    val top = Brush.verticalGradient(0f to Color.White.copy(alpha = strength * 0.5f), 0.5f to Color.Transparent)
    val light = rim(size, strength)
    onDrawWithContent {
        drawPath(path, top)
        drawContent()
        drawPath(path, light, style = Stroke(1.dp.toPx()))
    }
}
