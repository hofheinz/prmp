package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Animations
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.data.Palette
import io.github.hofheinz.prmp.data.ThemeMode
import io.github.hofheinz.prmp.data.UiScale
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
    var dialog by remember { mutableStateOf<String?>(null) }
    // Without colours from the wallpaper (before Android 12) "dynamic" is the blue.
    val palette = if (p.palette == Palette.DYNAMIC && !dynamicColorAvailable) Palette.BLUE else p.palette

    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_theme)) },
        supportingContent = { Text(stringResource(p.themeMode.label())) },
        modifier = Modifier.clickable { dialog = "theme" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_palette)) },
        supportingContent = { Text(stringResource(palette.label())) },
        trailingContent = { Swatch(palette) },
        modifier = Modifier.clickable { dialog = "palette" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_pure_black)) },
        supportingContent = { Text(stringResource(R.string.settings_pure_black_text)) },
        trailingContent = { Switch(checked = p.pureBlack, onCheckedChange = { v -> settings.update { it.copy(pureBlack = v) } }) },
        modifier = Modifier.clickable { settings.update { it.copy(pureBlack = !it.pureBlack) } },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_animations)) },
        supportingContent = { Text(stringResource(p.animations.label())) },
        modifier = Modifier.clickable { dialog = "animations" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_ui_scale)) },
        supportingContent = { Text(uiScaleLabel(p.uiScale)) },
        modifier = Modifier.clickable { dialog = "scale" },
    )

    when (dialog) {
        "theme" -> Choice(R.string.settings_theme, ThemeMode.entries, p.themeMode, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(themeMode = v) }
        }
        "palette" -> PaletteChoice(palette, { dialog = null }) { v -> settings.update { it.copy(palette = v) } }
        "animations" -> Choice(R.string.settings_animations, Animations.entries, p.animations, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(animations = v) }
        }
        "scale" -> Choice(R.string.settings_ui_scale, UiScale.entries, p.uiScale, { uiScaleLabel(it) }, { dialog = null }) { v ->
            settings.update { it.copy(uiScale = v) }
        }
    }
}

/** "Screens" settings: how the libraries and "Now playing" are laid out, and the queue beside them. */
@Composable
fun ScreenSettings(onEditNowPlaying: () -> Unit) {
    val settings = LocalContext.current.app.settings
    val p by settings.state.collectAsStateWithLifecycle()
    var dialog by remember { mutableStateOf<String?>(null) }

    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_now_layout)) },
        supportingContent = { Text(stringResource(R.string.settings_now_layout_text)) },
        modifier = Modifier.clickable(onClick = onEditNowPlaying),
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_album_layout)) },
        supportingContent = { Text(stringResource(p.albumLayout.label())) },
        modifier = Modifier.clickable { dialog = "albumLayout" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_video_layout)) },
        supportingContent = { Text(stringResource(p.videoLayout.label())) },
        modifier = Modifier.clickable { dialog = "videoLayout" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_side_queue)) },
        supportingContent = { Text(stringResource(R.string.settings_side_queue_text)) },
        trailingContent = { Switch(checked = p.sideQueue, onCheckedChange = { v -> settings.update { it.copy(sideQueue = v) } }) },
        modifier = Modifier.clickable { settings.update { it.copy(sideQueue = !it.sideQueue) } },
    )

    when (dialog) {
        "albumLayout" -> Choice(R.string.settings_album_layout, LibraryLayout.entries, p.albumLayout, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(albumLayout = v) }
        }
        "videoLayout" -> Choice(R.string.settings_video_layout, LibraryLayout.entries, p.videoLayout, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(videoLayout = v) }
        }
    }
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

@Composable
private fun PaletteChoice(selected: Palette, onDismiss: () -> Unit, onPick: (Palette) -> Unit) {
    val options = Palette.entries.filter { it != Palette.DYNAMIC || dynamicColorAvailable }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.settings_palette)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                for (o in options) {
                    Row(
                        Modifier.fillMaxWidth()
                            .selectable(selected = o == selected, role = Role.RadioButton) { onPick(o); onDismiss() }
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = o == selected, onClick = null)
                        Text(stringResource(o.label()), Modifier.padding(start = 12.dp).weight(1f))
                        Swatch(o)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_close)) } },
    )
}
