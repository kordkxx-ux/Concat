// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.storage

import java.io.ByteArrayOutputStream
import java.io.InputStream

/**
 * The files some documents name, found without knowing any document's
 * layout: every JSON string that could be a path, and every long number.
 * A format this build does not know, or a field added later, still counts,
 * and what is found by mistake only keeps a file that could have gone.
 */
class Mentions {
    /** Whole strings with a slash in them. */
    val paths = HashSet<String>()

    /** The last part of each of [paths], and strings that look like a bare file name. */
    val names = HashSet<String>()

    /** Runs of digits as long as a time in milliseconds, which begins the name of every picked file. */
    val stamps = HashSet<String>()

    /** Whether [name], a file in the shared media folder, is named by its name or by its time stamp. */
    fun has(name: String): Boolean = name in names || stampsOf(name).any { it in stamps }

    private fun string(text: String) {
        if (text.indexOf('/') >= 0 || text.indexOf('\\') >= 0) {
            paths += text
            names += text.substring(maxOf(text.lastIndexOf('/'), text.lastIndexOf('\\')) + 1)
        } else if (text.length <= 255 && text.indexOf('.') >= 0) {
            names += text
        }
    }

    /**
     * Adds what [stream] names. True when it is one whole JSON value: a
     * document cut short may have named more than is left of it. Nothing is
     * held but the string being read, so the size does not matter.
     */
    fun read(stream: InputStream): Boolean {
        val buffer = ByteArray(1 shl 16)
        val word = ByteArrayOutputStream()
        val digits = StringBuilder()
        var inside = false
        var escaped = false
        var escapes = false
        var tooLong = false
        var depth = 0
        var begun = false
        var broken = false
        while (true) {
            val count = stream.read(buffer)
            if (count < 0) break
            for (i in 0 until count) {
                val byte = buffer[i].toInt()
                if (byte in DIGITS) {
                    if (digits.length < 64) digits.append(byte.toChar())
                } else if (digits.isNotEmpty()) {
                    if (digits.length >= STAMP) stamps += digits.toString()
                    digits.setLength(0)
                }
                if (inside) {
                    if (!escaped && byte == QUOTE) {
                        inside = false
                        if (!tooLong) string(word.toString("UTF-8").let { if (escapes) unescape(it) else it })
                        continue
                    }
                    escaped = !escaped && byte == BACKSLASH
                    escapes = escapes || escaped
                    if (word.size() < LONGEST) word.write(byte) else tooLong = true
                    continue
                }
                when (byte) {
                    QUOTE -> {
                        inside = true
                        escaped = false
                        escapes = false
                        tooLong = false
                        word.reset()
                        if (depth == 0) broken = true
                    }
                    '{'.code, '['.code -> {
                        if (depth == 0 && begun) broken = true
                        begun = true
                        depth++
                    }
                    '}'.code, ']'.code -> if (--depth < 0) broken = true
                    ' '.code, '\n'.code, '\r'.code, '\t'.code -> Unit
                    else -> if (depth <= 0) broken = true
                }
            }
        }
        if (digits.length >= STAMP) stamps += digits.toString()
        return begun && depth == 0 && !inside && !broken
    }

    companion object {
        private const val QUOTE = '"'.code
        private const val BACKSLASH = '\\'.code
        private val DIGITS = '0'.code..'9'.code
        private const val STAMP = 12

        /** Past any path a phone can hold: captions and pictures written into a document are not paths. */
        private const val LONGEST = 16 * 1024

        private val RUNS = Regex("[0-9]{$STAMP,}")

        fun stampsOf(name: String): List<String> = RUNS.findAll(name).map { it.value }.toList()

        private fun unescape(text: String): String {
            val out = StringBuilder(text.length)
            var i = 0
            while (i < text.length) {
                val c = text[i++]
                if (c != '\\' || i >= text.length) {
                    out.append(c)
                    continue
                }
                when (val kind = text[i++]) {
                    'n' -> out.append('\n')
                    't' -> out.append('\t')
                    'r' -> out.append('\r')
                    'b' -> out.append('\b')
                    'f' -> out.append('\u000c')
                    'u' -> {
                        val code = if (i + 4 <= text.length) text.substring(i, i + 4).toIntOrNull(16) else null
                        if (code != null) {
                            out.append(code.toChar())
                            i += 4
                        }
                    }
                    else -> out.append(kind)
                }
            }
            return out.toString()
        }
    }
}
