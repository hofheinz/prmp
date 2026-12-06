package io.github.hofheinz.prmp.ui.nowplaying

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeDown
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.RepeatMode
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.rememberPosition
import io.github.hofheinz.prmp.ui.formatDuration

@Composable
fun NowPlayingScreen(onOpenAlbum: (String) -> Unit) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val position = rememberPosition(snap)
    val s = snap?.status
    val track = s?.current?.track

    BoxWithConstraints(Modifier.fillMaxSize().padding(24.dp)) {
        val wide = maxWidth > maxHeight && maxWidth > 700.dp
        if (track == null) {
            Text(
                stringResource(R.string.now_nothing),
                style = MaterialTheme.typography.titleMedium,
                textAlign = TextAlign.Center,
                modifier = Modifier.align(Alignment.Center),
            )
            return@BoxWithConstraints
        }
        val coverSize = if (wide) minOf(maxHeight, maxWidth / 2) else minOf(maxWidth, maxHeight * 0.5f)
        val info: @Composable () -> Unit = {
            Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.widthIn(max = 640.dp)) {
                Text(track.title, style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Spacer(Modifier.height(4.dp))
                Text(track.artist, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    listOfNotNull(track.album, track.date?.take(4)).joinToString(" · "),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.clickable(enabled = track.albumId.isNotEmpty()) { onOpenAlbum(track.albumId) },
                )
                Spacer(Modifier.height(16.dp))
                Transport(s, position)
            }
        }
        if (wide) {
            Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(32.dp)) {
                Cover(track.albumId, 1024, Modifier.size(coverSize), corner = 12.dp)
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) { info() }
            }
        } else {
            Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Cover(track.albumId, 1024, Modifier.size(coverSize), corner = 12.dp)
                Spacer(Modifier.height(24.dp))
                info()
            }
        }
    }
}

@Composable
private fun Transport(s: PlayerStatus, position: Long) {
    val repo = LocalContext.current.app.repository
    val duration = s.durationMs ?: s.current?.track?.durationMs ?: 0L
    var dragging by remember { mutableStateOf<Float?>(null) }
    val shown = dragging?.let { (it * duration).toLong() } ?: position

    Slider(
        value = if (duration > 0) (shown.toFloat() / duration).coerceIn(0f, 1f) else 0f,
        onValueChange = { dragging = it },
        onValueChangeFinished = {
            dragging?.let { f -> repo.command { seek((f * duration).toLong()) } }
            dragging = null
        },
        enabled = duration > 0 && s.state != PlayState.STOPPED,
        modifier = Modifier.fillMaxWidth(),
    )
    Row(Modifier.fillMaxWidth()) {
        Text(formatDuration(shown), style = MaterialTheme.typography.labelMedium)
        Spacer(Modifier.weight(1f))
        Text(formatDuration(duration.takeIf { it > 0 }), style = MaterialTheme.typography.labelMedium)
    }
    Spacer(Modifier.height(8.dp))
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        IconToggleButton(checked = s.shuffle, onCheckedChange = { on -> repo.command { setOptions(shuffle = on) } }) {
            Icon(Icons.Filled.Shuffle, stringResource(R.string.action_shuffle))
        }
        IconButton(onClick = { repo.command { previous() } }) {
            Icon(Icons.Filled.SkipPrevious, stringResource(R.string.action_previous), Modifier.size(36.dp))
        }
        FilledIconButton(onClick = repo::togglePlay, modifier = Modifier.size(72.dp)) {
            if (s.state == PlayState.PLAYING) {
                Icon(Icons.Filled.Pause, stringResource(R.string.action_pause), Modifier.size(40.dp))
            } else {
                Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play), Modifier.size(40.dp))
            }
        }
        IconButton(onClick = { repo.command { next() } }) {
            Icon(Icons.Filled.SkipNext, stringResource(R.string.action_next), Modifier.size(36.dp))
        }
        val nextRepeat = when (s.repeat) {
            RepeatMode.OFF -> RepeatMode.ALL
            RepeatMode.ALL -> RepeatMode.ONE
            RepeatMode.ONE -> RepeatMode.OFF
        }
        IconToggleButton(checked = s.repeat != RepeatMode.OFF, onCheckedChange = { repo.command { setOptions(repeat = nextRepeat) } }) {
            Icon(
                if (s.repeat == RepeatMode.ONE) Icons.Filled.RepeatOne else Icons.Filled.Repeat,
                stringResource(R.string.action_repeat),
            )
        }
    }
    Spacer(Modifier.height(8.dp))
    Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = { repo.command { stop() } }, enabled = s.state != PlayState.STOPPED) {
            Icon(Icons.Filled.Stop, stringResource(R.string.action_stop))
        }
        Spacer(Modifier.size(24.dp))
        if (s.power.cec) {
            IconButton(onClick = { repo.volume("down") }) { Icon(Icons.AutoMirrored.Filled.VolumeDown, stringResource(R.string.action_volume_down)) }
            IconButton(onClick = { repo.volume("mute") }) { Icon(Icons.AutoMirrored.Filled.VolumeOff, stringResource(R.string.action_mute)) }
            IconButton(onClick = { repo.volume("up") }) { Icon(Icons.AutoMirrored.Filled.VolumeUp, stringResource(R.string.action_volume_up)) }
        }
    }
}
