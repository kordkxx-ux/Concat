// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Application
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.concat.editor.R
import app.concat.editor.api.Caption
import app.concat.editor.api.CaptionEdits
import app.concat.editor.api.CaptionWord
import app.concat.editor.api.captions
import app.concat.editor.api.captionsEdit
import app.concat.editor.concat
import app.concat.editor.ui.components.AccentButton
import app.concat.editor.ui.components.ChoiceChip
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.components.PanelLabel
import app.concat.editor.ui.components.ToolPanel
import app.concat.editor.ui.glass.OutlinedTextField
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.shortTimecode
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The colours offered for keywords, the first being what a word is marked in where none was chosen. */
val KEYWORD_COLOURS = listOf("#ffe14d", "#7cf55c", "#4dd8ff", "#ff5cc8", "#ff8a3d", "#ff4d4d", "#b49bff")

/** What is looked for in every caption, and what goes in its place. */
data class CaptionSearch(val find: String = "", val with: String = "", val matchCase: Boolean = false, val wholeWord: Boolean = false, val replaced: Int? = null)

data class CaptionListUi(
    /** None until they are read. */
    val captions: List<Caption>? = null,
    /** The caption being corrected, its words as typed so far (none while untouched), and the word picked in it. */
    val open: String? = null,
    val draft: String? = null,
    val word: Int? = null,
    val search: CaptionSearch? = null,
    val error: String? = null,
)

/** The captions already on the timeline, corrected in place: every change goes through the editor as one undo step. */
class CaptionListViewModel(application: Application, private val path: String) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(CaptionListUi())
    val ui: StateFlow<CaptionListUi> = _ui
    private var reading: Job? = null

    private fun t(@StringRes id: Int): String = getApplication<Application>().getString(id)

    fun read() {
        reading?.cancel()
        reading = viewModelScope.launch {
            try {
                val captions = api.captions(path)
                _ui.update { now ->
                    val open = captions.firstOrNull { it.id == now.open }
                    now.copy(
                        captions = captions, open = open?.id, draft = now.draft.takeIf { open != null },
                        word = now.word?.takeIf { open != null && it in open.words.indices },
                    )
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(error = error.message ?: t(R.string.phoneJobs_didNotWork)) }
            }
        }
    }

    /** What was typed into the open caption and not sent yet, as an edit; shown as done at once. */
    private fun typed(): List<JSONObject> {
        val now = _ui.value
        val id = now.open ?: return emptyList()
        val text = now.draft?.trim() ?: return emptyList()
        val held = now.captions?.firstOrNull { it.id == id }
        _ui.update { ui ->
            ui.copy(
                draft = null,
                captions = if (text.isEmpty()) ui.captions else ui.captions?.map { if (it.id == id) it.typed(text) else it },
            )
        }
        // An empty caption is not a caption: the words it had come back.
        return if (text.isEmpty() || text == held?.text) emptyList() else listOf(CaptionEdits.setText(id, text))
    }

    private fun send(editor: EditorViewModel, edits: List<JSONObject>, then: (Int) -> Unit = {}) {
        if (edits.isEmpty()) return
        editor.edit(t(R.string.captions_captions)) {
            try {
                val (view, replaced) = api.captionsEdit(path, edits)
                _ui.update { it.copy(error = null) }
                then(replaced)
                view
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(error = error.message) }
                read()
                null
            }
        }
    }

    /** Opens a caption, or closes it when it is open; what was typed in the one before is kept. */
    fun open(editor: EditorViewModel, id: String?) {
        send(editor, typed())
        _ui.update { now -> now.copy(open = id.takeIf { it != now.open }, word = null) }
    }

    fun type(text: String) = _ui.update { it.copy(draft = text, word = null) }

    fun save(editor: EditorViewModel) = send(editor, typed())

    fun word(index: Int) = _ui.update { now -> now.copy(word = index.takeIf { it != now.word }) }

    /** [edits] to the captions, after what was typed: one undo step together. */
    fun change(editor: EditorViewModel, edits: List<JSONObject>) = send(editor, typed() + edits)

    fun split(editor: EditorViewModel, id: String, word: Int) {
        change(editor, listOf(CaptionEdits.split(id, word)))
        _ui.update { it.copy(word = null) }
    }

    fun search(search: CaptionSearch?) = _ui.update { it.copy(search = search) }

    fun replaceAll(editor: EditorViewModel) {
        val search = _ui.value.search?.takeIf { it.find.isNotEmpty() } ?: return
        send(editor, typed() + CaptionEdits.replace(search.find, search.with, search.matchCase, search.wholeWord)) { replaced ->
            _ui.update { it.copy(search = it.search?.copy(replaced = replaced)) }
        }
    }

    private fun Caption.typed(text: String) = copy(
        text = text,
        words = text.split(Regex("\\s+")).filter { it.isNotEmpty() }.mapIndexed { index, word -> CaptionWord(word, words.getOrNull(index)?.keyword == true) },
    )
}

