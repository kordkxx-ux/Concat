// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.storage

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class StorageTest {
    @get:Rule val folder = TemporaryFolder()

    private lateinit var inner: File
    private lateinit var outer: File
    private lateinit var home: File
    private lateinit var media: File
    private lateinit var projects: File
    private var exporting = false
    private val storage = Storage { exporting }
    private var stamp = 1_734_900_000_000L

    @Before fun places() {
        inner = folder.newFolder("inner")
        outer = folder.newFolder("outer")
        home = File(inner, "app.concat.editor").apply { mkdirs() }
        media = File(inner, "media").apply { mkdirs() }
        projects = File(outer, "Concat").apply { mkdirs() }
    }

    private fun where(others: List<File> = emptyList()) = Places(media, listOf(projects, File(inner, "Concat")), others, home, listOf(inner, outer))
    private fun survey() = Survey.of(where())
    private fun spare() = survey().spare.map { it.file }.toSet()

    private fun picked(name: String = "clip.mp4", bytes: Int = 100) = File(media, "${stamp++}-$name").apply { writeBytes(ByteArray(bytes)) }

    private fun document(vararg files: File, cover: File? = null) =
        """{"concat-project":1,
"cover":${cover?.let { "{\"picture\":\"${it.path}\"}" } ?: "null"},
"media":{${files.withIndex().joinToString { (i, file) -> "\"m$i\":{\"path\":\"${file.path}\",\"name\":\"a\"}" }}}
}
"""

    private fun project(name: String, vararg files: File, cover: File? = null, root: File = projects) = File(root, name).apply {
        mkdirs()
        File(this, "concat.json").writeText("{\"name\":\"$name\"}")
        File(this, "project.concat").writeText(document(*files, cover = cover))
    }

    @Test fun onlyWhatNothingNamesIsSpare() {
        val used = picked()
        val cover = picked("cover.jpg")
        val loose = picked()
        project("One", used, cover = cover)
        assertEquals(setOf(loose), spare())
        assertEquals(Freed(1, 100), storage.clean(where(), listOf(used, cover, loose)))
        assertTrue(used.exists() && cover.exists())
        assertFalse(loose.exists())
    }

    @Test fun aCopyKeepsWhatItSharesWithTheFirst() {
        val shared = picked()
        val alone = picked()
        val first = project("Первый", shared, alone)
        val copy = project("Первый (копия)", shared)
        assertEquals(first.walk().filter { it.isFile }.sumOf { it.length() } + 100, survey().sizes.first { it.folder == first }.freed)
        storage.deleteProject(where(), first)
        assertFalse(first.exists() || alone.exists())
        assertTrue(shared.exists())
        storage.deleteProject(where(), copy)
        assertFalse(copy.exists() || shared.exists())
    }

    @Test fun aCopyKeepsTheReversedClipInTheFirstsFolder() {
        val first = project("First")
        val reversed = File(first, "cache/reverse-1-0-500.mp4").apply { parentFile!!.mkdirs(); writeBytes(ByteArray(50)) }
        val proxy = File(first, "cache/proxy/p.mp4").apply { parentFile!!.mkdirs(); writeBytes(ByteArray(50)) }
        File(first, "project.concat").writeText(document(reversed))
        val copy = project("First copy", reversed)
        storage.deleteProject(where(), first)
        assertTrue(reversed.exists())
        assertFalse(proxy.exists() || Survey.isProject(first))
        assertEquals(emptySet<File>(), spare())
        assertEquals(listOf(copy), survey().sizes.map { it.folder })
        // And it goes once the copy has.
        storage.deleteProject(where(), copy)
        assertEquals(setOf(reversed), spare())
        storage.clean(where(), spare())
        assertFalse(first.exists())
    }

    @Test fun savesBeforeAndTemplatesAndTheRestCount() {
        val before = picked()
        val opened = picked()
        val template = picked()
        val setting = picked()
        val private = picked()
        val nested = picked()
        val one = project("One")
        File(one, "project.concat.prev").writeText(document(before))
        File(one, "concat.opened.json").writeText(document(opened))
        File(home, "templates/T").apply { mkdirs() }.let {
            File(it, "template.json").writeText("{}")
            File(it, "template.concat").writeText(document(template))
        }
        File(home, "sounds.json").writeText("[\"${setting.path}\"]")
        project("Two", private, root = File(inner, "Concat"))
        project("Deep", nested, root = File(outer, "elsewhere/further"))
        assertEquals(emptySet<File>(), spare())
    }

    @Test fun aProjectNamedLikeASkippedFolderCounts() {
        val files = listOf("cache", "models", "logs", "media", "ai").map { name -> picked().also { project(name, it) } }
        assertEquals(emptySet<File>(), spare())
        assertEquals(5, files.size)
    }

    @Test fun aProjectElsewhereCounts() {
        val used = picked()
        val far = project("Far", used, root = folder.newFolder("far"))
        assertEquals(setOf(used), spare())
        assertEquals(emptySet<Spare>(), Survey.of(where(listOf(far))).spare.toSet())
    }

    @Test fun whatCannotBeReadWholeStopsCleaning() {
        val loose = picked()
        val broken = project("Broken")
        val other = picked()
        val fine = project("Fine", other)
        val file = File(broken, "project.concat")
        for (text in listOf("", "{\"media\":{\"m1\":{\"path\":\"/a", "{} {}", "\u0000\u0000\u0000")) {
            file.writeText(text)
            assertEquals(Hold.Unreadable(file), storage.hold(survey()))
            assertEquals(Freed(0, 0), storage.clean(where(), listOf(loose)))
        }
        // Another can still be deleted, its videos kept for the broken one; and so can the broken one.
        storage.deleteProject(where(), fine)
        assertFalse(fine.exists())
        assertTrue(other.exists())
        storage.deleteProject(where(), broken)
        assertNull(storage.hold(survey()))
        assertEquals(setOf(loose, other), spare())
    }

    @Test fun nothingGoesWhileAProjectIsOpenOrExporting() {
        val loose = picked()
        val used = picked()
        val one = project("One", used)
        storage.opened("/somewhere/Two")
        assertEquals(Hold.Open("Two"), storage.hold(survey()))
        assertEquals(0, storage.clean(where(), listOf(loose)).files)
        storage.closed("/somewhere/Two")
        exporting = true
        assertEquals(0, storage.clean(where(), listOf(loose)).files)
        storage.deleteProject(where(), one)
        assertTrue(used.exists() && loose.exists())
    }

    @Test fun aFileOnItsWayInStays() {
        val coming = picked()
        storage.hold(coming)
        assertEquals(0, storage.clean(where(), listOf(coming)).files)
        storage.release(listOf(coming))
        assertEquals(1, storage.clean(where(), listOf(coming)).files)
    }

    @Test fun theSharedFoldersAreNotProjects() {
        val loose = picked()
        for (wrong in listOf(projects, media, home, inner, outer)) {
            assertTrue(runCatching { storage.deleteProject(where(), wrong) }.isFailure)
        }
        assertTrue(loose.exists() && projects.exists())
        // A folder that is no project of ours is left alone.
        val foreign = folder.newFolder("photos").also { File(it, "a.jpg").writeText("a") }
        assertEquals(Freed(0, 0), storage.deleteProject(where(), foreign))
        assertTrue(foreign.exists())
    }

    @Test fun namesAreReadHoweverTheyAreWritten() {
        fun of(text: String) = Mentions().apply { assertTrue(read(text.byteInputStream())) }
        assertTrue(of("""["C:\\media\\my \"clip\".mp4"]""").has("my \"clip\".mp4"))
        assertTrue(of("""["/m/\u0432\u0438\u0434\u0435\u043e.mp4"]""").has("видео.mp4"))
        assertTrue(of("""["/m/видео.mp4"]""").has("видео.mp4"))
        assertTrue(of("""["file:///m/1734900000001-%D0%B2.mp4"]""").has("1734900000001-в.mp4"))
        assertFalse(of("""["/m/1734900000002-в.mp4"]""").has("1734900000001-в.mp4"))
        // Longer than one read, so a name falls across two.
        val long = "{\"a\":\"${"x".repeat(65_520)}\",\"path\":\"/media/1734900000003-long name.mp4\"}"
        assertTrue("/media/1734900000003-long name.mp4" in of(long).paths)
    }
}
