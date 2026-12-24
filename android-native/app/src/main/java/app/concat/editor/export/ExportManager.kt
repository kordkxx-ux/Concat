// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.export

import android.content.ContentValues
import app.concat.editor.R
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import app.concat.editor.api.ApiEvent
import app.concat.editor.api.ConcatApi
import app.concat.editor.api.ExportPlan
import app.concat.editor.api.PhoneCodecs
import app.concat.editor.api.exportCodecs
import app.concat.editor.api.exportPlan
import app.concat.editor.api.exportRun
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The exports in one word, for whoever does not need each: the notification, the storage page, the smoke run. */
sealed interface ExportState {
    data object Idle : ExportState
    data class Running(val job: String, val title: String, val stage: String, val fraction: Float) : ExportState
    data class Done(val title: String, val file: File, val bytes: Long, val published: Uri?, val note: String?) : ExportState
    data class Failed(val title: String, val message: String, val cancelled: Boolean) : ExportState
}

/**
 * The exports of a process, one rendering and the rest waiting for it, as
 * the sheet and the foreground service both see them: `export.run`, then the
 * job's events, then the file published to the gallery. Lives in the
 * application, so it outlives the editor screen and the activity.
 */
class ExportManager(private val context: Context, private val api: ConcatApi, private val scope: CoroutineScope) {
    private val _items = MutableStateFlow<List<ExportItem>>(emptyList())
    /** Oldest first; ended ones stay until [dismiss]. */
    val items: StateFlow<List<ExportItem>> = _items

    private val _state = MutableStateFlow<ExportState>(ExportState.Idle)
    val state: StateFlow<ExportState> = _state

    /** Events for a job whose `export.run` reply has not come back yet. */
    private val early = HashMap<String, ApiEvent>()

    init {
        scope.launch { api.events.collect { handle(it) } }
    }

    private fun change(with: (List<ExportItem>) -> List<ExportItem>) = synchronized(this) {
        val next = with(_items.value)
        // The word first: whoever is woken by the items finds it said.
        _state.value = next.state()
        _items.value = next
    }

    private fun handle(event: ApiEvent) = synchronized(this) {
        val before = _items.value.firstOrNull { it.job == event.job }
        if (before == null) {
            // An engine may report before the reply naming the job lands;
            // the last word on each job is kept for that moment.
            if (early.size > 8) early.clear()
            early[event.job] = event
            return@synchronized
        }
        val after = before.heard(event)
        if (after == before) return@synchronized
        change { items -> items.map { if (it.job == after.job) after else it } }
        when (after.phase) {
            ExportPhase.Saving -> finish(after)
            // What was written of it is no video.
            is ExportPhase.Failed -> after.file.delete()
            else -> Unit
        }
    }

    /** The sheet's last choice, kept between exports and launches. */
    var lastChoice: ExportChoice
        get() = ExportChoice.kept(context.getSharedPreferences(PREFS, Context.MODE_PRIVATE))
        set(choice) = choice.keep(context.getSharedPreferences(PREFS, Context.MODE_PRIVATE))

    /** What [choice] comes to on the timeline of [path], or the engine's refusal thrown. */
    suspend fun plan(path: String, width: Int, height: Int, choice: ExportChoice, span: ClosedFloatingPointRange<Double>?, at: Double): ExportPlan =
        api.exportPlan(path, choice.spec("", width, height, span, at))

    /** What this phone writes at a size; see [PhoneCodecs.ready]. */
    suspend fun codecs(width: Int, height: Int, fps: Int): PhoneCodecs = api.exportCodecs(width, height, fps)

    /**
     * Starts rendering [path] as [choice] says, or puts it behind the ones
     * before it. The edit is the one there is now: what is changed while it
     * waits is not in it.
     */
    suspend fun start(
        path: String,
        title: String,
        width: Int,
        height: Int,
        choice: ExportChoice,
        span: ClosedFloatingPointRange<Double>? = null,
        at: Double = 0.0,
    ): Result<Unit> {
        lastChoice = choice
        val dir = folder.apply { mkdirs() }
        val safe = title.replace(Regex("[^A-Za-z0-9 _-]"), "_").ifBlank { "OverFlow" }
        val output = File(dir, "$safe-${System.currentTimeMillis()}.${choice.kind.extension}")
        return try {
            val job = api.exportRun(path, choice.spec(output.absolutePath, width, height, span, at))
            synchronized(this) {
                change { it + ExportItem(job, title, choice.kind, choice.codec.takeIf { choice.kind == ExportKind.Video }, output) }
                early.remove(job)?.let(::handle)
            }
            ContextCompat.startForegroundService(context, Intent(context, ExportService::class.java))
            Result.success(Unit)
        } catch (error: Exception) {
            Result.failure(error)
        }
    }

