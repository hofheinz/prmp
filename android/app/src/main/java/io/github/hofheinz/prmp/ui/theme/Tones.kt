package io.github.hofheinz.prmp.ui.theme

import kotlin.math.atan2
import kotlin.math.cbrt
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Colours of one hue at a given lightness ("tone" 0 = black … 100 = white),
 * like Material's tonal palettes: CIE L*C*h, with the chroma lowered where
 * the colour would not fit into sRGB. Colours are ARGB integers.
 */
internal object Tones {
    private const val XN = 0.95047
    private const val ZN = 1.08883

    /** Hue (degrees) and chroma of [argb]. */
    fun hueChroma(argb: Int): Pair<Double, Double> {
        fun lin(c: Int): Double {
            val v = c / 255.0
            return if (v <= 0.04045) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
        }
        val r = lin(argb shr 16 and 0xFF)
        val g = lin(argb shr 8 and 0xFF)
        val b = lin(argb and 0xFF)
        val x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / XN
        val y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b
        val z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / ZN
        fun f(t: Double) = if (t > 216.0 / 24389) cbrt(t) else (24389.0 / 27 * t + 16) / 116
        val a = 500 * (f(x) - f(y))
        val bb = 200 * (f(y) - f(z))
        val h = Math.toDegrees(atan2(bb, a)).let { if (it < 0) it + 360 else it }
        return h to sqrt(a * a + bb * bb)
    }

    /** The colour of [hue] and (at most) [chroma] at [tone]. */
    fun of(hue: Double, chroma: Double, tone: Double): Int {
        if (tone <= 0.0) return 0xFF000000.toInt()
        if (tone >= 100.0) return 0xFFFFFFFF.toInt()
        // Largest chroma up to the wanted one that fits.
        rgb(hue, chroma, tone)?.let { return it }
        var lo = 0.0
        var hi = chroma
        repeat(20) {
            val mid = (lo + hi) / 2
            if (rgb(hue, mid, tone) != null) lo = mid else hi = mid
        }
        return rgb(hue, lo, tone) ?: rgb(hue, 0.0, tone)!!
    }

    /** sRGB of L*C*h, or null outside sRGB. */
    private fun rgb(hue: Double, chroma: Double, tone: Double): Int? {
        val h = Math.toRadians(hue)
        val a = chroma * cos(h)
        val b = chroma * sin(h)
        val fy = (tone + 16) / 116
        val fx = fy + a / 500
        val fz = fy - b / 200
        fun inv(t: Double) = if (t * t * t > 216.0 / 24389) t * t * t else (116 * t - 16) / (24389.0 / 27)
        val x = XN * inv(fx)
        val y = inv(fy)
        val z = ZN * inv(fz)
        val lin = doubleArrayOf(
            3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
            -0.9692660 * x + 1.8760108 * y + 0.0415560 * z,
            0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
        )
        var out = 0xFF000000.toInt()
        for ((i, c) in lin.withIndex()) {
            if (c < -0.0001 || c > 1.0001) return null
            val v = c.coerceIn(0.0, 1.0)
            val s = if (v <= 0.0031308) 12.92 * v else 1.055 * v.pow(1 / 2.4) - 0.055
            out = out or ((s * 255 + 0.5).toInt().coerceIn(0, 255) shl (16 - 8 * i))
        }
        return out
    }
}

/**
 * The colour roles of a light or dark scheme grown from one [seed] colour
 * (the tones Material uses for its schemes). Error colours stay Material's.
 */
internal class SeedScheme(seed: Int, val dark: Boolean) {
    private val hue = Tones.hueChroma(seed).first
    private val chroma = 48.0

    private fun p(t: Int) = Tones.of(hue, chroma, t.toDouble())
    private fun s(t: Int) = Tones.of(hue, 16.0, t.toDouble())
    private fun t(t: Int) = Tones.of((hue + 60) % 360, 24.0, t.toDouble())
    private fun n(t: Int) = Tones.of(hue, 4.0, t.toDouble())
    private fun nv(t: Int) = Tones.of(hue, 8.0, t.toDouble())

    /** Light tone [l] or dark tone [d]. */
    private fun pick(tones: (Int) -> Int, l: Int, d: Int) = tones(if (dark) d else l)

    val primary = pick(::p, 40, 80)
    val onPrimary = pick(::p, 100, 20)
    val primaryContainer = pick(::p, 90, 30)
    val onPrimaryContainer = pick(::p, 10, 90)
    val inversePrimary = pick(::p, 80, 40)
    val secondary = pick(::s, 40, 80)
    val onSecondary = pick(::s, 100, 20)
    val secondaryContainer = pick(::s, 90, 30)
    val onSecondaryContainer = pick(::s, 10, 90)
    val tertiary = pick(::t, 40, 80)
    val onTertiary = pick(::t, 100, 20)
    val tertiaryContainer = pick(::t, 90, 30)
    val onTertiaryContainer = pick(::t, 10, 90)
    val background = pick(::n, 98, 6)
    val onBackground = pick(::n, 10, 90)
    val surfaceVariant = pick(::nv, 90, 30)
    val onSurfaceVariant = pick(::nv, 30, 80)
    val inverseSurface = pick(::n, 20, 90)
    val inverseOnSurface = pick(::n, 95, 20)
    val outline = pick(::nv, 50, 60)
    val outlineVariant = pick(::nv, 80, 30)
    val surfaceDim = pick(::n, 87, 6)
    val surfaceBright = pick(::n, 98, 24)
    val surfaceContainerLowest = pick(::n, 100, 4)
    val surfaceContainerLow = pick(::n, 96, 10)
    val surfaceContainer = pick(::n, 94, 12)
    val surfaceContainerHigh = pick(::n, 92, 17)
    val surfaceContainerHighest = pick(::n, 90, 22)
}
