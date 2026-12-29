package io.github.hofheinz.prmp.ui

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.HeartBroken
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Queue
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemColors
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.Album
import io.github.hofheinz.prmp.api.Artist
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.Favorites
import io.github.hofheinz.prmp.api.PlaylistQueueResult
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.photos.PhotoRoute
import io.github.hofheinz.prmp.ui.photos.PhotosTab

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
    /** One of the screens of photos: an album, a folder, a photo, …. */
    fun photos(route: PhotoRoute)
    /** The Photos tab, its [tab]. */
    fun photosTab(tab: PhotosTab)
    /** Sending photos of this device to a computer. */
    fun sendToComputer()
    /** The settings, their tab for TV and video: there the TV guide is set up. */
    fun tvSettings()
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
        override fun photos(route: PhotoRoute) {}
        override fun photosTab(tab: PhotosTab) {}
        override fun sendToComputer() {}
        override fun tvSettings() {}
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

/** Say where something went in the queue. */
internal fun PlayerRepository.queued(mode: AddMode) = message(if (mode == AddMode.NEXT) R.string.msg_play_next else R.string.msg_added)

/** Add to the queue as [mode] says without playing. */
fun PlayerRepository.enqueue(tracks: List<Long>, mode: AddMode) = command {
    queueAdd(tracks = tracks, mode = mode)
    queued(mode)
}

/** Replace the queue with the album and play its track at [start]. */
fun PlayerRepository.playAlbum(id: String, start: Int = 0) = addAndPlay(start) { queueAdd(album = id, mode = AddMode.REPLACE) }
/** Insert the album after the current track and play it. */
fun PlayerRepository.playAlbumNow(id: String) = addAndPlay { queueAdd(album = id, mode = AddMode.NEXT) }
/** As [enqueue], for a whole album. */
fun PlayerRepository.enqueueAlbum(id: String, mode: AddMode) = command {
    queueAdd(album = id, mode = mode)
    queued(mode)
}

/** Whether [key] is a favourite of [kind]; false while they are not known. */
fun Favorites?.holds(kind: FavKind, key: String): Boolean = this?.keys?.contains("${kind.wire}:$key") == true

/** Make [t] a favourite, or no longer. */
fun PlayerRepository.toggleFavorite(t: Track) = setFavorite(FavKind.TRACK, t.id.toString(), t.favoriteKey, !isFavorite(FavKind.TRACK, t.favoriteKey))

/** Add a playlist to the queue as [mode] says; replacing the queue, play it from the entry at [start]. */
fun PlayerRepository.queuePlaylist(id: Long, mode: AddMode, start: Int? = null) {
    if (mode == AddMode.REPLACE) {
        // An entry whose track is gone is not in the queue.
        addThenPlay<PlaylistQueueResult> { r -> r.itemIds.drop(start ?: 0).firstOrNull { it != null } ?: r.firstItem }.invoke { playlistQueue(id, mode) }
    } else {
        command {
            playlistQueue(id, mode)
            queued(mode)
        }
    }
}

/** Who made the track and what it is on, for a second line. */
val Track.line: String get() = listOf(artist, album).filter { it.isNotEmpty() }.joinToString(" · ")

/** The menu entry that adds a favourite or removes it ([on]). */
@Composable
fun FavoriteItem(on: Boolean, onClick: () -> Unit) = MenuItem(
    if (on) R.string.action_unfavorite else R.string.action_favorite,
    if (on) Icons.Filled.HeartBroken else Icons.Filled.FavoriteBorder,
    onClick = onClick,
)

/** The same for music, by its [id] in the library and its favourite [key]; nothing while the favourites are not known. */
@Composable
private fun FavoriteItem(kind: FavKind, id: String, key: String) {
    val repo = LocalContext.current.app.repository
    val favs by repo.favorites.collectAsStateWithLifecycle()
    if (favs == null) return
    val on = favs.holds(kind, key)
    FavoriteItem(on) { repo.setFavorite(kind, id, key, !on) }
}

/**
 * The menu entries of a track: queue actions, playlists, favourite, info,
 * album and artist; [queueActions] false in the queue itself.
 */
