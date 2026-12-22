// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import android.app.ActivityManager
import android.app.DownloadManager
import android.content.Context
import android.net.Uri
import android.os.Build
import android.util.Log
import app.concat.editor.R
import app.concat.editor.concat
import com.google.ai.edge.litertlm.Backend
import com.google.ai.edge.litertlm.Content
import com.google.ai.edge.litertlm.Contents
import com.google.ai.edge.litertlm.Conversation
import com.google.ai.edge.litertlm.ConversationConfig
import com.google.ai.edge.litertlm.Engine
import com.google.ai.edge.litertlm.EngineConfig
import com.google.ai.edge.litertlm.Message
import com.google.ai.edge.litertlm.OpenApiTool
import com.google.ai.edge.litertlm.SamplerConfig
import com.google.ai.edge.litertlm.tool
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** A model that can answer on the phone, downloaded when somebody wants it and never part of the app. */
class LocalModel(val id: String, val name: String, val url: String, val bytes: Long, val needsMemory: Long)

/** How one stands on this phone. */
sealed interface LocalState {
    data object Absent : LocalState
    data class Downloading(val fraction: Float) : LocalState
    data object Checking : LocalState
    data object Ready : LocalState
    data class Failed(val why: String) : LocalState
}

/**
 * The models for the phone itself: Google's Gemma 4 in LiteRT-LM's format,
 * Apache-2.0, from its own page. The phone's download service fetches them,
 * so a download goes on with the app closed; each is checked against the
 * hash its page gives before it is used.
 */
object LocalModels {
    private const val PREFS = "local-ai"
    private const val TAG = "overflow-local"

    val all: List<LocalModel> = listOf(
        LocalModel(
            "gemma-4-e2b", "Gemma 4 E2B",
            "https://huggingface.co/litert-community/gemma-4-E2B-it-litert-lm/resolve/main/gemma-4-E2B-it.litertlm",
            2_588_147_712, 5_400_000_000,
        ),
        LocalModel(
            "gemma-4-e4b", "Gemma 4 E4B",
            "https://huggingface.co/litert-community/gemma-4-E4B-it-litert-lm/resolve/main/gemma-4-E4B-it.litertlm",
            3_650_000_000, 7_300_000_000,
        ),
    )

    private val _states = MutableStateFlow<Map<String, LocalState>>(emptyMap())
    val states: StateFlow<Map<String, LocalState>> = _states
    private val watching = HashMap<String, Job>()

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private fun folder(context: Context): File? = context.getExternalFilesDir("ai")
    fun file(context: Context, model: LocalModel): File? = folder(context)?.let { File(it, "${model.id}.litertlm") }
    private fun part(context: Context, model: LocalModel): File? = folder(context)?.let { File(it, "${model.id}.part") }

    fun ready(context: Context): List<LocalModel> = all.filter { model -> file(context, model)?.isFile == true && prefs(context).contains("hash-${model.id}") }

    /** Why this phone cannot run it, or none: its memory, its processor, its room. */
    fun unfit(context: Context, model: LocalModel): String? {
        val memory = ActivityManager.MemoryInfo().also { (context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager).getMemoryInfo(it) }
        val room = folder(context)?.usableSpace ?: 0
        return when {
            Build.SUPPORTED_64_BIT_ABIS.none { it == "arm64-v8a" || it == "x86_64" } -> context.getString(R.string.phoneLocal_oldPhone)
            memory.totalMem < model.needsMemory -> context.getString(R.string.phoneLocal_fewMemory, gigabytes(memory.totalMem), gigabytes(model.needsMemory))
            file(context, model)?.isFile != true && room < model.bytes + 500_000_000 -> context.getString(R.string.phoneLocal_noRoom, gigabytes(model.bytes + 500_000_000 - room))
            else -> null
        }
    }

    private fun gigabytes(bytes: Long) = "%.1f".format(bytes / 1e9)

    private fun put(model: LocalModel, state: LocalState) = _states.update { it + (model.id to state) }

