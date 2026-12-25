package io.github.hofheinz.prmp.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Queue
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemColors
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.Album
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.ui.components.Cover

/** What to add to a playlist: tracks, an album or the whole queue. */
data class PlaylistSource(val tracks: List<Long> = emptyList(), val album: String? = null, val fromQueue: Boolean = false)

/**
 * Navigation and app-wide dialogs, provided by the main scaffold through
 * [LocalNavigator]. Each call opens a screen (or dialog) on top of the
 * current one; main thread.
 */
interface Navigator {
    fun album(id: String)
    fun artist(name: String)
    fun trackInfo(id: Long)
    fun playlist(id: Long)
    fun addToPlaylist(source: PlaylistSource)
    fun musicBrainz(kind: MbKind, id: String)
    fun lyrics(trackId: Long)
    fun smartShuffle()
    /** The queue: Music, its Queue tab. */
    fun queue()
    /** The help on [topic] (see `assets/help`). */
    fun help(topic: String)
    /** Teletext of [channel] (0: the channel playing). */
    fun teletext(channel: Long)
    /** The information pages in the app, beginning with [page] (from 0). */
    fun infoPages(page: Int)
}

/** The [Navigator] of the main scaffold; outside it (previews, tests) every call does nothing. */
val LocalNavigator = staticCompositionLocalOf<Navigator> {
    object : Navigator {
        override fun album(id: String) {}
        override fun artist(name: String) {}
        override fun help(topic: String) {}
        override fun trackInfo(id: Long) {}
        override fun playlist(id: Long) {}
        override fun addToPlaylist(source: PlaylistSource) {}
        override fun musicBrainz(kind: MbKind, id: String) {}
        override fun lyrics(trackId: Long) {}
        override fun smartShuffle() {}
        override fun queue() {}
        override fun teletext(channel: Long) {}
        override fun infoPages(page: Int) {}
    }
}

/**
 * Opens a MusicBrainz page: in the app if online information is enabled,
 * otherwise on musicbrainz.org in the browser.
 */
@Composable
fun rememberMusicBrainzOpener(): (MbKind, String) -> Unit {
    val ctx = LocalContext.current
    val nav = LocalNavigator.current
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val inApp = prefs.onlineMetadata
    return remember(inApp, nav) {
        { kind, id -> if (inApp) nav.musicBrainz(kind, id) else openUrl(ctx, kind.webUrl(id)) }
    }
}

// ---- queue actions on tracks and albums ----

/** Insert after the current track and play it; the rest of the queue stays. */
fun PlayerRepository.playNow(tracks: List<Long>) = addAndPlay { queueAdd(tracks = tracks, mode = AddMode.NEXT) }

/** Replace the queue and play, starting at [start]. */
fun PlayerRepository.replaceAndPlay(tracks: List<Long>, start: Int = 0) =
    addAndPlay(start) { queueAdd(tracks = tracks, mode = AddMode.REPLACE) }

/** Add to the queue as [mode] says without playing; shows [done] when added. */
fun PlayerRepository.enqueue(tracks: List<Long>, mode: AddMode, done: String) = command {
    queueAdd(tracks = tracks, mode = mode)
    message(done)
}

/** Replace the queue with the album and play its track at [start]. */
fun PlayerRepository.playAlbum(id: String, start: Int = 0) = addAndPlay(start) { queueAdd(album = id, mode = AddMode.REPLACE) }
/** Insert the album after the current track and play it. */
fun PlayerRepository.playAlbumNow(id: String) = addAndPlay { queueAdd(album = id, mode = AddMode.NEXT) }
/** As [enqueue], for a whole album. */
fun PlayerRepository.enqueueAlbum(id: String, mode: AddMode, done: String) = command {
    queueAdd(album = id, mode = mode)
    message(done)
}

/** An entry of a drop-down menu: [text] a string resource. */
@Composable
fun MenuItem(text: Int, icon: ImageVector, onClick: () -> Unit) {
    DropdownMenuItem(text = { Text(stringResource(text)) }, leadingIcon = { Icon(icon, null) }, onClick = onClick)
}

