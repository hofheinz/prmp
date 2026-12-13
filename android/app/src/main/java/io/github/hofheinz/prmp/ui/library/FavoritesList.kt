package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.Favorite
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.replaceAndPlay
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.ListSearch
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matching
import androidx.compose.ui.Alignment
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.layout.Box

/** Favourites tab of the library: tracks, albums, artists; filtered by [search]. */
@Composable
fun FavoritesList(search: ListSearch) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val favs by repo.favorites.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { repo.refreshFavorites() }
    val f = favs
    if (f == null || (f.tracks.isEmpty() && f.albums.isEmpty() && f.artists.isEmpty())) {
        Text(stringResource(R.string.favorites_empty), Modifier.padding(16.dp))
        return
    }
    SearchField(search, stringResource(R.string.favorites_search_hint))
    val words = search.words
    val tracks = remember(f, words) { f.tracks.matching(words) { listOf(it.title, it.subtitle, it.track?.title, it.track?.artist, it.track?.album) } }
    val albums = remember(f, words) { f.albums.matching(words) { listOf(it.title, it.subtitle, it.album?.title, it.album?.albumartist, it.album?.year) } }
    val artists = remember(f, words) { f.artists.matching(words) { listOf(it.title) } }
    if (tracks.isEmpty() && albums.isEmpty() && artists.isEmpty()) {
        NoMatches()
        return
    }
    val playable = tracks.mapNotNull { it.track }
    val listState = rememberLazyListState()
    Box(Modifier.fillMaxSize()) {
    LazyColumn(Modifier.fillMaxSize(), state = listState) {
        if (tracks.isNotEmpty()) {
            item { Header(R.string.favorites_tracks) }
            itemsIndexed(tracks, key = { _, it -> "t:" + it.key }) { _, fav ->
                val t = fav.track
                if (t == null) {
                    Missing(fav) { repo.setFavorite(FavKind.TRACK, fav.key, fav.key, false) }
                } else {
                    TrackRow(
                        t,
                        onPlayFromHere = { repo.replaceAndPlay(playable.map { it.id }, playable.indexOf(t).coerceAtLeast(0)) },
                        supporting = listOf(t.artist, t.album).filter { it.isNotEmpty() }.joinToString(" · "),
                    )
                }
            }
        }
        if (albums.isNotEmpty()) {
            item { Header(R.string.favorites_albums) }
            items(albums, key = { "a:" + it.key }) { fav ->
                val a = fav.album
                if (a == null) {
                    Missing(fav) { repo.setFavorite(FavKind.ALBUM, fav.key, fav.key, false) }
                } else {
                    ListItem(
                        leadingContent = { Cover(a.id, 128, Modifier.size(56.dp)) },
                        headlineContent = { Text(a.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        supportingContent = { Text(listOfNotNull(a.albumartist, a.year).joinToString(" · "), maxLines = 1) },
                        modifier = Modifier.clickable { nav.album(a.id) },
                    )
                }
            }
        }
        if (artists.isNotEmpty()) {
            item { Header(R.string.favorites_artists) }
            items(artists, key = { "r:" + it.key }) { fav ->
                if (fav.albumCount == 0) {
                    Missing(fav) { repo.setFavorite(FavKind.ARTIST, fav.key, fav.key, false) }
                } else {
                    ListItem(
                        leadingContent = { Icon(Icons.Filled.Person, null) },
                        headlineContent = { Text(fav.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        supportingContent = { Text(pluralStringResource(R.plurals.album_count, fav.albumCount, fav.albumCount)) },
                        modifier = Modifier.clickable { nav.artist(fav.title) },
                    )
                }
            }
        }
    }
    FastScrollbar(listState, Modifier.align(Alignment.TopEnd))
    }
}

@Composable
private fun Header(text: Int) {
    Text(
        stringResource(text),
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = 4.dp),
    )
}

/** A favourite that is not in the library (any more). */
@Composable
private fun Missing(fav: Favorite, onRemove: () -> Unit) {
    ListItem(
        headlineContent = { Text(fav.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = { Text(stringResource(R.string.favorites_missing, fav.subtitle.orEmpty())) },
        trailingContent = {
            IconButton(onClick = onRemove) { Icon(Icons.Filled.Favorite, stringResource(R.string.action_unfavorite)) }
        },
    )
}
