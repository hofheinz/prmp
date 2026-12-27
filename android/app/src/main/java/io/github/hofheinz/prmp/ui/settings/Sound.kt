package io.github.hofheinz.prmp.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.SettingRow

private val REPLAYGAIN = listOf("auto", "album", "track", "off")

private fun replaygainLabel(r: String) = when (r) {
    "album" -> R.string.replaygain_album
    "track" -> R.string.replaygain_track
    "off" -> R.string.replaygain_off
    else -> R.string.replaygain_auto
}

/** Player-side sound options, stored on the player (shared by all devices). */
@Composable
fun SoundSettings(onSurround: () -> Unit, onLights: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status ?: return
    SettingRow(
        stringResource(R.string.surround_title),
        if (st.surround) stringResource(presetLabel(st.upmix)) + " – " + stringResource(presetText(st.upmix)) else stringResource(R.string.settings_surround_off),
        onClick = onSurround,
    )
    if (st.has(Part.LIGHTS)) SettingRow(stringResource(R.string.lights_title), stringResource(R.string.lights_summary), onClick = onLights)
    ChoiceSetting(R.string.settings_replaygain, REPLAYGAIN, st.replaygain, ::replaygainLabel) { v -> repo.command { setOptions(replaygain = v) } }
}
