// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.api

import org.json.JSONObject

/** The project as it stood at one moment, kept in its folder (`versions.list`). */
data class Version(
    val id: String,
    /** What the person called it; empty when it was kept by itself. */
    val name: String,
    /** When, in milliseconds since 1970. */
    val at: Long,
    val clips: Int,
    val seconds: Double,
    /** Kept by itself, before going back to another. */
    val unasked: Boolean,
) {
    companion object {
        fun from(json: JSONObject) = Version(json.getString("id"), json.optString("name"), json.optLong("at"), json.optInt("clips"), json.optDouble("seconds", 0.0), json.optBoolean("unasked"))
    }
}
