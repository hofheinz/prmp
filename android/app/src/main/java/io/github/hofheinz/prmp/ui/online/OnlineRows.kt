package io.github.hofheinz.prmp.ui.online

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.OndemandVideo
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PublicOff
import androidx.compose.material.icons.filled.Replay
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.OnlineItem
import io.github.hofheinz.prmp.api.OnlinePlaylistInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.ui.FavoriteItem
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rowColors
import io.github.hofheinz.prmp.ui.date
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.videos.Here
import io.github.hofheinz.prmp.ui.videos.RowPlayButton
import io.github.hofheinz.prmp.ui.videos.hereNote
import io.github.hofheinz.prmp.ui.videos.rememberHere

/** A picture from the web (16:9), or a video icon. */
@Composable
fun Thumbnail(url: String?, width: Int = 112) {
    val h = width * 9 / 16
    val fallback = @Composable {
        Box(Modifier.size(width.dp, h.dp), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.OndemandVideo, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    if (url == null) {
        fallback()
    } else {
        SubcomposeAsyncImage(
            model = url,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier.size(width.dp, h.dp).clip(MaterialTheme.shapes.small),
            error = { fallback() },
            loading = { fallback() },
        )
    }
}

/** "Channel · 20 Dec 2026 · 12:34", "Live", "Playlist", and where it was left. */
@Composable
internal fun onlineDetails(i: OnlineItem, here: Here? = null): String = listOfNotNull(
    hereNote(here),
    i.channel,
    i.aired?.let(::date),
    when {
        i.live -> stringResource(R.string.online_live)
        i.isPlaylist -> stringResource(R.string.online_playlist)
        i.durationMs != null -> formatDuration(i.durationMs)
        else -> null
    },
    i.resumeMs?.takeIf { here == null }?.let { stringResource(R.string.online_resume_short, formatDuration(it)) },
).joinToString(" · ")

/** "12 videos · 1:02:03 · from youtube.com". */
@Composable
internal fun playlistLine(p: OnlinePlaylistInfo): String = listOfNotNull(
    pluralStringResource(R.plurals.video_count, p.length, p.length),
    formatDuration(p.durationMs),
    sourceHost(p.source)?.let { stringResource(R.string.online_playlist_from, it) },
).joinToString(" · ")

/** "youtube.com" for a playlist kept from there. */
internal fun sourceHost(url: String?): String? =
    url?.substringAfter("://", "")?.substringBefore('/')?.substringBefore('?')?.substringBefore(':')
        ?.removePrefix("www.")?.removePrefix("m.")?.takeIf { it.isNotEmpty() }

/** The addresses of the favourite videos and playlists. */
@Composable
internal fun rememberFavoriteUrls(repo: PlayerRepository): Set<String> {
    val favorites by repo.onlineFavorites.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { repo.onlineFavorites.load() }
    return remember(favorites) { favorites.value.orEmpty().mapTo(HashSet()) { it.url } }
}

/** Play [item] by itself (an online playlist: all its videos). */
internal fun PlayerRepository.playOnline(item: OnlineItem, resume: Boolean = true) =
    startCommand { force -> onlinePlay(item, resume, force) }

/**
 * Keep the online playlist at [source], called [title] there, as one of the
 * player's own; it fetches the videos, which can take a moment.
 */
internal fun PlayerRepository.keepOnlinePlaylist(source: String, title: String) {
    message(R.string.online_saving_playlist, title)
    command {
        val p = saveOnlinePlaylist(source)
        message(R.string.msg_online_playlist_saved, p.name)
    }
}

/**
 * One video or online playlist: a tap plays it (while it plays: pauses it
 * or goes on; while it is being started: says so), the menu, also by a long press, has the rest. [onPlay] plays
 * it in the list it is in, from where it was left or (`false`) from the
 * start; [ownItems] are that list's menu entries, [handle] comes last.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun OnlineRow(
    i: OnlineItem,
    favorite: Boolean,
    onAddToPlaylist: (OnlineItem) -> Unit,
    handle: @Composable () -> Unit = {},
    ownItems: @Composable () -> Unit = {},
    onPlay: (resume: Boolean) -> Unit,
) {
    val repo = LocalContext.current.app.repository
    val menu = rememberMenu()
    val here = rememberHere({ it.isOnline(i.url) }, { it.online?.url == i.url })
    var about by remember { mutableStateOf(false) }
    // A Mediathek programme's picture comes through the player.
    val picture = i.thumbnail ?: i.page?.let { p -> repo.api?.onlinePictureUrl(p) }
    ListItem(
        leadingContent = { Thumbnail(picture) },
        headlineContent = { Text(i.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            Column {
                Text(
                    onlineDetails(i, here),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    color = if (here != null) MaterialTheme.colorScheme.primary else Color.Unspecified,
                )
                if (i.blocked) NotHere()
            }
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (here != null) RowPlayButton(here)
                MoreMenu(menu) {
                    MenuItem(R.string.action_play, Icons.Filled.PlayArrow) { onPlay(true) }
                    if (i.resumeMs != null) MenuItem(R.string.video_from_start, Icons.Filled.Replay) { onPlay(false) }
                    if (i.isPlaylist) {
                        MenuItem(R.string.online_save_playlist, Icons.AutoMirrored.Filled.PlaylistAdd) { repo.keepOnlinePlaylist(i.url, i.title) }
                    } else {
                        MenuItem(R.string.action_add_to_playlist, Icons.AutoMirrored.Filled.PlaylistAdd) { onAddToPlaylist(i) }
                    }
                    FavoriteItem(favorite) { repo.setFavorite(i, !favorite) }
                    if (i.description != null) MenuItem(R.string.online_about, Icons.Filled.Info) { about = true }
                    ownItems()
                }
                handle()
            }
        },
        colors = rowColors(here != null),
        modifier = Modifier.combinedClickable(
            onLongClick = menu::show,
            onClick = {
                when (here) {
                    is Here.Playing -> repo.togglePlay()
                    is Here.Starting -> repo.onItsWay(here.what)
                    null -> onPlay(true)
                }
            },
        ),
    )
    if (about) AboutDialog(i, picture) { about = false }
}

/** The note on a programme that the broadcaster does not send to where the player is. */
@Composable
private fun NotHere() {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Icon(Icons.Filled.PublicOff, null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.error)
        Text(stringResource(R.string.online_not_here), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
    }
}

/** A Mediathek programme's title, channel, day, length and description. */
@Composable
private fun AboutDialog(i: OnlineItem, picture: String?, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(i.title) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (picture != null) Thumbnail(picture, width = 280)
                Text(onlineDetails(i), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (i.blocked) NotHere()
                i.description?.let { Text(it) }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_close)) } },
    )
}