@Composable
fun CaptionListPanel(list: CaptionListViewModel, editor: EditorViewModel, position: () -> Double, onHear: () -> Unit, onClose: () -> Unit) {
    val ui by list.ui.collectAsStateWithLifecycle()
    val editorUi by editor.ui.collectAsStateWithLifecycle()
    LaunchedEffect(editorUi.view) { if (editorUi.view != null) list.read() }
    // Put away with words typed and not sent, the panel sends them.
    DisposableEffect(list) { onDispose { list.save(editor) } }
    CaptionListBody(
        ui, position,
        remember(list, editor) {
            CaptionActions(
                open = { caption ->
                    if (list.ui.value.open != caption.id) editor.scrubTo(caption.start + 0.02)
                    list.open(editor, caption.id)
                },
                type = list::type, save = { list.save(editor) }, word = list::word, split = { id, word -> list.split(editor, id, word) },
                change = { list.change(editor, it) }, search = list::search, replaceAll = { list.replaceAll(editor) },
            )
        },
        onHear, onClose,
    )
}

/** What the list can ask for. */
class CaptionActions(
    val open: (Caption) -> Unit,
    val type: (String) -> Unit,
    val save: () -> Unit,
    val word: (Int) -> Unit,
    val split: (String, Int) -> Unit,
    val change: (List<JSONObject>) -> Unit,
    val search: (CaptionSearch?) -> Unit,
    val replaceAll: () -> Unit,
)

@Composable
fun CaptionListBody(ui: CaptionListUi, position: () -> Double, actions: CaptionActions, onHear: () -> Unit, onClose: () -> Unit) {
    val captions = ui.captions
    ToolPanel(
        stringResource(R.string.captions_captionList),
        onClose = onClose,
        scroll = false,
        actions = {
            if (!captions.isNullOrEmpty()) {
                IconAction(
                    ConcatIcons.Search, stringResource(R.string.captions_find), { actions.search(if (ui.search == null) CaptionSearch() else null) },
                    tint = if (ui.search != null) ConcatColors.accent else ConcatColors.fg, size = 20.dp,
                )
            }
        },
    ) {
        ui.error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
        if (captions == null) return@ToolPanel
        if (captions.isEmpty()) {
            PanelLabel(stringResource(R.string.captions_listEmptyTitle))
            AccentButton(stringResource(R.string.mediaPane_autoCaptions), onHear, Modifier.fillMaxWidth())
            return@ToolPanel
        }
        ui.search?.let { SearchRow(it, captions, actions) }
        val now by rememberUpdatedState(position)
        val said by remember(captions) { derivedStateOf { captions.lastOrNull { now() >= it.start && now() < it.end }?.id } }
        val rows = rememberLazyListState()
        // The one opened comes up to the top, where all that can be done with it has room.
        LaunchedEffect(ui.open) {
            val at = captions.indexOfFirst { it.id == ui.open }
            if (at >= 0) rows.animateScrollToItem(at)
        }
        LazyColumn(Modifier.fillMaxWidth().weight(1f, fill = false), rows, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            itemsIndexed(captions, key = { _, caption -> caption.id }) { index, caption ->
                val next = captions.drop(index + 1).any { it.laneId == caption.laneId }
                CaptionRow(caption, ui.takeIf { it.open == caption.id }, caption.id == said, next, actions)
            }
        }
    }
}

@Composable
private fun SearchRow(search: CaptionSearch, captions: List<Caption>, actions: CaptionActions) {
    Row(horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
        OutlinedTextField(search.find, { actions.search(search.copy(find = it, replaced = null)) }, Modifier.weight(1f), placeholder = { Text(stringResource(R.string.captions_find)) }, singleLine = true)
        OutlinedTextField(search.with, { actions.search(search.copy(with = it, replaced = null)) }, Modifier.weight(1f), placeholder = { Text(stringResource(R.string.captions_replaceWith)) }, singleLine = true)
    }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm), verticalAlignment = Alignment.CenterVertically) {
        val found = search.find.isNotEmpty() && captions.any { it.text.contains(search.find, ignoreCase = !search.matchCase) }
        AccentButton(stringResource(R.string.captions_replaceAll), actions.replaceAll, enabled = found, height = 34.dp)
        ChoiceChip(stringResource(R.string.captions_matchCase), search.matchCase, { actions.search(search.copy(matchCase = !search.matchCase, replaced = null)) })
        ChoiceChip(stringResource(R.string.captions_wholeWord), search.wholeWord, { actions.search(search.copy(wholeWord = !search.wholeWord, replaced = null)) })
    }
    search.replaced?.let { PanelLabel(if (it == 0) stringResource(R.string.captions_nothingMatched) else stringResource(R.string.captions_replacedCount, it)) }
}

