package io.github.hofheinz.prmp.ui.lights

import io.github.hofheinz.prmp.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LightControlsTest {
    @Test
    fun coloursHaveHueAndSaturation() {
        fun of(hex: String) = hexColor(hex)!!.hueAndSaturation()
        assertEquals(0f, of("#ff0000").first, 0.5f)
        assertEquals(120f, of("#00ff00").first, 0.5f)
        assertEquals(240f, of("#0000ff").first, 0.5f)
        // Between blue and red it goes on to 360.
        assertEquals(300f, of("#ff00ff").first, 0.5f)
        assertEquals(1f, of("#00d0ff").second, 0.01f)
        assertEquals(0.5f, of("#ff8080").second, 0.01f)
        assertEquals(0f to 0f, of("#000000"))
        assertEquals(0f to 0f, of("#ffffff"))
        assertNull(hexColor("none"))
        assertNull(hexColor(null))
    }

    @Test
    fun coloursHaveNames() {
        assertEquals(R.string.colour_red, colorName("#ff2a00"))
        assertEquals(R.string.palette_orange, colorName(FIRST_COLOR))
        assertEquals(R.string.palette_green, colorName("#2e7d32"))
        assertEquals(R.string.colour_turquoise, colorName("#00d0ff"))
        assertEquals(R.string.palette_blue, colorName("#0040ff"))
        assertEquals(R.string.colour_pink, colorName("#ff00c8"))
        assertEquals(R.string.light_white, colorName("#fff4e5"))
    }

    @Test
    fun namesThePlayerTakes() {
        assertTrue(isLightName("Sofa"))
        assertTrue(isLightName("Küche 2"))
        for (n in listOf("", "a/b", "a+b", "a#b", "0x01", "x".repeat(65))) assertFalse(n, isLightName(n))
    }
}