    /** How each stands: what is here, and any download that went on without the app. */
    fun refresh(context: Context) {
        for (model in all) {
            if (watching[model.id]?.isActive == true) continue
            val download = prefs(context).getLong("download-${model.id}", -1)
            when {
                download >= 0 -> watch(context, model, download)
                model in ready(context) -> put(model, LocalState.Ready)
                _states.value[model.id] !is LocalState.Failed -> put(model, LocalState.Absent)
            }
        }
    }

    /** Starts the download, on Wi-Fi alone: it is gigabytes. */
    fun download(context: Context, model: LocalModel) {
        if (watching[model.id]?.isActive == true) return
        unfit(context, model)?.let { return put(model, LocalState.Failed(it)) }
        put(model, LocalState.Downloading(0f))
        watching[model.id] = context.concat.scope.launch(Dispatchers.IO) {
            try {
                val hash = page(model)
                val part = part(context, model) ?: throw IOException(context.getString(R.string.phoneLocal_oldPhone))
                part.delete()
                val request = DownloadManager.Request(Uri.parse(model.url))
                    .setTitle(model.name)
                    .setAllowedOverMetered(false)
                    .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE)
                    .setDestinationUri(Uri.fromFile(part))
                val id = manager(context).enqueue(request)
                prefs(context).edit().putLong("download-${model.id}", id).putString("wanted-${model.id}", hash).apply()
                follow(context, model, id)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "download: ${error.javaClass.simpleName}: ${error.message}")
                put(model, LocalState.Failed(error.message ?: context.getString(R.string.phoneJobs_didNotWork)))
            }
        }
    }

    private fun watch(context: Context, model: LocalModel, id: Long) {
        watching[model.id] = context.concat.scope.launch(Dispatchers.IO) { follow(context, model, id) }
    }

    private fun manager(context: Context) = context.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager

    /** The file's hash as its page has it now: what the download has to come to. */
    private fun page(model: LocalModel): String {
        val connection = URL(model.url).openConnection() as HttpURLConnection
        try {
            connection.requestMethod = "HEAD"
            connection.instanceFollowRedirects = false
            connection.connectTimeout = 20_000
            connection.readTimeout = 20_000
            val code = connection.responseCode
            if (code !in 200..399) throw IOException("${model.name}: $code")
            return connection.getHeaderField("X-Linked-Etag")?.trim('"')?.takeIf { it.length == 64 } ?: throw IOException("${model.name}: no hash")
        } finally {
            connection.disconnect()
        }
    }

    private suspend fun follow(context: Context, model: LocalModel, id: Long) {
        while (true) {
            val (status, got, whole) = manager(context).query(DownloadManager.Query().setFilterById(id)).use { row ->
                if (!row.moveToFirst()) return@use Triple(DownloadManager.STATUS_FAILED, 0L, 0L)
                fun number(name: String) = row.getLong(row.getColumnIndexOrThrow(name))
                Triple(number(DownloadManager.COLUMN_STATUS).toInt(), number(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR), number(DownloadManager.COLUMN_TOTAL_SIZE_BYTES))
            }
            when (status) {
                DownloadManager.STATUS_SUCCESSFUL -> return finish(context, model)
                DownloadManager.STATUS_FAILED -> {
                    prefs(context).edit().remove("download-${model.id}").apply()
                    part(context, model)?.delete()
                    return put(model, LocalState.Failed(context.getString(R.string.phoneLocal_stopped)))
                }
                else -> put(model, LocalState.Downloading((got.toFloat() / (if (whole > 0) whole else model.bytes)).coerceIn(0f, 1f)))
            }
            delay(1_000)
        }
    }

    private fun finish(context: Context, model: LocalModel) {
        put(model, LocalState.Checking)
        val part = part(context, model) ?: return
        val wanted = prefs(context).getString("wanted-${model.id}", null)
        val digest = MessageDigest.getInstance("SHA-256")
        part.inputStream().use { input ->
            val block = ByteArray(1 shl 20)
            while (true) {
                val read = input.read(block)
                if (read < 0) break
                digest.update(block, 0, read)
            }
        }
        val found = digest.digest().joinToString("") { "%02x".format(it) }
        val whole = found == wanted && file(context, model)?.let { it.delete(); part.renameTo(it) } == true
        prefs(context).edit().remove("download-${model.id}").remove("wanted-${model.id}").apply { if (whole) putString("hash-${model.id}", found) }.apply()
        if (whole) {
            put(model, LocalState.Ready)
        } else {
            part.delete()
            put(model, LocalState.Failed(context.getString(R.string.phoneLocal_broken)))
        }
        Accounts.of(context).refresh()
    }

    /** Stops the download and takes away what came of it. */
    fun cancel(context: Context, model: LocalModel) {
        watching.remove(model.id)?.cancel()
        val id = prefs(context).getLong("download-${model.id}", -1)
        if (id >= 0) manager(context).remove(id)
        prefs(context).edit().remove("download-${model.id}").apply()
        part(context, model)?.delete()
        put(model, LocalState.Absent)
    }

    fun delete(context: Context, model: LocalModel) {
        context.concat.scope.launch(Dispatchers.IO) {
            LocalEngine.close()
            file(context, model)?.delete()
            prefs(context).edit().remove("hash-${model.id}").apply()
            put(model, LocalState.Absent)
            Accounts.of(context).refresh()
        }
    }

    /** What runs it: the graphics chip or the processor. */
    fun onProcessor(context: Context): Boolean = prefs(context).getBoolean("processor", false)
    fun useProcessor(context: Context, on: Boolean) = prefs(context).edit().putBoolean("processor", on).remove("trying").apply()

    /**
     * A driver that cannot take the model brings the app down with it. The
     * try is noted first, so the start after one goes to the processor.
     */
    internal fun tryingGraphics(context: Context): Boolean {
        if (onProcessor(context)) return false
        if (prefs(context).getBoolean("trying", false)) {
            useProcessor(context, true)
            return false
        }
        prefs(context).edit().putBoolean("trying", true).commit()
        return true
    }

    internal fun triedGraphics(context: Context, works: Boolean) = prefs(context).edit().remove("trying").putBoolean("processor", !works).apply()
}

