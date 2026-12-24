// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONObject

/** What an export would come to, before it is written: `export.plan`. */
data class ExportPlan(
    val width: Int,
    val height: Int,
    val fps: Double,
    val codec: String,
    /** The picture's bitrate; none for a GIF or a frame. */
    val videoKbps: Int?,
    val duration: Double,
    /** About how large the file comes to; unknown for a frame. */
    val bytes: Long?,
    /** What stands in the way, by its code: "tooLong", "shape", ... None of it stops the export. */
    val notes: List<String>,
) {
    companion object {
        fun from(json: JSONObject) = ExportPlan(
            width = json.optInt("width"),
            height = json.optInt("height"),
            fps = json.optDouble("rateNum", 30.0) / json.optDouble("rateDen", 1.0).coerceAtLeast(1.0),
            codec = json.optString("codec"),
            videoKbps = json.optInt("videoKbps").takeIf { it > 0 },
            duration = json.optDouble("duration", 0.0),
            bytes = json.optLong("bytes").takeIf { it > 0 },
            notes = json.optJSONArray("notes")?.objects()?.map { it.optString("code") }.orEmpty(),
        )
    }
}

/** What this phone writes at a size: `export.codecs`. A codec is in neither set while the chip has yet to say. */
data class PhoneCodecs(val ready: Boolean, val written: Set<String>, val onChip: Set<String>) {
    companion object {
        fun from(json: JSONObject): PhoneCodecs {
            val codecs = json.optJSONArray("codecs")?.objects().orEmpty()
            return PhoneCodecs(
                ready = json.optBoolean("ready"),
                written = codecs.filter { it.optBoolean("supported") }.map { it.optString("codec") }.toSet(),
                onChip = codecs.filter { it.optBoolean("hardware") }.map { it.optString("codec") }.toSet(),
            )
        }
    }
}

/** `export.run` for [spec], an `ExportSpec` as concat-api reads it; the job's name. */
suspend fun ConcatApi.exportRun(path: String, spec: JSONObject): String =
    (request(asked("export.run", path, spec)) as JSONObject).getString("job")

/** `export.plan`: what [spec] comes to. Nothing is written. */
suspend fun ConcatApi.exportPlan(path: String, spec: JSONObject): ExportPlan =
    ExportPlan.from(request(asked("export.plan", path, spec)) as JSONObject)

/** `export.codecs` at a size and rate. Answers at once; until [PhoneCodecs.ready], ask again. */
suspend fun ConcatApi.exportCodecs(width: Int, height: Int, fps: Int): PhoneCodecs = PhoneCodecs.from(
    request(JSONObject().put("method", "export.codecs").put("width", width).put("height", height).put("rateNum", fps).put("rateDen", 1)) as JSONObject,
)

private fun asked(method: String, path: String, spec: JSONObject) = JSONObject(spec.toString()).put("method", method).put("path", path)
