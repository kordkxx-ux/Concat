// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import org.junit.Assert.assertEquals
import org.junit.Test

class PicturesTest {
    private val seen = Seen("two", listOf(byteArrayOf(1, 2, 3), byteArrayOf(4)))

    @Test
    fun eachServiceGetsPicturesItsOwnWay() {
        val claude = Pictures.claude(seen)
        assertEquals("two", claude.getJSONObject(0).getString("text"))
        assertEquals("AQID", claude.getJSONObject(1).getJSONObject("source").getString("data"))
        val openAi = Pictures.openAi(seen.pictures)
        assertEquals("data:image/jpeg;base64,BA==", openAi.getJSONObject(2).getJSONObject("image_url").getString("url"))
    }

    @Test
    fun anOlderGeminiGetsThemBesideTheAnswer() {
        val now = Pictures.gemini("gemini-3.8-flash", "7", "see_frames", seen)
        assertEquals(1, now.size)
        assertEquals("BA==", now[0].getJSONObject("functionResponse").getJSONArray("parts").getJSONObject(1).getJSONObject("inlineData").getString("data"))
        assertEquals(3, Pictures.gemini("gemini-2.5-flash", "7", "see_frames", seen).size)
    }
}
