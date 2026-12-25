package io.github.hofheinz.prmp.ui.nowplaying

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Tune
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.Queue
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.RepeatMode
import io.github.hofheinz.prmp.data.Connection
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.NowButtonRows
import io.github.hofheinz.prmp.ui.components.StopButton
import io.github.hofheinz.prmp.ui.components.TransportButton
import io.github.hofheinz.prmp.ui.components.TransportSizes
import io.github.hofheinz.prmp.ui.components.TvPowerButton
import io.github.hofheinz.prmp.ui.pages.InfoPageButton
import io.github.hofheinz.prmp.ui.pages.infoPageWidth
import io.github.hofheinz.prmp.ui.components.VolumeButtons
import io.github.hofheinz.prmp.ui.components.rememberPosition
import io.github.hofheinz.prmp.ui.components.tvPowerWidth
import io.github.hofheinz.prmp.ui.components.volumeWidth
import io.github.hofheinz.prmp.ui.formatDuration

/** The Now playing tab: what is starting, a video, the radio or a web page in their own views, else the music (cover, track, position, controls as arranged in the settings). */
@Composable
fun NowPlayingScreen(onOpenAlbum: (String) -> Unit, onCustomize: () -> Unit, onQueue: () -> Unit) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val queue by repo.queue.collectAsStateWithLifecycle()
    val nav = LocalNavigator.current
    val snap by repo.status.collectAsStateWithLifecycle()
    val position = rememberPosition(snap)
    val s = snap?.status
    val track = s?.current?.track
    // Customizing the buttons is there whatever plays (the same rows for
    // music, videos and radio).
    s?.starting?.let {
        WithCustomize(onCustomize) { io.github.hofheinz.prmp.ui.videos.StartingView(it) }
        return
    }
    s?.video?.let { v ->
        WithCustomize(onCustomize) { io.github.hofheinz.prmp.ui.videos.VideoNowPlaying(s, v, position, prefs.now.rows) }
        return
    }
    s?.radio?.let { r ->
        io.github.hofheinz.prmp.ui.radio.RadioNowPlaying(s, r, prefs.now.rows, onCustomize)
        return
    }
    s?.web?.let { w ->
        io.github.hofheinz.prmp.ui.web.WebNowPlaying(s, w, prefs.now.rows, onCustomize)
        return
    }

    // Nothing known of the player yet (not connected since the app started).
    if (s == null) {
        val connection by repo.connection.collectAsStateWithLifecycle()
        Box(Modifier.fillMaxSize().padding(24.dp)) {
            Text(
                stringResource(if (connection == Connection.CONNECTING) R.string.now_connecting else R.string.now_not_connected),
                style = MaterialTheme.typography.titleMedium,
                textAlign = TextAlign.Center,
                modifier = Modifier.align(Alignment.Center),
            )
        }
        return
    }

    BoxWithConstraints(Modifier.fillMaxSize().padding(24.dp)) {
        // The queue is a tab of Music; this opens it from here.
        IconButton(onClick = onQueue, modifier = Modifier.align(Alignment.TopStart).zIndex(1f)) {
            Icon(Icons.AutoMirrored.Filled.QueueMusic, stringResource(R.string.nav_queue), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        CustomizeButton(onCustomize, Modifier.align(Alignment.TopEnd).zIndex(1f))
        // Landscape: cover and controls side by side, the controls scrolling
        // if need be (a phone on its side has too little height for both
        // one above the other).
        val wide = maxWidth > maxHeight * 1.2f
        if (track == null) {
            Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(stringResource(R.string.now_nothing), style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
                // The TV may be on all the same, or is to come on; an
                // information page needs nothing to play.
                val info by repo.info.collectAsStateWithLifecycle()
                val z = TransportSizes.Roomy
                val power = tvPowerWidth(s, z) != null && prefs.now.rows.any { NowButton.TV_OFF in it }
                val page = infoPageWidth(info, z) != null && prefs.now.rows.any { NowButton.INFO_PAGE in it }
                if (power || page) {
                    Spacer(Modifier.height(16.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        if (page) InfoPageButton(s, info, z)
                        if (power) TvPowerButton(s, z)
                    }
                }
            }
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
                if (prefs.now.details) Details(track, s, queue)
                Spacer(Modifier.height(16.dp))
                Transport(s, position, prefs.now.rows, track, onInfo = { nav.trackInfo(track.id) })
            }
        }
        if (wide) {
            Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(32.dp)) {
                Cover(track.albumId, 1024, Modifier.size(coverSize), corner = 12.dp)
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) { info() }
            }
        } else {
            Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                // The cover gives way, so the controls always fit (small phones,
                // details shown, larger interface size).
                Cover(track.albumId, 1024, Modifier.weight(1f, fill = false).sizeIn(maxWidth = coverSize, maxHeight = coverSize), corner = 12.dp)
                Spacer(Modifier.height(24.dp))
                info()
            }
        }
    }
}

