// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui

import app.concat.editor.ui.glass.GlassChoice
import app.concat.editor.ui.glass.GlassLook
import app.concat.editor.ui.glass.glassLook
import org.junit.Assert.assertEquals
import org.junit.Test

/** Which glass a phone gets: never one its Android cannot draw. */
class GlassLookTest {
    private fun look(sdk: Int, choice: GlassChoice = GlassChoice.Auto, weak: Boolean = false, saving: Boolean = false) = glassLook(sdk, choice, weak, saving)

    @Test
    fun each_android_gets_the_most_it_can_draw() {
        assertEquals(GlassLook.Painted, look(26))
        assertEquals(GlassLook.Painted, look(30))
        assertEquals(GlassLook.Frosted, look(31))
        assertEquals(GlassLook.Frosted, look(32))
        assertEquals(GlassLook.Liquid, look(33))
        assertEquals(GlassLook.Liquid, look(35))
    }

    @Test
    fun a_weak_phone_and_a_saving_one_get_it_painted_unless_asked() {
        assertEquals(GlassLook.Painted, look(35, weak = true))
        assertEquals(GlassLook.Painted, look(35, saving = true))
        assertEquals(GlassLook.Liquid, look(35, GlassChoice.Full, weak = true, saving = true))
        assertEquals(GlassLook.Frosted, look(31, GlassChoice.Full, saving = true))
    }

    @Test
    fun plain_is_plain_and_an_old_android_cannot_be_asked_for_more() {
        assertEquals(GlassLook.Painted, look(35, GlassChoice.Plain))
        assertEquals(GlassLook.Painted, look(30, GlassChoice.Full))
    }
}
