package io.github.hofheinz.prmp.smart

import io.github.hofheinz.prmp.api.CurrentItem
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.Track
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PlayTrackerTest {
    private fun track(id: Long) = Track(
        id = id, title = "T$id", artist = "A", album = "Al", albumId = "al1",
        durationMs = 200_000, date = "1994-05-01", genre = " Rock ", path = "a/$id.opus",
        // Track 2 is on a reissue.
        originalDate = if (id == 2L) "1978" else null,
    )

    private fun st(item: Long?, pos: Long, state: PlayState = PlayState.PLAYING) = PlayerStatus(
        state = state,
        current = item?.let { CurrentItem(it, 0, track(it)) },
        positionMs = pos,
        durationMs = 200_000,
    )

    @Test
    fun finishedSkippedAndPartial() {
        val t = PlayTracker()
        assertNull(t.onStatus(st(1, 0), 0, 1_000_000))
        // Plays to the end, the next one starts by itself.
        val p1 = t.onStatus(st(2, 0), 200_000, 1_200_000)!!
        assertEquals(Outcome.FINISHED, p1.outcome)
        assertEquals(200_000, p1.playedMs)
        assertEquals("path:a/1.opus", p1.key)
        assertEquals(1994, p1.year)
        assertEquals("Rock", p1.genre)
        assertEquals(1_000_000, p1.startedAt)
        // Skipped after 10 s.
        val p2 = t.onStatus(st(3, 0), 210_000, 1_210_000)!!
        assertEquals(Outcome.SKIPPED, p2.outcome)
        assertEquals(1978, p2.year)
        assertEquals(10_000, p2.playedMs)
        // 60 s, pause for an hour (no time counted), 60 s more: 120 s of 200 = partial.
        t.onStatus(st(3, 60_000, PlayState.PAUSED), 270_000, 1_270_000)
        t.onStatus(st(3, 60_000), 3_870_000, 4_870_000)
        val p3 = t.onStatus(st(4, 0), 3_930_000, 4_930_000)!!
        assertEquals(Outcome.PARTIAL, p3.outcome)
        assertEquals(120_000, p3.playedMs)
    }

    @Test
    fun seeksCountListeningTimeNotPosition() {
        val t = PlayTracker()
        t.onStatus(st(1, 0), 0, 0)
        // 5 s in, seek to near the end, 3 s later the next track: not "finished
        // by listening", but it did reach the end.
        t.onStatus(st(1, 190_000), 5_000, 5_000)
        val p = t.onStatus(st(2, 0), 15_000, 15_000)!!
        assertEquals(15_000, p.playedMs)
        assertEquals(Outcome.FINISHED, p.outcome)
    }

    @Test
    fun ignoresBlipsAndUnknownGaps() {
        val t = PlayTracker()
        t.onStatus(st(1, 0), 0, 0)
        assertNull("under a second", t.onStatus(st(2, 0), 500, 500))
        // The app was away for an hour; what happened to track 2 is unknown.
        assertNull(t.onStatus(st(3, 0), 3_600_000, 3_600_000))
    }

    @Test
    fun connectingMidTrackCountsWhatWasPlayed() {
        val t = PlayTracker()
        t.onStatus(st(1, 150_000), 0, 0)
        val p = t.onStatus(st(2, 0), 50_000, 50_000)!!
        assertEquals(Outcome.FINISHED, p.outcome)
    }

    @Test
    fun repeatOneRecordsEachRound() {
        val t = PlayTracker()
        t.onStatus(st(1, 0), 0, 0)
        val p = t.onStatus(st(1, 0), 200_000, 200_000)!!
        assertEquals(Outcome.FINISHED, p.outcome)
        val q = t.onStatus(st(2, 0), 230_000, 230_000)!!
        assertEquals(Outcome.SKIPPED, q.outcome)
        assertEquals(30_000, q.playedMs)
    }

    @Test
    fun stoppingIsNotASkipSignalByItself() {
        val t = PlayTracker()
        assertNull(t.onStatus(st(null, 0, PlayState.STOPPED), 0, 0))
        t.onStatus(st(1, 0), 1_000, 1_000)
        t.onStatus(st(1, 100_000, PlayState.STOPPED), 101_000, 101_000)
        val p = t.onStatus(st(null, 0, PlayState.STOPPED), 200_000, 200_000)!!
        assertEquals(Outcome.PARTIAL, p.outcome)
        assertEquals(100_000, p.playedMs)
    }
}
