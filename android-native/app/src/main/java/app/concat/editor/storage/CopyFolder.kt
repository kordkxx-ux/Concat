// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.storage

import java.io.File

/**
 * Where in [parent] a project called [name] is copied to: a folder by its
 * name, letters of every alphabet kept as the engine keeps them, and with a
 * number after it where there is one of that name already.
 */
fun folderFor(parent: File?, name: String): File {
    val clean = name.map { if (it.isISOControl() || it in "<>:\"/\\|?*") '-' else it }.joinToString("").trim('.', ' ').ifEmpty { "Untitled project" }
    return generateSequence(1) { it + 1 }.map { File(parent, if (it == 1) clean else "$clean $it") }.first { !it.exists() }
}
