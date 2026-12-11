package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.material3.ListItem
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
}
