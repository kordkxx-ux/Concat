// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

import app.concat.editor.ai.EditTools
import com.google.ai.edge.litertlm.Backend
import com.google.ai.edge.litertlm.Content
import com.google.ai.edge.litertlm.Contents
import com.google.ai.edge.litertlm.ConversationConfig
import com.google.ai.edge.litertlm.Engine
import com.google.ai.edge.litertlm.EngineConfig
import com.google.ai.edge.litertlm.Message
import com.google.ai.edge.litertlm.OpenApiTool
import com.google.ai.edge.litertlm.SamplerConfig
import com.google.ai.edge.litertlm.tool
import java.io.File
import org.json.JSONArray
import org.json.JSONObject

private class Ask(val words: String, val what: String, val right: (looked: List<String>, actions: List<JSONObject>) -> Boolean)

private fun List<JSONObject>.one(what: String, more: (JSONObject) -> Boolean = { true }) = any { it.optString("do") == what && more(it) }

private val ASKS = listOf(
    Ask("Сделай глич эдит на 15 секунд под музыку", "beat_edit, 15 s") { _, a -> a.one("beat_edit") { it.optDouble("length") == 15.0 } },
    Ask("добавь жёсткий шейк на все клипы", "a shake on all") { _, a -> a.one("add_preset") { it.optString("id").startsWith("shake") && it.optString("scope", "all") == "all" } },
    Ask("сделай картинку теплее и контрастнее", "colour, warmer, more contrast") { _, a -> a.one("colour") { it.optDouble("warmth", 0.0) > 0 && it.optDouble("contrast", 0.0) > 0 } },
    Ask("замедли выбранный клип в два раза", "speed 0.5 on the selected") { _, a -> a.one("speed") { it.optDouble("value") == 0.5 && it.optString("scope") == "selected" } },
    Ask("добавь переходы с вращением между клипами", "spin-cut") { _, a -> a.one("add_transition") { it.optString("id") == "overflow.spin-cut" } },
    Ask("что можно улучшить в этом монтаже?", "looks, changes nothing") { l, a -> EditTools.CHECK in l && a.isEmpty() },
    Ask("исправь склейку мимо бита", "looks, applies fix 1") { l, a -> EditTools.CHECK in l && a.one("apply_fix") { it.optInt("number") == 1 } },
    Ask("вырежи человека и размой фон", "cutout, blur") { _, a -> a.one("cutout") { it.optString("behind") == "blur" } },
    Ask("разверни клип задом наперёд", "reverse") { _, a -> a.one("reverse") },
    Ask("ускорь все клипы в полтора раза и добавь свечение", "two things: speed 1.5, a glow") { _, a -> a.one("speed") { it.optDouble("value") == 1.5 } && a.one("add_preset") { "glow" in it.optString("id") } },
    Ask("убери все эффекты со всех клипов", "clear_effects on all") { _, a -> a.one("clear_effects") { it.optString("scope", "all") == "all" } },
    Ask("Make this character head bump to the bass, using an aggressive Mixtape style.", "head_bump, aggressive or bass") { _, a -> a.one("head_bump") { it.optString("preset") in listOf("aggressive_mixtape", "bass_impact") } },
    Ask("сделай хедбамп на выбранном фото", "head_bump on the selected") { _, a -> a.one("head_bump") { it.optString("scope") == "selected" } },
    Ask("собери эдит в стиле mixtape на 15 секунд с вопросом WHO'S THE GOAT?", "mixtape, 15 s, the question") { _, a -> a.one("mixtape") { it.optDouble("length") == 15.0 && "GOAT" in it.optString("question") } },
    Ask("сделай футбольный эдит на 12 секунд", "football, 12 s") { _, a -> a.one("football") { it.optDouble("length") == 12.0 } },
    Ask("убери тряску камеры на всех видео", "stabilize on all") { _, a -> a.one("stabilize") { it.optString("scope", "all") == "all" } },
    Ask("вырежи паузы в речи", "cut_speech, pauses") { _, a -> a.one("cut_speech") { it.optBoolean("pauses") } },
    Ask("убери шум за голосом", "voice, speech without noise") { _, a -> a.one("voice") { it.optString("sound") == "speech" } },
    Ask("сделай музыку тише, когда я говорю", "duck") { _, a -> a.one("duck") },
    Ask("make everything black and white", "colour, no saturation") { _, a -> a.one("colour") { it.optDouble("saturation", 0.0) <= -80 } || a.one("add_effect") || a.one("add_preset") },
)

