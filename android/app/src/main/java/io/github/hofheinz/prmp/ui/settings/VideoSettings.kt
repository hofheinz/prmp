package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ListItem
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
    if ("remote_keys" in caps) {
        RemoteKeysSetting(
            st.remoteKeys,
            guide = "tv_screen_guide" in caps,
            teletext = "teletext" in caps,
            remote = "remote_input" in caps,
            lastChannel = "tv_previous" in caps,
            info = "info_pages" in caps,
        )
    }
    if ("volume_on_tv" in caps && st.volumeControl.adjustable) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_volume_on_tv)) },
            supportingContent = { Text(stringResource(R.string.settings_volume_on_tv_text)) },
            trailingContent = { Switch(checked = st.volumeOnTv, onCheckedChange = { v -> repo.command { setOptions(volumeOnTv = v) } }) },
            modifier = Modifier.clickable { repo.command { setOptions(volumeOnTv = !st.volumeOnTv) } },
        )
    }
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

/** The TV remote's keys that can be assigned (as the player names them); the colour keys since 0.8.16. */
internal val REMOTE_KEYS = listOf("up", "down", "left", "right", "select", "back", "volume_up", "volume_down", "mute", "red", "green", "yellow", "blue")

/** Keys of a remote control connected to the player itself (0.8.27; a TV keeps them for itself). */
internal val REMOTE_INPUT_KEYS = listOf("power", "home", "settings", "info", "subtitles", "app1", "app2", "app3", "app4")

/** The colour keys (players with teletext only). */
internal val COLOUR_KEYS = listOf("red", "green", "yellow", "blue")

/** What a key can do; "default" is what it always did. */
internal val REMOTE_ACTIONS = listOf(
    "default", "none", "play_pause", "stop", "next", "previous", "seek_back", "seek_forward",
    "seek_back_minute", "seek_forward_minute",
    "volume_up", "volume_down", "mute", "channel_up", "channel_down", "channel_previous", "guide", "teletext", "picture", "subtitles", "audio_track",
    "zoom", "aspect", "deinterlace", "quality", "info", "osd", "shuffle", "repeat", "tv_power",
    "info_page", "info_page_2", "info_page_3", "info_page_4",
)

/** The action that shows information page [page] (from 0). */
internal fun infoAction(page: Int): String = if (page == 0) "info_page" else "info_page_${page + 1}"

internal fun remoteKeyLabel(k: String) = when (k) {
    "up" -> R.string.remote_key_up
    "down" -> R.string.remote_key_down
    "left" -> R.string.remote_key_left
    "right" -> R.string.remote_key_right
    "select" -> R.string.remote_key_select
    "back" -> R.string.remote_key_back
    "volume_up" -> R.string.remote_key_volume_up
    "volume_down" -> R.string.remote_key_volume_down
    "red" -> R.string.remote_key_red
    "green" -> R.string.remote_key_green
    "yellow" -> R.string.remote_key_yellow
    "blue" -> R.string.remote_key_blue
    "power" -> R.string.remote_key_power
    "home" -> R.string.remote_key_home
    "settings" -> R.string.remote_key_settings
    "info" -> R.string.remote_key_info
    "subtitles" -> R.string.remote_key_subtitles
    "app1" -> R.string.remote_key_app1
    "app2" -> R.string.remote_key_app2
    "app3" -> R.string.remote_key_app3
    "app4" -> R.string.remote_key_app4
    else -> R.string.remote_key_mute
}