@Composable
private fun CaptionRow(caption: Caption, open: CaptionListUi?, said: Boolean, next: Boolean, actions: CaptionActions) {
    val shape = RoundedCornerShape(Radii.md)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(if (open != null) ConcatColors.raised else ConcatColors.launchField)
            .border(1.dp, if (said) ConcatColors.accent.copy(alpha = 0.7f) else Color.Transparent, shape),
    ) {
        if (open == null) {
            Row(Modifier.fillMaxWidth().clickable { actions.open(caption) }.padding(horizontal = Spacing.md, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Moment(caption)
                Text(worded(caption), style = ConcatType.body, color = ConcatColors.fg, modifier = Modifier.weight(1f).padding(start = Spacing.md))
            }
        } else {
            Corrected(caption, open, next, actions)
        }
    }
}

@Composable
private fun Moment(caption: Caption) = Text(shortTimecode(caption.start), style = ConcatType.timecode.copy(fontSize = 11.sp), color = ConcatColors.fgDim)

/** The caption with its keywords in their colour. */
private fun worded(caption: Caption) = buildAnnotatedString {
    val colour = caption.keywordColor?.let { colourOf(it.take(7)) } ?: ConcatColors.fg
    caption.words.forEachIndexed { index, word ->
        if (index > 0) append(' ')
        if (word.keyword) withStyle(SpanStyle(color = colour, fontWeight = FontWeight.SemiBold)) { append(word.text) } else append(word.text)
    }
}

/** The open caption: its words to type over, then each to pick, and what can be done with it. */
@Composable
private fun Corrected(caption: Caption, ui: CaptionListUi, next: Boolean, actions: CaptionActions) {
    Row(Modifier.fillMaxWidth().clickable { actions.open(caption) }.padding(start = Spacing.md, end = Spacing.xs), verticalAlignment = Alignment.CenterVertically) {
        Moment(caption)
        IconAction(ConcatIcons.StepBack, stringResource(R.string.captions_earlier), { actions.change(listOf(CaptionEdits.shift(caption.id, -0.1))) }, Modifier.padding(start = Spacing.sm), size = 16.dp)
        IconAction(ConcatIcons.StepForward, stringResource(R.string.captions_later), { actions.change(listOf(CaptionEdits.shift(caption.id, 0.1))) }, size = 16.dp)
        Spacer(Modifier.weight(1f))
        IconAction(ConcatIcons.Trash, stringResource(R.string.common_delete), { actions.change(listOf(CaptionEdits.delete(caption.id))) }, size = 18.dp, tint = ConcatColors.danger)
        IconAction(ConcatIcons.ChevronUp, stringResource(R.string.voiceover_close), { actions.open(caption) }, size = 18.dp)
    }
    Column(Modifier.padding(start = Spacing.md, end = Spacing.md, bottom = Spacing.md), verticalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                ui.draft ?: caption.text, actions.type, Modifier.weight(1f),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences), maxLines = 3,
            )
            if (ui.draft != null) IconAction(ConcatIcons.Check, stringResource(R.string.phoneCommon_done), actions.save, tint = ConcatColors.accent)
        }
        // The words are counted as the engine has them, so they wait until the typed ones are sent.
        if (ui.draft == null) {
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                caption.words.forEachIndexed { index, word -> ChoiceChip(word.text, index == ui.word, { actions.word(index) }) }
            }
            val picked = ui.word?.let { caption.words.getOrNull(it) }
            if (picked == null) PanelLabel(stringResource(R.string.phoneScript_tapWord)) else Picked(caption, ui.word, picked, actions)
        }
        if (next) GhostButton(stringResource(R.string.captions_mergeWithNext), { actions.change(listOf(CaptionEdits.merge(caption.id))) }, Modifier.fillMaxWidth(), height = 36.dp, icon = ConcatIcons.Merge)
    }
}

/** The picked word: a keyword or not, the colour its lane's keywords wear, and the caption parted before it. */
@Composable
private fun Picked(caption: Caption, at: Int, word: CaptionWord, actions: CaptionActions) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        ChoiceChip(stringResource(R.string.captions_keyword), word.keyword, { actions.change(CaptionEdits.mark(caption, at, !word.keyword, KEYWORD_COLOURS.first())) })
        if (at > 0) ChoiceChip(stringResource(R.string.phoneScript_splitBefore), false, { actions.split(caption.id, at) })
    }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        for (colour in KEYWORD_COLOURS) {
            val chosen = word.keyword && caption.keywordColor?.take(7).equals(colour, ignoreCase = true)
            Box(
                Modifier.size(34.dp).clip(CircleShape).background(colourOf(colour))
                    .border(if (chosen) 3.dp else 1.dp, if (chosen) ConcatColors.fgHot else ConcatColors.lineStrong, CircleShape)
                    .clickable(role = Role.RadioButton, onClickLabel = stringResource(R.string.captions_keyword)) {
                        actions.change(listOf(CaptionEdits.setKeyword(caption.id, at, true), CaptionEdits.setKeywordColor(caption.laneId, colour)))
                    }
                    .semantics { selected = chosen },
            )
        }
    }
}
