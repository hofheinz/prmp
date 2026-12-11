package io.github.hofheinz.prmp.ui.theme

import io.github.hofheinz.prmp.data.Palette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/** The fixed palettes: tones of one hue, and readable text on every colour. */
class TonesTest {
    private fun luminance(argb: Int): Double {
        fun lin(c: Int): Double {
            val v = c / 255.0
            return if (v <= 0.04045) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
        }
        return 0.2126 * lin(argb shr 16 and 0xFF) + 0.7152 * lin(argb shr 8 and 0xFF) + 0.0722 * lin(argb and 0xFF)
    }

    private fun contrast(a: Int, b: Int): Double {
        val la = luminance(a)
        val lb = luminance(b)
        return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
    }

    @Test
    fun tonesKeepTheirHue() {
        for (hue in listOf(10.0, 95.0, 150.0, 250.0, 300.0)) {
            for (tone in listOf(30.0, 50.0, 80.0)) {
                val (h, _) = Tones.hueChroma(Tones.of(hue, 30.0, tone))
                val d = abs(h - hue).let { min(it, 360 - it) }
                assertTrue("hue $hue tone $tone: $h", d < 3)
            }
        }
        assertEquals(0xFF000000.toInt(), Tones.of(120.0, 50.0, 0.0))
        assertEquals(0xFFFFFFFF.toInt(), Tones.of(120.0, 50.0, 100.0))
        // Lighter tones are lighter.
        assertTrue(luminance(Tones.of(250.0, 60.0, 40.0)) < luminance(Tones.of(250.0, 60.0, 90.0)))
    }

    @Test
    fun textIsReadableOnEveryPalette() {
        for (p in Palette.entries) {
            for (dark in listOf(false, true)) {
                val s = SeedScheme(p.seed(), dark)
                val what = "$p ${if (dark) "dark" else "light"}"
                assertTrue(what, contrast(s.primary, s.onPrimary) >= 4.5)
                assertTrue(what, contrast(s.primaryContainer, s.onPrimaryContainer) >= 4.5)
                assertTrue(what, contrast(s.secondaryContainer, s.onSecondaryContainer) >= 4.5)
                assertTrue(what, contrast(s.tertiaryContainer, s.onTertiaryContainer) >= 4.5)
                assertTrue(what, contrast(s.background, s.onBackground) >= 7)
                assertTrue(what, contrast(s.surfaceContainerHighest, s.onSurfaceVariant) >= 4.5)
                assertTrue(what, contrast(s.background, s.primary) >= 3)
                println(
                    "SWATCH $p $dark " + listOf(
                        s.primary, s.onPrimary, s.primaryContainer, s.onPrimaryContainer, s.secondaryContainer,
                        s.tertiaryContainer, s.background, s.surfaceContainer, s.surfaceContainerHighest, s.onBackground,
                    ).joinToString(" ") { "%08X".format(it) },
                )
            }
        }
    }
}
