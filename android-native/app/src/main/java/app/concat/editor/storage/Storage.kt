// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.storage

import java.io.File

/** Why nothing may be cleaned now. */
sealed interface Hold {
    /** A project is open, or did not save as it closed: what it uses is not all on the disk. */
    data class Open(val project: String) : Hold
    data object Exporting : Hold
    data class Unreadable(val file: File) : Hold
}

data class Freed(val files: Int, val bytes: Long)

/**
 * Deletes picked files, and only here. Every deletion looks through all the
 * projects again first (see [Survey]) and steps around files on their way
 * into one. Blocking: call it off the main thread.
 */
class Storage(private val exporting: () -> Boolean) {
    private val open = LinkedHashSet<String>()
    private val held = HashSet<File>()

    /** A project open in the editor, from before its first edit until it is saved and closed. */
    fun opened(path: String) = synchronized(open) { open += path }
    fun closed(path: String) = synchronized(open) { open -= path }

    /** A file being copied in, which no document names yet. */
    fun hold(file: File) = synchronized(held) { held += file }
    fun release(files: Collection<File>) = synchronized(held) { held -= files.toSet() }
    private fun isHeld(file: File) = synchronized(held) { file in held }

    fun hold(survey: Survey, except: File? = null): Hold? {
        synchronized(open) { open.firstOrNull { except == null || File(it) != except } }?.let { return Hold.Open(File(it).name) }
        if (exporting()) return Hold.Exporting
        return survey.unreadable.firstOrNull { except == null || !it.startsWith(except) }?.let(Hold::Unreadable)
    }

    /** Deletes those of [chosen] that are still spare. */
    @Synchronized
    fun clean(places: Places, chosen: Collection<File>): Freed {
        val survey = Survey.of(places)
        if (hold(survey) != null) return Freed(0, 0)
        val wanted = chosen.toSet()
        var files = 0
        var bytes = 0L
        for (spare in survey.spare) {
            if (spare.file !in wanted || isHeld(spare.file) || hold(survey) != null) continue
            if (spare.file.delete()) {
                files++
                bytes += spare.bytes
            }
        }
        // A leftover folder goes with the last file in it.
        for (owner in survey.owners) {
            val folder = owner.folder ?: continue
            if (!owner.isProject || Survey.isProject(folder) || !File(folder, Survey.LEFTOVER).isFile) continue
            if (Survey.files(folder).all { it.name == Survey.LEFTOVER }) folder.deleteRecursively()
        }
        return Freed(files, bytes)
    }

    /**
     * Deletes a project: its folder, and the picked files that only it used.
     * What another project uses stays, in the shared folder and in this one.
     * With something unreadable elsewhere only the folder goes; what is
     * spare then can be cleaned later.
     */
    @Synchronized
    fun deleteProject(places: Places, folder: File): Freed {
        val target = folder.canonicalFile
        for (kept in places.projects + places.roots + places.media + places.home) {
            require(!kept.canonicalFile.startsWith(target)) { "$folder is not a project's folder" }
        }
        val survey = Survey.of(places)
        val owner = survey.owner(folder) ?: return Freed(0, 0)
        val alone = if (hold(survey, except = owner.folder) == null) {
            survey.media.filter { file -> survey.users(file).let { it.size == 1 && it[0] === owner } && !isHeld(file) }
        } else {
            emptyList()
        }
        val needed = survey.neededElsewhere(owner)
        var files = 0
        var bytes = 0L
        fun remove(file: File) {
            val length = file.length()
            if (file.delete()) {
                files++
                bytes += length
            }
        }
        if (needed.isEmpty()) {
            val all = Survey.files(owner.folder!!)
            if (!owner.folder.deleteRecursively()) throw java.io.IOException("could not delete $folder")
            files += all.size
            bytes += owner.bytes
        } else {
            // Marked first: cut short, it is still a folder that can be cleaned.
            File(owner.folder!!, Survey.LEFTOVER).writeText("")
            Survey.files(owner.folder).filter { it !in needed && it.name != Survey.LEFTOVER }.forEach(::remove)
            owner.folder.walkBottomUp().filter { it.isDirectory && it != owner.folder }.forEach { if (it.list()?.isEmpty() == true) it.delete() }
        }
        closed(folder.path)
        // Only once the document is gone: until then it may still be opened.
        if (!Survey.isProject(owner.folder)) alone.forEach(::remove)
        return Freed(files, bytes)
    }
}
