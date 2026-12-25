// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.settings

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import app.concat.editor.ui.theme.COLOUR_THEMES
import app.concat.editor.ui.theme.Look
import kotlin.properties.ReadWriteProperty
import kotlin.reflect.KProperty

/**
 * What the person set, kept between launches and seen by every screen as it
 * changes. Loaded once, before the first screen.
 */
object AppSettings {
    private const val PREFS = "overflow"
    private var store: SharedPreferences? = null
    private val all = ArrayList<Kept<*>>()

    private class Kept<T>(
        val key: String,
        default: T,
        val read: SharedPreferences.(String, T) -> T,
        val write: SharedPreferences.Editor.(String, T) -> Unit,
    ) : ReadWriteProperty<AppSettings, T> {
        private val state: MutableState<T> = mutableStateOf(default)

        fun load(from: SharedPreferences) {
            state.value = runCatching { from.read(key, state.value) }.getOrDefault(state.value)
        }

        override fun getValue(thisRef: AppSettings, property: KProperty<*>): T = state.value

        override fun setValue(thisRef: AppSettings, property: KProperty<*>, value: T) {
            state.value = value
            store?.edit()?.also { it.write(key, value) }?.apply()
        }
    }

    private fun flag(key: String, default: Boolean) =
        Kept(key, default, { name, held -> getBoolean(name, held) }, { name, value -> putBoolean(name, value) }).also { all += it }

    private fun number(key: String, default: Int) =
        Kept(key, default, { name, held -> getInt(name, held) }, { name, value -> putInt(name, value) }).also { all += it }

    private fun words(key: String, default: String) =
        Kept(key, default, { name, held -> getString(name, held) ?: held }, { name, value -> putString(name, value) }).also { all += it }

    /** The app's colour, by [COLOUR_THEMES]' id. */
    private var themeId by words("theme", COLOUR_THEMES.first().id)
    var theme: String
        get() = themeId
        set(value) {
            themeId = value
            Look.theme = COLOUR_THEMES.firstOrNull { it.id == value } ?: COLOUR_THEMES.first()
        }

    /** How the glass is made, as [app.concat.editor.ui.glass.GlassChoice]'s place in the list. */
    var glass by number("glass", 0)

    /** Small buzzes under the finger. */
    var haptics by flag("haptics", true)

    /** The library's pictures move. */
    var movingCards by flag("movingCards", true)

    /** Fewer, larger pictures in the library. */
    var largeCards by flag("largeCards", false)

    /** A new project's frame rate and shape. */
    var newRate by number("newRate", 30)
    var newAspect by words("newAspect", "Portrait")

    /** What the preview's size is divided by. */
    var quality by number("quality", 1)

    /** The share of the editor's height the preview takes, in thousandths. */
    var previewShare by number("previewShare", 420)

    /** Light copies of large videos are made and shown while the picture moves. */
    var copies by flag("copies", true)

    /** Every change to a clip's placement puts a keyframe at the playhead. */
    var autoKey by flag("autoKey", false)

    /** A trimmed edge takes the rest of its lane along, instead of leaving a gap. */
    var rippleTrim by flag("rippleTrim", false)

    /** The lanes' switches show at the timeline's left. */
    var trackHeads by flag("trackHeads", true)

    /** Where an edit to the beat starts: a style's name, its length (0 for the song's), and the moments picked by what happens. */
    var beatStyle by words("beatStyle", "Velocity")
    var beatLength by number("beatLength", 0)
    var beatSmart by flag("beatSmart", true)
    var beatFill by flag("beatFill", true)

    /** What the AI proposes is shown before it is done. */
    var aiPlan by flag("aiPlan", true)

    /** Who listens for the video's text: a speech model's id and a language's code, empty for the first there is and for by ear. */
    var scriptModel by words("scriptModel", "")
    var scriptLanguage by words("scriptLanguage", "")

    /** The main menu's tools as the person put them, by id, and the ones put away. */
    private var orderText by words("tools", "")
    private var hiddenText by words("toolsHidden", "")
    var toolOrder: List<String>
        get() = orderText.split(',').filter { it.isNotEmpty() }
        set(value) { orderText = value.joinToString(",") }
    var toolsHidden: Set<String>
        get() = hiddenText.split(',').filter { it.isNotEmpty() }.toSet()
        set(value) { hiddenText = value.joinToString(",") }

    /** The main menu's page last open, by its section's name, and the tools last used, the newest first. */
    var menuSection by words("menuSection", "")
    private var recentText by words("toolsRecent", "")
    var toolsRecent: List<String>
        get() = recentText.split(',').filter { it.isNotEmpty() }
        set(value) { recentText = value.joinToString(",") }

    fun load(context: Context) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        store = prefs
        all.forEach { it.load(prefs) }
        theme = themeId
    }
}
