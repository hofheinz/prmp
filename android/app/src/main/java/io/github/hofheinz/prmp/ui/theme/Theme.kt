package io.github.hofheinz.prmp.ui.theme

import android.content.Context
import android.os.Build
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.Dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Palette
import io.github.hofheinz.prmp.data.ThemeMode
import io.github.hofheinz.prmp.data.UiPrefs
import io.github.hofheinz.prmp.data.UiScale

/**
 * Grows (or shrinks) everything, dp and sp alike, by the "Interface size"
 * setting. Text keeps Android's own font scaling (non-linear since Android
 * 14: large text grows less than small text), with the factor on top.
 */
@Composable
fun ScaledUi(scale: UiScale, content: @Composable () -> Unit) {
    val d = LocalDensity.current
    val factor = scale.factor ?: UiScale.auto(LocalConfiguration.current.smallestScreenWidthDp)
    if (factor == 1f) {
        content()
        return
    }
    val scaled = remember(d, factor) { ScaledDensity(d, factor) }
    CompositionLocalProvider(LocalDensity provides scaled, content = content)
}

/** [base] with every size times [factor]; text through [base]'s own font scaling. */
private class ScaledDensity(private val base: Density, private val factor: Float) : Density {
    override val density: Float = base.density * factor
    override val fontScale: Float = base.fontScale

    override fun TextUnit.toDp(): Dp = with(base) { this@toDp.toDp() }

    override fun Dp.toSp(): TextUnit = with(base) { this@toSp.toSp() }
}

/** Whether the app is dark, as set in Settings → Appearance. */
@Composable
fun isDark(mode: ThemeMode): Boolean = when (mode) {
    ThemeMode.SYSTEM -> isSystemInDarkTheme()
    ThemeMode.LIGHT -> false
    ThemeMode.DARK -> true
}

/** Whether this device offers colours from the wallpaper. */
val dynamicColorAvailable: Boolean get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

/** The seed colour of a fixed palette (the blue one is that of earlier versions). */
internal fun Palette.seed(): Int = when (this) {
    Palette.DYNAMIC, Palette.BLUE -> 0xFF00629B.toInt()
    Palette.GREEN -> 0xFF2E7D32.toInt()
    Palette.ORANGE -> 0xFFB86E00.toInt()
    Palette.RASPBERRY -> 0xFFAD1457.toInt()
    Palette.VIOLET -> 0xFF6750A4.toInt()
}

/** The colours for [palette], light or [dark], optionally on black. */
fun colorScheme(ctx: Context, palette: Palette, dark: Boolean, pureBlack: Boolean): ColorScheme {
    val scheme = if (palette == Palette.DYNAMIC && dynamicColorAvailable) {
        if (dark) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx)
    } else {
        fixedScheme(palette, dark)
    }
    return if (dark && pureBlack) scheme.onBlack() else scheme
}

internal fun fixedScheme(palette: Palette, dark: Boolean): ColorScheme {
    val s = SeedScheme(palette.seed(), dark)
    fun c(argb: Int) = Color(argb)
    val base = if (dark) darkColorScheme() else lightColorScheme()
    val scheme = base.copy(
        primary = c(s.primary),
        onPrimary = c(s.onPrimary),
        primaryContainer = c(s.primaryContainer),
        onPrimaryContainer = c(s.onPrimaryContainer),
        inversePrimary = c(s.inversePrimary),
        secondary = c(s.secondary),
        onSecondary = c(s.onSecondary),
        secondaryContainer = c(s.secondaryContainer),
        onSecondaryContainer = c(s.onSecondaryContainer),
        tertiary = c(s.tertiary),
        onTertiary = c(s.onTertiary),
        tertiaryContainer = c(s.tertiaryContainer),
        onTertiaryContainer = c(s.onTertiaryContainer),
        background = c(s.background),
        onBackground = c(s.onBackground),
        surface = c(s.background),
        onSurface = c(s.onBackground),
        surfaceVariant = c(s.surfaceVariant),
        onSurfaceVariant = c(s.onSurfaceVariant),
        surfaceTint = c(s.primary),
        inverseSurface = c(s.inverseSurface),
        inverseOnSurface = c(s.inverseOnSurface),
        outline = c(s.outline),
        outlineVariant = c(s.outlineVariant),
        surfaceBright = c(s.surfaceBright),
        surfaceDim = c(s.surfaceDim),
        surfaceContainer = c(s.surfaceContainer),
        surfaceContainerHigh = c(s.surfaceContainerHigh),
        surfaceContainerHighest = c(s.surfaceContainerHighest),
        surfaceContainerLow = c(s.surfaceContainerLow),
        surfaceContainerLowest = c(s.surfaceContainerLowest),
    )
    // Blue keeps the main colours of earlier versions exactly.
    if (palette != Palette.BLUE && palette != Palette.DYNAMIC) return scheme
    return if (dark) {
        scheme.copy(primary = Color(0xFF7FC8FF), secondary = Color(0xFFB7C8DA))
    } else {
        scheme.copy(primary = Color(0xFF00629B), secondary = Color(0xFF51606F))
    }
}

/** Dark colours on black: the background black, raised surfaces darker. */
private fun ColorScheme.onBlack(): ColorScheme {
    fun darker(c: Color) = lerp(c, Color.Black, 0.5f)
    return copy(
        background = Color.Black,
        surface = Color.Black,
        surfaceDim = Color.Black,
        surfaceContainerLowest = Color.Black,
        surfaceContainerLow = darker(surfaceContainerLow),
        surfaceContainer = darker(surfaceContainer),
        surfaceContainerHigh = darker(surfaceContainerHigh),
        surfaceContainerHighest = darker(surfaceContainerHighest),
        surfaceBright = darker(surfaceBright),
    )
}

/**
 * The app's theme from Settings → Appearance: light or dark, colours, and
 * how much moves ([LocalAnimations]).
 */
@Composable
fun PrmpTheme(content: @Composable () -> Unit) {
    val ctx = LocalContext.current
    val prefs: UiPrefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val dark = isDark(prefs.themeMode)
    val scheme = remember(prefs.palette, dark, prefs.pureBlack) { colorScheme(ctx, prefs.palette, dark, prefs.pureBlack) }
    MaterialTheme(colorScheme = scheme) {
        CompositionLocalProvider(LocalAnimations provides prefs.animations, content = content)
    }
}

/**
 * Status and navigation bar icons as light or dark as the app (Settings →
 * Appearance), not as Android; edge to edge as [enableEdgeToEdge] makes it.
 */
@Composable
fun SystemBarsLikeTheme(activity: ComponentActivity) {
    val prefs by activity.app.settings.state.collectAsStateWithLifecycle()
    val dark = isDark(prefs.themeMode)
    LaunchedEffect(dark) {
        activity.enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.auto(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT) { dark },
            navigationBarStyle = SystemBarStyle.auto(LIGHT_SCRIM, DARK_SCRIM) { dark },
        )
    }
}

/** The scrims behind three-button navigation, as [enableEdgeToEdge] has them by default. */
private val LIGHT_SCRIM = android.graphics.Color.argb(0xe6, 0xFF, 0xFF, 0xFF)
private val DARK_SCRIM = android.graphics.Color.argb(0x80, 0x1b, 0x1b, 0x1b)
