package io.github.hofheinz.prmp.ui.tv

import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RecordStateTest {
    private val news = Programme(start = 1000, stop = 2800, title = "News")
    private val film = Programme(start = 2800, stop = 9000, title = "Film")
    private val guide = listOf(news, film)

    @Test
    fun plannedProgrammeIsFound() {
        val rs = listOf(Recording(1, channelId = 7, start = 2800, stop = 9000, state = "scheduled"))
        assertEquals(1L, rs.of(7, film, guide)?.id)
        assertNull(rs.of(7, news, guide))
        assertNull(rs.of(8, film, guide))
    }

    @Test
    fun programmeOnAirIsRecordedFromWhenAsked() {
        // The player starts it at the moment of the request, not at the programme's start.
        val rs = listOf(Recording(2, channelId = 7, start = 1900, stop = 2800, state = "recording"))
        assertEquals(2L, rs.of(7, news, guide)?.id)
        assertNull(rs.of(7, film, guide))
    }

    @Test
    fun finishedRecordingsDoNotCount() {
        val rs = listOf(
            Recording(3, channelId = 7, start = 1000, stop = 2800, state = "done"),
            Recording(4, channelId = 7, start = 2800, stop = 9000, state = "failed"),
        )
        assertNull(rs.of(7, news, guide))
        assertNull(rs.of(7, film, guide))
        assertNull(rs.onAir(7, 2000))
    }

    @Test
    fun withoutGuideTheRecordingOnAirCounts() {
        val rs = listOf(Recording(5, channelId = 7, start = 1000, stop = 4600, state = "recording"))
        assertEquals(5L, rs.onAir(7, 2000)?.id)
        assertNull(rs.onAir(7, 5000))
        assertNull(rs.onAir(9, 2000))
    }

    @Test
    fun anEntryOverlappingTheNextShowsNotItsRecording() {
        // The guide holds "News; then Film" from 2000 to the film's end as well.
        val both = Programme(start = 2000, stop = 9000, title = "News; then Film")
        val guide = listOf(news, both, film)
        val rs = listOf(Recording(3, channelId = 7, title = "Film", start = 2800, stop = 9000, state = "scheduled"))
        assertEquals(3L, rs.of(7, film, guide)?.id)
        assertNull(rs.of(7, both, guide))
        // Recorded on air from the overlapping entry: its title says which.
        val onAir = listOf(Recording(4, channelId = 7, title = "News; then Film", start = 3000, stop = 9000, state = "recording"))
        assertEquals(4L, onAir.of(7, both, guide)?.id)
        assertNull(onAir.of(7, film, guide))
        // Without a matching title: the one that starts last.
        val other = listOf(Recording(5, channelId = 7, title = "Something", start = 3000, stop = 9000, state = "recording"))
        assertEquals(5L, other.of(7, film, guide)?.id)
        assertNull(other.of(7, both, guide))
    }
}
