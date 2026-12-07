package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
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
import io.github.hofheinz.prmp.api.VideoNow
import androidx.compose.foundation.layout.height
import io.github.hofheinz.prmp.data.StatusSnapshot

@Composable
private fun VideoBar(v: VideoNow, position: Long, onOpen: () -> Unit, onToggle: () -> Unit) {
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        Column {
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
                    if (v.state == "playing") {
                        Icon(Icons.Filled.Pause, stringResource(R.string.action_pause))
                    } else {
                        Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play))
                    }
                }
            }
        }
    }
}

/** Compact now-playing bar shown below the library and queue. */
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
    val track = s.current?.track ?: return
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        Column {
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
