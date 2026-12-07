package io.github.hofheinz.prmp.ui.videos

import io.github.hofheinz.prmp.api.Video
import org.junit.Assert.assertEquals
import org.junit.Test

class GroupVideosTest {
    @Test
    fun discsOfASeriesBecomeOneEntry() {
        val vs = listOf(
            Video(1, title = "Alien"),
            Video(5, title = "Voyager", imdb = "tt0112178", series = true, season = 2, disc = 3),
            Video(2, title = "Brazil"),
            Video(4, title = "Voyager", imdb = "tt0112178", series = true, season = 2, disc = 1),
            Video(6, title = "Other show", series = true, season = 1, disc = 1),
        )
        val g = groupVideos(vs)
        assertEquals(listOf("v1", "stt0112178", "v2", "stitle:Other show"), g.map { it.key })
        val voyager = g[1] as VideoEntry.Series
        assertEquals(listOf(4L, 5L), voyager.discs.map { it.id })
        assertEquals(listOf(2), voyager.seasons)
    }
}