/**
 * The menu of a track: queue actions, playlists, favourite, info, album and
 * artist. [extra] adds context items (e.g. in the queue) at the top.
 */
@Composable
fun TrackMenu(
    t: Track,
    expanded: Boolean,
    onDismiss: () -> Unit,
    extra: (@Composable (dismiss: () -> Unit) -> Unit)? = null,
    showQueueActions: Boolean = true,
) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val favs by repo.favorites.collectAsStateWithLifecycle()
    val fav = favs?.keys?.contains("track:${t.favoriteKey}") == true
    val next = stringResource(R.string.msg_play_next)
    val added = stringResource(R.string.msg_added)
    fun go(f: () -> Unit) = { onDismiss(); f() }
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss) {
        if (extra != null) {
            extra(onDismiss)
            HorizontalDivider()
        }
        if (showQueueActions) {
            MenuItem(R.string.action_play_now, Icons.Filled.PlayArrow, go { repo.playNow(listOf(t.id)) })
            MenuItem(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay, go { repo.enqueue(listOf(t.id), AddMode.NEXT, next) })
            MenuItem(R.string.action_add_to_queue, Icons.Filled.Queue, go { repo.enqueue(listOf(t.id), AddMode.END, added) })
            MenuItem(R.string.action_replace_queue, Icons.Filled.SwapHoriz, go { repo.replaceAndPlay(listOf(t.id)) })
        }
        MenuItem(R.string.action_add_to_playlist, Icons.AutoMirrored.Filled.PlaylistAdd, go { nav.addToPlaylist(PlaylistSource(tracks = listOf(t.id))) })
        if (favs != null) {
            MenuItem(
                if (fav) R.string.action_unfavorite else R.string.action_favorite,
                if (fav) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                go { repo.setFavorite(FavKind.TRACK, t.id.toString(), t.favoriteKey, !fav) },
            )
        }
        MenuItem(R.string.action_info, Icons.Filled.Info, go { nav.trackInfo(t.id) })
        MenuItem(R.string.action_lyrics, Icons.Filled.Lyrics, go { nav.lyrics(t.id) })
        if (t.albumId.isNotEmpty()) MenuItem(R.string.action_go_album, Icons.Filled.Album, go { nav.album(t.albumId) })
        if (t.albumartist.isNotEmpty()) MenuItem(R.string.action_go_artist, Icons.Filled.Person, go { nav.artist(t.albumartist) })
    }
}

/** The menu of an album (on the album screen and in grids). */
@Composable
fun AlbumMenu(a: Album, expanded: Boolean, onDismiss: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val favs by repo.favorites.collectAsStateWithLifecycle()
    val fav = favs?.keys?.contains("album:${a.favoriteKey}") == true
    val next = stringResource(R.string.msg_play_next)
    val added = stringResource(R.string.msg_added)
    fun go(f: () -> Unit) = { onDismiss(); f() }
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss) {
        MenuItem(R.string.action_play, Icons.Filled.PlayArrow, go { repo.playAlbum(a.id) })
        MenuItem(R.string.action_play_now_keep, Icons.Filled.PlayArrow, go { repo.playAlbumNow(a.id) })
        MenuItem(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay, go { repo.enqueueAlbum(a.id, AddMode.NEXT, next) })
        MenuItem(R.string.action_add_to_queue, Icons.Filled.Queue, go { repo.enqueueAlbum(a.id, AddMode.END, added) })
        MenuItem(R.string.action_add_to_playlist, Icons.AutoMirrored.Filled.PlaylistAdd, go { nav.addToPlaylist(PlaylistSource(album = a.id)) })
        if (favs != null) {
            MenuItem(
                if (fav) R.string.action_unfavorite else R.string.action_favorite,
                if (fav) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                go { repo.setFavorite(FavKind.ALBUM, a.id, a.favoriteKey, !fav) },
            )
        }
        if (a.albumartist.isNotEmpty()) MenuItem(R.string.action_go_artist, Icons.Filled.Person, go { nav.artist(a.albumartist) })
    }
}

