package io.github.hofheinz.prmp.ui.videos

import io.github.hofheinz.prmp.api.Video
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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
        assertEquals(listOf("id:1", "tt0112178", "id:2", "title:Other show"), g.map { it.key })
        val voyager = g[1]
        assertTrue(voyager.series)
        assertEquals(listOf(4L, 5L), voyager.discs.map { it.id })
        assertEquals(listOf(2), voyager.seasons)
    }

    @Test
    fun discsAndCopiesOfAFilmBecomeOneEntry() {
        val vs = listOf(
            // Two Blu-rays of one film, and the same film on DVD.
            Video(1, path = "LotR/disc2.iso", kind = "bluray", title = "The Fellowship", imdb = "tt0120737", disc = 2),
            Video(2, path = "LotR/dvd.iso", kind = "dvd", title = "The Fellowship", imdb = "tt0120737"),
            Video(3, path = "LotR/disc1.iso", kind = "bluray", title = "The Fellowship", imdb = "tt0120737", disc = 1),
            // The same film twice, without an IMDb ID: by title and year.
            Video(4, path = "Heat.iso", kind = "dvd", title = "Heat", year = 1995),
            Video(5, path = "Heat (2).iso", kind = "dvd", title = "heat", year = 1995),
            // Same title, other year: another film.
            Video(6, path = "Heat 1986.mkv", title = "Heat", year = 1986),
            // No year, no ID: alone even with the same title.
            Video(7, path = "a/Brazil.mkv", title = "Brazil"),
            Video(8, path = "b/Brazil.mkv", title = "Brazil"),
        )
        val g = groupVideos(vs)
        assertEquals(listOf("tt0120737", "film:heat|1995", "film:heat|1986", "id:7", "id:8"), g.map { it.key })
        val lotr = g[0]
        assertFalse(lotr.series)
        // Blu-ray before DVD, by disc.
        assertEquals(listOf(3L, 1L, 2L), lotr.discs.map { it.id })
        assertEquals(listOf("bluray", "dvd"), lotr.kinds)
        assertEquals(listOf(5L, 4L), g[1].discs.map { it.id })
    }

    @Test
    fun discsOfSeveralSeasonsStandBetweenTheirSeasons() {
        // S5D3, S5+6D1, S5+6D2, S6D1 (shuffled), all of one series.
        val vs = listOf(
            Video(1, path = "S6D1.iso", kind = "dvd", title = "Show", imdb = "tt1", series = true, season = 6, disc = 1),
            Video(2, path = "S5+6D2.iso", kind = "dvd", title = "Show", imdb = "tt1", series = true, season = 5, lastSeason = 6, disc = 2),
            Video(3, path = "S5D3.iso", kind = "dvd", title = "Show", imdb = "tt1", series = true, season = 5, disc = 3),
            Video(4, path = "S5+6D1.iso", kind = "dvd", title = "Show", imdb = "tt1", series = true, season = 5, lastSeason = 6, disc = 1),
        )
        val g = groupVideos(vs).single()
        assertEquals(listOf(3L, 4L, 2L, 1L), g.discs.map { it.id })
        assertEquals(listOf(5, 6), g.seasons)
    }

    @Test
    fun goesOnWithTheNextDisc() {
        fun disc(n: Int, watched: Boolean = false, resume: Long? = null) =
            Video(n.toLong(), title = "Show", imdb = "tt1", series = true, season = 1, disc = n, watched = watched, resumeMs = resume)
        fun next(vararg discs: Video) = VideoEntry(discs.toList()).next.id
        assertEquals(1L, next(disc(1), disc(2)))
        // The one that was left, not an earlier one.
        assertEquals(2L, next(disc(1, resume = 5), disc(2, resume = 7), disc(3)))
        assertEquals(3L, next(disc(1, watched = true), disc(2, watched = true), disc(3)))
        // All seen: from the first again.
        assertEquals(1L, next(disc(1, watched = true), disc(2, watched = true)))
        // A copy does not follow the other.
        val copies = listOf(Video(1, title = "Heat", year = 1995, watched = true), Video(2, title = "Heat", year = 1995))
        assertEquals(1L, VideoEntry(copies).next.id)
    }

    @Test
    fun shareSeen() {
        assertEquals(0.25f, seenShare(30_000, 120_000))
        assertEquals(1f, seenShare(130_000, 120_000))
        assertNull(seenShare(30_000, null))
        assertNull(seenShare(null, 120_000))
        assertNull(seenShare(30_000, 0))
    }
}
