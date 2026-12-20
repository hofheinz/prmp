package io.github.hofheinz.prmp.ui.tv

import io.github.hofheinz.prmp.api.TeletextRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TeletextTest {
    @Test
    fun pageNumbersUnderATap() {
        val text = "Wetter 171  Sport 200  Tel. 0800 1234"
        assertEquals(171, ttxPageAt(text, 7))
        assertEquals(171, ttxPageAt(text, 10))
        assertEquals(200, ttxPageAt(text, 18))
        assertNull(ttxPageAt(text, 2))
        // Four digits and numbers outside 100–899 are no pages.
        assertNull(ttxPageAt(text, 30))
        assertNull(ttxPageAt("Seite 999", 7))
    }

    @Test
    fun cellsAndMosaics() {
        val row = TeletextRow(text = "A\uE21F\uE241", fg = "13", bg = "4", flags = "08")
        val cells = row.cells()
        assertEquals(TTX_COLUMNS, cells.size)
        assertEquals(TtxCell('A', 1, 4, 0), cells[0])
        assertEquals(TtxCell('\uE21F', 3, 0, TTX_CONCEAL), cells[1])
        assertEquals(TtxCell(' ', 7, 0, 0), cells[39])
        assertEquals(0x1F to false, ttxMosaic(cells[1].ch))
        assertEquals(0x01 to true, ttxMosaic(cells[2].ch))
        assertNull(ttxMosaic('A'))
    }
}
