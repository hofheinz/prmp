package io.github.hofheinz.prmp.ui.library

import androidx.annotation.StringRes
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material3.ListItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.Favorite
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.HeartButton
import io.github.hofheinz.prmp.ui.components.ListSearch
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.line
import io.github.hofheinz.prmp.ui.replaceAndPlay

/** Favourites tab of the library: tracks, albums, artists; filtered by [search]. */
@Composable
fun FavoritesList(search: ListSearch) {
    val repo = LocalContext.current.app.repository
    val favs by repo.favorites.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { repo.refreshFavorites() }
    val f = favs ?: return Loading()
    if (f.tracks.isEmpty() && f.albums.isEmpty() && f.artists.isEmpty()) return EmptyText(stringResource(R.string.favorites_empty))
    SearchField(search, stringResource(R.string.favorites_search_hint))
    val words = search.words
    val tracks = remember(f, words) { f.tracks.matching(words) { listOf(it.title, it.subtitle, it.track?.title, it.track?.artist, it.track?.album) } }
    val albums = remember(f, words) { f.albums.matching(words) { listOf(it.title, it.subtitle, it.album?.title, it.album?.albumartist, it.album?.year) } }
    val artists = remember(f, words) { f.artists.matching(words) { listOf(it.title) } }
    if (tracks.isEmpty() && albums.isEmpty() && artists.isEmpty()) return NoMatches()
    val playable = tracks.mapNotNull { it.track }
    ScrollList {
        part(R.string.favorites_tracks, FavKind.TRACK, tracks) { fav ->
            fav.track?.let { t ->
                { TrackRow(t, onPlayFromHere = { repo.replaceAndPlay(playable.map { it.id }, playable.indexOf(t).coerceAtLeast(0)) }, supporting = t.line) }
            }
        }
        part(R.string.favorites_albums, FavKind.ALBUM, albums) { fav -> fav.album?.let { a -> { AlbumRow(a) } } }
        part(R.string.favorites_artists, FavKind.ARTIST, artists) { fav -> fav.artist?.let { a -> { ArtistRow(a) } } }
    }
}

/** The favourites of one [kind] under their heading; [row] draws one that is still in the library. */
private fun LazyListScope.part(@StringRes title: Int, kind: FavKind, list: List<Favorite>, row: (Favorite) -> (@Composable () -> Unit)?) {
    if (list.isEmpty()) return
    item(key = kind) { SectionTitle(stringResource(title)) }
    items(list, key = { "${kind.wire}:${it.key}" }) { fav -> row(fav)?.invoke() ?: Missing(kind, fav) }
}

/** A favourite that is not in the library (any more). */
@Composable
private fun Missing(kind: FavKind, fav: Favorite) {
    val repo = LocalContext.current.app.repository
    ListItem(
        headlineContent = { Text(fav.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = { Text(stringResource(R.string.not_in_library, fav.subtitle.orEmpty()).trim()) },
        trailingContent = { HeartButton(on = true) { repo.setFavorite(kind, fav.key, fav.key, false) } },
    )
}
