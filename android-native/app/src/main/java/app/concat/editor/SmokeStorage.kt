// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor

import android.util.Log
import app.concat.editor.api.Commands
import java.io.File

/**
 * Projects deleted and videos cleaned on a real device, with documents the
 * engine itself wrote: part of [Smoke]'s run, which fails when a video
 * something needs is gone, or one nothing needs is still there.
 */
object SmokeStorage {
    suspend fun run(app: ConcatApplication, clip: File) {
        val began = System.currentTimeMillis()
        fun video(name: String) = clip.copyTo(File(app.mediaDir, "${System.nanoTime()}-$name.${clip.extension}"))
        val shared = video("общее видео")
        val alone = video("alone")
        val loose = video("loose")
        val first = File(app.projectsDir, "smoke storage")
        val copy = File(app.projectsDir, "smoke storage copy")
        listOf(first, copy).forEach { it.deleteRecursively() }

        val path = app.api.createProject(app.projectsDir.absolutePath, first.name, 1080, 1920, 30)
        val media = app.api.import(path, shared.absolutePath).media.first()
        app.api.apply(path, Commands.addClipsInSequence(listOf(media.id), 0.0))
        app.api.close(path, save = true)
        first.copyRecursively(copy)
        app.api.open(path)
        app.api.import(path, alone.absolutePath)
        app.api.close(path, save = true)

        val spare = app.storage.survey().spare.map { it.file.name }
        check(spare == listOf(loose.name)) { "spare should be ${loose.name} alone, and is $spare" }
        app.storage.deleteProject(path)
        check(!first.exists() && !alone.exists()) { "the project or its own video is still there" }
        check(shared.exists()) { "a video the copy needs went with the project" }
        app.storage.clean(listOf(shared, loose))
        check(shared.exists() && !loose.exists()) { "cleaning took the wrong video" }
        app.storage.deleteProject(copy.absolutePath)
        check(!copy.exists() && !shared.exists()) { "the copy or its video is still there" }
        Log.i("concat", "smoke: note: storage cleaned right, in ${System.currentTimeMillis() - began} ms")
    }
}
