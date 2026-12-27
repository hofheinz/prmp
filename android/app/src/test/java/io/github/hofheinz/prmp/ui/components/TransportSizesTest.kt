package io.github.hofheinz.prmp.ui.components

import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.data.NowLayout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TransportSizesTest {
    @Test
    fun everyButtonIsATouchTarget() {
        for (z in listOf(TransportSizes.Roomy, TransportSizes.Compact)) {
            for (d in listOf(z.play, z.stop, z.skip, z.other)) assertTrue(d >= 48.dp)
            assertTrue(z.stop > z.skip && z.play > z.stop)
        }
    }

    @Test
    fun theMainRowFitsInOneLine() {
        val main = listOf(NowLayout.DEFAULT.rows[0])
        // 360 dp phone, 24 dp margins: 312 dp.
        assertEquals(TransportSizes.Roomy, TransportSizes.forRows(312.dp, main) { 0.dp })
        // 320 dp phone, 24 dp margins: 272 dp.
        assertEquals(TransportSizes.Compact, TransportSizes.forRows(272.dp, main) { 0.dp })
    }

    @Test
    fun theSecondRowOfMusicFitsOnAPhone() {
        // Favourite, stop, info, lyrics, TV off (the last channel is live TV's) on a 360 dp phone.
        val row = NowLayout.DEFAULT.rows[1] - NowButton.LAST_CHANNEL - NowButton.INFO_PAGE
        assertEquals(TransportSizes.Roomy, TransportSizes.forRows(312.dp, listOf(row)) { 0.dp })
        // With information pages set up, a little smaller, but still touch targets.
        val z = TransportSizes.forRows(312.dp, listOf(NowLayout.DEFAULT.rows[1] - NowButton.LAST_CHANNEL)) { 0.dp }
        assertTrue("${z.other}", z.other >= 40.dp)
    }

    @Test
    fun aVideoRowWithStopNextToPlayFitsByShrinking() {
        // Previous, play/pause with the 10 s skips, stop, next (a video, stop
        // moved next to play/pause) on a 360 dp phone: smaller than compact.
        val row = listOf(listOf(NowButton.PREVIOUS, NowButton.PLAY_PAUSE, NowButton.STOP, NowButton.NEXT))
        val widthOf = { z: TransportSizes, b: NowButton ->
            if (b == NowButton.PLAY_PAUSE) z.play + (z.skip + z.gap) * 2 else z.width(b) { 0.dp }
        }
        val z = TransportSizes.forRows(312.dp, row, widthOf)
        val used = row[0].fold(0.dp) { w, b -> w + widthOf(z, b) } + z.gap * 3
        assertTrue(used <= 312.dp)
        assertTrue(z.play < TransportSizes.Roomy.play)
        // Roomy where there is room (a tablet).
        assertEquals(TransportSizes.Roomy, TransportSizes.forRows(600.dp, row, widthOf))
    }
}
