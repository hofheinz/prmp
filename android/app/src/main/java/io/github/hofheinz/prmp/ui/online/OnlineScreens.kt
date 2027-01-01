package io.github.hofheinz.prmp.ui.online

import android.app.Application
import androidx.annotation.StringRes
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.OnlineItem
import io.github.hofheinz.prmp.api.OnlinePlaylistInfo
import io.github.hofheinz.prmp.api.OnlineResolved
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.Lookup
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceChip
import io.github.hofheinz.prmp.ui.components.ChoiceChips
import io.github.hofheinz.prmp.ui.components.ClearHistory
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.QueryField
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.TabPages
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.components.rememberMenu
import kotlinx.coroutines.launch

private enum class OnlineTab(val label: Int) {
    FAVORITES(R.string.tab_favorites),
    PLAYLISTS(R.string.tab_playlists),
    SEARCH(R.string.tab_search),
    HISTORY(R.string.tab_history),
}

/** What the search looks for: videos or online playlists of YouTube, or programmes of the broadcasters' Mediatheken. */
enum class OnlineKind(@StringRes val label: Int, @StringRes val hint: Int, @StringRes val intro: Int) {
    VIDEOS(R.string.online_search_videos, R.string.online_search_hint, R.string.online_search_intro),
    PLAYLISTS(R.string.tab_playlists, R.string.online_search_playlists_hint, R.string.online_search_playlists_intro),
    MEDIATHEKEN(R.string.online_search_mediathek, R.string.online_search_mediathek_hint, R.string.online_search_mediathek_intro),
}

data class OnlineQuery(val text: String, val kind: OnlineKind)

/**
 * The search, the address looked up last, the player's online playlists and
 * the videos played; the favourites are [PlayerRepository.onlineFavorites].
 */
class OnlineViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val search = Lookup<OnlineQuery, List<OnlineItem>>(repo, viewModelScope) { q ->
        when (q.kind) {
            OnlineKind.VIDEOS -> onlineSearch(q.text)
            OnlineKind.PLAYLISTS -> onlineSearch(q.text, kind = "playlist")
            OnlineKind.MEDIATHEKEN -> onlineSearch(q.text, source = "mediathek")
        }.results
    }
    val found = search.state
    val address = Lookup<String, OnlineResolved>(repo, viewModelScope) { onlineResolve(it) }
    val playlists = Loader(repo, viewModelScope) { onlinePlaylists() }
    val history = Loader(repo, viewModelScope) { onlineHistory() }

    init {
        playlists.load()
        history.load()
        viewModelScope.launch {
            repo.onlineChanged.collect {
                if (it == null || it == "playlists") playlists.load()
                if (it == null || it == "history") history.load()
            }
        }
    }

    fun search(text: String, kind: OnlineKind) = search.find(OnlineQuery(text.trim(), kind).takeIf { it.text.isNotEmpty() })
    fun retrySearch() = search.retry()

    fun createPlaylist(name: String, onCreated: (Long) -> Unit) {
        viewModelScope.launch { repo.ask { createOnlinePlaylist(name) }?.let { onCreated(it.id) } }
    }

    fun clearHistory(url: String? = null) = repo.command { clearOnlineHistory(url) }
}

/**
 * Play [item] of the [list] shown, called [name]: the videos of the list
 * are then before and after it. An online playlist plays by itself.
 */
private fun PlayerRepository.playFrom(list: List<OnlineItem>, item: OnlineItem, name: String, resume: Boolean) {
    if (item.isPlaylist) return playOnline(item, resume)
    val videos = list.filter { !it.isPlaylist }
    startCommand { force -> onlinePlayList(videos, videos.indexOf(item), name, resume, force) }
}

