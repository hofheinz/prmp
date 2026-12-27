package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.Album
import io.github.hofheinz.prmp.api.AlbumSort
import io.github.hofheinz.prmp.api.Artist
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.ui.AlbumItems
import io.github.hofheinz.prmp.ui.ArtistItems
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.Menu
import io.github.hofheinz.prmp.ui.components.MenuState
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.indexLetter
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.enqueueAlbum
import io.github.hofheinz.prmp.ui.playAlbum
import io.github.hofheinz.prmp.ui.playAlbumNow
import io.github.hofheinz.prmp.ui.plural

/** A tap opens [a]; a long press does what the settings say, as a rule opens its [menu]. */
@Composable
private fun Modifier.album(a: Album, menu: MenuState): Modifier {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val nav = LocalNavigator.current
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    fun longPress() = when (prefs.longPress) {
        TapAction.PLAY_FROM_HERE -> repo.playAlbum(a.id)
        TapAction.PLAY_NOW -> repo.playAlbumNow(a.id)
        TapAction.PLAY_NEXT -> repo.enqueueAlbum(a.id, AddMode.NEXT)
        TapAction.ADD_TO_QUEUE -> repo.enqueueAlbum(a.id, AddMode.END)
        TapAction.SHOW_MENU -> menu.show()
        TapAction.SHOW_INFO -> nav.album(a.id)
        TapAction.ADD_TO_PLAYLIST -> nav.addToPlaylist(PlaylistSource(album = a.id))
        TapAction.FAVORITE -> repo.setFavorite(FavKind.ALBUM, a.id, a.favoriteKey, !repo.isFavorite(FavKind.ALBUM, a.favoriteKey))
    }
    return combinedClickable(onLongClick = ::longPress) { nav.album(a.id) }
}

