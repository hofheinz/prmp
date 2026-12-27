package io.github.hofheinz.prmp.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.displayModeLabel
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.components.ChoiceDialog
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.SwitchSetting

private val SUBTITLES = listOf("off", "forced", "on")

private fun subtitlesLabel(m: String) = when (m) {
    "off" -> R.string.subtitles_off
    "on" -> R.string.subtitles_on
    else -> R.string.subtitles_forced
}

private val BLACK_BARS = listOf("never", "dvd", "always")

private fun blackBarsLabel(v: String) = when (v) {
    "never" -> R.string.black_bars_never
    "always" -> R.string.black_bars_always
    else -> R.string.black_bars_dvd
}

/** Player-side video options, shared by all devices. */
@Composable
fun VideoSettings() {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status ?: return
    ChoiceSetting(R.string.settings_subtitles, SUBTITLES, st.subtitles, ::subtitlesLabel, R.string.settings_subtitles_text) { v ->
        repo.command { setOptions(subtitles = v) }
    }
    VideoModeSetting(st.videoMode)
    // When black bars (letterbox, windowbox) are removed by themselves.
    ChoiceSetting(R.string.settings_black_bars, BLACK_BARS, st.blackBars, ::blackBarsLabel, R.string.settings_black_bars_text) { v ->
        repo.command { setOptions(blackBars = v) }
    }
    if (st.has(Part.ONLINE_VIDEO)) {
        SwitchSetting(R.string.settings_online_autoplay, st.onlineAutoplay, R.string.settings_online_autoplay_text) { v ->
            repo.command { setOptions(onlineAutoplay = v) }
        }
    }
}

/** The display mode for videos: auto (follows each video) or one of the TV's modes, fixed. */
@Composable
private fun VideoModeSetting(current: String) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val modes = remember { Loader(repo, scope) { videoModes().modes } }
    val state by modes.state.collectAsStateWithLifecycle()
    var open by rememberSaveable { mutableStateOf(false) }
    val auto = stringResource(R.string.video_mode_auto)
    val preferred = stringResource(R.string.video_mode_preferred)
    fun label(mode: String): String = when {
        mode == "auto" -> auto
        state.value.orEmpty().any { it.name == mode && it.preferred } -> "${displayModeLabel(mode)} ($preferred)"
        else -> displayModeLabel(mode)
    }
    SettingRow(
        stringResource(R.string.settings_video_mode),
        (if (current == "auto") auto else displayModeLabel(current)) + "\n" + stringResource(R.string.settings_video_mode_text),
    ) { open = true }
    if (open) {
        LaunchedEffect(Unit) { modes.load() }
        ChoiceDialog(
            stringResource(R.string.settings_video_mode),
            (listOf("auto") + state.value.orEmpty().map { it.name } + current).distinct(),
            current,
            { label(it) },
            onDismiss = { open = false },
            more = { LoadBox(state, modes::retry) {} },
        ) { v -> repo.command { setOptions(videoMode = v) } }
    }
}
