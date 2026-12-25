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
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Who a request in words may go to, each with the person's own key. */
enum class Provider(val id: String, val title: String, val site: String, val models: List<Pair<String, String>>) {
    Claude("claude", "Claude", "https://console.anthropic.com/settings/keys", listOf("claude-haiku-5-5" to "Haiku 5.5", "claude-sonnet-5-6" to "Sonnet 5.6", "claude-opus-5-6" to "Opus 5.6")),
    OpenAi("openai", "ChatGPT", "https://platform.openai.com/api-keys", listOf("gpt-6.1-terra" to "GPT-6.1 Terra", "gpt-6-luna" to "GPT-6 Luna", "gpt-6.2-sol" to "GPT-6.2 Sol")),
    Gemini("gemini", "Gemini", "https://aistudio.google.com/apikey", listOf("gemini-3.8-flash" to "Gemini 3.8 Flash")),

    /** Any service that speaks OpenAI's way: OpenRouter, Groq, DeepSeek, one of the team's own. */
    Other("other", "OpenAI API", "", emptyList()),

    /** A model on this phone: no key, no network, nothing sent. See [LocalModels]. */
    Local("local", "Gemma", "", emptyList());

    companion object {
        /** Those that are reached with a key. */
        val online: List<Provider> = entries.filter { it != Local }
    }
}

/** What came back: the tool's input when it was called, and what was said beside it. */
class Answer(val call: JSONObject?, val words: String)

/** What a look found: words, and JPEG pictures for a service that was let see them. */
class Seen(val text: String, val pictures: List<ByteArray> = emptyList())

/** The service answered, and said no. */
private class Refused(val code: Int, message: String) : IOException(message)

/** Looks a service may take before it answers. */
private const val TURNS = 14

