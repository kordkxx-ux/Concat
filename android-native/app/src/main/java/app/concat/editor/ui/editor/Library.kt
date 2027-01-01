// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.content.Context
import android.util.Base64
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.BuildConfig
import app.concat.editor.R
import app.concat.editor.api.Clip
import app.concat.editor.api.ClipKind
import app.concat.editor.api.PackageInfo
import app.concat.editor.api.ParamInfo
import app.concat.editor.api.Tied
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.ConcatIcon
import app.concat.editor.ui.components.DoneButton
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.glass.GlassTabs
import app.concat.editor.ui.glass.Glasses
import app.concat.editor.ui.glass.backdropSource
import app.concat.editor.ui.glass.glass
import app.concat.editor.ui.glass.rememberBackdrop
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Dimens
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import org.json.JSONArray
import org.json.JSONObject

/** Several effects with their knobs set, put on in one tap. */
class Preset(val id: String, val name: String, val category: String, val chain: List<JSONObject>, val own: Boolean = false) {
    /** What a heart and a picture know it by. */
    val card: String get() = "preset.$id"

    /** The links as a clip's chain takes them, each its own copy. */
    fun links(): List<JSONObject> = chain.map { JSONObject(it.toString()).put("enabled", true) }

    fun toJson(): JSONObject = JSONObject().put("id", id).put("name", name).put("category", category).put("chain", JSONArray().apply { chain.forEach { put(it) } })

    companion object {
        fun from(json: JSONObject, own: Boolean = false): Preset? {
            val chain = json.optJSONArray("chain") ?: return null
            val links = (0 until chain.length()).mapNotNull { chain.optJSONObject(it) }.filter { it.optString("id").isNotEmpty() }
            val name = json.optString("name").trim().take(40)
            if (links.isEmpty() || name.isEmpty()) return null
            return Preset(json.optString("id").ifEmpty { name }, name, json.optString("category").ifEmpty { "Style" }, links.take(24), own)
        }
    }
}

/** The library's hearts, what was used last, and the presets: the app's and the person's. */
class Library private constructor(private val context: Context) {
    private val prefs = context.getSharedPreferences("library", Context.MODE_PRIVATE)

    /** The app's own presets, read off its assets. */
    val bundled: List<Preset> = runCatching {
        val all = JSONArray(context.assets.open("presets.json").bufferedReader().use { it.readText() })
        (0 until all.length()).mapNotNull { Preset.from(all.getJSONObject(it)) }
    }.getOrDefault(emptyList())

    var hearts by mutableStateOf(lines("hearts").toSet())
        private set
    var recent by mutableStateOf(lines("recent"))
        private set
    var own by mutableStateOf(readOwn())
        private set

    val presets: List<Preset> get() = own + bundled

    fun preset(card: String): Preset? = presets.firstOrNull { it.card == card }

    fun toggleHeart(id: String) {
        hearts = if (id in hearts) hearts - id else hearts + id
        prefs.edit().putString("hearts", hearts.joinToString("\n")).apply()
    }

    fun used(id: String) {
        recent = (listOf(id) + recent.filter { it != id }).take(30)
        prefs.edit().putString("recent", recent.joinToString("\n")).apply()
    }

    fun save(name: String, links: List<JSONObject>): Preset? {
        val clean = name.trim().take(40)
        if (clean.isEmpty() || links.isEmpty()) return null
        val made = Preset("own-" + clean.lowercase().hashCode().toUInt().toString(36), clean, "Own", links.map { JSONObject(it.toString()) }, own = true)
        keep(listOf(made) + own.filter { it.id != made.id })
        return made
    }

    fun remove(preset: Preset) = keep(own.filter { it.id != preset.id })

    /** A preset somebody sent as text, kept; nothing when there is none in it. */
    fun take(text: String): Preset? = try {
        val code = text.substringAfter(MARK, "").trim().takeWhile { !it.isWhitespace() }
        val read = if (code.isEmpty()) null else Preset.from(JSONObject(String(Base64.decode(code, Base64.NO_WRAP or Base64.URL_SAFE))))
        read?.let { save(it.name, it.chain) }
    } catch (_: Exception) {
        null
    }

    fun asText(preset: Preset): String = MARK + Base64.encodeToString(preset.toJson().toString().toByteArray(), Base64.NO_WRAP or Base64.URL_SAFE)

    private fun keep(presets: List<Preset>) {
        own = presets
        prefs.edit().putString("own", JSONArray().apply { presets.forEach { put(it.toJson()) } }.toString()).apply()
    }

    private fun lines(key: String): List<String> = prefs.getString(key, "").orEmpty().split('\n').filter { it.isNotEmpty() }