internal fun remoteActionLabel(a: String) = when (a) {
    "none" -> R.string.remote_action_none
    "play_pause" -> R.string.remote_action_play_pause
    "stop" -> R.string.remote_action_stop
    "next" -> R.string.remote_action_next
    "previous" -> R.string.remote_action_previous
    "seek_back" -> R.string.remote_action_seek_back
    "seek_forward" -> R.string.remote_action_seek_forward
    "seek_back_minute" -> R.string.remote_action_seek_back_minute
    "seek_forward_minute" -> R.string.remote_action_seek_forward_minute
    "volume_up" -> R.string.remote_action_volume_up
    "volume_down" -> R.string.remote_action_volume_down
    "mute" -> R.string.remote_action_mute
    "channel_up" -> R.string.remote_action_channel_up
    "channel_down" -> R.string.remote_action_channel_down
    "channel_previous" -> R.string.remote_action_channel_previous
    "guide" -> R.string.remote_action_guide
    "teletext" -> R.string.remote_action_teletext
    "picture" -> R.string.remote_action_picture
    "subtitles" -> R.string.remote_action_subtitles
    "audio_track" -> R.string.remote_action_audio_track
    "zoom" -> R.string.remote_action_zoom
    "aspect" -> R.string.remote_action_aspect
    "deinterlace" -> R.string.remote_action_deinterlace
    "quality" -> R.string.remote_action_quality
    "info" -> R.string.remote_action_info
    "osd" -> R.string.remote_action_osd
    "shuffle" -> R.string.remote_action_shuffle
    "repeat" -> R.string.remote_action_repeat
    "tv_power" -> R.string.remote_action_tv_power
    "info_page" -> R.string.remote_action_info_page
    "info_page_2" -> R.string.remote_action_info_page_2
    "info_page_3" -> R.string.remote_action_info_page_3
    "info_page_4" -> R.string.remote_action_info_page_4
    else -> R.string.remote_action_default
}

/**
 * The TV remote's arrow, center, volume and colour keys, each assigned to an action (or what it always did);
 * the guide on the TV only with a player that has it ([guide]), the colour keys and teletext likewise ([teletext]);
 * the keys of a remote control of the player's own with a player that reads one ([remote]);
 * the Back key and the last channel with a player that knows it ([lastChannel]); an information page
 * for each there is ([info]).
 */
@Composable
private fun RemoteKeysSetting(assigned: Map<String, String>, guide: Boolean, teletext: Boolean, remote: Boolean, lastChannel: Boolean, info: Boolean) {
    val keys = REMOTE_KEYS.filter { (teletext || it !in COLOUR_KEYS) && (lastChannel || it != "back") } +
        if (remote) REMOTE_INPUT_KEYS else emptyList()
    val repo = LocalContext.current.app.repository
    val pages by repo.info.collectAsStateWithLifecycle()
    // An information page is told by its name, too.
    val action: @Composable (String) -> String = { a ->
        val label = stringResource(remoteActionLabel(a))
        val name = pages?.pages.orEmpty().filterIndexed { i, _ -> infoAction(i) == a }.firstOrNull()?.name
        if (name.isNullOrEmpty()) label else "$label ($name)"
    }
    var open by rememberSaveable { mutableStateOf(false) }
    var key by rememberSaveable { mutableStateOf<String?>(null) }
    val summary = if (assigned.isEmpty()) {
        stringResource(R.string.remote_keys_as_usual)
    } else {
        val parts = mutableListOf<String>()
        for (k in keys.filter { it in assigned }) {
            parts += stringResource(remoteKeyLabel(k)) + ": " + action(assigned.getValue(k))
        }
        parts.joinToString(", ")
    }
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_remote_keys)) },
        supportingContent = {
            val text = stringResource(R.string.settings_remote_keys_text)
            Text(summary + "\n" + if (remote) text + " " + stringResource(R.string.settings_remote_keys_input) else text)
        },
        modifier = Modifier.clickable { open = true },
    )
    if (open) {
        AlertDialog(
            onDismissRequest = { open = false },
            title = { Text(stringResource(R.string.settings_remote_keys)) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    for (k in keys) {
                        ListItem(
                            headlineContent = { Text(stringResource(remoteKeyLabel(k))) },
                            supportingContent = { Text(action(assigned[k] ?: "default")) },
                            modifier = Modifier.clickable { key = k },
                        )
                    }
                }
            },
            confirmButton = { TextButton(onClick = { open = false }) { Text(stringResource(R.string.action_close)) } },
        )
    }
    key?.let { k ->
        val shown = pages?.pages.orEmpty().indices.map { infoAction(it) }
        val actions = REMOTE_ACTIONS.filter {
            (guide || it != "guide") && (teletext || it != "teletext") && (lastChannel || it != "channel_previous") &&
                (!it.startsWith("info_page") || it == assigned[k] || (info && it in shown))
        }
        Choice(R.string.settings_remote_key_action, actions, assigned[k] ?: "default", { action(it) }, { key = null }) { a ->
            repo.command { setOptions(remoteKeys = mapOf(k to a)) }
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
