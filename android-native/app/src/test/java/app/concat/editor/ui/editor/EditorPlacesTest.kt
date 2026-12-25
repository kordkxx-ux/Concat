// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EditorPlacesTest {
    private fun places(width: Int, height: Int, share: Float = 0.42f, aspect: Float = 9f / 16, open: Boolean = false, typing: Boolean = false, full: Boolean = false, foot: Int = 24) =
        EditorPlaces.of(width.dp, height.dp, foot.dp, share, aspect, open, typing, full)

    @Test
    fun a_phone_upright_has_its_parts_one_under_another() {
        val at = places(411, 870)
        assertEquals(EditorShape.Upright, at.shape)
        assertEquals(at.topBar.bottom, at.preview.y)
        assertEquals(at.preview.bottom, at.handle!!.y)
        assertEquals(at.handle!!.bottom, at.transport.y)
        assertEquals(at.transport.bottom, at.work.y)
        assertEquals(870.dp, at.work.bottom)
        for (part in listOf(at.topBar, at.preview, at.transport, at.work)) assertEquals(411.dp, part.width)
    }

    @Test
    fun no_finger_makes_the_preview_push_the_timeline_away() {
        for (height in listOf(640, 870)) for (share in listOf(0f, 5f)) {
            val at = places(411, height, share)
            assertTrue(at.preview.height > 100.dp)
            assertTrue("$height $share: ${at.work.height}", at.work.height > 100.dp)
        }
    }

    @Test
    fun a_phone_on_its_side_has_the_picture_beside_the_work() {
        for (width in listOf(640, 740, 870, 950)) for (aspect in listOf(9f / 16, 1f, 16f / 9)) {
            val at = places(width, 390, aspect = aspect)
            assertEquals(EditorShape.Sideways, at.shape)
            assertNull(at.handle)
            assertEquals(at.preview.right, at.work.x)
            assertEquals(width.dp, at.work.right)
            assertTrue(at.work.width >= (width / 2).dp)
            assertTrue(at.transport.bottom <= (390 - 24).dp)
        }
    }

    @Test
    fun the_keyboard_on_a_phone_on_its_side_leaves_the_picture_its_size() {
        val before = places(870, 390, open = true)
        val typing = places(870, 390, open = true, typing = true, foot = 220)
        assertTrue(typing.preview.height >= before.preview.height)
        assertEquals(0.dp, typing.work.y)
    }

    @Test
    fun a_tablet_on_its_side_opens_a_panel_beside_the_picture() {
        val shut = places(1280, 800)
        val open = places(1280, 800, open = true)
        assertEquals(EditorShape.Wide, open.shape)
        assertEquals(1280.dp, shut.preview.width)
        assertEquals(1280.dp, open.preview.width + open.panelWidth)
        assertEquals(shut.preview.height, open.preview.height)
        assertEquals(open.transport.bottom, open.work.y + open.above)
        assertNotNull(open.handle)
        assertEquals(1280.dp, open.library.right)
    }

    @Test
    fun a_tablet_upright_keeps_its_panels_within_reach() {
        val at = places(800, 1280, open = true)
        assertEquals(EditorShape.Upright, at.shape)
        assertEquals(640.dp, at.panelWidth)
    }

    @Test
    fun full_screen_is_all_picture() {
        for ((width, height) in listOf(411 to 870, 870 to 390, 1280 to 800)) {
            val at = places(width, height, full = true)
            assertEquals(Spot(0.dp, 0.dp, width.dp, height.dp), at.preview)
            assertNull(at.handle)
        }
    }
}
