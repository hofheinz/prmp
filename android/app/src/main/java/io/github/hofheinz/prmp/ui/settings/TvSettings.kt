package io.github.hofheinz.prmp.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.SwitchSetting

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
 * The keys of remote controls, the volume shown on the TV, and what the player
 * does when the TV switches off and comes back on: options stored on the
 * player (shared by all devices).
 */
@Composable
fun TvSettings(onRemoteKeys: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status ?: return
    if (st.has(Part.KEYS)) RemoteKeysSetting(onRemoteKeys)
    if (st.volume.adjustable) {
        SwitchSetting(R.string.settings_volume_on_tv, st.volumeOnTv, R.string.settings_volume_on_tv_text) { v ->
            repo.command { setOptions(volumeOnTv = v) }
        }
    }
    ChoiceSetting(R.string.settings_tv_standby, TV_STANDBY, st.tvStandby, ::tvStandbyLabel) { v -> repo.command { setOptions(tvStandby = v) } }
    ChoiceSetting(R.string.settings_tv_on, TV_ON, st.tvOn, ::tvOnLabel) { v -> repo.command { setOptions(tvOn = v) } }
    // Only what this player has (live TV, radio), besides what is set.
    val idle = TV_ON_IDLE.filter {
        it == st.tvOnIdle || it == "blank" || (it == "live_tv" && st.has(Part.TV)) || (it == "radio" && st.has(Part.RADIO))
    }
    if (idle.size > 1) {
        ChoiceSetting(R.string.settings_tv_on_idle, idle, st.tvOnIdle, ::tvOnIdleLabel) { v -> repo.command { setOptions(tvOnIdle = v) } }
    }
}
