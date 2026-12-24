// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TitlesTest {
    private fun clip(text: JSONObject) = Clip(
        id = "c1", trackId = "t1", mediaId = "", name = "", kind = ClipKind.Text, start = 0.0, duration = 2.0,
        sourceStart = 0.0, volume = 1.0, speed = 1.0, text = text,
    )

    private fun word(from: Int, to: Int) = JSONObject().put("start", from * 0.5).put("end", to * 0.5).put("from", from).put("to", to)

    private fun landed(content: String, vararg words: JSONObject) = JSONObject().put("content", content)
        .put("words", JSONArray(words.toList()))
        .put("wordLooks", JSONObject().put("upcoming", JSONObject().put("opacity", 0)))

    @Test
    fun a_title_says_what_of_it_lands() {
        assertEquals("letter", TitleLook.landingOf(landed("Бит", word(0, 1), word(1, 2), word(2, 3))))
        assertEquals("word", TitleLook.landingOf(landed("Мой бит", word(0, 3), word(4, 7))))
        // An emoji is one character to the engine and two to Kotlin.
        assertEquals("word", TitleLook.landingOf(landed("😀 да", word(0, 1), word(2, 4))))
        assertNull(TitleLook.landingOf(JSONObject().put("content", "Бит")))
        // Karaoke: the words to come are seen.
        assertNull(TitleLook.landingOf(landed("Мой бит", word(0, 3), word(4, 7)).put("wordLooks", JSONObject())))
    }

    @Test
    fun a_ready_look_keeps_the_words_and_a_caption_its_times() {
        val preset = TitlePreset("p", "P", true, JSONObject().put("content", "Look").put("color", "#ff0000").put("runs", JSONArray().put(1)).put("fontFamily", "Mine"), "/f/mine.ttf")
        val style = landed("Мой бит", word(0, 3), word(4, 7)).put("italic", true).put("runs", JSONArray().put(2))
        val dressed = TitleLook.of(clip(style), caption = true).dressed(preset)
        assertEquals("Мой бит", dressed.words)
        assertEquals("#ff0000", dressed.style.getString("color"))
        assertEquals(2, dressed.style.getJSONArray("words").length())
        assertFalse(dressed.style.has("italic"))
        assertFalse(dressed.style.has("runs"))
        assertEquals("/f/mine.ttf", dressed.fonts["Mine"])
    }

    @Test
    fun a_new_title_edit_is_the_whole_of_it() {
        val look = TitleLook.fresh.saying("Бит \n").copy(motion = JSONObject().put("in", JSONObject().put("kind", "pop")), fonts = mapOf("Inter" to "/f/a.ttf"))
        val command = Commands.dressTitle(clip(JSONObject()), look, Landing(JSONArray().put(word(0, 1)), JSONObject().put("said", JSONObject())), null)
        assertEquals("batch", command.getString("op"))
        val (font, title) = command.getJSONArray("commands").objects()
        assertEquals("addFont", font.getString("op"))
        val patch = title.getJSONObject("patch")
        assertEquals("Бит", patch.getJSONObject("text").getString("content"))
        assertEquals(1, patch.getJSONObject("text").getJSONArray("words").length())
        assertEquals("pop", patch.getJSONObject("motion").getJSONObject("in").getString("kind"))

        val plain = Commands.dressTitle(clip(JSONObject()), TitleLook.fresh.saying("Бит"), null, null)
        assertEquals("updateClip", plain.getString("op"))
        assertTrue(plain.getJSONObject("patch").isNull("motion"))
        assertFalse(plain.getJSONObject("patch").getJSONObject("text").has("words"))
    }

    @Test
    fun a_caption_dresses_its_lane_but_keeps_its_words() {
        val lane = JSONObject().put("offsetY", 0.3).put("style", JSONObject().put("color", "#ffffff").put("wordLooks", JSONObject().put("spoken", JSONObject())))
        val look = TitleLook(JSONObject().put("content", "Слово").put("color", "#00ff00").put("words", JSONArray()))
        val command = Commands.dressTitle(clip(JSONObject()), look, null, lane)
        val restyled = command.getJSONArray("commands").objects().last()
        assertEquals("setCaptionLook", restyled.getString("op"))
        assertEquals("t1", restyled.getString("trackId"))
        assertEquals(0.3, restyled.getJSONObject("look").getDouble("offsetY"), 0.0)
        val style = restyled.getJSONObject("look").getJSONObject("style")
        assertEquals("#00ff00", style.getString("color"))
        assertFalse(style.has("content"))
        assertFalse(style.has("words"))
        assertTrue("the lane's way with words stays", style.getJSONObject("wordLooks").has("spoken"))
    }

    @Test
    fun colours_are_read_and_written_as_the_document_has_them() {
        assertEquals("#ff375f", Hex.solid("#FF375F80"))
        assertNull(Hex.solid(""))
        assertNull(Hex.solid("#12345g"))
        assertEquals(1.0, Hex.opacity("#ff375f"), 0.0)
        assertEquals(0.5, Hex.opacity("#ff375f80"), 0.01)
        assertEquals("#ff375f80", Hex.of("#ff375f", 0.5))
        assertEquals("#ff375f", Hex.of("#ff375f80", 1.0))
        for (hex in listOf("#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ff375f", "#0a84ff", "#cbf53f", "#bf5af2")) {
            val (hue, saturation, value) = Hex.hsv(hex)
            assertEquals(hex, Hex.ofHsv(hue, saturation, value))
        }
        assertEquals("#ff0000", Hex.ofHsv(360f, 1f, 1f))
    }
}
