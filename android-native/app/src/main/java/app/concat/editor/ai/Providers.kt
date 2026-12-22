// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.concat.editor.BuildConfig
import app.concat.editor.R
import app.concat.editor.api.objects
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONArray
import org.json.JSONObject

/** Who a request in words may go to, each with the person's own key. */
enum class Provider(val id: String, val title: String, val site: String, val models: List<Pair<String, String>>) {
    Claude("claude", "Claude", "https://console.anthropic.com/settings/keys", listOf("claude-haiku-5-5" to "Haiku 5.5", "claude-sonnet-5-6" to "Sonnet 5.6", "claude-opus-5-6" to "Opus 5.6")),
    OpenAi("openai", "ChatGPT", "https://platform.openai.com/api-keys", listOf("gpt-6.1-terra" to "GPT-6.1 Terra", "gpt-6-luna" to "GPT-6 Luna", "gpt-6.2-sol" to "GPT-6.2 Sol")),
    Gemini("gemini", "Gemini", "https://aistudio.google.com/apikey", listOf("gemini-3.8-flash" to "Gemini 3.8 Flash")),

    /** Any service that speaks OpenAI's way: OpenRouter, Groq, DeepSeek, one of the team's own. */
    Other("other", "OpenAI API", "", emptyList()),
}

/** What came back: the tool's input when it was called, and what was said beside it. */
class Answer(val call: JSONObject?, val words: String)

/**
 * The person's own keys: kept on this phone only, under a key of the
 * phone's keystore, each sent to nobody but its own service, never logged.
 */
private object KeySafe {
    private const val PREFS = "ai"
    private const val ALIAS = "overflow-ai"

    // Claude's was here before the others, under this name.
    private fun held(provider: Provider) = if (provider == Provider.Claude) "key" else "key-${provider.id}"

    private fun secret(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(
                KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build(),
            )
        }.generateKey()
    }

    fun put(context: Context, provider: Provider, key: String?) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
        if (key.isNullOrBlank()) return prefs.remove(held(provider)).apply()
        val cipher = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, secret()) }
        val sealed = cipher.iv + cipher.doFinal(key.trim().toByteArray())
        prefs.putString(held(provider), Base64.encodeToString(sealed, Base64.NO_WRAP)).apply()
    }

    fun get(context: Context, provider: Provider): String? = try {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(held(provider), null)?.let { text ->
            val sealed = Base64.decode(text, Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, secret(), GCMParameterSpec(128, sealed, 0, 12))
            String(cipher.doFinal(sealed, 12, sealed.size - 12))
        }
    } catch (_: Exception) {
        // Another phone's backup, or a keystore that was wiped: asked for again.
        null
    }
}

/** The services connected on this phone, which one answers, and with which model. Its network calls are for a background thread. */
class Accounts private constructor(private val context: Context) {
    private val prefs = context.getSharedPreferences("ai", Context.MODE_PRIVATE)

    var connected by mutableStateOf(emptySet<Provider>())
        private set
    var provider by mutableStateOf(Provider.entries.firstOrNull { it.id == prefs.getString("provider", null) } ?: Provider.Claude)
        private set

    /** The model picked for each service, and what each said it has. */
    var picked by mutableStateOf(Provider.entries.associateWith { modelKept(it) })
        private set
    var offered by mutableStateOf(emptyMap<Provider, List<String>>())
        private set

    /** The address of the service that is nobody's in particular. */
    var address by mutableStateOf(prefs.getString("address", null) ?: "https://openrouter.ai/api/v1")
        private set

    private fun modelKept(of: Provider): String =
        prefs.getString(if (of == Provider.Claude) "model" else "model-${of.id}", null)?.takeIf { it.isNotBlank() } ?: of.models.firstOrNull()?.first.orEmpty()

    val model: String get() = picked[provider].orEmpty()

    fun modelName(of: Provider, id: String): String = of.models.firstOrNull { it.first == id }?.second ?: id

