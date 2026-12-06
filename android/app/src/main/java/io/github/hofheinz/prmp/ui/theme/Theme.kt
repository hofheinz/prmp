package io.github.hofheinz.prmp.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import io.github.hofheinz.prmp.data.UiScale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

private val Dark = darkColorScheme(primary = Color(0xFF7FC8FF), secondary = Color(0xFFB7C8DA))
private val Light = lightColorScheme(primary = Color(0xFF00629B), secondary = Color(0xFF51606F))

/** Grows (or shrinks) everything, dp and sp alike, by the "Interface size" setting. */
@Composable
fun ScaledUi(scale: UiScale, content: @Composable () -> Unit) {
    val d = LocalDensity.current
    val factor = scale.factor ?: UiScale.auto(LocalConfiguration.current.smallestScreenWidthDp)
    CompositionLocalProvider(LocalDensity provides Density(d.density * factor, d.fontScale), content = content)
}

@Composable
fun PrmpTheme(dark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val ctx = LocalContext.current
    val scheme = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> if (dark) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx)
        dark -> Dark
        else -> Light
    }
    MaterialTheme(colorScheme = scheme, content = content)
}
