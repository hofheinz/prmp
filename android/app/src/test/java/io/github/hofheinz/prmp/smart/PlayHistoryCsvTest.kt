package io.github.hofheinz.prmp.smart

import org.junit.Assert.assertEquals
import org.junit.Test

class PlayHistoryCsvTest {
    private fun play(title: String, artist: String) = Play(
        startedAt = 0, key = "path:a.flac", trackId = 1, title = title, artist = artist, album = "Al",
        albumId = "al1", genre = null, year = 1994, durationMs = 200_000, playedMs = 200_000,
        outcome = Outcome.FINISHED,
    )

    @Test
    fun textsThatLookLikeFormulasStayText() {
        val lines = PlayHistory.toCsv(listOf(play("=HYPERLINK(\"x\")", "+44"), play("Plain, \"quoted\"", "-ism"))).split("\r\n")
        assertEquals("1970-01-01T00:00:00Z,\"'=HYPERLINK(\"\"x\"\")\",'+44,Al,,1994,200,200,finished,path:a.flac,al1", lines[1])
        assertEquals("1970-01-01T00:00:00Z,\"Plain, \"\"quoted\"\"\",'-ism,Al,,1994,200,200,finished,path:a.flac,al1", lines[2])
    }
}
