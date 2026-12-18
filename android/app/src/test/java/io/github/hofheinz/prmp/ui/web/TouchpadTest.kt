package io.github.hofheinz.prmp.ui.web

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchpadTest {
    @Test
    fun clicksKeepTheirPlaceAmongMoves() {
        val pad = PadSender()
        pad.show()
        pad.move(0.01f, 0.02f)
        pad.move(0.01f, 0.02f)
        pad.button(PadButton.CLICK)
        pad.move(0.1f, 0f)
        pad.scroll(0f, 10f)
        pad.scroll(0f, 10f)
        // The moves before the click as one, the click, the move after it,
        // the scrolling as one.
        assertFalse(pad.take()!!.click)
        assertTrue(pad.take()!!.click)
        assertFalse(pad.take()!!.click)
        assertFalse(pad.take()!!.click)
        assertNull(pad.take())
    }

    @Test
    fun dragPressesAndReleases() {
        val pad = PadSender()
        pad.button(PadButton.DOWN)
        pad.move(0.1f, 0f)
        pad.button(PadButton.UP)
        // Only the release answers with the field it lands in.
        assertEquals(listOf(false, false, true), List(3) { pad.take()!!.click })
        assertNull(pad.take())
    }

    @Test
    fun fastStrokesGoFurther() {
        val slow = padGain(1f, 20, 400f)
        val fast = padGain(40f, 20, 400f)
        assertEquals(0.6f / 400f, slow, 1e-6f)
        assertEquals(3.5f * slow, fast, 1e-6f)
        // A slow stroke across the pad: 0.6 widths of the page.
        assertEquals(0.6f, 400f * slow, 1e-4f)
    }
}