    /** Which services have a key: read off the keystore, so not on the main thread. */
    fun refresh() {
        connected = if (BuildConfig.SMOKE) setOf(Provider.Claude, Provider.Gemini) else Provider.entries.filter { KeySafe.get(context, it) != null }.toSet()
        if (provider !in connected) connected.firstOrNull()?.let { choose(it) }
    }

    fun setKey(of: Provider, key: String?) {
        runCatching { KeySafe.put(context, of, key) }
        refresh()
        if (key != null && of in connected) choose(of)
    }

    fun choose(one: Provider) {
        provider = one
        prefs.edit().putString("provider", one.id).apply()
    }

    fun chooseModel(of: Provider, id: String) {
        picked = picked + (of to id.trim())
        prefs.edit().putString(if (of == Provider.Claude) "model" else "model-${of.id}", id.trim()).apply()
    }

    fun useAddress(text: String) {
        address = text.trim().trimEnd('/')
        prefs.edit().putString("address", address).apply()
    }

    private fun t(id: Int, vararg args: Any): String = context.getString(id, *args)

    private fun keyOf(of: Provider): String = KeySafe.get(context, of) ?: throw IOException(t(R.string.phoneAi_noKey, of.title))

    /** Asks the service what models the key may use: also how a key is tried. */
    fun check(of: Provider): Int {
        val key = keyOf(of)
        val names = when (of) {
            Provider.Claude -> call(of, "https://api.anthropic.com/v1/models?limit=100", key, null).optJSONArray("data")?.objects().orEmpty().map { it.optString("id") }
            Provider.OpenAi -> call(of, "https://api.openai.com/v1/models", key, null).optJSONArray("data")?.objects().orEmpty().sortedByDescending { it.optLong("created") }.map { it.optString("id") }
                .filter { name -> name.startsWith("gpt-") && listOf("audio", "image", "realtime", "transcribe", "tts", "search", "codex").none { it in name } }
            Provider.Gemini -> call(of, "https://generativelanguage.googleapis.com/v1beta/models?pageSize=200", key, null).optJSONArray("models")?.objects().orEmpty()
                .filter { it.optJSONArray("supportedGenerationMethods")?.toString().orEmpty().contains("generateContent") }
                .map { it.optString("name").removePrefix("models/") }.filter { it.startsWith("gemini") }
            Provider.Other -> call(of, "${secure()}/models", key, null).optJSONArray("data")?.objects().orEmpty().map { it.optString("id") }
        }.filter { it.isNotEmpty() }
        offered = offered + (of to names.take(120))
        if (of == Provider.Other && picked[of].isNullOrEmpty()) names.firstOrNull()?.let { chooseModel(of, it) }
        return names.size
    }

    private fun secure(): String {
        if (!address.startsWith("https://")) throw IOException(t(R.string.phoneAi_needHttps))
        return address
    }