/** The Online videos tab: favourites, playlists, search and history of videos from the web, played on the TV. */
@Composable
fun OnlineScreen(onPlaylist: (Long) -> Unit) {
    val vm: OnlineViewModel = viewModel()
    val repo = vm.repo
    val favorites by repo.onlineFavorites.state.collectAsStateWithLifecycle()
    val favoriteUrls = rememberFavoriteUrls(repo)
    val playlists by vm.playlists.state.collectAsStateWithLifecycle()
    val history by vm.history.state.collectAsStateWithLifecycle()
    var tab by rememberSaveable { mutableStateOf(OnlineTab.FAVORITES) }
    var address by rememberSaveable { mutableStateOf<String?>(null) }
    var naming by rememberSaveable { mutableStateOf(false) }
    var addTo by remember { mutableStateOf<OnlineItem?>(null) }
    // Each list keeps its own filter; the search tab searches the web.
    val searches = OnlineTab.entries.associateWith { rememberListSearch() }
    // A link shared to the app: look it up.
    val shared by repo.sharedLink.collectAsStateWithLifecycle()
    LaunchedEffect(shared) {
        shared?.let {
            address = it
            repo.shareLink(null)
        }
    }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.online_title), help = "online") {
            if (tab != OnlineTab.SEARCH) SearchAction(searches.getValue(tab))
            IconButton(onClick = { address = "" }) { Icon(Icons.Filled.Link, stringResource(R.string.online_play_address)) }
            if (tab == OnlineTab.PLAYLISTS) {
                IconButton(onClick = { naming = true }) { Icon(Icons.Filled.Add, stringResource(R.string.playlist_new)) }
            }
        }
        TabPages(OnlineTab.entries, tab, OnlineTab::label, { tab = it }) { page ->
            ContentColumn {
                val search = searches.getValue(page)
                if (page != OnlineTab.SEARCH) {
                    SearchField(search, stringResource(if (page == OnlineTab.PLAYLISTS) R.string.playlists_search_hint else R.string.online_filter_hint))
                }
                val list = @Composable { all: List<OnlineItem>, name: String, empty: Int, ownItems: @Composable (OnlineItem) -> Unit ->
                    VideoList(repo, all, search.words, favoriteUrls, name, empty, { addTo = it }, ownItems)
                }
                when (page) {
                    OnlineTab.FAVORITES -> LoadBox(favorites, repo.onlineFavorites::retry) {
                        list(it, stringResource(R.string.tab_favorites), R.string.online_favorites_empty) {}
                    }
                    OnlineTab.PLAYLISTS -> LoadBox(playlists, vm.playlists::retry) { PlaylistsTab(repo, it, search.words, onPlaylist) }
                    OnlineTab.SEARCH -> SearchTab(vm) { all, name -> list(all, name, R.string.online_search_none) {} }
                    OnlineTab.HISTORY -> LoadBox(history, vm.history::retry) { all ->
                        if (all.isNotEmpty()) ClearHistory(R.string.online_history_clear_text) { vm.clearHistory() }
                        list(all, stringResource(R.string.tab_history), R.string.online_history_empty) { i ->
                            MenuItem(R.string.history_remove, Icons.Filled.Delete) { vm.clearHistory(i.url) }
                        }
                    }
                }
            }
        }
    }
    address?.let { initial ->
        // A link shared while the dialog is open starts it anew.
        key(initial) {
            PlayAddressDialog(vm.address, initial, favoriteUrls, onAddToPlaylist = { addTo = it }) { address = null }
        }
    }
    if (naming) NameDialog(stringResource(R.string.playlist_new), onDismiss = { naming = false }) { vm.createPlaylist(it, onPlaylist) }
    addTo?.let { AddToOnlinePlaylistDialog(it) { addTo = null } }
}