    private fun readOwn(): List<Preset> = runCatching {
        val held = JSONArray(prefs.getString("own", "[]"))
        (0 until held.length()).mapNotNull { Preset.from(held.getJSONObject(it), own = true) }
    }.getOrDefault(emptyList())

    companion object {
        private const val MARK = "OVERFLOW-PRESET:"
        private var held: Library? = null
        fun of(context: Context): Library = held ?: Library(context.applicationContext).also { held = it }
    }
}

/** The library's pages. */
enum class LibraryTab(val title: Int, val kind: String?) {
    Effects(R.string.common_effects, "effect"),
    Presets(R.string.phoneLibrary_presets, null),
    Layer(R.string.phoneLibrary_onLayer, null),
    Transitions(R.string.mediaPane_transitions, "transition"),
    Filters(R.string.mediaPane_filters, "filter"),
    Sound(R.string.phoneLibrary_sound, "audio"),
}

/** Where a tap puts what it is on. */
private enum class Target(val label: Int) { Clip(R.string.phoneLibrary_toClip), All(R.string.phoneHits_allClips), Over(R.string.phoneLibrary_asLayer) }

private const val HEARTS = "\u2665"
private const val RECENT = "\u21BA"

/** One tile of the grid, a package or a preset. */
private class Entry(val card: String, val name: String, val category: String, val about: String, val pkg: PackageInfo?, val preset: Preset?)

/**
 * Everything the app can put on a picture, in one place under the preview:
 * pages by kind, a search over all of them, categories, hearts, what was
 * used last, and the effects of the clip itself with their knobs.
 */
