package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Sort
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryScrollableTabRow
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.runAlbumAction
import androidx.compose.ui.platform.LocalContext
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.ui.rememberMusicBrainzOpener
import io.github.hofheinz.prmp.api.Album
import io.github.hofheinz.prmp.api.AlbumSort
import io.github.hofheinz.prmp.ui.AlbumMenu
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.LayoutToggle
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.ui.components.indexLetter
import io.github.hofheinz.prmp.ui.playlists.PlaylistsList
import io.github.hofheinz.prmp.ui.queue.QueueScreen

/** The tab of Music that shows the queue (the last one). */
const val QUEUE_TAB = 4

/**
 * Music: albums, artists, playlists, favourites and the queue as tabs.
 * The shown [tab] is kept by the caller, so that the queue can be opened
 * from elsewhere.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryScreen(
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
    onSearch: () -> Unit,
    onPlaylist: (Long) -> Unit,
    tab: Int,
    onTab: (Int) -> Unit,
) {
    val vm: LibraryViewModel = viewModel()
    val albums by vm.albums.collectAsStateWithLifecycle()
    val artists by vm.artists.collectAsStateWithLifecycle()
    val sort by vm.sort.collectAsStateWithLifecycle()
    var sortMenu by rememberSaveable { mutableStateOf(false) }
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()

    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.nav_music)) },
            actions = {
                HelpAction(if (tab == QUEUE_TAB) "queue" else "music")
                IconButton(onClick = onSearch) { Icon(Icons.Filled.Search, stringResource(R.string.action_search)) }
                if (tab == 0) {
                    LayoutToggle(prefs.albumLayout) { l -> settings.update { it.copy(albumLayout = l) } }
                    Box {
                        IconButton(onClick = { sortMenu = true }) {
                            Icon(Icons.AutoMirrored.Filled.Sort, stringResource(R.string.action_sort))
                        }
                        DropdownMenu(expanded = sortMenu, onDismissRequest = { sortMenu = false }) {
                            for ((s, label) in listOf(
                                AlbumSort.ARTIST to R.string.sort_artist,
                                AlbumSort.TITLE to R.string.sort_title,
                                AlbumSort.YEAR to R.string.sort_year,
                                AlbumSort.ADDED to R.string.sort_added,
                            )) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(label)) },
                                    leadingIcon = { RadioButton(selected = sort == s, onClick = null) },
                                    onClick = {
                                        vm.setSort(s)
                                        sortMenu = false
                                    },
                                )
                            }
                        }
                    }
                }
            },
        )
        // Scrolls where the labels do not fit (phones, long German words).
        PrimaryScrollableTabRow(selectedTabIndex = tab, edgePadding = 0.dp) {
            for ((i, label) in listOf(R.string.tab_albums, R.string.tab_artists, R.string.tab_playlists, R.string.tab_favorites, R.string.nav_queue).withIndex()) {
                Tab(selected = tab == i, onClick = { onTab(i) }, text = { Text(stringResource(label), maxLines = 1) })
            }
        }
        when (tab) {
            0 -> AlbumGrid(albums, vm::moreAlbums, vm::retry, onAlbum, sort = sort)
            QUEUE_TAB -> QueueScreen(inMusic = true)
            2 -> PlaylistsList(onPlaylist)
            3 -> FavoritesList()
            else -> Box(Modifier.fillMaxSize()) {
                val listState = rememberLazyListState()
                LazyColumn(Modifier.fillMaxSize(), state = listState) {
                    itemsIndexed(artists.items, key = { i, a -> "$i/${a.name}" }) { i, a ->
                        if (i >= artists.items.size - 40) vm.moreArtists()
                        ListItem(
                            headlineContent = { Text(a.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            supportingContent = { Text(pluralStringResource(R.plurals.album_count, a.albumCount, a.albumCount)) },
                            modifier = Modifier.clickable { onArtist(a.name) },
                        )
                    }
                    item { PagerFooter(artists, vm::retry) }
                }
                FastScrollbar(
                    listState,
                    Modifier.align(Alignment.TopEnd),
                    totalItems = artists.total.takeIf { it >= 0 },
                    label = { i -> artists.items.getOrNull(i)?.let { indexLetter(it.sortName.ifBlank { it.name }) } },
                )
            }
        }
    }
}

/**
 * Albums as a grid of covers or, as the settings say, a list with one
 * album per row; more pages load near the end.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun AlbumGrid(
    albums: Paged<Album>,
    loadMore: () -> Unit,
    retry: () -> Unit,
    onAlbum: (String) -> Unit,
    showArtist: Boolean = true,
    sort: AlbumSort? = null,
) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val nav = LocalNavigator.current
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val next = stringResource(R.string.msg_play_next)
    val added = stringResource(R.string.msg_added)
    // A bubble only where the sort key is known here (the artist order uses sort names).
    val label: ((Int) -> String?)? = when (sort) {
        AlbumSort.TITLE -> { i -> albums.items.getOrNull(i)?.let { indexLetter(it.title) } }
        AlbumSort.YEAR -> { i -> albums.items.getOrNull(i)?.year }
        else -> null
    }
    val total = albums.total.takeIf { it >= 0 }

    /** Tap opens the album; a long press does what the settings say (default: its menu). */
    @Composable
    fun Entry(a: Album, content: @Composable (Modifier, @Composable () -> Unit) -> Unit) {
        var menu by remember { mutableStateOf(false) }
        val onLong = {
            runAlbumAction(prefs.longPress, a, repo, nav, next, added, open = { onAlbum(a.id) }, menu = { menu = true })
        }
        content(Modifier.combinedClickable(onLongClick = onLong) { onAlbum(a.id) }) { AlbumMenu(a, menu) { menu = false } }
    }

    Box(Modifier.fillMaxSize()) {
        when (prefs.albumLayout) {
            LibraryLayout.LIST -> {
                val listState = rememberLazyListState()
                LazyColumn(Modifier.fillMaxSize(), state = listState) {
                    itemsIndexed(albums.items, key = { _, a -> a.id }) { i, a ->
                        if (i >= albums.items.size - 40) loadMore()
                        Entry(a) { click, menu ->
                            Box {
                                menu()
                                ListItem(
                                    headlineContent = { Text(a.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    supportingContent = {
                                        val line = if (showArtist) listOfNotNull(a.albumartist.ifBlank { null }, a.year).joinToString(" · ") else a.year.orEmpty()
                                        if (line.isNotEmpty()) Text(line, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    },
                                    leadingContent = { Cover(a.id, 128, Modifier.size(56.dp)) },
                                    modifier = click,
                                )
                            }
                        }
                    }
                    item { PagerFooter(albums, retry) }
                }
                FastScrollbar(listState, Modifier.align(Alignment.TopEnd), totalItems = total, label = label)
            }
            LibraryLayout.TILES -> {
                val gridState = rememberLazyGridState()
                LazyVerticalGrid(
                    columns = GridCells.Adaptive(150.dp),
                    contentPadding = PaddingValues(12.dp),
                    modifier = Modifier.fillMaxSize(),
                    state = gridState,
                ) {
                    itemsIndexed(albums.items, key = { _, a -> a.id }) { i, a ->
                        if (i >= albums.items.size - 40) loadMore()
                        Entry(a) { click, menu ->
                            Column(Modifier.padding(6.dp).then(click)) {
                                menu()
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
                    }
                    item(span = { GridItemSpan(maxLineSpan) }) { PagerFooter(albums, retry) }
                }
                FastScrollbar(gridState, Modifier.align(Alignment.TopEnd), totalItems = total, label = label)
            }
        }
    }
}

@Composable
fun PagerFooter(p: Paged<*>, retry: () -> Unit) {
    Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) {
        when {
            p.error != null -> Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(p.error, color = MaterialTheme.colorScheme.error)
                Button(onClick = retry) { Text(stringResource(R.string.action_retry)) }
            }
            p.loading -> CircularProgressIndicator()
            p.complete && p.items.isEmpty() -> Text(stringResource(R.string.library_empty))
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ArtistScreen(onBack: () -> Unit, onAlbum: (String) -> Unit) {
    val vm: ArtistViewModel = viewModel()
    val albums by vm.albums.collectAsStateWithLifecycle()
    val openMb = rememberMusicBrainzOpener()
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    val mbid = albums.items.firstNotNullOfOrNull { it.albumartistMbid?.takeIf { m -> !m.contains(';') } }
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(vm.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("music")
                LayoutToggle(prefs.albumLayout) { l -> settings.update { it.copy(albumLayout = l) } }
                if (mbid != null) {
                    IconButton(onClick = { openMb(MbKind.ARTIST, mbid) }) { Icon(Icons.Filled.Info, stringResource(R.string.mb_open_artist)) }
                }
            },
        )
        AlbumGrid(albums, vm::more, vm::retry, onAlbum, showArtist = false)
    }
}
