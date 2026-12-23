package io.github.hofheinz.prmp.ui.videos

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Starting
import io.github.hofheinz.prmp.api.VideoNow
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.rememberPosition
import io.github.hofheinz.prmp.ui.formatDuration

/**
 * Whether an item of a detail screen is the one the player starts or plays
 * now: its play buttons then control that playback instead of starting it
 * again from where it was left.
 */
sealed interface Here {
    data object Starting : Here
    data class Playing(val video: VideoNow, val position: Long) : Here
}

/** What of the item [starts]/[plays] describe happens now (null: nothing). */
@Composable
fun rememberHere(starts: (Starting) -> Boolean, plays: (VideoNow) -> Boolean): Here? {
    val snap by LocalContext.current.app.repository.status.collectAsStateWithLifecycle()
    val s = snap?.status ?: return null
    if (s.starting?.let(starts) == true) return Here.Starting
    // Something else is starting: what played before is on its way out.
    if (s.starting != null) return null
    val v = s.video?.takeIf(plays) ?: return null
    // Only the item that plays follows the position.
    return Here.Playing(v, rememberPosition(snap))
}

/** Library video [id] (any title of it). */
@Composable
fun rememberVideoHere(id: Long): Here? = rememberHere({ it.isVideo(id) }, { it.isVideo(id) })

/** Disc title [title] of library video [id]. */
fun Here.title(title: Long): Here? = when (this) {
    Here.Starting -> null
    is Here.Playing -> takeIf { video.playingTitle == title }
}

/**
 * The play buttons of an item that plays now: pause or continue where it is
 * (not where it was left before), and open Now playing.
 */
@Composable
fun PlayingButtons(here: Here, onOpen: () -> Unit) {
    val repo = LocalContext.current.app.repository
    when (here) {
        Here.Starting -> Button(onClick = onOpen) {
            CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = MaterialTheme.colorScheme.onPrimary)
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.playing_starting))
        }
        is Here.Playing -> {
            val running = here.video.running || here.video.state == "loading"
            Button(onClick = { repo.togglePlay() }) {
                Icon(if (running) Icons.Filled.Pause else Icons.Filled.PlayArrow, null)
                Spacer(Modifier.width(6.dp))
                Text(stringResource(if (running) R.string.playing_pause_at else R.string.playing_continue_at, formatDuration(here.position)))
            }
            OutlinedButton(onClick = onOpen) {
                Icon(Icons.Filled.Tv, null)
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.nav_now_playing))
            }
        }
    }
}

/** A list row's play button: pause or continue while its item plays, else [onPlay]. */
@Composable
fun RowPlayButton(here: Here?, onPlay: () -> Unit) {
    val repo = LocalContext.current.app.repository
    when (here) {
        Here.Starting -> Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
        }
        is Here.Playing -> {
            val running = here.video.running || here.video.state == "loading"
            IconButton(onClick = { repo.togglePlay() }) {
                Icon(
                    if (running) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                    stringResource(if (running) R.string.action_pause else R.string.playing_continue),
                    tint = MaterialTheme.colorScheme.primary,
                )
            }
        }
        null -> IconButton(onClick = onPlay) { Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play)) }
    }
}

/** A list row's note while its item starts or plays: "Playing · 12:34". */
@Composable
fun hereNote(here: Here?): String? = when (here) {
    null -> null
    Here.Starting -> stringResource(R.string.playing_starting)
    is Here.Playing -> stringResource(
        if (here.video.state == "paused") R.string.playing_paused_note else R.string.playing_note,
        formatDuration(here.position),
    )
}

/**
 * Now playing while the player starts a video, channel or recording (waking
 * the TV, reading a disc, opening a stream take a few seconds), or only
 * switches on the TV.
 */
@Composable
fun StartingView(s: Starting) {
    Column(
        Modifier.fillMaxSize().padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        CircularProgressIndicator(Modifier.size(56.dp))
        Spacer(Modifier.height(24.dp))
        if (s.name.isNotEmpty()) {
            Text(s.name, style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 640.dp))
            Spacer(Modifier.height(8.dp))
        }
        Text(
            stringResource(
                when (s.phase) {
                    "tv" -> R.string.starting_tv
                    "opening" -> if (s.kind == "channel") R.string.tv_tuning else R.string.starting_opening
                    else -> R.string.starting_preparing
                },
            ),
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.primary,
            textAlign = TextAlign.Center,
        )
        // The TV alone: nothing need start then.
        if (s.kind != "tv") {
            Spacer(Modifier.height(4.dp))
            Text(
                stringResource(R.string.starting_note),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
    }
}
