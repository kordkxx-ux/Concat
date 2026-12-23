// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.storage

import android.net.Uri
import android.os.Environment
import android.provider.OpenableColumns
import app.concat.editor.ConcatApplication
import app.concat.editor.R
import app.concat.editor.api.ApiException
import app.concat.editor.export.ExportState
import java.io.File
import java.io.IOException
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withContext

/** Picked files being copied in: which of how many, and the bytes of all of them, [total] 0 while a provider will not say. */
data class Copying(val number: Int, val count: Int, val done: Long, val total: Long) {
    val fraction: Float? get() = if (total > 0) (done.toDouble() / total).toFloat().coerceIn(0f, 1f) else null
}

/** The phone's side of [Storage]: where the folders are, and picked files copied in. */
class PhoneStorage(private val app: ConcatApplication) {
    val files = Storage(exporting = { app.exports.state.value is ExportState.Running })

    private val _copying = MutableStateFlow<Copying?>(null)
    val copying: StateFlow<Copying?> = _copying
    @Volatile private var stopped = false
    private val last = AtomicLong(System.currentTimeMillis())

    /**
     * Every folder a project may be in. Thrown, not guessed, when one cannot
     * be seen: with the shared storage away, or on the stand-in engine, which
     * writes no documents, every video would look like one nobody needs.
     */
    private suspend fun places(): Places {
        val shared = app.getExternalFilesDir(null)
        if (app.api.engine.isFake || shared == null || Environment.getExternalStorageState() != Environment.MEDIA_MOUNTED) {
            throw IOException(app.getString(R.string.phoneStorage_notReady))
        }
        return Places(
            media = app.mediaDir,
            projects = listOf(File(shared, "Concat"), File(app.filesDir, "Concat")),
            others = app.api.listProjects().map { File(it.path) },
            home = File(app.filesDir, "app.concat.editor"),
            roots = listOf(app.filesDir, shared),
        )
    }

    suspend fun survey(): Survey = places().let { withContext(Dispatchers.IO) { Survey.of(it) } }

    suspend fun clean(chosen: Collection<File>): Freed = places().let { withContext(Dispatchers.IO) { files.clean(it, chosen) } }

    /** Deletes a project closed before. Where nothing can be looked through, its folder stays too: a copy may need it. */
    suspend fun deleteProject(path: String): Freed = places().let { withContext(Dispatchers.IO) { files.deleteProject(it, File(path)) } }

    /**
     * The files behind [uris] copied into the app's storage, since the engine
     * reads paths, and handed to [use]. All or none: when one will not copy,
     * or the person stops it, those before it go too. They are safe from
     * cleaning until [use] is done with them.
     */
    suspend fun <T> bring(uris: List<Uri>, use: suspend (List<File>) -> T): T {
        val made = ArrayList<File>()
        try {
            try {
                withContext(Dispatchers.IO) { copy(uris, made) }
            } catch (error: Throwable) {
                made.forEach { it.delete() }
                throw error
            } finally {
                _copying.value = null
            }
            return use(made)
        } finally {
            files.release(made)
        }
    }

    /** Stops the copying: what waits for it ends as if it was never asked for. */
    fun stopCopying() {
        stopped = true
    }

    private suspend fun copy(uris: List<Uri>, made: MutableList<File>) {
        val resolver = app.contentResolver
        stopped = false
        val about = uris.map { uri ->
            var name: String? = null
            var size = 0L
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use {
                if (it.moveToFirst()) {
                    val names = it.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    val sizes = it.getColumnIndex(OpenableColumns.SIZE)
                    if (names >= 0) name = it.getString(names)
                    if (sizes >= 0 && !it.isNull(sizes)) size = it.getLong(sizes)
                }
            }
            (name ?: "picked") to size
        }
        val total = if (about.all { it.second > 0 }) about.sumOf { it.second } else 0L
        if (about.sumOf { it.second } + SPARE_ROOM > app.mediaDir.usableSpace) throw noRoom()
        var done = 0L
        var shown = 0L
        val buffer = ByteArray(1 shl 20)
        for ((i, uri) in uris.withIndex()) {
            _copying.value = Copying(i + 1, uris.size, done, total)
            // Each pick its own file: two picks of one name are two files.
            val target = File(app.mediaDir, "${stamp()}-${about[i].first.replace('/', '_').takeLast(80)}")
            files.hold(target)
            made += target
            try {
                val input = resolver.openInputStream(uri) ?: throw IOException("The provider would not open $uri")
                input.use { from ->
                    target.outputStream().use { to ->
                        while (true) {
                            currentCoroutineContext().ensureActive()
                            if (stopped) throw CancellationException("copying stopped")
                            val count = from.read(buffer)
                            if (count < 0) break
                            to.write(buffer, 0, count)
                            done += count
                            val now = System.currentTimeMillis()
                            if (now - shown > 100) {
                                shown = now
                                _copying.value = Copying(i + 1, uris.size, done, total)
                            }
                        }
                    }
                }
            } catch (error: IOException) {
                throw if (app.mediaDir.usableSpace < SPARE_ROOM / 4) noRoom() else error
            }
        }
    }

    /** The time in milliseconds, never the same twice: what [Mentions] knows a file by. */
    private fun stamp(): Long = last.updateAndGet { maxOf(it + 1, System.currentTimeMillis()) }

    private fun noRoom() = ApiException("noRoom", app.getString(R.string.phoneStorage_noRoom))

    private companion object {
        /** Left free on the phone, so a project can still be saved. */
        const val SPARE_ROOM = 100L * 1024 * 1024
    }
}
