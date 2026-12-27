package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.FillState
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.plural
import kotlinx.coroutines.launch

/** What this device itself looks up online: lyrics and MusicBrainz pages. */
@Composable
fun LyricsSettings() {
    val app = LocalContext.current.app
    val p by app.settings.state.collectAsStateWithLifecycle()
    var clearing by rememberSaveable { mutableStateOf(false) }
    SwitchSetting(R.string.settings_online_lyrics, p.onlineLyrics, R.string.settings_online_lyrics_text) { v ->
        app.settings.update { it.copy(onlineLyrics = v) }
    }
    SettingRow(stringResource(R.string.settings_clear_lyrics), stringResource(R.string.settings_clear_lyrics_text)) { clearing = true }
    SwitchSetting(R.string.settings_online_metadata, p.onlineMetadata, R.string.settings_online_metadata_text) { v ->
        app.settings.update { it.copy(onlineMetadata = v) }
    }
    if (clearing) {
        ConfirmDialog(
            stringResource(R.string.settings_clear_lyrics_title),
            stringResource(R.string.settings_clear_lyrics_ask),
            stringResource(R.string.action_delete),
            onDismiss = { clearing = false },
        ) {
            app.repository.command {
                clearLyrics()
                app.repository.message(R.string.msg_lyrics_cleared)
            }
        }
    }
}

/** Fetch everything still missing, once, onto the player. */
@Composable
internal fun MetadataFillItem() {
    val app = LocalContext.current.app
    val fill by app.metadataFill.state.collectAsStateWithLifecycle()
    ListItem(
        headlineContent = { Text(stringResource(if (fill.running) R.string.settings_fill_running else R.string.settings_fill)) },
        supportingContent = {
            Column {
                Text(fillText(fill), color = if (fill.error != null) MaterialTheme.colorScheme.error else Color.Unspecified)
                if (fill.downloadsOff) Text(stringResource(R.string.error_downloads_off))
                if (fill.running && fill.total > 0) {
                    LinearProgressIndicator(
                        progress = { fill.done.toFloat() / fill.total },
                        modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                    )
                }
            }
        },
        trailingContent = if (fill.running) ({ TextButton(onClick = app.metadataFill::cancel) { Text(stringResource(R.string.action_cancel)) } }) else null,
        modifier = Modifier.clickable(enabled = !fill.running, onClick = app.metadataFill::start),
    )
}

/** How [fill] is doing, or did; before it ran, what it is for. */
@Composable
private fun fillText(fill: FillState): String = when {
    fill.running -> stringResource(R.string.settings_fill_progress, fill.done, fill.total)
    fill.error != null -> stringResource(R.string.settings_fill_failed, fill.error)
    fill.finished -> stringResource(
        R.string.settings_fill_done,
        plural(R.plurals.fill_videos, fill.videos),
        plural(R.plurals.count_tracks, fill.lyrics),
        plural(R.plurals.fill_failed, fill.failed),
    ) + if (fill.artists > 0) "\n" + plural(R.plurals.settings_fill_artists, fill.artists) else ""
    else -> stringResource(R.string.settings_fill_text) + " " + stringResource(R.string.settings_fill_artists_text)
}

/**
 * Have the player write a metadata file (.prmp.toml) per video into its
 * metadata folder, to be copied next to the videos.
 */
@Composable
internal fun MetadataExportItem() {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    if (!snap.has(Part.VIDEOS)) return
    val scope = rememberCoroutineScope()
    var running by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<String?>(null) }
    val res = LocalResources.current
    SettingRow(
        stringResource(if (running) R.string.video_export_running else R.string.video_export_metadata),
        result ?: stringResource(R.string.video_export_metadata_text),
        enabled = !running,
    ) {
        running = true
        scope.launch {
            val r = try {
                repo.ask { exportVideoMetadata() }
            } finally {
                running = false
            }
            if (r == null) return@launch
            val done = res.getString(
                R.string.video_export_done,
                res.plural(R.plurals.export_written, r.written),
                res.plural(R.plurals.export_unchanged, r.unchanged),
                r.folder,
            )
            val failed = r.failed.firstOrNull()?.let {
                res.getQuantityString(R.plurals.video_export_failed, r.failed.size, r.failed.size, "${it.video}: ${it.error}")
            }
            result = listOfNotNull(done, failed).joinToString("\n")
            repo.message(done)
        }
    }
}
