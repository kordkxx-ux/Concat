// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.engine

import android.content.Context
import app.concat.editor.R
import android.util.Log
import android.view.Surface
import app.concat.editor.BuildConfig
import kotlinx.coroutines.flow.SharedFlow

/**
 * The editor as the app holds it: the API's one JSON call, its events, and
 * a preview per open project. Two implementations: [FakeEngineBridge],
 * in memory, for a build without the engine, and `NativeEngineBridge`
 * (src/native/java) over the UniFFI `EditorApi`.
 *
 * Every method but [events] may block; call them off the main thread,
 * except [PreviewBridge.attachSurface] and [PreviewBridge.detachSurface],
 * which belong to the SurfaceHolder callbacks that must wait for them.
 */
interface EngineBridge {
    /** True for the in-memory stand-in. */
    val isFake: Boolean

    /** Every event the API raises, as its JSON object. */
    val events: SharedFlow<String>

    /** One request, `{"method": ...}`, and its reply: `{"result": ...}` or `{"error": ...}`. */
    fun call(request: String): String

    /** The picture and sound of an open project. */
    fun preview(projectPath: String): PreviewBridge

    /** The light copies of videos kept in a project's folder, in bytes. */
    fun copiesKept(projectPath: String): Long = 0

    /** Deletes a project's light copies and says how many bytes that freed. They are made again when its preview wants them. */
    fun clearCopies(projectPath: String): Long = 0
}

/** What the preview shows of the edit. An export always has all of it. */
enum class Showing(val id: String) { Everything("all"), NoBlur("no-blur"), NoEffects("no-effects") }

/** How far the light copies of an open project's videos are: how many are there, how many are to come, and the share done of the one being made. */
data class CopiesAt(val ready: Int, val waiting: Int, val fraction: Float)

/**
 * What the preview's own thread measured since the surface came: how many
 * frames it showed, how many a second in the last second of playing, how long
 * the usual and the slow ones of that second took, how many came too late to
 * show, and how long a finger waits for its frame. The times are in
 * milliseconds.
 */
data class FrameTimes(
    val shown: Long = 0,
    val perSecond: Double = 0.0,
    val typical: Double = 0.0,
    val slow: Double = 0.0,
    val late: Long = 0,
    val scrub: Double = 0.0,
)

/** One project's picture and sound. */
interface PreviewBridge {
    /** Draws on [surface]; `mode` is "vulkan", "gl" or "cpu". */
    fun attachSurface(surface: Surface, width: Int, height: Int, mode: String)

    /** Returns once nothing draws on the surface any more. */
    fun detachSurface()

    /** Reads the edit again: after every change sent through the API. */
    fun refresh()
    fun play()
    fun pause()
    fun seek(seconds: Double)
    fun position(): Double
    fun duration(): Double
    fun isPlaying(): Boolean

    /** Lets the preview's device and audio stream go. */
    fun release()

    /**
     * Whether the preview moved to a slower way of drawing because the
     * phone's graphics failed under it; the editor says so.
     */
    fun slower(): Boolean = false

    /** Draws at a share of the size each way: 1 full, 2 half, 3 a third, 4 a quarter. Exports are untouched. */
    fun setQuality(share: Int) = Unit

    /** Leaves the blur or all the effects out of the preview, for speed. Exports are untouched. */
    fun setShowing(showing: Showing) = Unit

    /**
     * Until the next [setShowing]: the cutout that starts at [startMs] on
     * lane [track], counted from the bottom, is shown whole, what it keeps
     * tinted, for a brush to go over. The rest is drawn as it is.
     */
    fun showPainting(track: Int, startMs: Long) = Unit

    /** Whether light copies of large videos are made and read while the picture moves. Exports read the videos themselves. */
    fun setCopies(on: Boolean) = Unit
    fun copies(): CopiesAt = CopiesAt(0, 0, 0f)
    fun frameTimes(): FrameTimes = FrameTimes()

    /** The largest sample of each side of the sound since this was last asked, left and right, 1 full scale; empty where nothing measures it. */
    fun levels(): FloatArray = FloatArray(0)
}

/** Why a release build has no engine: it shows this rather than run on the stand-in. */
class EngineUnavailable(message: String, cause: Throwable) : RuntimeException(message, cause)

/**
 * Picks the native bridge when it was compiled in and its library loads.
 * A debug build falls back to the in-memory engine, for working on the
 * screens without the engine. A release build never does: the stand-in keeps
 * nothing, so somebody's edits would vanish. It throws [EngineUnavailable].
 */
object EngineFactory {
    private const val TAG = "concat-engine"

    fun create(context: Context): EngineBridge {
        try {
            val native = Class.forName("app.concat.editor.engine.NativeEngineBridge")
            return native.getConstructor(Context::class.java).newInstance(context) as EngineBridge
        } catch (error: ClassNotFoundException) {
            if (!BuildConfig.DEBUG) throw EngineUnavailable(context.getString(R.string.phoneEngine_noEngine), error)
            Log.i(TAG, "built without the engine's bindings: the in-memory engine stands in")
        } catch (error: Throwable) {
            val cause = (error as? java.lang.reflect.InvocationTargetException)?.targetException ?: error
            if (!BuildConfig.DEBUG) throw EngineUnavailable(context.getString(R.string.phoneEngine_wouldNotStart, cause.message ?: cause.javaClass.simpleName), cause)
            // A library that will not load (wrong ABI, a missing .so) is the
            // fake engine in a debug build, not a dead app.
            Log.e(TAG, "the native engine would not start; the in-memory engine stands in", cause)
        }
        return FakeEngineBridge(context)
    }
}