/**
 * A track in a list. Tapping does what the settings say; [onPlayFromHere]
 * is the list-specific "play this list from here".
 */
@Composable
fun TrackRow(
    t: Track,
    onPlayFromHere: () -> Unit,
    modifier: Modifier = Modifier,
    number: String? = null,
    supporting: String? = null,
    trailing: (@Composable () -> Unit)? = null,
    colors: ListItemColors = ListItemDefaults.colors(),
    menuExtra: (@Composable (dismiss: () -> Unit) -> Unit)? = null,
    tap: TapAction? = null,
    queueActions: Boolean = true,
    /** Long-press action; null: the library setting. */
    longPress: TapAction? = null,
    /** Replaces the long-press action (queue and playlists). */
    onLongClick: (() -> Unit)? = null,
    longPressEnabled: Boolean = true,
) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val nav = LocalNavigator.current
    var menu by remember { mutableStateOf(false) }
    val next = stringResource(R.string.msg_play_next)
    val added = stringResource(R.string.msg_added)
    fun run(a: TapAction) {
        when (a) {
            TapAction.PLAY_FROM_HERE -> onPlayFromHere()
            TapAction.PLAY_NOW -> repo.playNow(listOf(t.id))
            TapAction.PLAY_NEXT -> repo.enqueue(listOf(t.id), AddMode.NEXT, next)
            TapAction.ADD_TO_QUEUE -> repo.enqueue(listOf(t.id), AddMode.END, added)
            TapAction.SHOW_MENU -> menu = true
            TapAction.SHOW_INFO -> nav.trackInfo(t.id)
            TapAction.ADD_TO_PLAYLIST -> nav.addToPlaylist(PlaylistSource(tracks = listOf(t.id)))
            TapAction.FAVORITE -> repo.setFavorite(FavKind.TRACK, t.id.toString(), t.favoriteKey, !repo.isFavorite(FavKind.TRACK, t.favoriteKey))
        }
    }
    val onTap: () -> Unit = { run(tap ?: prefs.tap) }
    val onLong: (() -> Unit)? = when {
        !longPressEnabled -> null
        onLongClick != null -> onLongClick
        else -> {
            { run(longPress ?: prefs.longPress) }
        }
    }
    ListItem(
        leadingContent = if (number == null) {
            { Cover(t.albumId, 128, Modifier.size(44.dp)) }
        } else {
            {
                Text(
                    number,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.width(28.dp),
                )
            }
        },
        headlineContent = { Text(t.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = supporting?.let { { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis) } },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                trailing?.invoke()
                Text(formatDuration(t.durationMs), style = MaterialTheme.typography.bodySmall)
                Box {
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    TrackMenu(t, menu, { menu = false }, menuExtra, queueActions)
                }
            }
        },
        colors = colors,
        modifier = modifier.fillMaxWidth().combinedClickable(onLongClick = onLong, onClick = onTap),
    )
}

/** Runs a tap/long-press action on an album (library grids). */
fun runAlbumAction(a: TapAction, album: Album, repo: PlayerRepository, nav: Navigator, next: String, added: String, open: () -> Unit, menu: () -> Unit) {
    when (a) {
        TapAction.PLAY_FROM_HERE -> repo.playAlbum(album.id)
        TapAction.PLAY_NOW -> repo.playAlbumNow(album.id)
        TapAction.PLAY_NEXT -> repo.enqueueAlbum(album.id, AddMode.NEXT, next)
        TapAction.ADD_TO_QUEUE -> repo.enqueueAlbum(album.id, AddMode.END, added)
        TapAction.SHOW_MENU -> menu()
        TapAction.SHOW_INFO -> open()
        TapAction.ADD_TO_PLAYLIST -> nav.addToPlaylist(PlaylistSource(album = album.id))
        TapAction.FAVORITE -> repo.setFavorite(FavKind.ALBUM, album.id, album.favoriteKey, !repo.isFavorite(FavKind.ALBUM, album.favoriteKey))
    }
}
