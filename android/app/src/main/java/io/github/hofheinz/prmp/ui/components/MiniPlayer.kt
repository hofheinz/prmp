package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.Starting
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.StatusSnapshot
import io.github.hofheinz.prmp.ui.online.Thumbnail
import io.github.hofheinz.prmp.ui.radio.StationLogo
import io.github.hofheinz.prmp.ui.radio.radioStateText
import io.github.hofheinz.prmp.ui.tv.ChannelLogo
import io.github.hofheinz.prmp.ui.tv.onAirTitle
import io.github.hofheinz.prmp.ui.videos.rememberWait
import io.github.hofheinz.prmp.ui.videos.startingText
import io.github.hofheinz.prmp.ui.web.webStateText

/** Whether there is anything for [MiniPlayer] and [TopPlayer] to show. */
val PlayerStatus.hasCurrent: Boolean get() = begun != null || video != null || radio != null || web != null || current?.track != null

/** What is being started, if it has a name to show. */
private val PlayerStatus.begun: Starting? get() = begins?.takeIf { it.name.isNotEmpty() }

/** What the overviews show of what plays, or is being started. */
private class Overview(
    val title: String,
    /** The artist, the programme on air, what the station plays, …. */
    val line: String,
    /** Its length in ms; null: live, or a web page. */
    val length: Long?,
    val running: Boolean,
    /** False: nothing to play or pause (a web page without a video). */
    val pausable: Boolean = true,
    /** It does not play yet: only to be stopped. */
    val begins: Boolean = false,
    /** What "next" leads to; null: there is no next one. */
    val next: Int? = null,
    /** The picture, as high as asked for. */
    val picture: @Composable (Dp) -> Unit,
)

/** What is being started, a video, the radio, a web page or the current track, in that order; null without any of them. */
@Composable
private fun overview(snap: StatusSnapshot?): Overview? {
    val s = snap?.status ?: return null
    s.begun?.let { b ->
        return Overview(
            title = b.name,
            line = startingText(b, rememberWait(snap).value),
            length = null,
            running = false,
            begins = true,
            picture = { h ->
                Box(Modifier.size(h), contentAlignment = Alignment.Center) { CircularProgressIndicator(Modifier.size(h * 0.7f), strokeWidth = 3.dp) }
            },
        )
    }
    s.video?.let { v ->
        val onTv = listOfNotNull(stringResource(R.string.video_on_tv), v.year?.toString()).joinToString(" · ")
        val channel = v.channel
        val online = v.online
        return Overview(
            title = v.title,
            line = channel?.let { onAirTitle(it) } ?: onTv,
            length = v.durationMs.takeIf { channel == null },
            running = v.running,
            picture = { h ->
                when {
                    channel != null -> ChannelLogo(channel, h.value.toInt())
                    online != null -> Thumbnail(online.thumbnail, h.value.toInt() * 16 / 9)
                    else -> Poster(v.id, v.hasPoster, 128, Modifier.height(h))
                }
            },
        )
    }
    s.radio?.let { r ->
        return Overview(
            title = r.station.name,
            line = radioStateText(r)?.takeIf { r.state != "playing" } ?: r.title?.takeIf { it.isNotBlank() } ?: stringResource(R.string.radio_title),
            length = null,
            running = r.running,
            next = R.string.radio_next,
            picture = { h -> StationLogo(r.station, h) },
        )
    }
    s.web?.let { w ->
        return Overview(
            title = w.name.ifBlank { w.url },
            line = w.title.takeIf { it.isNotBlank() && it != w.name } ?: webStateText(w),
            length = null,
            running = w.playing,
            pausable = w.media,
            picture = { h -> Icon(Icons.Filled.Language, null, Modifier.size(h).padding(4.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant) },
        )
    }
    val track = s.current?.track ?: return null
    return Overview(
        title = track.title,
        line = track.artist,
        length = s.durationMs ?: track.durationMs,
        running = s.state == PlayState.PLAYING,
        next = R.string.action_next,
        picture = { h -> Cover(track.albumId, 128, Modifier.size(h)) },
    )
}

/** How far it has played; nothing for what has no end. Alone here, as it changes four times a second. */
@Composable
private fun Progress(snap: StatusSnapshot?, length: Long?, modifier: Modifier) {
    if (length == null || length <= 0) return
    val position by rememberPosition(snap)
    LinearProgressIndicator(
        progress = { (position.toFloat() / length).coerceIn(0f, 1f) },
        modifier = modifier,
        drawStopIndicator = {},
    )
}

/** Play or pause, and the next one where there is one; for what is being started: stop. */
@Composable
private fun Buttons(o: Overview, repo: PlayerRepository) {
    if (o.begins) {
        IconButton(onClick = { repo.command { stop() } }) { Icon(Icons.Filled.Stop, stringResource(R.string.action_stop)) }
        return
    }
    if (o.pausable) PlayPauseButton(o.running)
    if (o.next != null) {
        IconButton(onClick = { repo.command { next() } }) { Icon(Icons.Filled.SkipNext, stringResource(o.next)) }
    }
}

/** The colour of the bars: they stand out while something is being started, as nothing else moves then. */
@Composable
private fun barColor(o: Overview, usual: Color): Color = if (o.begins) MaterialTheme.colorScheme.secondaryContainer else usual

/**
 * What plays, in a bar below the other screens, in windows too narrow for
 * [TopPlayer]; nothing without anything current. A tap opens "Now playing"
 * ([onOpen]). The bar keeps its content clear of the system navigation bar,
 * which lies under it beside a navigation rail (under the app's navigation
 * bar, that bar has taken it).
 */
@Composable
fun MiniPlayer(onOpen: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val o = overview(snap) ?: return
    Surface(color = barColor(o, MaterialTheme.colorScheme.surface), tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        Column(Modifier.navigationBarsPadding()) {
            Progress(snap, o.length, Modifier.fillMaxWidth())
            Row(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                o.picture(48.dp)
                Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                    Text(o.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        o.line,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Buttons(o, repo)
            }
        }
    }
}

/**
 * The same in the top bar of wide windows (see [AppBar]), where it takes no
 * height from the screen below; it fills the width it is given.
 */
@Composable
fun TopPlayer(onOpen: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val o = overview(snap) ?: return
    Surface(
        onClick = onOpen,
        shape = RoundedCornerShape(12.dp),
        color = barColor(o, MaterialTheme.colorScheme.surfaceContainerHigh),
        contentColor = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.fillMaxWidth().height(TOP_PLAYER_HEIGHT),
    ) {
        Box(Modifier.fillMaxSize()) {
            Row(Modifier.fillMaxSize().padding(start = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                o.picture(40.dp)
                Column(Modifier.weight(1f).padding(horizontal = 10.dp)) {
                    Text(o.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleSmall)
                    Text(
                        o.line,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Buttons(o, repo)
            }
            Progress(snap, o.length, Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(3.dp))
        }
    }
}

private val TOP_PLAYER_HEIGHT = 52.dp
