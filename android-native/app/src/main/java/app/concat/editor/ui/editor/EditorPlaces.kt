// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.coerceAtMost
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import app.concat.editor.ui.theme.Dimens

/** Where one part of the editor stands, from the screen's top left. */
data class Spot(val x: Dp, val y: Dp, val width: Dp, val height: Dp) {
    val right get() = x + width
    val bottom get() = y + height
}

/** How the editor's parts share a screen. */
enum class EditorShape {
    /** One under another: a phone held upright, and a tablet too. */
    Upright,

    /** A phone on its side: the picture at the left, all the rest at the right. */
    Sideways,

    /** A tablet on its side: the picture over the timeline, an open panel beside the picture. */
    Wide,
}

/**
 * The editor's parts on a screen of some size. The timeline, the tools and
 * the panels live in [work]; [above] is how much of its top the picture
 * takes, where the two overlap so a panel can stand beside the picture.
 */
data class EditorPlaces(
    val shape: EditorShape,
    val topBar: Spot,
    val preview: Spot,
    /** The bar that is pulled to size the preview; none where its size is given. */
    val handle: Spot?,
    val transport: Spot,
    val work: Spot,
    val above: Dp,
    val panelWidth: Dp,
    val library: Spot,
    /** Whether the preview can be made as large as a finger likes, or something open needs the room. */
    val largest: Float,
) {
    companion object {
        /** How much of the editor's height a finger may give the preview: the timeline keeps a lane or two under the tools. */
        const val SMALLEST = 0.22f
        const val LARGEST = 0.58f
        val HANDLE = 18.dp
        /** Panels and tools are no wider than a hand's reach. */
        private val WIDEST_PANEL = 640.dp
        /** Below this height there is no room for the timeline under the picture. */
        private val TALL_ENOUGH = 600.dp
        /** The least width the transport's buttons fit in. */
        private val TRANSPORT_LEAST = 344.dp

        fun shapeOf(width: Dp, height: Dp): EditorShape = when {
            width <= height -> EditorShape.Upright
            height < TALL_ENOUGH -> EditorShape.Sideways
            else -> EditorShape.Wide
        }

        /**
         * [foot] is what the phone's own bar or the keyboard takes from the
         * bottom; [share] how much of the height the preview was given;
         * [aspect] the video's width over its height; [open] whether a panel
         * or the library is up, and [typing] whether the keyboard is.
         */
        fun of(width: Dp, height: Dp, foot: Dp, share: Float, aspect: Float, open: Boolean, typing: Boolean, fullscreen: Boolean): EditorPlaces {
            val shape = shapeOf(width, height)
            val total = height - foot
            val top = Dimens.topBar
            val largest = if (open && shape == EditorShape.Upright) Dimens.PREVIEW_SHARE else LARGEST
            val whole = Spot(0.dp, 0.dp, width, height)
            if (fullscreen) {
                val transport = Spot(0.dp, total - Dimens.transport, width, Dimens.transport)
                return EditorPlaces(shape, Spot(0.dp, 0.dp, width, top), whole, null, transport, whole, 0.dp, width, whole, largest)
            }
            val tall = total * share.coerceIn(SMALLEST, largest)
            return when (shape) {
                EditorShape.Upright -> {
                    val preview = Spot(0.dp, top, width, tall)
                    val handle = Spot(0.dp, preview.bottom, width, HANDLE)
                    val transport = Spot(0.dp, handle.bottom, width, Dimens.transport)
                    // The library lies over everything under the preview, which stays in sight.
                    val shelf = (total - top - tall).coerceAtLeast(240.dp) + foot
                    EditorPlaces(
                        shape, Spot(0.dp, 0.dp, width, top), preview, handle, transport,
                        work = Spot(0.dp, transport.bottom, width, (height - transport.bottom).coerceAtLeast(0.dp)),
                        above = 0.dp, panelWidth = min(width, WIDEST_PANEL),
                        library = Spot(0.dp, height - shelf, width, shelf), largest = largest,
                    )
                }
                EditorShape.Sideways -> {
                    // The keyboard lies over the picture's side rather than squeeze it away.
                    val under = if (typing) 0.dp else foot
                    val picture = (height - under - Dimens.transport).coerceAtLeast(0.dp)
                    val most = width / 2
                    val left = (picture * aspect + 24.dp).coerceIn(min(TRANSPORT_LEAST, most), most)
                    val right = width - left
                    // Every line counts while something is written.
                    val bar = if (typing) 0.dp else top
                    EditorPlaces(
                        shape, Spot(left, 0.dp, right, top),
                        preview = Spot(0.dp, 0.dp, left, picture), handle = null,
                        transport = Spot(0.dp, picture, left, Dimens.transport),
                        work = Spot(left, bar, right, (height - bar).coerceAtLeast(0.dp)),
                        above = 0.dp, panelWidth = right, library = Spot(left, 0.dp, right, height), largest = largest,
                    )
                }
                EditorShape.Wide -> {
                    val side = (width * 0.38f).coerceIn(360.dp, 460.dp).coerceAtMost(width / 2)
                    val left = if (open) width - side else width
                    val preview = Spot(0.dp, top, left, tall)
                    val handle = Spot(0.dp, preview.bottom, left, HANDLE)
                    val transport = Spot(0.dp, handle.bottom, left, Dimens.transport)
                    EditorPlaces(
                        shape, Spot(0.dp, 0.dp, width, top), preview, handle, transport,
                        work = Spot(0.dp, top, width, (height - top).coerceAtLeast(0.dp)),
                        above = transport.bottom - top, panelWidth = side,
                        library = Spot(width - side, top, side, height - top), largest = largest,
                    )
                }
            }
        }
    }
}