@Composable
fun LibraryScreen(
    start: LibraryTab,
    catalogue: CatalogueViewModel,
    editor: EditorViewModel,
    beats: BeatsViewModel,
    onReact: (Clip, Tied, ParamInfo) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    /** What the system takes of the screen's foot: the pictures go under it, the pages' names stay above. */
    foot: Dp = 0.dp,
) {
    val library = Library.of(LocalContext.current)
    val state by catalogue.ui.collectAsStateWithLifecycle()
    val ui by editor.ui.collectAsStateWithLifecycle()
    val clip = ui.view?.clip(ui.selected)
    var tab by rememberSaveable { mutableStateOf(start) }
    var query by rememberSaveable { mutableStateOf("") }
    var category by rememberSaveable(tab) { mutableStateOf<String?>(null) }
    var target by rememberSaveable { mutableStateOf(Target.Clip) }
    /** The last thing put on: its knob is offered at once. */
    var last by remember { mutableStateOf<String?>(null) }
    var opened by remember { mutableStateOf(if (BuildConfig.SMOKE) "overflow.shake-in" else null) }
    LaunchedEffect(Unit) { catalogue.load() }
    ReelClock()

    fun put(entry: Entry) {
        library.used(entry.card)
        val kind = entry.pkg?.kind
        if (kind == "transition") {
            if (target == Target.All) editor.addTransitions(entry.card, entry.name, 0.4, true) else editor.applyPackage("transition", entry.card, entry.name)
            return
        }
        val links = entry.preset?.links() ?: listOf(app.concat.editor.api.AppliedEffect.fresh(entry.card))
        when {
            kind == "audio" -> editor.applyPackage("audio", entry.card, entry.name)
            target == Target.Over && clip?.kind != ClipKind.Layer -> {
                editor.addLayer(entry.name, links)
                target = Target.Clip
            }
            else -> editor.addChain(entry.name, links, everywhere = target == Target.All)
        }
        last = links.last().optString("id")
    }

    val backdrop = rememberBackdrop()
    val sounding = clip?.kind == ClipKind.Audio || clip?.kind == ClipKind.Video
    // What was just put on, with its strength under the thumb.
    val index = clip?.videoEffects?.indexOfLast { it.id == last } ?: -1
    val link = clip?.videoEffects?.getOrNull(index)
    val pkg = link?.let { catalogue.find(it.id) }
    val fresh = clip != null && link != null && pkg != null && clip.kind != ClipKind.Transition && (tab != LibraryTab.Layer || query.isNotBlank())
    // The glass at the foot: the pages, and the fresh effect's knob over them.
    val under = foot + Dimens.float + (if (query.isBlank()) PAGES + Dimens.float else 0.dp) + (if (fresh) FRESH + Dimens.float else 0.dp)

    Box(
        modifier.fillMaxWidth()
            .glass(RoundedCornerShape(topStart = Radii.glass, topEnd = Radii.glass), Glasses.thick)
            .clickable(remember { MutableInteractionSource() }, indication = null) {},
    ) {
    Column(Modifier.fillMaxSize().backdropSource(backdrop)) {
        Row(Modifier.fillMaxWidth().padding(start = Dimens.float, end = Dimens.float, top = Dimens.float), verticalAlignment = Alignment.CenterVertically) {
            LibrarySearch(query, { query = it }, Modifier.weight(1f))
            IconAction(
                if (ui.playing) ConcatIcons.Pause else ConcatIcons.Play,
                stringResource(if (ui.playing) R.string.previewPane_pause else R.string.previewPane_play), editor::togglePlay,
            )
            IconAction(ConcatIcons.Undo, stringResource(R.string.studio_undo), editor::undo, enabled = ui.view?.canUndo == true, size = 20.dp)
            DoneButton(onClose)
        }
        if (query.isBlank() && tab == LibraryTab.Layer) {
            LayerStack(clip, catalogue, editor, beats, onReact, library, opened, Modifier.weight(1f), foot = under)
            return@Column
        } else {
            val entries = remember(state.packages, library.own, tab, query, library.hearts, library.recent, category) {
                val packages = state.packages.map { Entry(it.id, it.name, it.category, it.description, it, null) }
                val presets = library.presets.map { Entry(it.card, it.name, it.category, "", null, it) }
                val everything = packages.filter { it.pkg?.kind != "audio" || sounding } + presets
                when {
                    query.isNotBlank() -> {
                        val words = query.trim().lowercase().split(' ').filter { it.isNotEmpty() }
                        everything.filter { entry -> words.all { word -> listOf(entry.name, entry.category, entry.about, entry.card).any { it.contains(word, ignoreCase = true) } } }
                            .sortedBy { !it.name.contains(query.trim(), ignoreCase = true) }
                    }
                    else -> {
                        val page = if (tab == LibraryTab.Presets) presets else packages.filter { it.pkg?.kind == tab.kind }
                        when (category) {
                            null -> page.sortedWith(compareBy({ !it.card.startsWith("overflow.") && !it.card.startsWith("user.") && it.preset == null }, { rank(it.category) }))
                            HEARTS -> page.filter { it.card in library.hearts }
                            RECENT -> library.recent.mapNotNull { id -> page.firstOrNull { it.card == id } }
                            else -> page.filter { it.category == category }
                        }
                    }
                }
            }
            if (query.isBlank()) {
                val page = remember(state.packages, library.own, tab) {
                    if (tab == LibraryTab.Presets) library.presets.map { it.category } else state.packages.filter { it.kind == tab.kind }.map { it.category }
                }
                val counts = page.groupingBy { it }.eachCount()
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = Spacing.md, vertical = Spacing.xs),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    ChoiceChip("${stringResource(R.string.common_all)} ${page.size}", category == null, { category = null })
                    ChoiceChip("$HEARTS ${stringResource(R.string.phoneLibrary_hearts)}", category == HEARTS, { category = HEARTS })
                    ChoiceChip("$RECENT ${stringResource(R.string.phoneLibrary_recent)}", category == RECENT, { category = RECENT })
                    for ((name, count) in counts.entries.sortedBy { rank(it.key) }) {
                        ChoiceChip("${categoryLabel(name)} $count", category == name, { category = name })
                    }
                }
            }
            val transitions = query.isBlank() && tab == LibraryTab.Transitions
            Row(Modifier.fillMaxWidth().padding(horizontal = Spacing.md, vertical = Spacing.xs), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.phoneLibrary_putOn), style = ConcatType.caption, color = ConcatColors.fgDim)
                for (choice in Target.entries) {
                    if (choice == Target.Over && transitions) continue
                    TargetChip(stringResource(if (choice == Target.Clip && transitions) R.string.phoneLibrary_thisCut else choice.label), target == choice) { target = choice }
                }
            }

            val on = clip?.videoEffects?.map { it.id }?.toSet().orEmpty()
            val grid = rememberLazyGridState()
            LaunchedEffect(tab, category, query) { grid.scrollToItem(0) }
            LazyVerticalGrid(
                columns = GridCells.Fixed(if (AppSettings.largeCards) 3 else 4),
                state = grid,
                modifier = Modifier.weight(1f).fillMaxWidth(),
                contentPadding = PaddingValues(start = Spacing.md, end = Spacing.md, top = Spacing.xs, bottom = under),
                horizontalArrangement = Arrangement.spacedBy(Spacing.sm),
                verticalArrangement = Arrangement.spacedBy(Spacing.sm),
            ) {
                if (!state.loaded || entries.isEmpty()) {
                    item(span = { GridItemSpan(maxLineSpan) }) {
                        PanelLabel(
                            when {
                                !state.loaded -> stringResource(R.string.phoneCommon_loading)
                                state.error != null -> state.error ?: ""
                                category == HEARTS -> stringResource(R.string.phoneLibrary_noHearts)
                                else -> stringResource(R.string.phoneCatalogue_nothingMatches)
                            },
                            Modifier.padding(vertical = Spacing.xl),
                        )
                    }
                }
                items(entries, key = { it.card }) { entry ->
                    LibraryTile(
                        entry.card, entry.name,
                        picked = entry.card in on,
                        heart = entry.card in library.hearts,
                        kind = if (query.isBlank()) null else entry.pkg?.kind ?: "preset",
                        onHeart = { library.toggleHeart(entry.card) },
                    ) {
                        if (entry.card in on && target == Target.Clip) {
                            opened = entry.card
                            query = ""
                            tab = LibraryTab.Layer
                        } else {
                            put(entry)
                        }
                    }
                }
            }
        }
    }
    Column(
        Modifier.align(Alignment.BottomCenter).padding(horizontal = Dimens.float).padding(bottom = foot + Dimens.float),
        verticalArrangement = Arrangement.spacedBy(Dimens.float),
    ) {
        if (fresh && clip != null && link != null && pkg != null) {
            Column(
                Modifier.fillMaxWidth().height(FRESH).glass(RoundedCornerShape(Radii.xl), Glasses.thick, backdrop).padding(start = Spacing.lg, end = Spacing.sm),
                verticalArrangement = Arrangement.Center,
            ) {
                val knob = pkg.params.firstOrNull { it.key == pkg.intensity } ?: pkg.params.firstOrNull { it.type == "float" }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(pkg.name, style = ConcatType.heading, color = ConcatColors.fg, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    GhostButton(stringResource(R.string.common_adjust), {
                        opened = link.id
                        query = ""
                        tab = LibraryTab.Layer
                    }, icon = ConcatIcons.Sliders, height = 32.dp)
                    IconAction(ConcatIcons.Trash, stringResource(R.string.common_remove), {
                        editor.removeLink(clip.id, "videoEffects", index)
                        last = null
                    }, size = 18.dp, box = 36.dp)
                }
                if (knob != null) AtPlayhead(editor) { at -> KnobRow(clip, "videoEffects", index, link, knob, editor, at, compact = true, onPulse = null) }
            }
        }
        if (query.isBlank()) {
            val pages = LibraryTab.entries.filter { it != LibraryTab.Sound || sounding }
            val laid = (clip?.videoEffects?.size ?: 0) + (clip?.filters?.size ?: 0)
            Box(Modifier.fillMaxWidth().height(PAGES).glass(CircleShape, over = backdrop), contentAlignment = Alignment.Center) {
                GlassTabs(
                    pages.map { stringResource(it.title) + if (it == LibraryTab.Layer && laid > 0) " $laid" else "" },
                    pages.indexOf(tab).coerceAtLeast(0), { tab = pages[it] },
                    Modifier.fillMaxWidth().padding(horizontal = 6.dp).clip(CircleShape), height = PAGES - 12.dp,
                )
            }
        }
    }
    }
}