    /** One question with one tool to answer it with. */
    fun ask(system: String, question: String, tool: String, about: String, input: JSONObject): Answer {
        val of = provider
        val key = keyOf(of)
        val name = model
        if (name.isEmpty()) throw IOException(t(R.string.phoneAi_pickModel))
        return when (of) {
            Provider.Claude -> {
                val body = JSONObject().put("model", name).put("max_tokens", 8000).put("system", system)
                    .put("tools", JSONArray().put(JSONObject().put("name", tool).put("description", about).put("input_schema", input)))
                    .put("messages", JSONArray().put(JSONObject().put("role", "user").put("content", question)))
                val content = call(of, "https://api.anthropic.com/v1/messages", key, body).optJSONArray("content")?.objects().orEmpty()
                Answer(
                    content.firstOrNull { it.optString("type") == "tool_use" }?.optJSONObject("input"),
                    content.filter { it.optString("type") == "text" }.joinToString("\n") { it.optString("text") }.trim(),
                )
            }
            Provider.Gemini -> {
                fun said(text: String) = JSONArray().put(JSONObject().put("text", text))
                val body = JSONObject().put("systemInstruction", JSONObject().put("parts", said(system)))
                    .put("contents", JSONArray().put(JSONObject().put("role", "user").put("parts", said(question))))
                    .put("tools", JSONArray().put(JSONObject().put("functionDeclarations", JSONArray().put(JSONObject().put("name", tool).put("description", about).put("parameters", input)))))
                val reply = call(of, "https://generativelanguage.googleapis.com/v1beta/models/$name:generateContent", key, body)
                val parts = reply.optJSONArray("candidates")?.optJSONObject(0)?.optJSONObject("content")?.optJSONArray("parts")?.objects().orEmpty()
                Answer(
                    parts.firstNotNullOfOrNull { it.optJSONObject("functionCall")?.optJSONObject("args") },
                    parts.filter { !it.optBoolean("thought") }.joinToString("\n") { it.optString("text") }.trim(),
                )
            }
            Provider.OpenAi, Provider.Other -> {
                val body = JSONObject().put("model", name)
                    .put("messages", JSONArray().put(JSONObject().put("role", "system").put("content", system)).put(JSONObject().put("role", "user").put("content", question)))
                    .put("tools", JSONArray().put(JSONObject().put("type", "function").put("function", JSONObject().put("name", tool).put("description", about).put("parameters", input))))
                // The small one calls a tool here only when it does not think first.
                if (of == Provider.OpenAi && name.startsWith("gpt-6-luna")) body.put("reasoning_effort", "none")
                val where = if (of == Provider.OpenAi) "https://api.openai.com/v1" else secure()
                val message = call(of, "$where/chat/completions", key, body).optJSONArray("choices")?.optJSONObject(0)?.optJSONObject("message")
                val asked = message?.optJSONArray("tool_calls")?.optJSONObject(0)?.optJSONObject("function")?.optString("arguments")
                Answer(
                    asked?.let { runCatching { JSONObject(it) }.getOrNull() },
                    if (message == null || message.isNull("content")) "" else message.optString("content").trim(),
                )
            }
        }
    }

    /** One request, posted when it has a body; its answer, or an exception with words for the screen. */
    private fun call(of: Provider, address: String, key: String, body: JSONObject?): JSONObject {
        val connection = URL(address).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = 20_000
            connection.readTimeout = 120_000
            // A key goes to the address it is for and to no other.
            connection.instanceFollowRedirects = false
            when (of) {
                Provider.Claude -> {
                    connection.setRequestProperty("x-api-key", key)
                    connection.setRequestProperty("anthropic-version", "2023-06-01")
                }
                Provider.Gemini -> connection.setRequestProperty("x-goog-api-key", key)
                Provider.OpenAi, Provider.Other -> connection.setRequestProperty("authorization", "Bearer $key")
            }
            if (body != null) {
                connection.requestMethod = "POST"
                connection.doOutput = true
                connection.setRequestProperty("content-type", "application/json")
                connection.outputStream.use { it.write(body.toString().toByteArray()) }
            }
            val code = connection.responseCode
            val text = (if (code in 200..299) connection.inputStream else connection.errorStream)?.bufferedReader()?.use { it.readText() }.orEmpty()
            if (code in 200..299) return JSONObject(text)
            val why = runCatching { JSONObject(text).optJSONObject("error")?.optString("message") }.getOrNull().orEmpty().take(300)
            throw IOException(
                when {
                    code == 401 || code == 403 || (code == 400 && "API key" in why) -> t(R.string.phoneAi_badKey, of.title)
                    code == 429 -> t(R.string.phoneAi_tooMany)
                    else -> t(R.string.phoneAi_failed, of.title, code) + if (why.isEmpty()) "" else " $why"
                },
            )
        } catch (_: java.net.UnknownHostException) {
            throw IOException(t(R.string.phoneAi_offline, of.title))
        } catch (_: java.net.SocketTimeoutException) {
            throw IOException(t(R.string.phoneAi_offline, of.title))
        } finally {
            connection.disconnect()
        }
    }

    companion object {
        private var held: Accounts? = null
        fun of(context: Context): Accounts = held ?: Accounts(context.applicationContext).also { held = it }
    }
}
