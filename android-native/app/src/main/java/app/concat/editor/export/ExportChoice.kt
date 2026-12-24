// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.export

import android.content.SharedPreferences
import androidx.annotation.StringRes
import app.concat.editor.R
import kotlin.math.roundToInt
import org.json.JSONObject

/** How a file comes out: smaller and quicker, the recommended default, or finer and bigger. */
enum class ExportQuality(val crf: Int, val preset: String, @StringRes val label: Int) {
    Smaller(24, "veryfast", R.string.phoneExport_smaller),
    Recommended(20, "medium", R.string.phoneExport_recommended),
    Higher(17, "slow", R.string.phoneExport_higher),
}

/** What is written: a video, a looping picture, or the one frame at the playhead. */
enum class ExportKind(val extension: String, val mime: String) {
    Video("mp4", "video/mp4"),
    Gif("gif", "image/gif"),
    Frame("png", "image/png"),
}

/** Where a video is meant to go: `export.targets`' ids, and their names. The engine settles the rest. */
enum class ExportTarget(val id: String, val title: String) {
    TikTok("tiktok", "TikTok"),
    Reels("reels", "Reels"),
    Shorts("shorts", "Shorts"),
}

/** The codecs a phone may have, by the engine's names. */
enum class ExportCodec(val id: String, val title: String, @StringRes val hint: Int) {
    H264("h264", "H.264", R.string.export_playsEverywhere),
    Hevc("hevc", "HEVC", R.string.export_halfTheSize),
    Av1("av1", "AV1", R.string.export_smallest),
}

/** The short sides the sheet offers, and the names it gives them. */
val EXPORT_SIDES = listOf(480 to "480p", 720 to "720p", 1080 to "1080p", 1440 to "2K", 2160 to "4K")

/** The frame rates the sheet offers besides the timeline's own. */
val EXPORT_RATES = listOf(24, 25, 30, 50, 60)

val GIF_SIDES = listOf(320, 480, 720)
val GIF_RATES = listOf(10, 15, 25)

/** The bitrates of one's own, in Mb/s. */
val EXPORT_MBPS = 1f..60f

/**
 * What the export sheet chose, kept between exports: the short side of the
 * frame (the timeline's shape kept), the frame rate (null for the timeline's
 * own) and the quality of a video of one's own; and beside them what else
 * there is to choose.
 */
data class ExportChoice(
    val shortSide: Int,
    val fps: Int?,
    val quality: ExportQuality,
    val kind: ExportKind = ExportKind.Video,
    /** Null for settings of one's own. */
    val target: ExportTarget? = null,
    val codec: ExportCodec = ExportCodec.H264,
    /** An average bitrate in place of [quality], in Mb/s. */
    val mbps: Int? = null,
    val gifSide: Int = 480,
    val gifFps: Int = 15,
) {
    /**
     * This as concat-api's `ExportSpec`, for a timeline of [width] x
     * [height]. [span] is the stretch of it in seconds, or all of it; a
     * frame is the one at [at].
     *
     * Always standard range: no phone's encoder is given ten bits. And
     * always with leave to fall back on H.264, which every phone writes.
     */
    fun spec(output: String, width: Int, height: Int, span: ClosedFloatingPointRange<Double>?, at: Double): JSONObject {
        val spec = JSONObject().put("output", output).put("hdr", false).put("queue", true)
        fun size(short: Int) {
            val (w, h) = sized(width, height, short)
            spec.put("width", w).put("height", h)
        }
        when (kind) {
            ExportKind.Video -> {
                spec.put("codec", codec.id).put("fallback", true)
                if (target != null) {
                    spec.put("target", target.id).put("preset", ExportQuality.Recommended.preset)
                } else {
                    size(shortSide)
                    if (fps != null) spec.put("rateNum", fps).put("rateDen", 1)
                    spec.put("preset", quality.preset)
                    if (mbps != null) spec.put("bitrateKbps", mbps * 1000) else spec.put("crf", quality.crf)
                }
            }
            ExportKind.Gif -> {
                spec.put("codec", "gif").put("rateNum", gifFps).put("rateDen", 1)
                size(gifSide)
            }
            ExportKind.Frame -> spec.put("codec", "png").put("from", at.coerceAtLeast(0.0))
        }
        if (span != null && kind != ExportKind.Frame) spec.put("from", span.start).put("to", span.endInclusive)
        return spec
    }

    fun keep(prefs: SharedPreferences) = prefs.edit()
        .putInt("side", shortSide).putInt("fps", fps ?: 0).putString("quality", quality.name)
        .putString("kind", kind.name).putString("target", target?.name).putString("codec", codec.name)
        .putInt("mbps", mbps ?: 0).putInt("gifSide", gifSide).putInt("gifFps", gifFps)
        .apply()

    companion object {
        fun kept(prefs: SharedPreferences): ExportChoice {
            fun <T : Enum<T>> named(key: String, all: List<T>): T? = prefs.getString(key, null)?.let { name -> all.firstOrNull { it.name == name } }
            return ExportChoice(
                shortSide = prefs.getInt("side", 1080).takeIf { side -> EXPORT_SIDES.any { it.first == side } } ?: 1080,
                fps = prefs.getInt("fps", 0).takeIf { it in EXPORT_RATES },
                quality = named("quality", ExportQuality.entries) ?: ExportQuality.Recommended,
                kind = named("kind", ExportKind.entries) ?: ExportKind.Video,
                target = named("target", ExportTarget.entries),
                codec = named("codec", ExportCodec.entries) ?: ExportCodec.H264,
                mbps = prefs.getInt("mbps", 0).takeIf { it > 0 }?.coerceIn(EXPORT_MBPS.start.roundToInt(), EXPORT_MBPS.endInclusive.roundToInt()),
                gifSide = prefs.getInt("gifSide", 480).takeIf { it in GIF_SIDES } ?: 480,
                gifFps = prefs.getInt("gifFps", 15).takeIf { it in GIF_RATES } ?: 15,
            )
        }

        /** The timeline's shape with its short side at [short], both even. */
        fun sized(width: Int, height: Int, short: Int): Pair<Int, Int> {
            if (width <= 0 || height <= 0) return 1080 to 1920
            val scale = short.toDouble() / minOf(width, height)
            fun even(v: Double) = (Math.round(v / 2) * 2).toInt().coerceAtLeast(2)
            return even(width * scale) to even(height * scale)
        }
    }
}
