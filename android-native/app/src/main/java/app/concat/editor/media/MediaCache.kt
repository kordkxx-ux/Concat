// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.media

import android.graphics.BitmapFactory
import android.os.SystemClock
import android.util.Log
import android.util.LruCache
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import app.concat.editor.api.ConcatApi
import app.concat.editor.api.Peaks
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

/** A strip on hand, and what it shows: the one asked for, or one standing in for it. */
class Strip(val image: ImageBitmap, val of: StripKey)

/**
 * The timeline's pictures and sound outlines (`media.filmstrip`,
 * `media.peaks`), fetched once and kept in memory, least recently used
 * first out. Reads come from drawing code on the main thread and never
 * block: a miss starts the request and returns what it has, and
 * [version] changes when something lands so whatever drew it draws again.
 */
class MediaCache(private val api: ConcatApi, private val scope: CoroutineScope) {
    /** Read by whatever draws from the cache, so a load redraws it. */
    var version by mutableIntStateOf(0)
        private set

    private val strips = object : LruCache<StripKey, ImageBitmap>(STRIP_BYTES) {
        override fun sizeOf(key: StripKey, value: ImageBitmap) = value.width * value.height * 4

        override fun entryRemoved(evicted: Boolean, key: StripKey, old: ImageBitmap, new: ImageBitmap?) {
            if (new == null) held[key.file]?.remove(key)
        }
    }
    /** The strips in [strips], by file. */
    private val held = HashMap<String, MutableSet<StripKey>>()
    private val peaks = LruCache<String, Peaks>(48)
    private val pending = HashSet<Any>()
    private val refused = Refusals(SystemClock::uptimeMillis)
    private val waiting = Newest<StripKey>(WAITING)
    private var reading = 0
    private val gate = Semaphore(READERS)

    /** The strip for [key], or while it loads the one held that shows the most of the same stretch. */
    fun strip(key: StripKey): Strip? {
        strips.get(key)?.let { return Strip(it, key) }
        if (key !in pending && !refused.holds(key)) {
            waiting.ask(key)
            read()
        }
        val other = standIn(key, held[key.file].orEmpty()) ?: return null
        return strips.get(other)?.let { Strip(it, other) }
    }

    /** Starts on what waits, as far as there are hands for it. */
    private fun read() {
        while (reading < READERS) {
            val key = waiting.next() ?: return
            reading++
            pending += key
            scope.launch(Dispatchers.Main) {
                try {
                    val image = gate.withPermit {
                        val bytes = api.mediaFilmstrip(key.file, key.from, key.to, key.count, key.height)
                        withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap() }
                    }
                    if (image != null) {
                        refused.forget(key)
                        held.getOrPut(key.file) { LinkedHashSet() } += key
                        strips.put(key, image)
                        version++
                    } else {
                        refused.add(key)
                    }
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Exception) {
                    // An engine without the method, a file that will not decode:
                    // the clip keeps its plain colour.
                    Log.w(TAG, "no filmstrip for ${key.file}: ${error.message}")
                    refused.add(key)
                } finally {
                    pending -= key
                    reading--
                    read()
                }
            }
        }
    }

    /** [file]'s sound outline, or null while it loads. */
    fun peaks(projectPath: String?, file: String): Peaks? {
        peaks.get(file)?.let { return it }
        val key = "peaks:$file"
        if (key !in pending && !refused.holds(key)) {
            pending += key
            scope.launch(Dispatchers.Main) {
                try {
                    val outline = gate.withPermit { api.mediaPeaks(projectPath, file, PER_SECOND) }
                    refused.forget(key)
                    peaks.put(file, outline)
                    version++
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Exception) {
                    Log.w(TAG, "no peaks for $file: ${error.message}")
                    refused.add(key)
                } finally {
                    pending -= key
                }
            }
        }
        return null
    }

    companion object {
        private const val TAG = "concat-media"
        private const val STRIP_BYTES = 30 * 1024 * 1024
        /** Files read at once. */
        private const val READERS = 2
        /** Strips that wait at most: more than a screen shows. */
        private const val WAITING = 64
        const val PER_SECOND = 20

        /** The strip counts asked for: a few sizes, so zooming reuses strips rather than asking anew at every step. */
        private val COUNTS = intArrayOf(1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 60)

        fun bucket(wanted: Int): Int = COUNTS.firstOrNull { it >= wanted } ?: COUNTS.last()
    }
}