/** An album in a list: tap opens it, ⋮ has the rest; [showArtist] not where all are by one. */
@Composable
fun AlbumRow(a: Album, showArtist: Boolean = true) {
    val menu = rememberMenu()
    ListItem(
        leadingContent = { Cover(a.id, 128, Modifier.size(56.dp)) },
        headlineContent = { Text(a.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            val line = listOfNotNull(a.albumartist.takeIf { showArtist && it.isNotBlank() }, a.year).joinToString(" · ")
            if (line.isNotEmpty()) Text(line, maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        trailingContent = { MoreMenu(menu) { AlbumItems(a) } },
        modifier = Modifier.album(a, menu),
    )
}

/** An album as a tile, with its menu on a long press. */
@Composable
fun AlbumTile(a: Album, modifier: Modifier = Modifier, showArtist: Boolean = true) {
    val menu = rememberMenu()
    Column(modifier.clip(MaterialTheme.shapes.small).album(a, menu).padding(6.dp)) {
        Menu(menu) { AlbumItems(a) }
        Cover(a.id, 256, Modifier.fillMaxWidth())
        Text(a.title, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
        Text(
            if (showArtist) a.albumartist else a.year.orEmpty(),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** An artist in a list: tap opens the albums, ⋮ has the rest. */
@Composable
fun ArtistRow(a: Artist) {
    val nav = LocalNavigator.current
    val menu = rememberMenu()
    ListItem(
        leadingContent = { ArtistAvatar(a, 128, Modifier.size(48.dp)) },
        headlineContent = { Text(a.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = { Text(plural(R.plurals.count_albums, a.albumCount)) },
        trailingContent = { MoreMenu(menu) { ArtistItems(a) } },
        modifier = Modifier.combinedClickable(onLongClick = menu::show) { nav.artist(a.name) },
    )
}

/** An artist as a tile, with the menu on a long press. */
@Composable
private fun ArtistTile(a: Artist) {
    val nav = LocalNavigator.current
    val menu = rememberMenu()
    Column(
        Modifier.clip(MaterialTheme.shapes.small).combinedClickable(onLongClick = menu::show) { nav.artist(a.name) }.padding(8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Menu(menu) { ArtistItems(a) }
        ArtistAvatar(a, 256, Modifier.fillMaxWidth())
        Text(
            a.name,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(top = 6.dp),
        )
        Text(
            plural(R.plurals.count_albums, a.albumCount),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
        )
    }
}

/**
 * Albums as a grid of covers or, as the settings say, a list. A bubble
 * beside the scrollbar where the [sort] key is known here (the artist order
 * uses sort names); [header] goes above them and scrolls with them.
 */
@Composable
fun AlbumList(pager: Pager<Album>, showArtist: Boolean = true, sort: AlbumSort? = null, header: (@Composable () -> Unit)? = null) = PagedList(
    pager,
    key = Album::id,
    tile = 150.dp,
    label = when (sort) {
        AlbumSort.TITLE -> { a -> indexLetter(a.title) }
        AlbumSort.YEAR -> { a -> a.year }
        else -> null
    },
    header = header,
    row = { AlbumRow(it, showArtist) },
) { AlbumTile(it, showArtist = showArtist) }

/** The artists, laid out as the albums. */
@Composable
fun ArtistList(pager: Pager<Artist>) = PagedList(
    pager,
    key = Artist::name,
    tile = 120.dp,
    label = { a -> indexLetter(a.sortName.ifBlank { a.name }) },
    row = { ArtistRow(it) },
) { ArtistTile(it) }

/** What [pager] has as rows or as tiles (at least [tile] wide), as the settings say; the next page loads near the end. */
@Composable
private fun <T : Any> PagedList(
    pager: Pager<T>,
    key: (T) -> Any,
    tile: Dp,
    label: ((T) -> String?)?,
    header: (@Composable () -> Unit)? = null,
    row: @Composable (T) -> Unit,
    content: @Composable (T) -> Unit,
) {
    val prefs by LocalContext.current.app.settings.state.collectAsStateWithLifecycle()
    val p by pager.state.collectAsStateWithLifecycle()
    val before = if (header != null) 1 else 0
    val bubble: ((Int) -> String?)? = label?.let { l -> { i -> p.items.getOrNull(i - before)?.let(l) } }
    val total = p.total.takeIf { it >= 0 }?.plus(before)
    // A list keeps showing the entry it shows first, by its key: with one key
    // it would follow the circle to the end once the first page is there.
    val footer = if (p.items.isEmpty()) "waiting" else "footer"
    when (prefs.albumLayout) {
        LibraryLayout.LIST -> ScrollList(totalItems = total, label = bubble) {
            if (header != null) item(key = "header") { header() }
            itemsIndexed(p.items, key = { _, it -> key(it) }) { i, it ->
                LoadAhead(p, i, pager::more)
                row(it)
            }
            item(key = footer) { PagedFooter(p, pager::retry) }
        }
        LibraryLayout.TILES -> Box(Modifier.fillMaxSize()) {
            val grid = rememberLazyGridState()
            LazyVerticalGrid(GridCells.Adaptive(tile), Modifier.fillMaxSize(), grid, contentPadding = PaddingValues(6.dp)) {
                if (header != null) item(key = "header", span = { GridItemSpan(maxLineSpan) }) { header() }
                itemsIndexed(p.items, key = { _, it -> key(it) }) { i, it ->
                    LoadAhead(p, i, pager::more)
                    content(it)
                }
                item(key = footer, span = { GridItemSpan(maxLineSpan) }) { PagedFooter(p, pager::retry) }
            }
            FastScrollbar(grid, Modifier.align(Alignment.TopEnd), totalItems = total, label = bubble)
        }
    }
}

/** Loads the next page while item [i], which shows, is near the end of [p]. */
@Composable
private fun LoadAhead(p: Paged<*>, i: Int, more: () -> Unit) {
    if (i >= p.items.size - 40 && !p.complete) LaunchedEffect(p.read, p.loading) { more() }
}

@Composable
private fun PagedFooter(p: Paged<*>, retry: () -> Unit) {
    when {
        p.error != null -> LoadError(p.error, retry)
        p.loading -> Loading()
        p.complete && p.items.isEmpty() -> EmptyText(stringResource(R.string.library_empty))
    }
}
