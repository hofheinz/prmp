package io.github.hofheinz.prmp.ui.library

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AlbumSort
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.LayoutToggle
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SortMenu
import io.github.hofheinz.prmp.ui.components.TabPages
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.playlists.PlaylistActions
import io.github.hofheinz.prmp.ui.playlists.PlaylistsList
import io.github.hofheinz.prmp.ui.queue.QueueScreen

/** The tabs of Music. */
enum class MusicTab(@param:StringRes val label: Int) {
    ALBUMS(R.string.tab_albums),
    ARTISTS(R.string.tab_artists),
    PLAYLISTS(R.string.tab_playlists),
    FAVORITES(R.string.tab_favorites),
    QUEUE(R.string.nav_queue),
}

private fun AlbumSort.label(): Int = when (this) {
    AlbumSort.ARTIST -> R.string.sort_artist
    AlbumSort.TITLE -> R.string.sort_title
    AlbumSort.YEAR -> R.string.sort_year
    AlbumSort.ADDED -> R.string.sort_added
}

/** Music in tabs. The shown [tab] is kept by the caller, so that the queue can be opened from elsewhere. */
@Composable
fun LibraryScreen(tab: MusicTab, onTab: (MusicTab) -> Unit, onSearch: () -> Unit) {
    val vm: LibraryViewModel = viewModel()
    val sort by vm.sort.collectAsStateWithLifecycle()
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    // Playlists and favourites are filtered in place; the rest searches the library.
    val playlistSearch = rememberListSearch()
    val favoriteSearch = rememberListSearch()
    val help = when (tab) {
        MusicTab.PLAYLISTS -> "playlists"
        MusicTab.QUEUE -> "queue"
        else -> "music"
    }

    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.nav_music), help = help) {
            when (tab) {
                MusicTab.PLAYLISTS -> SearchAction(playlistSearch)
                MusicTab.FAVORITES -> SearchAction(favoriteSearch)
                else -> IconButton(onClick = onSearch) { Icon(Icons.Filled.Search, stringResource(R.string.action_search)) }
            }
            if (tab == MusicTab.ALBUMS || tab == MusicTab.ARTISTS) LayoutToggle(prefs.albumLayout) { l -> settings.update { it.copy(albumLayout = l) } }
            if (tab == MusicTab.ALBUMS) SortMenu(AlbumSort.entries, sort, AlbumSort::label, vm::setSort)
            if (tab == MusicTab.PLAYLISTS) PlaylistActions()
        }
        TabPages(MusicTab.entries, tab, MusicTab::label, onTab, scroll = true) {
            when (it) {
                MusicTab.ALBUMS -> AlbumList(vm.albums, sort = sort)
                MusicTab.ARTISTS -> ArtistList(vm.artists)
                MusicTab.PLAYLISTS -> PlaylistsList(playlistSearch)
                MusicTab.FAVORITES -> FavoritesList(favoriteSearch)
                MusicTab.QUEUE -> QueueScreen(inMusic = true)
            }
        }
    }
}