/** How much of one look is sent: a long song's every beat is more than anybody needs. */
private const val LOOK = 24_000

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

    val model: String get() = if (provider == Provider.Local) localModel()?.id.orEmpty() else picked[provider].orEmpty()

    fun modelName(of: Provider, id: String): String =
        if (of == Provider.Local) LocalModels.all.firstOrNull { it.id == id }?.name ?: id else of.models.firstOrNull { it.first == id }?.second ?: id

    /** The model on the phone that answers: the one picked, or any that is here. */
    private fun localModel(): LocalModel? = LocalModels.ready(context).let { ready -> ready.firstOrNull { it.id == picked[Provider.Local] } ?: ready.firstOrNull() }

    /** Which services have a key: read off the keystore, so not on the main thread. */
    fun refresh() {
        connected = if (BuildConfig.SMOKE) setOf(Provider.Claude, Provider.Gemini) else {
            Provider.entries.filter { if (it == Provider.Local) LocalModels.ready(context).isNotEmpty() else KeySafe.get(context, it) != null }.toSet()
        }
        if (provider !in connected) connected.firstOrNull()?.let { choose(it) }
    }

    /** Who was let see frames and read what is said: for a service of no name, the address it was said of. */
    private var seers by mutableStateOf(Provider.online.filter { prefs.getString("sees-${it.id}", null) != null }.associateWith { prefs.getString("sees-${it.id}", null).orEmpty() })

    private fun seerOf(of: Provider) = if (of == Provider.Other) address else of.id

    /** Whether the person let [of] see frames of the edit and what is said in it. The model on the phone sends nothing, so there is nothing to allow. */
    fun sees(of: Provider): Boolean = of != Provider.Local && seers[of] == seerOf(of)

    fun letSee(of: Provider, on: Boolean) {
        seers = if (on) seers + (of to seerOf(of)) else seers - of
        prefs.edit().apply { if (on) putString("sees-${of.id}", seerOf(of)) else remove("sees-${of.id}") }.apply()
    }

    fun setKey(of: Provider, key: String?) {
        if (key == null) letSee(of, false)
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
            Provider.Local -> LocalModels.ready(context).map { it.id }
        }.filter { it.isNotEmpty() }
        offered = offered + (of to names.take(120))
        if (of == Provider.Other && picked[of].isNullOrEmpty()) names.firstOrNull()?.let { chooseModel(of, it) }
        return names.size
    }

    private fun secure(): String {
        if (!address.startsWith("https://")) throw IOException(t(R.string.phoneAi_needHttps))
        return address
    }

    /**
     * One question, answered by calling one of [ends]. A service is given the
     * one that takes every action at once; the model on the phone several
     * simple ones, whose calls come back put together the same way. It may first look
     * at what it needs with [looks], which [read] answers; whatever it asks
     * for beside those is told there is no such tool. [looked] hears of each.
     */
    suspend fun ask(
        system: String,
        question: String,
        looks: List<AiTool>,
        ends: List<AiTool>,
        read: suspend (String, JSONObject) -> Seen,
        looked: (String) -> Unit = {},
    ): Answer {
        val of = provider
        if (of == Provider.Local) {
            val here = localModel() ?: throw IOException(t(R.string.phoneLocal_none))
            return LocalEngine.ask(context, here, system, question, looks, ends, { tool, input -> read(tool, input).text }, looked)
        }
        val final = ends.single()
        val key = keyOf(of)
        val name = model
        if (name.isEmpty()) throw IOException(t(R.string.phoneAi_pickModel))
        val talk = JSONArray().put(
            when (of) {
                Provider.Gemini -> JSONObject().put("role", "user").put("parts", said(question))
                else -> JSONObject().put("role", "user").put("content", question)
            },
        )
        var words = ""
        // The last pictures sent: where they are in the talk, and the same without them.
        var shown: Pair<Int, JSONObject>? = null
        for (round in 1..TURNS) {
            // The last turn has the one tool left that ends it.
            val tools = if (round < TURNS) looks + final else listOf(final)
            val heard = try {
                turn(of, key, name, system, talk, tools)
            } catch (error: Refused) {
                // Not every model takes pictures: once more in words only.
                val (at, plain) = shown?.takeIf { error.code in setOf(400, 404, 415, 422) } ?: throw error
                talk.put(at, plain)
                turn(of, key, name, system, talk, tools)
            }
            shown = null
            if (heard.words.isNotEmpty()) words = heard.words
            heard.calls.firstOrNull { it.name == final.name }?.let { return Answer(it.input, words) }
            if (heard.calls.isEmpty()) return Answer(null, words)
            val answers = heard.calls.map { call ->
                looked(call.name)
                val known = looks.any { it.name == call.name }
                val found = if (!known) Seen("There is no tool of that name.") else try {
                    read(call.name, call.input)
                } catch (error: kotlinx.coroutines.CancellationException) {
                    throw error
                } catch (error: Exception) {
                    Seen("It could not be read: ${error.message}")
                }
                call to if (found.text.length > LOOK) Seen(found.text.take(LOOK) + "\n(cut short here)", found.pictures) else found
            }
            talk.put(heard.raw)
            val asWords = answers.map { (call, seen) -> call to if (seen.pictures.isEmpty()) seen else Seen("The pictures could not be shown to this model.") }
            if (of == Provider.OpenAi || of == Provider.Other) {
                for ((call, seen) in answers) talk.put(JSONObject().put("role", "tool").put("tool_call_id", call.id).put("content", seen.text))
                // A tool's answer holds only words there, so pictures come after it as a message of ours.
                val pictures = answers.flatMap { it.second.pictures }
                if (pictures.isNotEmpty()) {
                    shown = talk.length() to JSONObject().put("role", "user").put("content", "The pictures could not be shown to this model.")
                    talk.put(JSONObject().put("role", "user").put("content", Pictures.openAi(pictures)))
                }
            } else {
                if (answers.any { it.second.pictures.isNotEmpty() }) shown = talk.length() to answered(of, name, asWords)
                talk.put(answered(of, name, answers))
            }
        }
        return Answer(null, words)
    }

    /** What the looks found, as one message of Claude's or Gemini's. */
    private fun answered(of: Provider, model: String, answers: List<Pair<Call, Seen>>): JSONObject =
        if (of == Provider.Claude) {
            JSONObject().put("role", "user").put(
                "content",
                JSONArray(answers.map { (call, seen) -> JSONObject().put("type", "tool_result").put("tool_use_id", call.id).put("content", if (seen.pictures.isEmpty()) seen.text else Pictures.claude(seen)) }),
            )
        } else {
            JSONObject().put("role", "user").put("parts", JSONArray(answers.flatMap { (call, seen) -> Pictures.gemini(model, call.id, call.name, seen) }))
        }

    private fun said(text: String) = JSONArray().put(JSONObject().put("text", text))

    private class Call(val id: String, val name: String, val input: JSONObject)

    /** One turn of theirs: what they called, what they said, and the turn as it came, to be sent back whole. */
    private class Turn(val calls: List<Call>, val words: String, val raw: JSONObject)

    private suspend fun turn(of: Provider, key: String, name: String, system: String, talk: JSONArray, tools: List<AiTool>): Turn = withContext(Dispatchers.IO) {
        fun nothing() = JSONObject().put("type", "object").put("properties", JSONObject())
        when (of) {
            Provider.Claude -> {
                val body = JSONObject().put("model", name).put("max_tokens", 8000).put("system", system).put("messages", talk)
                    .put("tools", JSONArray().apply { for (tool in tools) put(JSONObject().put("name", tool.name).put("description", tool.about).put("input_schema", tool.input ?: nothing())) })
                val content = call(of, "https://api.anthropic.com/v1/messages", key, body).optJSONArray("content") ?: JSONArray()
                Turn(
                    content.objects().filter { it.optString("type") == "tool_use" }.map { Call(it.optString("id"), it.optString("name"), it.optJSONObject("input") ?: JSONObject()) },
                    content.objects().filter { it.optString("type") == "text" }.joinToString("\n") { it.optString("text") }.trim(),
                    JSONObject().put("role", "assistant").put("content", content),
                )
            }
            Provider.Gemini -> {
                val body = JSONObject().put("systemInstruction", JSONObject().put("parts", said(system))).put("contents", talk)
                    .put(
                        "tools",
                        JSONArray().put(
                            JSONObject().put(
                                "functionDeclarations",
                                JSONArray().apply {
                                    for (tool in tools) put(JSONObject().put("name", tool.name).put("description", tool.about).also { one -> tool.input?.let { one.put("parameters", it) } })
                                },
                            ),
                        ),
                    )
                val reply = call(of, "https://generativelanguage.googleapis.com/v1beta/models/$name:generateContent", key, body)
                val content = reply.optJSONArray("candidates")?.optJSONObject(0)?.optJSONObject("content") ?: JSONObject()
                val parts = content.optJSONArray("parts")?.objects().orEmpty()
                Turn(
                    parts.mapNotNull { it.optJSONObject("functionCall") }.map { Call(it.optString("id"), it.optString("name"), it.optJSONObject("args") ?: JSONObject()) },
                    parts.filter { !it.optBoolean("thought") }.joinToString("\n") { it.optString("text") }.trim(),
                    content.put("role", "model"),
                )
            }
            Provider.OpenAi, Provider.Other -> {
                val messages = JSONArray().put(JSONObject().put("role", "system").put("content", system))
                for (i in 0 until talk.length()) messages.put(talk.get(i))
                val body = JSONObject().put("model", name).put("messages", messages)
                    .put(
                        "tools",
                        JSONArray().apply {
                            for (tool in tools) put(JSONObject().put("type", "function").put("function", JSONObject().put("name", tool.name).put("description", tool.about).put("parameters", tool.input ?: nothing())))
                        },
                    )
                // The small one calls a tool here only when it does not think first.
                if (of == Provider.OpenAi && name.startsWith("gpt-6-luna")) body.put("reasoning_effort", "none")
                val where = if (of == Provider.OpenAi) "https://api.openai.com/v1" else secure()
                val message = call(of, "$where/chat/completions", key, body).optJSONArray("choices")?.optJSONObject(0)?.optJSONObject("message") ?: JSONObject()
                Turn(
                    message.optJSONArray("tool_calls")?.objects().orEmpty().mapNotNull { asked ->
                        val function = asked.optJSONObject("function") ?: return@mapNotNull null
                        Call(asked.optString("id"), function.optString("name"), runCatching { JSONObject(function.optString("arguments")) }.getOrNull() ?: JSONObject())
                    },
                    if (message.isNull("content")) "" else message.optString("content").trim(),
                    message.put("role", "assistant"),
                )
            }
            Provider.Local -> error("answered on the phone")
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
                Provider.Local -> error("answered on the phone")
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
            throw Refused(
                code,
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
