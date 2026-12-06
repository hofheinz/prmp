package io.github.hofheinz.prmp.smart

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

class ScoringTest {
    private val now = 1_800_000_000_000L
    private val day = Scoring.DAY

    // Artists 0..3, one album each, 25 tracks per artist.
    private val catalog = Catalog(
        version = "v",
        artists = listOf("Liked", "Skipped", "Neutral", "Other"),
        genres = listOf("Jazz", "Metal"),
        albums = (0..3).map { CatalogAlbum("al$it", "Album $it", it) },
        tracks = (0 until 100).map { i ->
            val a = i / 25
            CatalogTrack(i.toLong(), "k$i", "Track $i", a, a, if (a == 1) 1 else 0, 1970 + a * 10, 200)
        },
    )

    private fun play(i: Int, o: Outcome, daysAgo: Double) = catalog.tracks[i].let { t ->
        Play(
            startedAt = now - (daysAgo * day).toLong(), key = t.key, trackId = t.id, title = t.title,
            artist = catalog.artistOf(t), album = catalog.albumOf(t)!!.title, albumId = catalog.albumOf(t)!!.id,
            genre = catalog.genreOf(t), year = t.year, durationMs = 200_000,
            playedMs = if (o == Outcome.SKIPPED) 5_000 else 200_000, outcome = o,
        )
    }

    private val history = buildList {
        for (i in 0 until 10) add(play(i, Outcome.FINISHED, 10.0 + i))
        for (i in 25 until 35) add(play(i, Outcome.SKIPPED, 10.0 + i))
    }

    @Test
    fun affinityDecaysAndShrinks() {
        val p = Scoring.profile(history, now)
        val liked = p.artist["Liked"]!!
        assertEquals(10, liked.finished)
        assertTrue(liked.affinity() in 0.5..1.0)
        assertTrue(p.artist["Skipped"]!!.affinity() < -0.5)
        // One finished play: positive but far from certain.
        val one = Scoring.profile(listOf(play(50, Outcome.FINISHED, 0.0)), now).artist["Neutral"]!!
        assertEquals(1.0 / 2.5, one.affinity(), 1e-9)
        // A play one half-life ago counts half.
        val old = Scoring.profile(listOf(play(50, Outcome.FINISHED, 30.0)), now).artist["Neutral"]!!
        assertEquals(0.5, old.pos, 1e-9)
        assertEquals("Album 0", p.label(Facet.ALBUM, "al0"))
        assertEquals("Metal", p.label(Facet.GENRE, "metal"))
    }

    @Test
    fun explanationsNameTheReasons() {
        val p = Scoring.profile(history, now)
        val fav = FavoriteSet(artists = setOf("Liked"))
        val s = Scoring.score(catalog.tracks[12], catalog, p, fav, SmartParams(), now, explain = true)
        val kinds = s.reasons.map { it.kind }.toSet()
        assertTrue(kinds.containsAll(setOf(ReasonKind.ARTIST, ReasonKind.ALBUM, ReasonKind.FAV_ARTIST, ReasonKind.NEVER_PLAYED)))
        assertEquals(s.score, s.reasons.sumOf { it.value }, 0.06 * 12)
        val artist = s.reasons.first { it.kind == ReasonKind.ARTIST }
        assertEquals("Liked", artist.subject)
        assertEquals(10, artist.stat!!.finished)
        // A track just played gets a strong penalty.
        val recent = Scoring.profile(history + play(13, Outcome.FINISHED, 0.01), now)
        val r = Scoring.score(catalog.tracks[13], catalog, recent, fav, SmartParams(), now, explain = true)
        assertTrue(r.reasons.first { it.kind == ReasonKind.RECENT }.value < -2.0)
    }

    @Test
    fun picksFollowTheHistory() {
        val p = Scoring.profile(history, now)
        val counts = IntArray(4)
        val rnd = Random(42)
        repeat(40) {
            Scoring.pick(catalog, p, FavoriteSet(), SmartParams(adventure = 0.2, artistGap = 0), 10, now, random = rnd)
                .forEach { counts[it.track.artist]++ }
        }
        assertTrue("liked ${counts.toList()}", counts[0] > counts[2])
        assertTrue("skipped ${counts.toList()}", counts[1] < counts[2] && counts[1] < counts[3])
    }

    @Test
    fun noRepeatsExclusionsAndArtistGap() {
        val p = Scoring.profile(history, now)
        val exclude = (0L until 5L).toSet()
        val picks = Scoring.pick(catalog, p, FavoriteSet(), SmartParams(artistGap = 3), 40, now, exclude, listOf(0, 1, 2), Random(1))
        assertEquals(40, picks.size)
        assertEquals(40, picks.map { it.track.id }.toSet().size)
        assertTrue(picks.none { it.track.id in exclude })
        val artists = listOf(0, 1, 2) + picks.map { it.track.artist }
        // With four artists and a gap of three, every window of four is all different.
        artists.windowed(4).forEach { assertEquals(it.toString(), 4, it.toSet().size) }
    }

    @Test
    fun fewArtistsStillFill() {
        val picks = Scoring.pick(catalog, Profile.EMPTY, FavoriteSet(), SmartParams(artistGap = 3), 10, now, exclude = (25L until 100L).toSet())
        assertEquals(10, picks.size)
    }

    @Test
    fun preferencesOverview() {
        val p = Scoring.profile(history, now)
        val liked = Scoring.preferences(p, Facet.ARTIST)
        assertEquals("Liked", liked.single().name)
        val disliked = Scoring.preferences(p, Facet.GENRE, disliked = true)
        assertEquals("Metal", disliked.single().name)
        assertEquals(listOf("1970"), Scoring.preferences(p, Facet.DECADE).map { it.name })
        assertNotNull(p.firstPlay)
        assertNull(Profile.EMPTY.firstPlay)
    }

    @Test
    fun catalogParses() {
        val c = Catalog.parse(
            """{"version":"3-9-a-b","artists":["A","B"],"genres":["Rock"],
               "albums":[{"id":"x","title":"X","artist":1}],
               "tracks":[[7,"rec-1","Song",0,0,0,1999,215],[8,"path:a.opus","",1,0,-1,0,0]]}""",
        )!!
        assertEquals("3-9-a-b", c.version)
        assertEquals("Rock", c.genreOf(c.byId[7]!!))
        assertNull(c.genreOf(c.byId[8]!!))
        assertEquals("B", c.artistOf(c.byId[8]!!))
        assertEquals("X", c.albumOf(c.byId[7]!!)!!.title)
        assertNull(Catalog.parse("""{"version":"v","unchanged":true}"""))
    }
}
