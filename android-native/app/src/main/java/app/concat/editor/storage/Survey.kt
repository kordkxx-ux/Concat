// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.storage

import java.io.File
import java.io.IOException

/**
 * Where the app keeps things. [projects] are the folders projects are made
 * in; [others] are projects that recents know elsewhere; [home] is the
 * engine's own folder, with the templates in it; [roots] are the app's whole
 * folders, looked through for any document the rest did not cover.
 */
class Places(
    val media: File,
    val projects: List<File>,
    val others: List<File>,
    val home: File,
    val roots: List<File>,
)

/** One that may need files: a project, a template, or with no folder everything else the app keeps. */
class Owner(val folder: File?, val mentions: Mentions, val bytes: Long, val isProject: Boolean, val hasDocument: Boolean)

/** A file nothing needs. */
data class Spare(val file: File, val bytes: Long, val modified: Long)

/** What one project takes: its folder, the picked files it uses, and what goes if it alone goes. */
data class ProjectSize(val folder: File, val own: Long, val media: Long, val freed: Long) {
    val whole: Long get() = own + media
}

/**
 * Which picked files are needed by what. Picked files lie in one folder that
 * every project shares, and a copy of a project names the same files as the
 * one it was made from, so a file is spare only when no project, no earlier
 * save of one, no template and nothing else the app wrote names it.
 *
 * [unreadable] is what could not be read whole. While there is any, nothing
 * can be said to be spare: that one may have named it.
 */
class Survey private constructor(val owners: List<Owner>, val media: List<File>, val unreadable: List<File>) {
    private val users: Map<File, List<Owner>> = media.associateWith { file -> owners.filter { it.mentions.has(file.name) } }

    val mediaBytes: Long = media.sumOf { it.length() }

    fun users(file: File): List<Owner> = users[file] ?: owners.filter { it.mentions.has(file.name) }

    fun owner(folder: File): Owner? = owners.firstOrNull { it.folder != null && same(it.folder, folder) }

    /** Picked files nothing names, and what deleted projects left for others that no longer need it. */
    val spare: List<Spare> by lazy {
        if (unreadable.isNotEmpty()) return@lazy emptyList()
        val left = owners.filter { it.isLeftover }.flatMap { owner ->
            val needed = neededElsewhere(owner)
            files(owner.folder!!).filter { it.name != LEFTOVER && it !in needed }
        }
        (media.filter { users(it).isEmpty() } + left).map { Spare(it, it.length(), it.lastModified()) }.sortedByDescending { it.bytes }
    }

    val sizes: List<ProjectSize> by lazy {
        owners.filter { it.isProject && !it.isLeftover }.map { owner ->
            val used = media.filter { owner in users(it) }
            ProjectSize(owner.folder!!, owner.bytes, used.sumOf { it.length() }, owner.bytes + used.filter { users(it).size == 1 }.sumOf { it.length() })
        }.sortedByDescending { it.whole }
    }

    /**
     * The files in [owner]'s folder that something else names. A copy of a
     * project goes on naming the reversed clips, held frames and template
     * sounds in the folder it was copied from.
     */
    fun neededElsewhere(owner: Owner): Set<File> {
        val folder = owner.folder ?: return emptySet()
        val inside = "/${folder.name}/"
        val named = owners.filter { it !== owner }.flatMap { other -> other.mentions.paths.filter { inside in it } }
        if (named.isEmpty()) return emptySet()
        return files(folder).filter { file ->
            val tail = inside + file.relativeTo(folder).invariantSeparatorsPath
            named.any { it.endsWith(tail) }
        }.toSet()
    }

    companion object {
        /** Marks a deleted project's folder that still holds files another project uses. */
        const val LEFTOVER = ".overflow-leftover"

        /** What has to read whole, by name: the engine's documents, now and under earlier names. */
        private val DOCUMENTS = setOf("project.concat", "concat.json", "wolfcut.json", "template.concat", "template.json")

        private val Owner.isLeftover get() = folder != null && isProject && !hasDocument && File(folder, LEFTOVER).isFile

        internal fun same(a: File, b: File) = a == b || a.canonicalFile == b.canonicalFile

        internal fun files(folder: File): List<File> = folder.walkTopDown().filter { it.isFile }.toList()

        fun isProject(folder: File) = DOCUMENTS.any { File(folder, it).isFile }

        fun of(places: Places): Survey {
            val unreadable = ArrayList<File>()
            val owners = ArrayList<Owner>()

            fun list(folder: File): List<File> = folder.listFiles()?.sortedBy { it.name } ?: run {
                if (folder.exists()) unreadable += folder
                emptyList()
            }

            // The folder's documents read, every file's size added up.
            fun look(folder: File, mentions: Mentions, skip: (File) -> Boolean): Pair<Long, Boolean> {
                var bytes = 0L
                var document = false
                val waiting = ArrayDeque(listOf(folder))
                while (waiting.isNotEmpty()) {
                    for (file in list(waiting.removeLast())) {
                        if (file.isDirectory) {
                            if (!skip(file)) waiting += file
                            continue
                        }
                        bytes += file.length()
                        val must = file.name in DOCUMENTS
                        document = document || must
                        try {
                            val whole = !must && !isJson(file) || file.inputStream().use(mentions::read)
                            if (must && !whole) unreadable += file
                        } catch (_: IOException) {
                            unreadable += file
                        }
                    }
                }
                return bytes to document
            }

            fun own(folder: File, isProject: Boolean) {
                if (owners.any { it.folder != null && same(it.folder, folder) }) return
                val mentions = Mentions()
                // The work files are only weighed: they are many, and no document is among them.
                val cache = File(folder, "cache")
                val (bytes, document) = look(folder, mentions) { it == cache }
                owners += Owner(folder, mentions, bytes + files(cache).sumOf { it.length() }, isProject, document)
            }

            places.projects.forEach { root -> list(root).filter { it.isDirectory }.forEach { own(it, isProject = true) } }
            places.others.filter { it.isDirectory }.forEach { own(it, isProject = true) }
            list(File(places.home, "templates")).filter { it.isDirectory }.forEach { own(it, isProject = false) }

            // Everything else, but for the big downloads and the logs, which
            // name every file that was ever opened.
            val passed = (listOf(places.media, File(places.home, "models"), File(places.home, "logs")) +
                places.roots.map { File(it, "ai") } + owners.mapNotNull { it.folder }).map { it.canonicalFile }.toSet()
            val rest = Mentions()
            val bytes = places.roots.sumOf { root -> look(root, rest) { it.canonicalFile in passed }.first }
            owners += Owner(null, rest, bytes, isProject = false, hasDocument = false)

            return Survey(owners, list(places.media).filter { it.isFile }, unreadable)
        }

        private fun isJson(file: File): Boolean = file.inputStream().use { stream ->
            val head = ByteArray(64)
            val count = stream.read(head)
            (0 until count).map { head[it].toInt().toChar() }.firstOrNull { !it.isWhitespace() } in listOf('{', '[')
        }
    }
}
