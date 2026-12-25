// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class EditToolsTest {
    /** A number of a type nothing here knows, as the runtime hands them over. */
    private class Own(private val text: String) : Number() {
        override fun toByte() = toDouble().toInt().toByte()
        override fun toDouble() = text.toDouble()
        override fun toFloat() = text.toFloat()
        override fun toInt() = toDouble().toInt()
        override fun toLong() = toDouble().toLong()
        override fun toShort() = toDouble().toInt().toShort()
    }

    @Test
    fun aModelsNumbersArrive() {
        val input = EditTools.input(mapOf("value" to Own("0.5"), "number" to Own("3"), "scope" to "all", "list" to listOf(Own("1"))))
        assertEquals(0.5, input.getDouble("value"), 1e-9)
        assertEquals(3, input.getInt("number"))
        assertEquals(1, input.getJSONArray("list").getInt(0))
    }

    @Test
    fun simpleCallsBecomeTheAppsActions() {
        val call = EditTools.gathered(
            listOf(
                "set_speed" to JSONObject().put("value", 1.5).put("scope", "all"),
                "set_colour" to JSONObject().put("brightness", 50).put("warmth", 20),
                "cut_out" to JSONObject().put("behind", "blur"),
                "answer" to JSONObject().put("text", "Готово"),
            ),
            "",
        )
        val actions = call.getJSONArray("actions")
        assertEquals("Готово", call.getString("say"))
        assertEquals(3, actions.length())
        assertEquals("speed", actions.getJSONObject(0).getString("do"))
        assertEquals("all", actions.getJSONObject(0).getString("scope"))
        assertEquals(1.0, actions.getJSONObject(1).getDouble("exposure"), 1e-9)
        assertEquals("person", actions.getJSONObject(2).getString("subject"))
    }

    @Test
    fun soundAndSpeechCallsBecomeTheAppsActions() {
        val call = EditTools.gathered(
            listOf(
                "cut_pauses" to JSONObject(), "duck_music" to JSONObject(), "stabilize" to JSONObject().put("scope", "selected"),
                "clean_sound" to JSONObject().put("keep", "speech"), "clean_sound" to JSONObject().put("keep", "music"),
            ),
            "",
        )
        val actions = call.getJSONArray("actions")
        val all = (0 until actions.length()).map(actions::getJSONObject)
        assertEquals(listOf("cut_speech", "duck", "stabilize", "voice", "voice"), all.map { it.getString("do") })
        assertTrue(all.all { it.getString("do") in EditTools.OWN })
        assertTrue(all[0].getBoolean("pauses"))
        assertEquals("selected", all[2].getString("scope"))
        assertEquals("speech", all[3].getString("sound"))
        assertEquals("vocals", all[4].getString("sound"))
        assertEquals(0, all[4].getInt("voice_level"))
    }

    @Test
    fun anAttachIsPutInTheEnginesWords() {
        val given = JSONObject().put("do", "attach").put("clip", "title").put("film", "video").put("track", "t1").put("with_size", false).put("snap", true)
        val out = EditTools.engine(given)
        assertEquals("video", out.getString("to"))
        assertEquals(false, out.getBoolean("scale"))
        assertTrue(!out.has("film") && !out.has("with_size") && given.has("film"))
        // The same words of another action are left as they are.
        assertEquals(2.0, EditTools.engine(JSONObject().put("do", "set_transform").put("scale", 2.0)).getDouble("scale"), 1e-9)
    }

    @Test
    fun everyToolIsWhole() {
        val tools = EditTools.LOOKS + EditTools.HANDS + EditTools.SEE + EditTools.EDIT + EditTools.SMALL_LOOKS + EditTools.small(listOf("Velocity"), listOf("overflow.spin-cut"))
        for (tool in tools) {
            assertTrue(tool.name, tool.about.isNotBlank())
            val input = tool.input ?: continue
            val needs = input.optJSONArray("required") ?: continue
            for (i in 0 until needs.length()) assertTrue("${tool.name}: ${needs.getString(i)}", input.getJSONObject("properties").has(needs.getString(i)))
        }
    }
}
