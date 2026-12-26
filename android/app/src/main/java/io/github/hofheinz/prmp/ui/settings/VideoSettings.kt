package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.material3.ListItem
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.displayModeLabel
import io.github.hofheinz.prmp.app

private val SUBTITLES = listOf("off", "forced", "on")

private fun subtitlesLabel(m: String) = when (m) {
    "off" -> R.string.subtitles_off
    "on" -> R.string.subtitles_on
    else -> R.string.subtitles_forced
}

/** Player-side video options (capability `subtitle_default`), shared by all devices. */
@Composable
fun VideoSettings() {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status ?: return
    var open by rememberSaveable { mutableStateOf(false) }
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_subtitles)) },
        supportingContent = {
            Text(stringResource(subtitlesLabel(st.subtitles)) + "\n" + stringResource(R.string.settings_subtitles_text))
        },
        modifier = Modifier.clickable { open = true },
    )
    if (open) {
        Choice(R.string.settings_subtitles, SUBTITLES, st.subtitles, { stringResource(subtitlesLabel(it)) }, { open = false }) { v ->
            repo.command { setOptions(subtitles = v) }
        }
    }
    if ("video_mode" in st.server?.capabilities.orEmpty()) VideoModeSetting(st.videoMode)
    if ("video_view" in st.server?.capabilities.orEmpty()) BlackBarsSetting(st.blackBars)
    val caps = st.server?.capabilities.orEmpty()
    val autoplay = st.onlineAutoplay
    if ("online_video" in caps && autoplay != null) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_online_autoplay)) },
            supportingContent = { Text(stringResource(R.string.settings_online_autoplay_text)) },
            trailingContent = { Switch(checked = autoplay, onCheckedChange = { v -> repo.command { setOptions(onlineAutoplay = v) } }) },
            modifier = Modifier.clickable { repo.command { setOptions(onlineAutoplay = !autoplay) } },
        )
    }
}

private val BLACK_BARS = listOf("never", "dvd", "always")

private fun blackBarsLabel(v: String) = when (v) {
    "never" -> R.string.black_bars_never
    "always" -> R.string.black_bars_always
    else -> R.string.black_bars_dvd
}

/** When black bars (letterbox, windowbox) are removed by themselves. */
@Composable
private fun BlackBarsSetting(current: String) {
    val repo = LocalContext.current.app.repository
    var open by rememberSaveable { mutableStateOf(false) }
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_black_bars)) },
        supportingContent = { Text(stringResource(blackBarsLabel(current)) + "\n" + stringResource(R.string.settings_black_bars_text)) },
        modifier = Modifier.clickable { open = true },
    )
    if (open) {
        Choice(R.string.settings_black_bars, BLACK_BARS, current, { stringResource(blackBarsLabel(it)) }, { open = false }) { v ->
            repo.command { setOptions(blackBars = v) }
        }
    }
}

/** The display mode for videos: auto (follows each video) or one of the TV's modes, fixed. */
@Composable
private fun VideoModeSetting(current: String) {
    val repo = LocalContext.current.app.repository
    var open by rememberSaveable { mutableStateOf(false) }
    val auto = stringResource(R.string.video_mode_auto)
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_video_mode)) },
        supportingContent = {
            val value = if (current == "auto") auto else displayModeLabel(current)
            Text(value + "\n" + stringResource(R.string.settings_video_mode_text))
        },
        modifier = Modifier.clickable { open = true },
    )
    if (open) {
        var modes by androidx.compose.runtime.remember { mutableStateOf<List<io.github.hofheinz.prmp.api.DisplayMode>?>(null) }
        LaunchedEffect(Unit) { modes = runCatching { repo.api?.videoModes()?.modes }.getOrNull().orEmpty() }
        val preferred = stringResource(R.string.video_mode_preferred)
        val labels = modes.orEmpty().associate { m -> m.name to displayModeLabel(m.name) + if (m.preferred) " ($preferred)" else "" }
        val options = listOf("auto") + modes.orEmpty().map { it.name } + listOfNotNull(current.takeIf { it != "auto" && it !in labels })
        Choice(
            R.string.settings_video_mode,
            options,
            current,
            { if (it == "auto") auto else labels[it] ?: displayModeLabel(it) },
            { open = false },
        ) { v -> repo.command { setOptions(videoMode = v) } }
    }
}
