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
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LongState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.Overlay
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.Queue
import io.github.hofheinz.prmp.api.RepeatMode
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Connection
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.data.NowLayout
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.HeartTransport
import io.github.hofheinz.prmp.ui.components.NowButtonRows
import io.github.hofheinz.prmp.ui.components.PlayPauseButton
import io.github.hofheinz.prmp.ui.components.SeekBar
import io.github.hofheinz.prmp.ui.components.StopButton
import io.github.hofheinz.prmp.ui.components.TransportButton
import io.github.hofheinz.prmp.ui.components.TransportSizes
import io.github.hofheinz.prmp.ui.components.TvPowerButton
import io.github.hofheinz.prmp.ui.components.VolumeButtons
import io.github.hofheinz.prmp.ui.components.rememberPosition
import io.github.hofheinz.prmp.ui.components.rememberSeek
import io.github.hofheinz.prmp.ui.components.tvPowerWidth
import io.github.hofheinz.prmp.ui.components.volumeWidth
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.holds
import io.github.hofheinz.prmp.ui.pages.InfoPageButton
import io.github.hofheinz.prmp.ui.pages.infoPageWidth
import io.github.hofheinz.prmp.ui.photos.SlideshowBar
import io.github.hofheinz.prmp.ui.photos.SlideshowNow
import io.github.hofheinz.prmp.ui.radio.RadioNowPlaying
import io.github.hofheinz.prmp.ui.toggleFavorite
import io.github.hofheinz.prmp.ui.tv.details
import io.github.hofheinz.prmp.ui.videos.StartingView
import io.github.hofheinz.prmp.ui.videos.VideoNowPlaying
import io.github.hofheinz.prmp.ui.videos.rememberWait
import io.github.hofheinz.prmp.ui.web.WebNowPlaying

/**
 * The Now playing tab: what is starting, a video, the radio or a web page
 * in their own views, else the music (cover, track, position). The controls
 * are the same rows for all of them, as arranged in the settings.
 */
@Composable
fun NowPlayingScreen(onOpenAlbum: (String) -> Unit, onCustomize: () -> Unit, onQueue: () -> Unit) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val snap by repo.status.collectAsStateWithLifecycle()
    val position = rememberPosition(snap)
    val s = snap?.status
    val rows = prefs.now.rows
    val starting = s?.starting
    val video = s?.video
    val radio = s?.radio
    val web = s?.web
    val slideshow = s?.slideshow
    when {
        // Nothing known of the player yet (not connected since the app started).
        s == null -> NowFrame("now-playing", onCustomize) {
            val connection by repo.connection.collectAsStateWithLifecycle()
            NothingPlays(if (connection == Connection.CONNECTING) R.string.now_connecting else R.string.now_not_connected)
        }
        starting != null -> NowFrame("now-playing", onCustomize) { StartingView(starting, onCancel = { repo.command { stop() } }) }
        video != null -> NowFrame("now-playing", onCustomize) { VideoNowPlaying(s, video, position, rememberWait(snap), rows) }
        radio != null -> NowFrame("radio", onCustomize, slideshow = slideshow) { RadioNowPlaying(s, radio, rows) }
        web != null -> NowFrame("web", onCustomize, slideshow = slideshow) { WebNowPlaying(s, web, rows) }
        // Photos on the TV, and nothing to hear.
        slideshow != null && s.track == null -> NowFrame("photos", onCustomize) { SlideshowNow(slideshow) }
        // The queue is a tab of Music; the button opens it from here.
        else -> NowFrame("now-playing", onCustomize, onQueue.takeIf { s.has(Part.MUSIC) }, slideshow) {
            val track = s.track
            if (track == null) NothingPlays(R.string.now_nothing) { GoOn(s); TvButtons(s, rows) } else MusicNowPlaying(s, track, position, prefs.now, onOpenAlbum)
        }
    }
}

/**
 * [content] below what is there whatever plays: the queue ([onQueue], for
 * music), the [help] and the layout of this screen (its buttons, the
 * details); and photos on the TV meanwhile ([slideshow]).
 */
@Composable
private fun NowFrame(help: String, onCustomize: () -> Unit, onQueue: (() -> Unit)? = null, slideshow: Overlay? = null, content: @Composable () -> Unit) {
    val tint = MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp)) {
            if (onQueue != null) IconButton(onClick = onQueue) { Icon(Icons.AutoMirrored.Filled.QueueMusic, stringResource(R.string.nav_queue), tint = tint) }
            Spacer(Modifier.weight(1f))
            HelpAction(help)
            IconButton(onClick = onCustomize) { Icon(Icons.Filled.Tune, stringResource(R.string.settings_now_layout), tint = tint) }
        }
        slideshow?.let { SlideshowBar(it) }
        Box(Modifier.weight(1f).fillMaxWidth()) { content() }
    }
}

