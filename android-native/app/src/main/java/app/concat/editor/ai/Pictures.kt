// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import java.util.Base64
import org.json.JSONArray
import org.json.JSONObject

/** Pictures in a tool's answer, the way each service takes them. */
internal object Pictures {
    private const val KIND = "image/jpeg"
    private fun text(bytes: ByteArray) = Base64.getEncoder().encodeToString(bytes)

    fun claude(seen: Seen) = JSONArray().put(JSONObject().put("type", "text").put("text", seen.text)).apply {
        for (one in seen.pictures) put(JSONObject().put("type", "image").put("source", JSONObject().put("type", "base64").put("media_type", KIND).put("data", text(one))))
    }

    fun openAi(pictures: List<ByteArray>) = JSONArray().put(JSONObject().put("type", "text").put("text", "The frames asked for, in order.")).apply {
        for (one in pictures) put(JSONObject().put("type", "image_url").put("image_url", JSONObject().put("url", "data:$KIND;base64,${text(one)}")))
    }

    /** From Gemini 3 on pictures are inside the answer; those before take them only beside it. */
    fun gemini(model: String, id: String, name: String, seen: Seen): List<JSONObject> {
        val reply = JSONObject().put("name", name).put("response", JSONObject().put("result", seen.text))
        if (id.isNotEmpty()) reply.put("id", id)
        val pictures = seen.pictures.map { JSONObject().put("inlineData", JSONObject().put("mimeType", KIND).put("data", text(it))) }
        val answer = JSONObject().put("functionResponse", reply)
        if (pictures.isEmpty()) return listOf(answer)
        if (model.startsWith("gemini-1") || model.startsWith("gemini-2")) return listOf(answer) + pictures
        reply.put("parts", JSONArray(pictures))
        return listOf(answer)
    }
}