/**
 * The model at work: opened for the first question, kept for the next few
 * minutes and closed again, since it holds more memory than the editor.
 * One question at a time, on a background thread, and it can be stopped.
 */
object LocalEngine {
    private const val TAG = "overflow-local"

    /** Room for the tools, a few looks and the answer. */
    private const val TOKENS = 8192
    private const val ROUNDS = 6

    /** How much of one look it is given: it has far less room than a service. */
    private const val LOOK = 5_000
    private const val IDLE = 180_000L

    private val turn = Mutex()
    private var engine: Engine? = null
    private var holds: String? = null
    private var closing: Job? = null

    suspend fun ask(
        context: Context,
        model: LocalModel,
        system: String,
        question: String,
        looks: List<AiTool>,
        final: AiTool,
        read: suspend (String, JSONObject) -> String,
        looked: (String) -> Unit,
    ): Answer = turn.withLock {
        closing?.cancel()
        try {
            withContext(Dispatchers.Default) {
                val open = opened(context, model)
                val tools = (looks + final).map { one ->
                    tool(object : OpenApiTool {
                        override fun getToolDescriptionJsonString(): String =
                            JSONObject().put("name", one.name).put("description", one.about).put("parameters", one.input ?: JSONObject().put("type", "object").put("properties", JSONObject())).toString()

                        // Never called: the calls are answered here, one by one.
                        override fun execute(paramsJsonString: String): String = "{}"
                    })
                }
                open.createConversation(
                    ConversationConfig(
                        systemInstruction = Contents.of(system),
                        tools = tools,
                        samplerConfig = SamplerConfig(topK = 20, topP = 0.9, temperature = 0.2),
                        automaticToolCalling = false,
                    ),
                ).use { talk -> answer(talk, question, looks, final, read, looked) }
            }
        } finally {
            closing = context.concat.scope.launch {
                delay(IDLE)
                close()
            }
        }
    }

