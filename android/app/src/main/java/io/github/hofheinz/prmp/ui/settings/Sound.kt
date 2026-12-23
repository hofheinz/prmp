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

private val REPLAYGAIN = listOf("auto", "album", "track", "off")
private val TV_STANDBY = listOf("pause", "stop", "rewake")
private val TV_ON = listOf("live_tv", "resume", "blank")
private val TV_ON_IDLE = listOf("blank", "live_tv", "radio")

private fun replaygainLabel(r: String) = when (r) {
    "album" -> R.string.replaygain_album
    "track" -> R.string.replaygain_track
    "off" -> R.string.replaygain_off
    else -> R.string.replaygain_auto
}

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

/** Player-side sound options, stored on the player (shared by all devices). */
@Composable
fun SoundSettings(onSurround: () -> Unit, onLights: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status ?: return
    val caps = st.server?.capabilities.orEmpty()
    var dialog by rememberSaveable { mutableStateOf<String?>(null) }
    val surround = st.layout == "5.1"

    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_surround)) },
        supportingContent = { Text(stringResource(if (surround) R.string.settings_surround_on else R.string.settings_surround_off)) },
        trailingContent = {
            Switch(checked = surround, onCheckedChange = { on -> repo.command { setOptions(layout = if (on) "5.1" else "stereo") } })
        },
        modifier = Modifier.clickable { repo.command { setOptions(layout = if (surround) "stereo" else "5.1") } },
    )
    if ("upmix" in caps) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.surround_title)) },
            supportingContent = { Text(stringResource(presetLabel(st.upmix)) + " – " + stringResource(presetText(st.upmix))) },
            modifier = Modifier.clickable(onClick = onSurround),
        )
    }
    if ("lights" in caps) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.lights_title)) },
            supportingContent = { Text(stringResource(R.string.lights_summary)) },
            modifier = Modifier.clickable(onClick = onLights),
        )
    }
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_replaygain)) },
        supportingContent = { Text(stringResource(replaygainLabel(st.replaygain))) },
        modifier = Modifier.clickable { dialog = "replaygain" },
    )

    val close = { dialog = null }
    when (dialog) {
        "replaygain" -> Choice(R.string.settings_replaygain, REPLAYGAIN, st.replaygain, { stringResource(replaygainLabel(it)) }, close) { v ->
            repo.command { setOptions(replaygain = v) }
        }
    }
}

/**
 * What the player does when the TV switches off and comes back on: options
 * stored on the player (shared by all devices), shown under Behaviour.
 */
@Composable
fun TvPowerSettings() {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status ?: return
    val caps = st.server?.capabilities.orEmpty()
    var dialog by rememberSaveable { mutableStateOf<String?>(null) }
    if ("tv_standby" in caps) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_standby)) },
            supportingContent = { Text(stringResource(tvStandbyLabel(st.tvStandby)) + " · " + stringResource(R.string.settings_for_all_devices)) },
            modifier = Modifier.clickable { dialog = "tv" },
        )
    }
    if ("tv_on" in caps) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_on)) },
            supportingContent = { Text(stringResource(tvOnLabel(st.tvOn)) + " · " + stringResource(R.string.settings_for_all_devices)) },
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
            supportingContent = { Text(stringResource(tvOnIdleLabel(st.tvOnIdle)) + " · " + stringResource(R.string.settings_for_all_devices)) },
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
