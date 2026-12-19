package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.RadioNow
import io.github.hofheinz.prmp.api.VideoNow
import io.github.hofheinz.prmp.ui.radio.StationLogo
import io.github.hofheinz.prmp.ui.radio.radioStateText
import androidx.compose.foundation.layout.height
import io.github.hofheinz.prmp.data.StatusSnapshot

@Composable
private fun VideoBar(v: VideoNow, position: Long, onOpen: () -> Unit, onToggle: () -> Unit) {
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        Column(Modifier.navigationBarsPadding()) {
            val dur = v.durationMs
            if (dur != null && dur > 0) {
                LinearProgressIndicator(
                    progress = { (position.toFloat() / dur).coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth(),
                    drawStopIndicator = {},
                )
            }
            Row(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Poster(v.id, v.hasPoster, 128, Modifier.height(48.dp))
                Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                    Text(v.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        listOfNotNull(stringResource(R.string.video_on_tv), v.year?.toString()).joinToString(" · "),
                        maxLines = 1,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onToggle) {
                    if (v.running) {
                        Icon(Icons.Filled.Pause, stringResource(R.string.action_pause))
                    } else {
                        Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play))
                    }
                }
            }
        }
    }
}

@Composable
private fun RadioBar(r: RadioNow, onOpen: () -> Unit, onToggle: () -> Unit, onNext: () -> Unit) {
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        Row(
            Modifier.navigationBarsPadding().padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            StationLogo(r.station, 48.dp)
            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                Text(r.station.name, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
                Text(
                    radioStateText(r)?.takeIf { r.state != "playing" } ?: r.title?.takeIf { it.isNotBlank() } ?: stringResource(R.string.radio_live),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            IconButton(onClick = onToggle) {
                if (r.running) {
                    Icon(Icons.Filled.Pause, stringResource(R.string.action_pause))
                } else {
                    Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play))
                }
            }
            IconButton(onClick = onNext) { Icon(Icons.Filled.SkipNext, stringResource(R.string.radio_next)) }
        }
    }
}

/**
 * Compact now-playing bar shown below the library and queue: a video, the
 * radio, a web page or the current track, in that order; nothing without a
 * status or anything current. [position] is the position in ms (see
 * [rememberPosition]); [onOpen] opens the matching "Now playing", [onToggle]
 * plays or pauses, [onNext] skips (music, radio). Each bar keeps its content
 * clear of the system navigation bar, which lies under it beside a
 * navigation rail (under the app's navigation bar, that bar has taken it).
 */
@Composable
fun MiniPlayer(
    snap: StatusSnapshot?,
    position: Long,
    onOpen: () -> Unit,
    onToggle: () -> Unit,
    onNext: () -> Unit,
) {
    val s = snap?.status ?: return
    s.video?.let { v ->
        VideoBar(v, position, onOpen, onToggle)
        return
    }
    s.radio?.let { r ->
        RadioBar(r, onOpen, onToggle, onNext)
        return
    }
    s.web?.let { w ->
        io.github.hofheinz.prmp.ui.web.WebBar(w, onOpen, onToggle)
        return
    }
    val track = s.current?.track ?: return
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        Column(Modifier.navigationBarsPadding()) {
            val dur = s.durationMs ?: track.durationMs
            if (dur != null && dur > 0) {
                LinearProgressIndicator(
                    progress = { (position.toFloat() / dur).coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth(),
                    drawStopIndicator = {},
                )
            }
            Row(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Cover(track.albumId, 128, Modifier.size(48.dp))
                Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                    Text(track.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        track.artist,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onToggle) {
                    if (s.state == PlayState.PLAYING) {
                        Icon(Icons.Filled.Pause, stringResource(R.string.action_pause))
                    } else {
                        Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play))
                    }
                }
                IconButton(onClick = onNext) { Icon(Icons.Filled.SkipNext, stringResource(R.string.action_next)) }
            }
        }
    }
}
