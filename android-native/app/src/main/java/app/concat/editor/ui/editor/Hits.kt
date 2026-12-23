// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.api.ClipKind
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** A one-tap look: a package, and its knobs besides the strength. */
class Hit(val id: String, val name: String, val onCuts: Boolean = true, val levels: List<Double> = listOf(35.0, 60.0, 95.0), val with: Map<String, Double> = emptyMap())

/** Smart Cut's Impact tab for the phone, and what an edit to the beat can put on each cut. */
val HITS: List<Hit> = listOf(
    Hit("overflow.shake-in", "Shake In"),
    Hit("overflow.spin-in", "Spin In", levels = listOf(45.0, 100.0, 200.0)),
    Hit("overflow.stretch-frame", "Stretch"),
    Hit("overflow.grid", "Grid", levels = listOf(100.0, 100.0, 100.0)),
    Hit("overflow.blink", "Blink", levels = listOf(100.0, 100.0, 100.0)),
    Hit("overflow.card", "3D Card", onCuts = false, levels = listOf(100.0, 100.0, 100.0)),
    Hit("overflow.cube", "3D Cube", onCuts = false, levels = listOf(100.0, 100.0, 100.0)),
    Hit("overflow.dream-glow", "Dream Glow", onCuts = false),
    Hit("overflow.cut-hit", "Cut Hit"),
    Hit("overflow.edit-shake", "Shake", with = mapOf("settle" to 12.0)),
    Hit("overflow.colour-hit", "RGB"),
    Hit("overflow.block-glitch", "Glitch", with = mapOf("settle" to 8.0)),
    Hit("overflow.slice-shift", "Slices"),
    Hit("overflow.swing", "Swing"),
    Hit("overflow.negative-flash", "Negative", levels = listOf(50.0, 80.0, 100.0)),
    Hit("overflow.twitch", "Twitch"),
    Hit("overflow.pixel-melt", "Melt", onCuts = false),
    Hit("overflow.deep-glow", "Deep Glow", onCuts = false),
    Hit("overflow.edge-glow", "Edge Glow", onCuts = false, levels = listOf(45.0, 75.0, 100.0)),
    Hit("overflow.manga-ink", "Manga", onCuts = false, levels = listOf(60.0, 85.0, 100.0)),
    Hit("overflow.edit-sharp", "4K Sharp", onCuts = false),
)

/** The effects' pictures, bundled under assets/cards: one square, or the frames of a moving one side by side. */
private object Cards {
    // Counted in kilobytes: a moving picture is as large as five that stand still.
    private val held = object : LruCache<String, ImageBitmap>(32 * 1024) {
        override fun sizeOf(key: String, value: ImageBitmap): Int = value.width * value.height * 2 / 1024
    }
    private var names: Set<String>? = null

    fun load(context: Context, id: String): ImageBitmap? {
        held.get(id)?.let { return it }
        val all = names ?: context.assets.list("cards").orEmpty().toSet().also { names = it }
        val file = "$id.webp"
        if (file !in all) return null
        // Half the memory of a full picture, and no eye tells them apart at this size.
        val how = BitmapFactory.Options().apply { inPreferredConfig = Bitmap.Config.RGB_565 }
        return context.assets.open("cards/$file").use { BitmapFactory.decodeStream(it, null, how) }?.asImageBitmap()?.also { held.put(id, it) }
    }
}

/** Which frame the moving pictures show: read as they are drawn, so only the drawing is done again. */
private object Reel {
    var frame by mutableIntStateOf(0)
}

/** Keeps the moving pictures moving while the page it is on is up. */
@Composable
fun ReelClock() {
    val moving = AppSettings.movingCards
    LaunchedEffect(moving) {
        Reel.frame = 0
        while (moving) {
            delay(90)
            Reel.frame += 1
        }
    }
}

/** What a package looks like: its picture, or its letters on a colour of its own. */
@Composable
fun PackagePicture(id: String, name: String, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    var picture by remember(id) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(id) { picture = withContext(Dispatchers.IO) { runCatching { Cards.load(context, id) }.getOrNull() } }
    val shown = picture
    if (shown != null) {
        Canvas(modifier) {
            val side = shown.height
            val frames = (shown.width / side).coerceAtLeast(1)
            val frame = if (frames > 1) Reel.frame % frames else 0
            // The square cropped to the box it is given.
            val wide = size.width >= size.height
            val w = if (wide) side else (side * size.width / size.height).toInt().coerceAtLeast(1)
            val h = if (wide) (side * size.height / size.width).toInt().coerceAtLeast(1) else side
            drawImage(
                shown,
                srcOffset = IntOffset(frame * side + (side - w) / 2, (side - h) / 2),
                srcSize = IntSize(w, h),
                dstSize = IntSize(size.width.toInt(), size.height.toInt()),
            )
        }
    } else {
        val hue = 210f + (id.hashCode() and 0xff) * 120f / 256f
        Box(
            modifier.background(Brush.linearGradient(listOf(Color.hsv(hue, 0.6f, 0.62f), Color.hsv((hue + 40f) % 360f, 0.7f, 0.34f)))),
            contentAlignment = Alignment.Center,
        ) { Text(name.take(2), style = ConcatType.title, color = Color.White) }
    }
}

/** One tap, one hit: on the selected clip, or on every clip of its track. */
@Composable
fun HitsPanel(editor: EditorViewModel, onClose: () -> Unit) {
    val ui by editor.ui.collectAsStateWithLifecycle()
    val clip = ui.view?.clip(ui.selected)
    var level by rememberSaveable { mutableIntStateOf(1) }
    var all by rememberSaveable { mutableStateOf(false) }
    val usable = clip != null && clip.kind != ClipKind.Transition && clip.kind != ClipKind.Audio
    val on = clip?.videoEffects?.map { it.id }?.toSet().orEmpty()
    ToolPanel(stringResource(R.string.phoneHits_title), onClose = onClose, onConfirm = onClose) {
        Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
            for ((index, name) in listOf(R.string.phoneHits_light, R.string.phoneHits_medium, R.string.phoneHits_hard).withIndex()) {
                ChoiceChip(stringResource(name), selected = level == index, onClick = { level = index })
            }
            Spacer(Modifier.weight(1f))
            ChoiceChip(stringResource(R.string.phoneHits_allClips), selected = all, onClick = { all = !all })
        }
        if (!usable) PanelLabel(stringResource(R.string.phoneCatalogue_selectToApply))
        for (row in HITS.chunked(4)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                for (hit in row) {
                    val lit = hit.id in on
                    val shape = RoundedCornerShape(Radii.md)
                    Column(Modifier.weight(1f).alpha(if (usable) 1f else 0.4f), horizontalAlignment = Alignment.CenterHorizontally) {
                        Box(
                            Modifier.fillMaxWidth().aspectRatio(1.25f).clip(shape)
                                .border(if (lit) 2.dp else 1.dp, if (lit) ConcatColors.accent else ConcatColors.line, shape)
                                .clickable(enabled = usable && !ui.busy) { editor.toggleHit(hit, hit.levels[level], all) },
                        ) { PackagePicture(hit.id, hit.name, Modifier.fillMaxSize()) }
                        Text(
                            hit.name,
                            style = ConcatType.caption,
                            color = if (lit) ConcatColors.accent else ConcatColors.fg,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(top = 4.dp),
                        )
                    }
                }
                repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
        PanelLabel(stringResource(R.string.phoneHits_note))
    }
}
