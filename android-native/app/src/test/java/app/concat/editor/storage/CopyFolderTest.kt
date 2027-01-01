// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.storage

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class CopyFolderTest {
    @Test
    fun namesOfOneLengthInAnotherAlphabetAreFoldersApart() {
        val parent = Files.createTempDirectory("copies").toFile()
        try {
            val summer = folderFor(parent, "Лето — копия")
            assertEquals("Лето — копия", summer.name)
            summer.mkdirs()
            assertNotEquals(summer, folderFor(parent, "Море — копия"))
            // A folder left by a project since renamed is not written into.
            assertEquals("Лето — копия 2", folderFor(parent, "Лето — копия").name)
        } finally {
            parent.deleteRecursively()
        }
    }

    @Test
    fun whatAFileSystemRefusesIsTakenOut() {
        assertEquals("a-b-c", folderFor(File("/nowhere"), " a/b:c. ").name)
        assertEquals("Untitled project", folderFor(File("/nowhere"), " .. ").name)
    }
}