/** In place of what plays: [text], and [below] it what can be done all the same. */
@Composable
private fun NothingPlays(text: Int, below: @Composable () -> Unit = {}) {
    Column(
        Modifier.fillMaxSize().padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
    ) {
        Text(stringResource(text), style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
        below()
    }
}

/** After a stop, the queue can go on with the track it was stopped at. */
@Composable
private fun GoOn(s: PlayerStatus) {
    val repo = LocalContext.current.app.repository
    val track = s.current?.track ?: return
    val busy by repo.playBusy.collectAsStateWithLifecycle()
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        FilledTonalButton(onClick = repo::togglePlay, enabled = !busy) {
            Icon(Icons.Filled.PlayArrow, null, Modifier.size(ButtonDefaults.IconSize))
            Spacer(Modifier.size(ButtonDefaults.IconSpacing))
            Text(stringResource(R.string.now_play_queue))
        }
        Text(
            listOf(track.title, track.artist).filter { it.isNotBlank() }.joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** With nothing playing, the TV may be on all the same, or is to come on; and an information page needs nothing to play. */
@Composable
private fun TvButtons(s: PlayerStatus, rows: List<List<NowButton>>) {
    val info by LocalContext.current.app.repository.info.collectAsStateWithLifecycle()
    val z = TransportSizes.Roomy
    Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        if (infoPageWidth(info, z) != null && rows.any { NowButton.INFO_PAGE in it }) InfoPageButton(s, info, z)
        if (tvPowerWidth(s, z) != null && rows.any { NowButton.TV_OFF in it }) TvPowerButton(s, z)
    }
}

/** The current track: its cover, names, position and controls. */
@Composable
private fun MusicNowPlaying(s: PlayerStatus, track: Track, position: LongState, now: NowLayout, onOpenAlbum: (String) -> Unit) {
    val nav = LocalNavigator.current
    val queue by LocalContext.current.app.repository.queue.collectAsStateWithLifecycle()
    BoxWithConstraints(Modifier.fillMaxSize().padding(start = 24.dp, end = 24.dp, bottom = 24.dp)) {
        // Landscape: cover and controls side by side, the controls scrolling
        // if need be (a phone on its side has too little height for both
        // one above the other).
        val wide = maxWidth > maxHeight * 1.2f
        val coverSize = if (wide) minOf(maxHeight, maxWidth / 2) else minOf(maxWidth, maxHeight * 0.5f)
        val info: @Composable () -> Unit = {
            Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.widthIn(max = 640.dp)) {
                Text(track.title, style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(
                    track.artist,
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.primary,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.clickable(enabled = track.albumartist.isNotEmpty(), role = Role.Button) { nav.artist(track.albumartist) }.padding(vertical = 6.dp),
                )
                Text(
                    listOfNotNull(track.album, track.date?.take(4)).joinToString(" · "),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.clickable(enabled = track.albumId.isNotEmpty(), role = Role.Button) { onOpenAlbum(track.albumId) }.padding(vertical = 6.dp),
                )
                if (now.details) Details(track, s, queue)
                Spacer(Modifier.height(12.dp))
                Transport(s, position, now.rows, track, onInfo = { nav.trackInfo(track.id) })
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
private fun Transport(s: PlayerStatus, position: LongState, rows: List<List<NowButton>>, track: Track, onInfo: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val favs by repo.favorites.collectAsStateWithLifecycle()
    val duration = s.durationMs ?: s.current?.track?.durationMs ?: 0L
    val seek = rememberSeek(s.current?.itemId, { position.longValue }, duration) { ms -> repo.command { seek(ms) } }

    SeekBar(seek, enabled = true)
    Spacer(Modifier.height(8.dp))
    val vol = s.volume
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
            NowButton.PLAY_PAUSE -> PlayPauseButton(s.state == PlayState.PLAYING, filled = true, size = z.play, iconSize = z.playIcon)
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
                        stringResource(
                            when (s.repeat) {
                                RepeatMode.OFF -> R.string.action_repeat
                                RepeatMode.ALL -> R.string.action_repeat_all
                                RepeatMode.ONE -> R.string.action_repeat_one
                            },
                        ),
                        Modifier.size(z.otherIcon),
                    )
                }
            }
            NowButton.STOP -> StopButton(z, onClick = { repo.command { stop() } })
            NowButton.FAVORITE -> if (favs != null) {
                val fav = favs.holds(FavKind.TRACK, track.favoriteKey)
                HeartTransport(fav, z) { repo.toggleFavorite(track) }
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
