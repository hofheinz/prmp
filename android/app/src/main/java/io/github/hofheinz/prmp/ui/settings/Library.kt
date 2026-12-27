package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.plural
import java.io.IOException
import kotlinx.coroutines.launch

/** What this device itself looks up online: lyrics and MusicBrainz pages. */
@Composable
fun LyricsSettings() {
    val settings = LocalContext.current.app.settings
    val p by settings.state.collectAsStateWithLifecycle()
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_online_lyrics)) },
        supportingContent = { Text(stringResource(R.string.settings_online_lyrics_text)) },
        trailingContent = { Switch(checked = p.onlineLyrics, onCheckedChange = { v -> settings.update { it.copy(onlineLyrics = v) } }) },
        modifier = Modifier.clickable { settings.update { it.copy(onlineLyrics = !it.onlineLyrics) } },
    )
    val app = LocalContext.current.app
    val scope = rememberCoroutineScope()
    val cleared = stringResource(R.string.msg_lyrics_cleared)
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_clear_lyrics)) },
        supportingContent = { Text(stringResource(R.string.settings_clear_lyrics_text)) },
        modifier = Modifier.clickable {
            scope.launch {
                app.lyrics.clear()
                app.repository.message(cleared)
            }
        },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_online_metadata)) },
        supportingContent = { Text(stringResource(R.string.settings_online_metadata_text)) },
        trailingContent = { Switch(checked = p.onlineMetadata, onCheckedChange = { v -> settings.update { it.copy(onlineMetadata = v) } }) },
        modifier = Modifier.clickable { settings.update { it.copy(onlineMetadata = !it.onlineMetadata) } },
    )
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
                Text(
                    when {
                        fill.running -> stringResource(R.string.settings_fill_progress, fill.done, fill.total)
                        fill.error != null -> stringResource(R.string.settings_fill_failed, fill.error.orEmpty())
                        fill.finished -> stringResource(
                            R.string.settings_fill_done,
                            plural(R.plurals.fill_videos, fill.videos),
                            plural(R.plurals.count_tracks, fill.lyrics),
                            plural(R.plurals.fill_failed, fill.failed),
                        ) +
                            if (fill.artists > 0) "\n" + pluralStringResource(R.plurals.settings_fill_artists, fill.artists, fill.artists) else ""
                        else -> stringResource(R.string.settings_fill_text) + " " + stringResource(R.string.settings_fill_artists_text)
                    } + if (fill.downloadsOff) "\n" + stringResource(R.string.video_downloads_off) else "",
                    color = if (fill.error != null) MaterialTheme.colorScheme.error else Color.Unspecified,
                )
                if (fill.running && fill.total > 0) {
                    LinearProgressIndicator(
                        progress = { fill.done.toFloat() / fill.total },
                        modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                    )
                }
            }
        },
        trailingContent = if (fill.running) ({ TextButton(onClick = { app.metadataFill.cancel() }) { Text(stringResource(R.string.action_cancel)) } }) else null,
        modifier = Modifier.clickable(enabled = !fill.running) { app.metadataFill.start() },
    )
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
    ListItem(
        headlineContent = { Text(stringResource(if (running) R.string.video_export_running else R.string.video_export_metadata)) },
        supportingContent = { Text(result ?: stringResource(R.string.video_export_metadata_text)) },
        modifier = Modifier.clickable(enabled = !running) {
            running = true
            scope.launch {
                try {
                    val r = repo.api?.exportVideoMetadata() ?: return@launch
                    val done = res.getString(
                        R.string.video_export_done,
                        res.plural(R.plurals.export_written, r.written),
                        res.plural(R.plurals.export_unchanged, r.unchanged),
                        r.folder,
                    )
                    val failed = r.failed.firstOrNull()?.let {
                        res.getQuantityString(R.plurals.video_export_failed, r.failed.size, r.failed.size, "${it.video}: ${it.error}")
                    }
                    result = done + (failed?.let { "\n" + it } ?: "")
                    repo.message(done)
                } catch (e: ApiException) {
                    repo.report(e)
                } catch (e: IOException) {
                    repo.report(e.message ?: e.toString())
                } finally {
                    running = false
                }
            }
        },
    )
}
