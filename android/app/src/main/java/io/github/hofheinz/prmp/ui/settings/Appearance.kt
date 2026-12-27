package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Animations
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.data.Palette
import io.github.hofheinz.prmp.data.ThemeMode
import io.github.hofheinz.prmp.data.UiScale
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.theme.colorScheme
import io.github.hofheinz.prmp.ui.theme.dynamicColorAvailable
import io.github.hofheinz.prmp.ui.theme.isDark

fun ThemeMode.label(): Int = when (this) {
    ThemeMode.SYSTEM -> R.string.theme_system
    ThemeMode.LIGHT -> R.string.theme_light
    ThemeMode.DARK -> R.string.theme_dark
}

fun Palette.label(): Int = when (this) {
    Palette.DYNAMIC -> R.string.palette_dynamic
    Palette.BLUE -> R.string.palette_blue
    Palette.GREEN -> R.string.palette_green
    Palette.ORANGE -> R.string.palette_orange
    Palette.RASPBERRY -> R.string.palette_raspberry
    Palette.VIOLET -> R.string.palette_violet
}

fun Animations.label(): Int = when (this) {
    Animations.NORMAL -> R.string.animations_normal
    Animations.REDUCED -> R.string.animations_reduced
    Animations.OFF -> R.string.animations_off
}

/** "Appearance" settings: light or dark, colours, animations and size. */
@Composable
fun AppearanceSettings() {
    val settings = LocalContext.current.app.settings
    val p by settings.state.collectAsStateWithLifecycle()
    ChoiceSetting(R.string.settings_theme, ThemeMode.entries, p.themeMode, { it.label() }) { v -> settings.update { it.copy(themeMode = v) } }
    ChoiceSetting(
        stringResource(R.string.settings_palette),
        Palette.entries.filter { it != Palette.DYNAMIC || dynamicColorAvailable },
        // Without colours from the wallpaper (before Android 12) "dynamic" is the blue.
        if (p.palette == Palette.DYNAMIC && !dynamicColorAvailable) Palette.BLUE else p.palette,
        { stringResource(it.label()) },
        leading = { Swatch(it) },
    ) { v -> settings.update { it.copy(palette = v) } }
    SwitchSetting(R.string.settings_pure_black, p.pureBlack, R.string.settings_pure_black_text) { v -> settings.update { it.copy(pureBlack = v) } }
    ChoiceSetting(R.string.settings_animations, Animations.entries, p.animations, { it.label() }) { v -> settings.update { it.copy(animations = v) } }
    ChoiceSetting(stringResource(R.string.settings_ui_scale), UiScale.entries, p.uiScale, { uiScaleLabel(it) }) { v ->
        settings.update { it.copy(uiScale = v) }
    }
}

/** "Screens" settings: how the libraries and "Now playing" are laid out, and the queue beside them. */
@Composable
fun ScreenSettings(onEditNowPlaying: () -> Unit) {
    val settings = LocalContext.current.app.settings
    val p by settings.state.collectAsStateWithLifecycle()
    SettingRow(stringResource(R.string.settings_now_layout), stringResource(R.string.settings_now_layout_text), onClick = onEditNowPlaying)
    ChoiceSetting(R.string.settings_album_layout, LibraryLayout.entries, p.albumLayout, { it.label() }) { v -> settings.update { it.copy(albumLayout = v) } }
    ChoiceSetting(R.string.settings_video_layout, LibraryLayout.entries, p.videoLayout, { it.label() }) { v -> settings.update { it.copy(videoLayout = v) } }
    SwitchSetting(R.string.settings_side_queue, p.sideQueue, R.string.settings_side_queue_text) { v -> settings.update { it.copy(sideQueue = v) } }
}

@Composable
private fun uiScaleLabel(s: UiScale): String {
    val auto = UiScale.auto(LocalConfiguration.current.smallestScreenWidthDp)
    val pct = { f: Float -> "${(f * 100).toInt()} %" }
    return when (s) {
        UiScale.AUTO -> stringResource(R.string.ui_scale_auto, pct(auto))
        else -> pct(s.factor!!)
    }
}

/** The palette's main colour and a container colour, as the app is now light or dark. */
@Composable
private fun Swatch(palette: Palette) {
    val ctx = LocalContext.current
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val dark = isDark(prefs.themeMode)
    val scheme = remember(palette, dark) { colorScheme(ctx, palette, dark, pureBlack = false) }
    Box(
        Modifier.size(32.dp).border(1.dp, MaterialTheme.colorScheme.outline, CircleShape).padding(3.dp)
            .background(scheme.primaryContainer, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(14.dp).background(scheme.primary, CircleShape))
    }
}