/** The search; [list] shows what it found, with a name for it. */
@Composable
private fun SearchTab(vm: OnlineViewModel, list: @Composable (List<OnlineItem>, String) -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    var kind by rememberSaveable { mutableStateOf(OnlineKind.VIDEOS) }
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val found by vm.found.collectAsStateWithLifecycle()
    QueryField(text, { text = it }, stringResource(kind.hint)) { vm.search(text, kind) }
    // Another kind searches again.
    val kinds = OnlineKind.entries.filter { it != OnlineKind.MEDIATHEKEN || it == kind || snap.has(Part.MEDIATHEK) }
    ChoiceChips(kinds, kind, { stringResource(it.label) }) { k ->
        if (k != kind) {
            kind = k
            vm.search(text, k)
        }
    }
    val error = found.error
    val result = found.result
    when {
        found.busy -> Loading()
        error != null -> LoadError(error, vm::retrySearch) {
            if (kind != OnlineKind.MEDIATHEKEN) Text(stringResource(R.string.online_error_hint), style = MaterialTheme.typography.bodySmall)
        }
        result == null -> EmptyText(stringResource(kind.intro))
        else -> {
            // What does not play where the player is is left out, unless the user wants to see it.
            val settings = LocalContext.current.app.settings
            val prefs by settings.state.collectAsStateWithLifecycle()
            val (elsewhere, here) = remember(result) { result.partition { it.blocked } }
            if (elsewhere.isNotEmpty()) {
                Row(
                    Modifier.padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    ChoiceChip(stringResource(R.string.online_only_available), prefs.onlyAvailable) {
                        settings.update { it.copy(onlyAvailable = !it.onlyAvailable) }
                    }
                    if (prefs.onlyAvailable) {
                        Text(
                            stringResource(R.string.online_left_out, elsewhere.size),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
            if (prefs.onlyAvailable && here.isEmpty() && elsewhere.isNotEmpty()) {
                EmptyText(pluralStringResource(R.plurals.online_all_elsewhere, elsewhere.size, elsewhere.size))
            } else {
                list(if (prefs.onlyAvailable) here else result, stringResource(R.string.online_search_list, found.query?.text.orEmpty()))
            }
        }
    }
}

/**
 * Videos (and online playlists) of a list called [name]; a tap plays one
 * among those shown (the ones that match [words]). [empty] says what the
 * list is for, [ownItems] are its menu entries.
 */
@Composable
private fun VideoList(
    repo: PlayerRepository,
    all: List<OnlineItem>,
    words: List<String>,
    favorites: Set<String>,
    name: String,
    @StringRes empty: Int,
    onAddToPlaylist: (OnlineItem) -> Unit,
    ownItems: @Composable (OnlineItem) -> Unit,
) {
    val shown = remember(all, words) { all.distinctBy { it.url }.matching(words) { listOf(it.title, it.channel) } }
    when {
        all.isEmpty() -> EmptyText(stringResource(empty))
        shown.isEmpty() -> NoMatches()
        else -> ScrollList {
            items(shown, key = { it.url }) { i ->
                OnlineRow(i, i.url in favorites, onAddToPlaylist, ownItems = { ownItems(i) }) { resume -> repo.playFrom(shown, i, name, resume) }
            }
        }
    }
}

/** The player's online playlists: a tap opens one. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun PlaylistsTab(repo: PlayerRepository, playlists: List<OnlinePlaylistInfo>, words: List<String>, onOpen: (Long) -> Unit) {
    val shown = remember(playlists, words) { playlists.matching(words) { listOf(it.name) } }
    when {
        playlists.isEmpty() -> EmptyText(stringResource(R.string.online_playlists_empty))
        shown.isEmpty() -> NoMatches()
        else -> ScrollList {
            items(shown, key = { it.id }) { p ->
                val menu = rememberMenu()
                val play = { repo.startCommand { force -> onlinePlayPlaylist(p.id, force = force) } }
                ListItem(
                    leadingContent = { Thumbnail(p.thumbnail) },
                    headlineContent = { Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    supportingContent = { Text(playlistLine(p), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    trailingContent = {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            IconButton(onClick = play, enabled = p.length > 0) {
                                Icon(Icons.Filled.PlayArrow, stringResource(R.string.online_play_all))
                            }
                            PlaylistMenu(p, repo, menu, onPlay = play)
                        }
                    },
                    modifier = Modifier.combinedClickable(onLongClick = menu::show) { onOpen(p.id) },
                )
            }
        }
    }
}