@Composable
fun TrackItems(t: Track, queueActions: Boolean = true) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    if (queueActions) {
        MenuItem(R.string.action_play_now, Icons.Filled.PlayArrow) { repo.playNow(listOf(t.id)) }
        MenuItem(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay) { repo.enqueue(listOf(t.id), AddMode.NEXT) }
        MenuItem(R.string.action_add_to_queue, Icons.Filled.Queue) { repo.enqueue(listOf(t.id), AddMode.END) }
        MenuItem(R.string.action_replace_queue, Icons.Filled.SwapHoriz) { repo.replaceAndPlay(listOf(t.id)) }
    }
    MenuItem(R.string.action_add_to_playlist, Icons.AutoMirrored.Filled.PlaylistAdd) { nav.addToPlaylist(PlaylistSource(tracks = listOf(t.id))) }
    FavoriteItem(FavKind.TRACK, t.id.toString(), t.favoriteKey)
    MenuItem(R.string.action_info, Icons.Filled.Info) { nav.trackInfo(t.id) }
    MenuItem(R.string.action_lyrics, Icons.Filled.Lyrics) { nav.lyrics(t.id) }
    if (t.albumId.isNotEmpty()) MenuItem(R.string.action_go_album, Icons.Filled.Album) { nav.album(t.albumId) }
    if (t.albumartist.isNotEmpty()) MenuItem(R.string.action_go_artist, Icons.Filled.Person) { nav.artist(t.albumartist) }
}

/** The menu entries of an album, wherever one is shown. */
@Composable
fun AlbumItems(a: Album) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    MenuItem(R.string.action_play, Icons.Filled.PlayArrow) { repo.playAlbum(a.id) }
    MenuItem(R.string.action_play_now_keep, Icons.Filled.PlayArrow) { repo.playAlbumNow(a.id) }
    MenuItem(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay) { repo.enqueueAlbum(a.id, AddMode.NEXT) }
    MenuItem(R.string.action_add_to_queue, Icons.Filled.Queue) { repo.enqueueAlbum(a.id, AddMode.END) }
    MenuItem(R.string.action_add_to_playlist, Icons.AutoMirrored.Filled.PlaylistAdd) { nav.addToPlaylist(PlaylistSource(album = a.id)) }
    FavoriteItem(FavKind.ALBUM, a.id, a.favoriteKey)
    if (a.albumartist.isNotEmpty()) MenuItem(R.string.action_go_artist, Icons.Filled.Person) { nav.artist(a.albumartist) }
}

/** The menu entries of an artist, wherever one is shown. */
@Composable
fun ArtistItems(a: Artist) {
    val open = rememberMusicBrainzOpener()
    FavoriteItem(FavKind.ARTIST, a.name, a.favoriteKey)
    // Several IDs: an album by more than one.
    a.mbid?.takeIf { ';' !in it }?.let { id -> MenuItem(R.string.mb_open_artist, Icons.Filled.Info) { open(MbKind.ARTIST, id) } }
}

/**
 * A track in a list. Tapping does what the settings say; [onPlayFromHere]
 * is the list-specific "play this list from here". [mark] goes before the
 * length, [handle] last in the row, [extra] entries first in the menu.
 */
@Composable
fun TrackRow(
    t: Track,
    onPlayFromHere: () -> Unit,
    modifier: Modifier = Modifier,
    number: String? = null,
    supporting: String? = null,
    mark: (@Composable () -> Unit)? = null,
    handle: (@Composable () -> Unit)? = null,
    colors: ListItemColors = ListItemDefaults.colors(),
    tap: TapAction? = null,
    queueActions: Boolean = true,
    /** Long-press action; null: the library setting. */
    longPress: TapAction? = null,
    /** Replaces the long-press action. */
    onLongClick: (() -> Unit)? = null,
    /** False where a long press drags the row. */
    longPressEnabled: Boolean = true,
    extra: (@Composable () -> Unit)? = null,
) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val nav = LocalNavigator.current
    val menu = rememberMenu()
    fun run(a: TapAction) {
        when (a) {
            TapAction.PLAY_FROM_HERE -> onPlayFromHere()
            TapAction.PLAY_NOW -> repo.playNow(listOf(t.id))
            TapAction.PLAY_NEXT -> repo.enqueue(listOf(t.id), AddMode.NEXT)
            TapAction.ADD_TO_QUEUE -> repo.enqueue(listOf(t.id), AddMode.END)
            TapAction.SHOW_MENU -> menu.show()
            TapAction.SHOW_INFO -> nav.trackInfo(t.id)
            TapAction.ADD_TO_PLAYLIST -> nav.addToPlaylist(PlaylistSource(tracks = listOf(t.id)))
            TapAction.FAVORITE -> repo.toggleFavorite(t)
        }
    }
    val onLong: (() -> Unit)? = (onLongClick ?: { run(longPress ?: prefs.longPress) }).takeIf { longPressEnabled }
    ListItem(
        leadingContent = {
            if (number == null) {
                Cover(t.albumId, 128, Modifier.size(44.dp))
            } else {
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
                mark?.invoke()
                Text(formatDuration(t.durationMs), style = MaterialTheme.typography.bodySmall)
                MoreMenu(menu) {
                    if (extra != null) {
                        extra()
                        HorizontalDivider()
                    }
                    TrackItems(t, queueActions)
                }
                handle?.invoke()
            }
        },
        colors = colors,
        modifier = modifier.fillMaxWidth().combinedClickable(onLongClick = onLong) { run(tap ?: prefs.tap) },
    )
}