/** The pages' names at the foot, and the knob of what was just put on. */
private val PAGES = 54.dp
private val FRESH = 92.dp

@Composable
private fun TargetChip(text: String, on: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.height(28.dp).clip(CircleShape).background(if (on) ConcatColors.accent else ConcatColors.launchField)
            .clickable(onClick = onClick).padding(horizontal = 10.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = ConcatType.caption, color = if (on) ConcatColors.onAccent else ConcatColors.fgMuted, maxLines = 1) }
}

@Composable
private fun LibrarySearch(query: String, onChange: (String) -> Unit, modifier: Modifier) {
    BasicTextField(
        value = query,
        onValueChange = onChange,
        singleLine = true,
        textStyle = ConcatType.body.copy(color = ConcatColors.fg),
        cursorBrush = SolidColor(ConcatColors.accent),
        modifier = modifier,
        decorationBox = { field ->
            Row(
                Modifier.fillMaxWidth().height(42.dp).clip(CircleShape).background(ConcatColors.well)
                    .border(1.dp, ConcatColors.line, CircleShape).padding(horizontal = Spacing.md),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ConcatIcon(ConcatIcons.Search, tint = ConcatColors.fgDim, size = 16.dp)
                Spacer(Modifier.width(Spacing.sm))
                Box(Modifier.weight(1f)) {
                    if (query.isEmpty()) Text(stringResource(R.string.phoneLibrary_search), style = ConcatType.body, color = ConcatColors.fgDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    field()
                }
                if (query.isNotEmpty()) {
                    Box(Modifier.size(24.dp).clip(CircleShape).clickable { onChange("") }, contentAlignment = Alignment.Center) {
                        ConcatIcon(ConcatIcons.Close, tint = ConcatColors.fgMuted, size = 14.dp)
                    }
                }
            }
        },
    )
}

/** A moving picture with a name under it and a heart in its corner. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun LibraryTile(card: String, name: String, picked: Boolean, heart: Boolean, kind: String?, onHeart: () -> Unit, onClick: () -> Unit) {
    val shape = RoundedCornerShape(Radii.lg)
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(1f).clip(shape)
                .border(if (picked) 2.dp else 1.dp, if (picked) ConcatColors.accent else ConcatColors.line, shape)
                .combinedClickable(onClick = onClick, onLongClick = onHeart),
        ) {
            PackagePicture(card, name, Modifier.fillMaxSize())
            if (picked) {
                Box(Modifier.align(Alignment.BottomStart).padding(4.dp).size(18.dp).clip(CircleShape).background(ConcatColors.accent), contentAlignment = Alignment.Center) {
                    ConcatIcon(ConcatIcons.Check, tint = ConcatColors.onAccent, size = 12.dp)
                }
            }
            if (kind != null) {
                Text(
                    stringResource(
                        when (kind) {
                            "transition" -> R.string.clipInspector_transition
                            "filter" -> R.string.phoneLibrary_filter
                            "preset" -> R.string.phoneLibrary_preset
                            "audio" -> R.string.phoneLibrary_sound
                            else -> R.string.phoneLibrary_effect
                        },
                    ),
                    style = ConcatType.badge, color = Color.White, maxLines = 1,
                    modifier = Modifier.align(Alignment.BottomEnd).padding(4.dp).clip(RoundedCornerShape(Radii.xs)).background(Color.Black.copy(alpha = 0.55f)).padding(horizontal = 4.dp, vertical = 1.dp),
                )
            }
            Box(Modifier.align(Alignment.TopEnd).size(30.dp).clickable(remember { MutableInteractionSource() }, indication = null, onClick = onHeart), contentAlignment = Alignment.Center) {
                Text(if (heart) "\u2665" else "\u2661", style = ConcatType.heading, color = if (heart) ConcatColors.danger else Color.White.copy(alpha = 0.75f))
            }
        }
        Spacer(Modifier.height(4.dp))
        Text(name, style = ConcatType.caption, color = if (picked) ConcatColors.accent else ConcatColors.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

private val CATEGORY_ORDER = listOf(
    "Own", "Imported", "Shake", "Glitch", "Impact", "Flash", "Motion", "Light", "Glow", "Particles", "Color", "Colour", "Cutout", "Distort", "Blur", "Stylize", "Style", "Split & Mirror", "Retro", "Film", "Basic",
)

private fun rank(category: String): Int = CATEGORY_ORDER.indexOf(category).let { if (it < 0) 99 else it }

/** A category's name in the app's language, or its own. */
@Composable
fun categoryLabel(name: String): String = when (name) {
    "Own" -> stringResource(R.string.phoneLibrary_own)
    "Imported" -> stringResource(R.string.phoneLibrary_luts)
    "Shake" -> stringResource(R.string.phoneLibrary_shake)
    "Glitch" -> stringResource(R.string.phoneLibrary_glitch)
    "Impact" -> stringResource(R.string.phoneLibrary_impact)
    "Flash" -> stringResource(R.string.phoneLibrary_flash)
    "Motion" -> stringResource(R.string.phoneLibrary_motion)
    "Light", "Glow" -> stringResource(R.string.phoneLibrary_light)
    "Particles" -> stringResource(R.string.phoneLibrary_particles)
    "Color", "Colour" -> stringResource(R.string.phoneLibrary_colour)
    "Cutout" -> stringResource(R.string.phoneLibrary_cutout)
    "Distort" -> stringResource(R.string.phoneLibrary_distort)
    "Blur" -> stringResource(R.string.phoneLibrary_blur)
    "Stylize", "Style", "Stylised" -> stringResource(R.string.phoneLibrary_style)
    "Split & Mirror" -> stringResource(R.string.phoneLibrary_split)
    "Retro" -> stringResource(R.string.phoneLibrary_retro)
    "Film" -> stringResource(R.string.phoneLibrary_film)
    "Basic" -> stringResource(R.string.phoneLibrary_basic)
    else -> name
}

/** The clip a page is about, in a word: used by the pages that need one. */
fun Clip.isPicture(): Boolean = kind == ClipKind.Video || kind == ClipKind.Image