private const val STATE = """{"frame":"1080x1920","seconds":14.2,"videos":7,"pictures":0,"song":true,"playhead":2.1,"selected":{"kind":"Video","seconds":2.0,"speed":1},"effectsOnSelected":[]}"""
private const val CHECKED = """[{"number":1,"time":4.1,"end":4.1,"problem":"This cut misses the beat.","suggestion":"Move the cut onto the beat.","confidence":0.9,"canFix":true},{"number":2,"time":9.0,"end":9.6,"problem":"There is no picture here.","suggestion":"Draw the clip before it out over the gap.","confidence":0.97,"canFix":true}]"""

fun main(args: Array<String>) {
    val (model, app, packages) = args
    val presets = JSONArray(File(app, "presets.json").readText()).let { all -> (0 until all.length()).map(all::getJSONObject) }.filter { it.getString("category") != "Cutout" }.map { it.getString("id") }
    val transitions = File(packages).listFiles().orEmpty().filter { it.name.startsWith("overflow.") && File(it, "effect.toml").readText().contains("kind = \"transition\"") }.map { it.name }.sorted()
    val system = EditTools.shortWords(presets)
    val ends = EditTools.small(listOf("Velocity", "Strips", "Glitch", "Dream", "Manga", "3D", "Chaos", "Clean"), transitions)
    val tools = (EditTools.SMALL_LOOKS + ends).map { one ->
        tool(object : OpenApiTool {
            override fun getToolDescriptionJsonString() =
                JSONObject().put("name", one.name).put("description", one.about).put("parameters", one.input ?: JSONObject().put("type", "object").put("properties", JSONObject())).toString()

            override fun execute(paramsJsonString: String) = "{}"
        })
    }
    val began = System.nanoTime()
    var right = 0
    Engine(EngineConfig(modelPath = model, backend = Backend.CPU(), maxNumTokens = 8192)).use { engine ->
        engine.initialize()
        println("opened in ${(System.nanoTime() - began) / 1_000_000} ms; told ${system.length} letters")
        for (ask in ASKS) {
            val start = System.nanoTime()
            val looked = ArrayList<String>()
            var said = ""
            var actions = emptyList<JSONObject>()
            val failed = runCatching {
                engine.createConversation(ConversationConfig(systemInstruction = Contents.of(system), tools = tools, samplerConfig = SamplerConfig(topK = 20, topP = 0.9, temperature = 0.2), automaticToolCalling = false)).use { talk ->
                    var next = Message.user("The project now: $STATE\n\nThe request, ${ask.words}")
                    for (round in 1..6) {
                        val heard = talk.sendMessage(next)
                        said = heard.contents.contents.filterIsInstance<Content.Text>().joinToString("") { it.text }
                        val done = heard.toolCalls.filter { call -> ends.any { it.name == call.name } }
                        if (done.isNotEmpty()) {
                            val call = EditTools.gathered(done.map { it.name to EditTools.input(it.arguments) }, said)
                            said = call.optString("say")
                            actions = call.optJSONArray("actions")?.let { all -> (0 until all.length()).mapNotNull(all::optJSONObject) }.orEmpty()
                            break
                        }
                        if (heard.toolCalls.isEmpty()) break
                        next = Message.tool(Contents.of(heard.toolCalls.map { looked += it.name; Content.ToolResponse(it.name, if (it.name == EditTools.CHECK) CHECKED else STATE) }))
                    }
                }
            }.exceptionOrNull()
            val ok = failed == null && ask.right(looked, actions)
            if (ok) right += 1
            println("::${if (ok) "notice" else "warning"} title=${if (ok) "right" else "WRONG"}, ${(System.nanoTime() - start) / 1_000_000_000} s::${ask.words} [${ask.what}] looked $looked, did $actions, said: $said ${failed ?: ""}".replace('\n', ' '))
        }
    }
    println("::notice title=local model::$right of ${ASKS.size} right")
}