    /** Stops the one that renders, or [job]. */
    fun cancel(job: String? = null) {
        val named = job ?: _items.value.current()?.job ?: return
        scope.launch {
            try {
                api.exportCancel(named)
            } catch (error: Exception) {
                Log.w(TAG, "cancel refused", error)
            }
        }
    }

    /** Puts away what has ended, once the sheet has shown how. */
    fun dismiss() = change { items -> items.filterNot { it.phase.ended } }

    private fun finish(item: ExportItem) {
        scope.launch {
            val bytes = item.file.length()
            val (uri, note) = withContext(Dispatchers.IO) {
                try {
                    // The gallery has it whole: the app's own copy would only take the room twice.
                    publish(item.file, item.title, item.kind).also { item.file.delete() } to null
                } catch (error: Exception) {
                    Log.w(TAG, "could not publish ${item.file.name}", error)
                    null to context.getString(R.string.phoneExport_savedInAppOnly, error.message)
                }
            }
            change { items -> items.map { if (it.job == item.job) it.copy(phase = ExportPhase.Done(bytes, uri, note)) else it } }
        }
    }

    /** Copies the file into Movies/OverFlow, or a picture into Pictures/OverFlow, where the gallery finds it. */
    private fun publish(file: File, title: String, kind: ExportKind): Uri {
        val video = kind == ExportKind.Video
        val home = if (video) Environment.DIRECTORY_MOVIES else Environment.DIRECTORY_PICTURES
        val resolver = context.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
            put(MediaStore.MediaColumns.TITLE, title)
            put(MediaStore.MediaColumns.MIME_TYPE, kind.mime)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.MediaColumns.RELATIVE_PATH, "$home/OverFlow")
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            } else {
                // Before scoped storage the row names its file, which needs
                // WRITE_EXTERNAL_STORAGE (declared up to API 28).
                @Suppress("DEPRECATION")
                val into = File(Environment.getExternalStoragePublicDirectory(home), "OverFlow").apply { mkdirs() }
                @Suppress("DEPRECATION")
                put(MediaStore.MediaColumns.DATA, File(into, file.name).absolutePath)
            }
        }
        val collection = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            if (video) MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) else MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        } else {
            if (video) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI
        }
        val uri = resolver.insert(collection, values) ?: error("the media store made no entry")
        try {
            val copied = resolver.openOutputStream(uri)?.use { out -> file.inputStream().use { it.copyTo(out, 1 shl 20) } }
                ?: error("the media store would not open the entry")
            check(copied > 0 && copied == file.length()) { "only $copied of ${file.length()} bytes were copied" }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
            }
        } catch (error: Exception) {
            resolver.delete(uri, null, null)
            throw error
        }
        return uri
    }

    private val folder get() = File(context.cacheDir, "exports")

    /**
     * Finished videos still in the app: the ones that would not go to the
     * gallery, and the copies builds before this one left behind.
     */
    fun kept(): List<File> = if (_state.value is ExportState.Running) emptyList() else folder.listFiles().orEmpty().filter { it.isFile }

    /** Deletes those of [files] that are [kept], but not one the export sheet is still showing. */
    fun forget(files: Collection<File>) = synchronized(this) {
        val shown = _items.value.filter { (it.phase as? ExportPhase.Done)?.published == null }.map { it.file }
        kept().filter { it in files && it !in shown }.forEach { it.delete() }
    }

    /** The share sheet for a finished export: its gallery entry, or the app's own copy. */
    fun shareIntent(item: ExportItem): Intent {
        val uri = (item.phase as? ExportPhase.Done)?.published
            ?: FileProvider.getUriForFile(context, "${context.packageName}.files", item.file)
        val send = Intent(Intent.ACTION_SEND).apply {
            type = item.kind.mime
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        return Intent.createChooser(send, context.getString(R.string.phoneSheets_share))
    }

    companion object {
        private const val TAG = "concat-export"
        private const val PREFS = "app.concat.editor.export"
    }
}
