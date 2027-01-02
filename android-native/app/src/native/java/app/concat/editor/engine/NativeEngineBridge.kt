// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.engine

import android.content.Context
import android.util.Log
import android.view.Surface
import app.concat.editor.ConcatNative
import java.io.File
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import uniffi.concat_mobile.ApiEvents
import uniffi.concat_mobile.EditorApi
import uniffi.concat_mobile.KeepAwake
import uniffi.concat_mobile.Preview
import uniffi.concat_mobile.setKeepAwake

/**
 * The engine itself, through the UniFFI bindings build-rust.sh generates.
 * Compiled only when they exist (app/build.gradle.kts); [EngineFactory]
 * finds it by name, so nothing in src/main names it.
 */
@Suppress("unused") // Made by reflection in EngineFactory.
class NativeEngineBridge(context: Context) : EngineBridge {
    override val isFake = false

    private val _events = MutableSharedFlow<String>(
        extraBufferCapacity = 256,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )
    override val events: SharedFlow<String> = _events

    private val api: EditorApi

    /** Held for the process: the phone's text-to-speech stays bound while it lives. */
    private val phoneVoice: AndroidPhoneVoice

    init {
        // Loads the library, and hands it the JavaVM and Context first.
        ConcatNative.init(context.applicationContext, context.filesDir.absolutePath)
        // Settings, recents, templates and models in one folder, the one the
        // Slint app used (its XDG bases were the files folder, under the
        // host's identifier), so an update over it keeps every project in
        // recents, the downloaded models and the settings.
        val home = File(context.filesDir, "app.concat.editor").apply { mkdirs() }
        api = EditorApi(
            home.absolutePath,
            home.absolutePath,
            object : ApiEvents {
                // On whichever engine thread raised it; the flow takes it from any.
                override fun event(json: String) {
                    _events.tryEmit(json)
                }
            },
        )
        // Starts the phone's text-to-speech, which offers itself to read
        // aloud once it is up.
        phoneVoice = AndroidPhoneVoice(context)
        setKeepAwake(object : KeepAwake {
            override fun stayAwake(on: Boolean) {
                Wakefulness.held.value = on
            }
        })
    }

    override fun call(request: String): String = api.call(request)

    override fun preview(projectPath: String): PreviewBridge = NativePreview(api.preview(projectPath))

    override fun copiesKept(projectPath: String): Long = uniffi.concat_mobile.copiesKept(projectPath).bytes.toLong()

    override fun clearCopies(projectPath: String): Long = uniffi.concat_mobile.clearCopies(projectPath).toLong()
}

/**
 * The engine's preview. Loops that follow the playhead, and a seek on its
 * way, may still hold it when the editor has closed and [release]d it; the
 * bindings answer a call on an object let go by throwing, which took the app
 * down. Here such a call does nothing and says it stands still.
 */
private class NativePreview(private val preview: Preview) : PreviewBridge {
    private inline fun <T> held(gone: T, ask: () -> T): T = try {
        ask()
    } catch (error: IllegalStateException) {
        Log.i("concat-preview", "asked after it was let go: ${error.message}")
        gone
    }

    override fun attachSurface(surface: Surface, width: Int, height: Int, mode: String) = held(Unit) {
        val window = ConcatNative.windowFromSurface(surface)
        if (window != 0L) preview.attachSurface(window.toULong(), width.toUInt(), height.toUInt(), mode)
    }

    override fun detachSurface() = held(Unit) {
        val times = frameTimes()
        // What a phone in somebody's hand can say of its own speed.
        if (times.shown > 0) Log.i("concat-preview", "detached: $times, ${copies()}")
        preview.detachSurface()
    }

    override fun refresh() {
        try {
            preview.refresh()
        } catch (error: Exception) {
            Log.e("concat-preview", "refresh failed", error)
        }
    }

    override fun play() = held(Unit) { preview.play() }
    override fun pause() = held(Unit) { preview.pause() }
    override fun seek(seconds: Double) = held(Unit) { preview.seek(seconds) }
    override fun position(): Double = held(0.0) { preview.position() }
    override fun duration(): Double = held(0.0) { preview.duration() }
    override fun isPlaying(): Boolean = held(false) { preview.isPlaying() }
    override fun setQuality(share: Int) = held(Unit) { preview.setQuality(share.toUInt()) }
    override fun setShowing(showing: Showing) = held(Unit) { preview.setShowing(showing.id) }
    override fun showPainting(track: Int, startMs: Long) = held(Unit) { preview.setShowing("painting:$track:$startMs") }
    override fun setCopies(on: Boolean) = held(Unit) { preview.setCopies(on) }
    override fun copies(): CopiesAt = held(CopiesAt(0, 0, 0f)) { preview.copies().let { CopiesAt(it.ready.toInt(), it.waiting.toInt(), it.fraction) } }
    override fun frameTimes(): FrameTimes = held(FrameTimes()) {
        preview.stats().let { FrameTimes(it.frames.toLong(), it.playFps, it.typicalFrameMs, it.slowFrameMs, it.lateFrames.toLong(), it.meanScrubMs) }
    }
    override fun levels(): FloatArray = held(FloatArray(0)) { preview.levels().toFloatArray() }
    override fun slower(): Boolean = held(false) { preview.stats().fallbacks > 0uL }
    override fun release() = held(Unit) {
        preview.detachSurface()
        preview.close()
    }
}
