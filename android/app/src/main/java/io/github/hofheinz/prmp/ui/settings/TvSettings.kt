package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.material3.ListItem
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app

private val TV_STANDBY = listOf("pause", "stop", "rewake")
private val TV_ON = listOf("live_tv", "resume", "blank")
private val TV_ON_IDLE = listOf("blank", "live_tv", "radio")

private fun tvStandbyLabel(t: String) = when (t) {
    "stop" -> R.string.tv_standby_stop
    "rewake" -> R.string.tv_standby_rewake
    else -> R.string.tv_standby_pause
}

private fun tvOnLabel(t: String) = when (t) {
    "resume" -> R.string.tv_on_resume
    "blank" -> R.string.tv_on_blank
    else -> R.string.tv_on_live_tv
}

private fun tvOnIdleLabel(t: String) = when (t) {
    "live_tv" -> R.string.tv_on_live_tv
    "radio" -> R.string.tv_on_idle_radio
    else -> R.string.tv_on_idle_blank
}

/**
 * The TV's remote control, the volume shown on the TV, and what the player
 * does when the TV switches off and comes back on: options stored on the
 * player (shared by all devices).
 */
@Composable
fun TvSettings() {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status ?: return
    val caps = st.server?.capabilities.orEmpty()
    var dialog by rememberSaveable { mutableStateOf<String?>(null) }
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
    if ("tv_standby" in caps) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_standby)) },
            supportingContent = { Text(stringResource(tvStandbyLabel(st.tvStandby))) },
            modifier = Modifier.clickable { dialog = "tv" },
        )
    }
    if ("tv_on" in caps) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_on)) },
            supportingContent = { Text(stringResource(tvOnLabel(st.tvOn))) },
            modifier = Modifier.clickable { dialog = "tv_on" },
        )
    }
    // Only what this player has (live TV, radio), besides what is set.
    val idleChoices = TV_ON_IDLE.filter {
        it == st.tvOnIdle || it == "blank" || (it == "live_tv" && "tv" in caps) || (it == "radio" && "radio" in caps)
    }
    if ("tv_on_idle" in caps && idleChoices.size > 1) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_on_idle)) },
            supportingContent = { Text(stringResource(tvOnIdleLabel(st.tvOnIdle))) },
            modifier = Modifier.clickable { dialog = "tv_on_idle" },
        )
    }
    val close = { dialog = null }
    when (dialog) {
        "tv" -> Choice(R.string.settings_tv_standby, TV_STANDBY, st.tvStandby, { stringResource(tvStandbyLabel(it)) }, close) { v ->
            repo.command { setOptions(tvStandby = v) }
        }
        "tv_on" -> Choice(R.string.settings_tv_on, TV_ON, st.tvOn, { stringResource(tvOnLabel(it)) }, close) { v ->
            repo.command { setOptions(tvOn = v) }
        }
        "tv_on_idle" -> Choice(R.string.settings_tv_on_idle, idleChoices, st.tvOnIdle, { stringResource(tvOnIdleLabel(it)) }, close) { v ->
            repo.command { setOptions(tvOnIdle = v) }
        }
    }
}
