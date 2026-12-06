package io.github.hofheinz.prmp.data

/** One line of synced lyrics. */
data class LyricLine(val timeMs: Long, val text: String)

/**
 * A small LRC parser: `[mm:ss]`, `[mm:ss.xx]` or `[mm:ss.xxx]` time tags (one
 * or more per line), `[offset:±ms]`, other `[tag:value]` lines ignored.
 */
object Lrc {
    private val TIME = Regex("""\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]""")
    private val TAG = Regex("""^\[([a-zA-Z#]+):(.*)]\s*$""")

    fun parse(text: String): List<LyricLine> {
        var offset = 0L
        val out = ArrayList<LyricLine>()
        for (raw in text.lineSequence()) {
            val line = raw.trim().removePrefix("\uFEFF")
            if (line.isEmpty()) continue
            val tag = TAG.matchEntire(line)
            if (tag != null && !TIME.matchesAt(line, 0)) {
                if (tag.groupValues[1].equals("offset", ignoreCase = true)) {
                    offset = tag.groupValues[2].trim().removePrefix("+").toLongOrNull() ?: 0L
                }
                continue
            }
            var pos = 0
            val times = ArrayList<Long>()
            while (true) {
                val m = TIME.matchAt(line, pos) ?: break
                val (min, sec, frac) = m.destructured
                val fracMs = when (frac.length) {
                    0 -> 0L
                    1 -> frac.toLong() * 100
                    2 -> frac.toLong() * 10
                    else -> frac.toLong()
                }
                times += (min.toLong() * 60 + sec.toLong()) * 1000 + fracMs
                pos = m.range.last + 1
            }
            if (times.isEmpty()) continue
            // Word-level ("enhanced") tags like <00:01.20> are dropped.
            val words = line.substring(pos).replace(Regex("""<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>"""), "").trim()
            // LRC's [offset] is positive when lyrics should appear earlier.
            for (t in times) out += LyricLine((t - offset).coerceAtLeast(0), words)
        }
        out.sortBy { it.timeMs }
        return out
    }

    /** Index of the line being sung at [positionMs], or -1 before the first. */
    fun current(lines: List<LyricLine>, positionMs: Long): Int {
        var lo = 0
        var hi = lines.size - 1
        var ans = -1
        while (lo <= hi) {
            val mid = (lo + hi) ushr 1
            if (lines[mid].timeMs <= positionMs) {
                ans = mid
                lo = mid + 1
            } else {
                hi = mid - 1
            }
        }
        return ans
    }

    /** The text of synced lyrics without time tags. */
    fun plain(text: String): String = parse(text).joinToString("\n") { it.text }
}
