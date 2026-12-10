package io.github.hofheinz.prmp.ui.tv

import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RecordStateTest {
    private val news = Programme(start = 1000, stop = 2800, title = "News")
    private val film = Programme(start = 2800, stop = 9000, title = "Film")

    @Test
    fun plannedProgrammeIsFound() {
        val rs = listOf(Recording(1, channelId = 7, start = 2800, stop = 9000, state = "scheduled"))
        assertEquals(1L, rs.of(7, film)?.id)
        assertNull(rs.of(7, news))
        assertNull(rs.of(8, film))
    }

    @Test
    fun programmeOnAirIsRecordedFromWhenAsked() {
        // The player starts it at the moment of the request, not at the programme's start.
        val rs = listOf(Recording(2, channelId = 7, start = 1900, stop = 2800, state = "recording"))
        assertEquals(2L, rs.of(7, news)?.id)
        assertNull(rs.of(7, film))
    }

    @Test
    fun finishedRecordingsDoNotCount() {
        val rs = listOf(
            Recording(3, channelId = 7, start = 1000, stop = 2800, state = "done"),
            Recording(4, channelId = 7, start = 2800, stop = 9000, state = "failed"),
        )
        assertNull(rs.of(7, news))
        assertNull(rs.of(7, film))
        assertNull(rs.onAir(7, 2000))
    }

    @Test
    fun withoutGuideTheRecordingOnAirCounts() {
        val rs = listOf(Recording(5, channelId = 7, start = 1000, stop = 4600, state = "recording"))
        assertEquals(5L, rs.onAir(7, 2000)?.id)
        assertNull(rs.onAir(7, 5000))
        assertNull(rs.onAir(9, 2000))
    }
}
