package io.github.hofheinz.prmp.ui.videos

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LongState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Starting
import io.github.hofheinz.prmp.api.VideoNow
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.PlayPauseButton
import io.github.hofheinz.prmp.ui.components.rememberPosition
import io.github.hofheinz.prmp.ui.formatDuration

/**
 * Whether an item of a detail screen is the one the player starts or plays
 * now: its play buttons then control that playback instead of starting it
 * again from where it was left.
 */
sealed interface Here {
    data object Starting : Here
    /** [position] changes four times a second: read it only where it is shown. */
    data class Playing(val video: VideoNow, val position: LongState) : Here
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

/** The position as text: it changes once a second, not with every step of the position. */
@Composable
private fun Here.Playing.at(): String {
    val at by remember(position) { derivedStateOf { formatDuration(position.longValue) } }
    return at
}

/**
 * In place of the play buttons of an item that plays now: pause it or go on
 * where it is (not where it was left before), and open Now playing.
 */
@Composable
fun PlayingButtons(here: Here, onOpen: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        RowPlayButton(here, filled = true)
        Text(hereNote(here).orEmpty(), color = MaterialTheme.colorScheme.primary)
    }
    OutlinedButton(onClick = onOpen) { IconText(Icons.Filled.Tv, stringResource(R.string.nav_now_playing)) }
}

/** The button of the item that plays: pause it or go on; a circle while it starts. */
@Composable
fun RowPlayButton(here: Here, filled: Boolean = false) {
    when (here) {
        Here.Starting -> Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
        }
        is Here.Playing -> PlayPauseButton(here.video.running, here.video.waiting, filled = filled)
    }
}

/** What a button says, with an [icon] before it. */
@Composable
fun RowScope.IconText(icon: ImageVector, text: String) {
    Icon(icon, null)
    Spacer(Modifier.width(8.dp))
    Text(text)
}

/** A list row's note while its item starts or plays: "Playing now · 12:34". */
@Composable
fun hereNote(here: Here?): String? = when (here) {
    null -> null
    Here.Starting -> stringResource(R.string.playing_starting)
    is Here.Playing -> stringResource(if (here.video.state == "paused") R.string.playing_paused_note else R.string.playing_note, here.at())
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
