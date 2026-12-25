// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.util.Log
import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.concat.editor.R

/**
 * A request said instead of typed, heard by the phone's own speech service:
 * the one that works on the phone where there is one with the language, else
 * the usual one, which may send the sound to whoever made it. For the main
 * thread only, as the service asks.
 */
class Dictation(private val context: Context, private val heard: (String) -> Unit) {
    var listening by mutableStateOf(false)
        private set

    /** What it makes of the words so far. */
    var partial by mutableStateOf("")
        private set

    /** Whether the sound stays on the phone. */
    var here by mutableStateOf(true)
        private set

    @get:StringRes
    var error by mutableStateOf<Int?>(null)
        private set

    private var service: SpeechRecognizer? = null

    private fun hereToo() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && SpeechRecognizer.isOnDeviceRecognitionAvailable(context)

    /** Whether this phone can listen at all. */
    val offered: Boolean by lazy { runCatching { hereToo() || SpeechRecognizer.isRecognitionAvailable(context) }.getOrDefault(false) }

    fun start(language: String) = begin(language, onPhone = hereToo())

    private fun begin(language: String, onPhone: Boolean) {
        close()
        error = null
        here = onPhone
        try {
            val made = if (onPhone && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) SpeechRecognizer.createOnDeviceSpeechRecognizer(context) else SpeechRecognizer.createSpeechRecognizer(context)
            service = made
            made.setRecognitionListener(Ear(made, language, onPhone))
            made.startListening(
                Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                    .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                    .putExtra(RecognizerIntent.EXTRA_LANGUAGE, language)
                    .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true),
            )
            listening = true
        } catch (failed: RuntimeException) {
            Log.w(TAG, "the speech service did not start", failed)
            close()
            error = R.string.phoneJobs_didNotWork
        }
    }

    /** Enough said: what was heard comes as usual. */
    fun finish() {
        service?.stopListening()
    }

    /** The microphone was not allowed. */
    fun refuse() {
        error = R.string.phoneAi_voiceNotAllowed
    }

    /** Stops, and nothing comes of it. */
    fun close() {
        service?.destroy()
        service = null
        listening = false
        partial = ""
    }

    private inner class Ear(private val of: SpeechRecognizer, private val language: String, private val onPhone: Boolean) : RecognitionListener {
        private fun words(results: Bundle?) = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty().trim()

        override fun onPartialResults(results: Bundle?) {
            if (service === of) words(results).takeIf { it.isNotEmpty() }?.let { partial = it }
        }

        override fun onResults(results: Bundle?) {
            if (service !== of) return
            val said = words(results).ifEmpty { partial }
            close()
            if (said.isEmpty()) error = R.string.phoneAi_notHeard else heard(said)
        }

        override fun onError(code: Int) {
            if (service !== of) return
            val said = partial
            close()
            Log.i(TAG, "listening ended with $code, on the phone: $onPhone")
            when {
                // The one on the phone has no such language yet: the usual one may.
                onPhone && code in NO_LANGUAGE && SpeechRecognizer.isRecognitionAvailable(context) -> begin(language, onPhone = false)
                said.isNotEmpty() -> heard(said)
                code == SpeechRecognizer.ERROR_NO_MATCH || code == SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> error = R.string.phoneAi_notHeard
                code == SpeechRecognizer.ERROR_NETWORK || code == SpeechRecognizer.ERROR_NETWORK_TIMEOUT -> error = R.string.phoneAi_voiceOffline
                code == SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> error = R.string.phoneAi_voiceNotAllowed
                else -> error = R.string.phoneJobs_didNotWork
            }
        }

        override fun onReadyForSpeech(params: Bundle?) = Unit
        override fun onBeginningOfSpeech() = Unit
        override fun onRmsChanged(level: Float) = Unit
        override fun onBufferReceived(buffer: ByteArray?) = Unit
        override fun onEndOfSpeech() = Unit
        override fun onEvent(type: Int, params: Bundle?) = Unit
    }

    private companion object {
        const val TAG = "overflow-dictation"

        /** `ERROR_LANGUAGE_NOT_SUPPORTED`, `ERROR_LANGUAGE_UNAVAILABLE`, `ERROR_CANNOT_CHECK_SUPPORT`. */
        val NO_LANGUAGE = setOf(12, 13, 14)
    }
}
