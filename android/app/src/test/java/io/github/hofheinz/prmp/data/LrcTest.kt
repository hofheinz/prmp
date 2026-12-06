package io.github.hofheinz.prmp.data

import org.junit.Assert.assertEquals
import org.junit.Test

class LrcTest {
    @Test
    fun parsesTimesTagsAndOffsets() {
        val lines = Lrc.parse(
            """
            [ti:Song]
            [ar:Someone]
            [00:12.30]Second
            [00:01.5]First
            [01:02.345][01:30.00]Chorus <00:01.20>word
            [00:20.00]
            Not a timed line
            """.trimIndent(),
        )
        assertEquals(
            listOf(
                LyricLine(1_500, "First"),
                LyricLine(12_300, "Second"),
                LyricLine(20_000, ""),
                LyricLine(62_345, "Chorus word"),
                LyricLine(90_000, "Chorus word"),
            ),
            lines,
        )
        // Positive offset: lyrics appear earlier.
        assertEquals(1_000, Lrc.parse("[offset:+500]\n[00:01.50]x").single().timeMs)
    }

    @Test
    fun currentLine() {
        val l = Lrc.parse("[00:01.00]a\n[00:02.00]b\n[00:03.00]c")
        assertEquals(-1, Lrc.current(l, 500))
        assertEquals(0, Lrc.current(l, 1_000))
        assertEquals(1, Lrc.current(l, 2_999))
        assertEquals(2, Lrc.current(l, 60_000))
        assertEquals("a\nb\nc", Lrc.plain("[00:01.00]a\n[00:02.00]b\n[00:03.00]c"))
    }
}