/** The button that opens the layout of this screen (its buttons, the details). */
@Composable
fun CustomizeButton(onCustomize: () -> Unit, modifier: Modifier = Modifier) {
    IconButton(onClick = onCustomize, modifier = modifier) {
        Icon(Icons.Filled.Tune, stringResource(R.string.settings_now_layout), tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** [content] with [CustomizeButton] in the top corner, where the music screen has it. */
@Composable
private fun WithCustomize(onCustomize: () -> Unit, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize()) {
        content()
        CustomizeButton(onCustomize, Modifier.align(Alignment.TopEnd).padding(24.dp).zIndex(1f))
    }
}

/** More about the current track: numbers, genre, album artist, queue position, next track. */
@Composable
private fun Details(track: Track, s: PlayerStatus, queue: Queue?) {
    val order = queue?.inPlayOrder().orEmpty()
    val idx = order.indexOfFirst { it.id == s.current?.itemId }
    val next = order.getOrNull(idx + 1)?.track ?: if (s.repeat == RepeatMode.ALL) order.firstOrNull()?.track else null
    val lines = listOfNotNull(
        track.albumartist.takeIf { it.isNotEmpty() && it != track.artist }?.let { stringResource(R.string.now_album_artist, it) },
        listOfNotNull(
            track.trackNo?.let { n -> if ((track.discNo ?: 1) > 1) stringResource(R.string.now_disc_track, track.discNo ?: 1, n) else stringResource(R.string.now_track, n) },
            track.genre,
            if (idx >= 0) stringResource(R.string.now_queue_position, idx + 1, order.size) else null,
        ).joinToString(" · ").takeIf { it.isNotEmpty() },
        next?.let { stringResource(R.string.now_up_next, it.title, it.artist) },
    )
    Spacer(Modifier.height(8.dp))
    for (l in lines) {
        Text(
            l,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun Transport(s: PlayerStatus, position: Long, rows: List<List<NowButton>>, track: Track, onInfo: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val favs by repo.favorites.collectAsStateWithLifecycle()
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
    val vol = s.volumeControl
    val info by repo.info.collectAsStateWithLifecycle()
    NowButtonRows(
        rows,
        { b, z ->
            when (b) {
                NowButton.VOLUME -> volumeWidth(vol, z)
                NowButton.TV_OFF -> tvPowerWidth(s, z)
                NowButton.INFO_PAGE -> infoPageWidth(info, z)
                NowButton.LAST_CHANNEL -> null
                else -> z.width(b) { 0.dp }
            }
        },
    ) { b, z ->
        when (b) {
            NowButton.SHUFFLE -> IconToggleButton(
                checked = s.shuffle,
                onCheckedChange = { on -> repo.command { setOptions(shuffle = on) } },
                modifier = Modifier.size(z.other),
            ) {
                Icon(Icons.Filled.Shuffle, stringResource(R.string.action_shuffle), Modifier.size(z.otherIcon))
            }
            NowButton.PREVIOUS -> TransportButton(
                Icons.Filled.SkipPrevious, stringResource(R.string.action_previous), z.skip, z.skipIcon, { repo.command { previous() } },
            )
            NowButton.PLAY_PAUSE -> FilledIconButton(onClick = repo::togglePlay, modifier = Modifier.size(z.play)) {
                if (s.state == PlayState.PLAYING) {
                    Icon(Icons.Filled.Pause, stringResource(R.string.action_pause), Modifier.size(z.playIcon))
                } else {
                    Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play), Modifier.size(z.playIcon))
                }
            }
            NowButton.NEXT -> TransportButton(
                Icons.Filled.SkipNext, stringResource(R.string.action_next), z.skip, z.skipIcon, { repo.command { next() } },
            )
            NowButton.REPEAT -> {
                val nextRepeat = when (s.repeat) {
                    RepeatMode.OFF -> RepeatMode.ALL
                    RepeatMode.ALL -> RepeatMode.ONE
                    RepeatMode.ONE -> RepeatMode.OFF
                }
                IconToggleButton(
                    checked = s.repeat != RepeatMode.OFF,
                    onCheckedChange = { repo.command { setOptions(repeat = nextRepeat) } },
                    modifier = Modifier.size(z.other),
                ) {
                    Icon(
                        if (s.repeat == RepeatMode.ONE) Icons.Filled.RepeatOne else Icons.Filled.Repeat,
                        stringResource(R.string.action_repeat),
                        Modifier.size(z.otherIcon),
                    )
                }
            }
            NowButton.STOP -> StopButton(z, onClick = { repo.command { stop() } }, enabled = s.state != PlayState.STOPPED)
            NowButton.FAVORITE -> if (favs != null) {
                val fav = favs?.keys?.contains("track:${track.favoriteKey}") == true
                TransportButton(
                    if (fav) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                    stringResource(if (fav) R.string.action_unfavorite else R.string.action_favorite),
                    z.other,
                    z.otherIcon,
                    { repo.setFavorite(FavKind.TRACK, track.id.toString(), track.favoriteKey, !fav) },
                    tint = if (fav) MaterialTheme.colorScheme.primary else Color.Unspecified,
                )
            }
            NowButton.INFO -> TransportButton(Icons.Filled.Info, stringResource(R.string.action_info), z.other, z.otherIcon, onInfo)
            NowButton.LYRICS -> TransportButton(
                Icons.Filled.Lyrics, stringResource(R.string.action_lyrics), z.other, z.otherIcon, { nav.lyrics(track.id) },
            )
            NowButton.ADD_TO_PLAYLIST -> TransportButton(
                Icons.AutoMirrored.Filled.PlaylistAdd,
                stringResource(R.string.action_add_to_playlist),
                z.other,
                z.otherIcon,
                { nav.addToPlaylist(PlaylistSource(tracks = listOf(track.id))) },
            )
            NowButton.VOLUME -> VolumeButtons(vol, z)
            NowButton.TV_OFF -> TvPowerButton(s, z)
            NowButton.INFO_PAGE -> InfoPageButton(s, info, z)
            NowButton.LAST_CHANNEL -> {}
        }
    }
}
