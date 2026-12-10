package io.github.hofheinz.prmp.ui.components

import androidx.compose.ui.unit.dp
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
        // 360 dp phone, 24 dp margins: 312 dp.
        assertEquals(TransportSizes.Roomy, TransportSizes.forWidth(312.dp))
        // 320 dp phone, 24 dp margins: 272 dp.
        val small = TransportSizes.forWidth(272.dp)
        assertEquals(TransportSizes.Compact, small)
        assertTrue(small.row <= 272.dp)
    }
}