    private suspend fun answer(talk: Conversation, question: String, looks: List<AiTool>, final: AiTool, read: suspend (String, JSONObject) -> String, looked: (String) -> Unit): Answer {
        var next = Message.user(question)
        var words = ""
        repeat(ROUNDS) {
            val heard = said(talk, next)
            val text = heard.contents.contents.filterIsInstance<Content.Text>().joinToString("") { it.text }.trim()
            if (text.isNotEmpty()) words = text
            heard.toolCalls.firstOrNull { it.name == final.name }?.let { return Answer(JSONObject(it.arguments), words) }
            if (heard.toolCalls.isEmpty()) return Answer(null, words)
            val answers = heard.toolCalls.map { call ->
                looked(call.name)
                val found = if (looks.none { it.name == call.name }) "There is no tool of that name." else try {
                    read(call.name, JSONObject(call.arguments))
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Exception) {
                    "It could not be read: ${error.message}"
                }
                Content.ToolResponse(call.name, if (found.length > LOOK) found.take(LOOK) + " (cut short here)" else found)
            }
            next = Message.tool(Contents.of(answers))
        }
        return Answer(null, words)
    }

    /** One turn of its, on a thread of its own; stopping the question stops it, and waits for it to have stopped. */
    private suspend fun said(talk: Conversation, message: Message): Message {
        val reply = CompletableDeferred<Message>()
        Thread({
            runCatching { talk.sendMessage(message) }.fold({ reply.complete(it) }, { reply.completeExceptionally(IOException(it.message ?: it.javaClass.simpleName, it)) })
        }, "local-ai").start()
        try {
            return reply.await()
        } catch (stopped: CancellationException) {
            runCatching { talk.cancelProcess() }
            // The conversation is closed next, and must not be under it.
            withContext(NonCancellable) { reply.join() }
            throw stopped
        }
    }

    private fun opened(context: Context, model: LocalModel): Engine {
        engine?.takeIf { holds == model.id }?.let { return it }
        shut()
        val path = LocalModels.file(context, model)?.takeIf { it.isFile }?.path ?: throw IOException(context.getString(R.string.phoneLocal_none))
        val memory = ActivityManager.MemoryInfo().also { (context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager).getMemoryInfo(it) }
        if (memory.lowMemory || memory.availMem < 1_200_000_000) throw IOException(context.getString(R.string.phoneLocal_busyMemory))
        fun open(backend: Backend): Engine {
            val made = Engine(EngineConfig(modelPath = path, backend = backend, maxNumTokens = TOKENS, cacheDir = context.cacheDir.path))
            try {
                made.initialize()
            } catch (error: Throwable) {
                runCatching { made.close() }
                throw error
            }
            return made
        }
        val began = System.currentTimeMillis()
        var made: Engine? = null
        if (LocalModels.tryingGraphics(context)) {
            made = runCatching { open(Backend.GPU()) }.onFailure { Log.w(TAG, "graphics: ${it.message}") }.getOrNull()
            LocalModels.triedGraphics(context, made != null)
        }
        val ready = made ?: runCatching { open(Backend.CPU()) }.getOrElse { throw IOException(it.message ?: context.getString(R.string.phoneJobs_didNotWork), it) }
        Log.i(TAG, "${model.id} opened on ${if (made != null) "graphics" else "processor"} in ${System.currentTimeMillis() - began} ms")
        engine = ready
        holds = model.id
        return ready
    }

    /** Lets go of its memory, once it is not at work. */
    suspend fun close() = turn.withLock { shut() }

    private fun shut() {
        engine?.let { runCatching { it.close() } }
        engine = null
        holds = null
    }
}
