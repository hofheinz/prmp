package io.github.hofheinz.prmp.ui.online

import androidx.compose.ui.text.style.TextAlign
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.filled.Info
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.videos.rememberHere
import io.github.hofheinz.prmp.ui.videos.hereNote
import io.github.hofheinz.prmp.ui.videos.RowPlayButton
import io.github.hofheinz.prmp.ui.videos.Here
import android.app.Application
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.OndemandVideo
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Replay
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.VerticalAlignBottom
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.FilterChip
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.OnlineItem
import io.github.hofheinz.prmp.api.OnlinePlaylistDetail
import io.github.hofheinz.prmp.api.OnlinePlaylistInfo
import io.github.hofheinz.prmp.api.OnlineResolved
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.MenuItem
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.dragHandle
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.playlists.NameDialog
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The first http(s) address in a shared text ("Title https://youtu.be/…"), or null. */
fun linkIn(text: String?): String? {
    if (text == null) return null
    val m = Regex("""https?://[^\s<>"']+""", RegexOption.IGNORE_CASE).find(text) ?: return null
    return m.value.trimEnd('.', ',', ')', ';', '!', '?').takeIf { it.length <= 2048 }
}

/** Whether [url] is an address the player accepts. */
fun isWebAddress(url: String): Boolean {
    val u = url.trim()
    return (u.startsWith("https://", ignoreCase = true) || u.startsWith("http://", ignoreCase = true)) &&
        u.length in 10..2048 && u.none { it.isWhitespace() }
}

private enum class OnlineTab(val label: Int) {
    SEARCH(R.string.online_tab_search),
    FAVORITES(R.string.online_tab_favorites),
    PLAYLISTS(R.string.online_tab_playlists),
    HISTORY(R.string.online_tab_history),
}

/** The Online videos tab: search, favourites, online playlists and history (null: not loaded). */
data class OnlineUi(
    val searching: Boolean = false,
    val query: String = "",
    /** What the search looks for: "video", "playlist" (online playlists) or "mediathek" (the broadcasters' Mediatheken). */
    val searchKind: String = "video",
    val results: List<OnlineItem>? = null,
    val searchError: String? = null,
    val favorites: List<OnlineItem>? = null,
    val playlists: List<OnlinePlaylistInfo>? = null,
    val history: List<OnlineItem>? = null,
    val error: String? = null,
)

/** Loads the Online videos tab's lists and reloads each when it changes on the player. */
class OnlineViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _state = MutableStateFlow(OnlineUi())
    val state: StateFlow<OnlineUi> = _state.asStateFlow()

    init {
        load(null)
        viewModelScope.launch { repo.onlineChanged.collect { load(it) } }
    }

    private fun fail(e: Exception) {
        if (e is CancellationException) throw e
        _state.update { it.copy(error = e.message ?: e.toString()) }
    }

    /** Load favourites, playlists and/or history (`what`; null: all). */
    fun load(what: String?) {
        viewModelScope.launch {
            val api = repo.api ?: return@launch
            try {
                if (what == null || what == "favorites") _state.update { it.copy(favorites = api.onlineFavorites(), error = null) }
                if (what == null || what == "playlists") _state.update { it.copy(playlists = api.onlinePlaylists(), error = null) }
                if (what == null || what == "history") _state.update { it.copy(history = api.onlineHistory(), error = null) }
            } catch (e: Exception) {
                fail(e)
            }
        }
    }

    private var searching: Job? = null

    /** Search videos, or ([kind] "playlist") online playlists. */
    fun search(q: String, kind: String = _state.value.searchKind) {
        val query = q.trim()
        if (query.isEmpty()) {
            if (kind != _state.value.searchKind) {
                searching?.cancel()
                _state.update { it.copy(searchKind = kind, searching = false, results = null, searchError = null) }
            }
            return
        }
        searching?.cancel()
        _state.update { it.copy(searching = true, query = query, searchKind = kind, searchError = null) }
        searching = viewModelScope.launch {
            try {
                val r = if (kind == "mediathek") {
                    repo.api!!.onlineSearch(query, source = "mediathek")
                } else {
                    repo.api!!.onlineSearch(query, kind)
                }
                _state.update { it.copy(searching = false, results = r.results) }
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                _state.update { it.copy(searching = false, searchError = e.message ?: e.toString()) }
            }
        }
    }

    fun play(item: OnlineItem, resume: Boolean = true) = repo.startCommand { force -> onlinePlay(item, resume, force) }

    /** Play [list] from [index] (search results, favourites, history). */
    fun playFrom(list: List<OnlineItem>, index: Int, name: String?) {
        // Online playlists in the list are played by themselves.
        val item = list.getOrNull(index) ?: return
        if (item.isPlaylist) return play(item)
        val videos = list.filter { !it.isPlaylist }
        repo.startCommand { force -> onlinePlayList(videos, videos.indexOf(item).coerceAtLeast(0), name, force = force) }
    }

    fun isFavorite(url: String): Boolean = _state.value.favorites?.any { it.url == url } == true

    fun setFavorite(item: OnlineItem, on: Boolean) {
        viewModelScope.launch {
            val ok = if (on) {
                repo.exec { addOnlineFavorite(item) }
            } else {
                val id = item.favId ?: _state.value.favorites?.firstOrNull { it.url == item.url }?.favId ?: return@launch
                repo.exec { removeOnlineFavorite(id) }
            }
            if (ok) {
                repo.message(getApplication<Application>().getString(if (on) R.string.msg_favorite_added else R.string.msg_favorite_removed))
                load("favorites")
            }
        }
    }

    fun createPlaylist(name: String, onCreated: (Long) -> Unit = {}) {
        viewModelScope.launch {
            var id = 0L
            if (repo.exec { id = createOnlinePlaylist(name).id }) {
                load("playlists")
                onCreated(id)
            }
        }
    }

    fun clearHistory(url: String? = null) = repo.command { clearOnlineHistory(url) }

    /**
     * Keep the online playlist at [source] as one of the player's playlists
     * (it fetches the videos; that can take a moment).
     */
    fun savePlaylist(source: String, title: String) {
        val app = getApplication<Application>()
        repo.message(app.getString(R.string.online_saving_playlist, title))
        repo.command {
            val p = saveOnlinePlaylist(source)
            repo.message(app.getString(R.string.msg_online_playlist_saved, p.name))
        }
    }
}

/** "youtube.com" for a playlist kept from there. */
fun sourceHost(url: String?): String? =
    url?.substringAfter("://", "")?.substringBefore('/')?.substringBefore('?')?.substringBefore(':')
        ?.removePrefix("www.")?.removePrefix("m.")?.takeIf { it.isNotEmpty() }

/** A thumbnail from the web (16:9), or a video icon. */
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

/** A broadcast day, as the device writes dates. */
private fun day(unixSeconds: Long): String =
    java.text.DateFormat.getDateInstance(java.text.DateFormat.SHORT).format(java.util.Date(unixSeconds * 1000))

/** "Channel · 20.12.26 · 12:34", "Live", "Playlist", and where it was left. */
@Composable
private fun details(i: OnlineItem, here: Here? = null): String = listOfNotNull(
    hereNote(here),
    i.channel,
    i.aired?.let { day(it) },
    when {
        i.live -> stringResource(R.string.online_live)
        i.isPlaylist -> stringResource(R.string.online_playlist)
        i.durationMs != null -> formatDuration(i.durationMs)
        else -> null
    },
    i.resumeMs?.takeIf { here == null }?.let { stringResource(R.string.online_resume_short, formatDuration(it)) },
).joinToString(" · ")

/**
 * One video: tap plays it, the menu (or a long press) offers the rest.
 * [menuExtra] adds items of the list it is in.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun VideoRow(
    i: OnlineItem,
    vm: OnlineViewModel,
    onPlay: () -> Unit,
    onAddToPlaylist: () -> Unit,
    trailing: (@Composable () -> Unit)? = null,
    menuExtra: @Composable (dismiss: () -> Unit) -> Unit = {},
) {
    var menu by remember { mutableStateOf(false) }
    val state by vm.state.collectAsStateWithLifecycle()
    val favorite = state.favorites?.any { it.url == i.url } == true
    val here = rememberHere({ it.isOnline(i.url) }, { it.online?.url == i.url })
    var about by remember { mutableStateOf(false) }
    // A Mediathek programme's picture comes through the player.
    val picture = i.thumbnail ?: i.page?.let { p -> vm.repo.api?.onlinePictureUrl(p) }
    if (about) AboutDialog(i, picture) { about = false }
    ListItem(
        leadingContent = { Thumbnail(picture) },
        headlineContent = { Text(i.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            Text(
                details(i, here),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                color = if (here != null) MaterialTheme.colorScheme.primary else androidx.compose.ui.graphics.Color.Unspecified,
            )
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (here != null) RowPlayButton(here, onPlay)
                Box {
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        fun go(f: () -> Unit) = { menu = false; f() }
                        MenuItem(R.string.action_play, Icons.Filled.PlayArrow, go(onPlay))
                        if (i.description != null) MenuItem(R.string.online_about, Icons.Filled.Info, go { about = true })
                        if (i.resumeMs != null) MenuItem(R.string.video_from_start, Icons.Filled.Replay, go { vm.play(i, resume = false) })
                        if (favorite) {
                            MenuItem(R.string.action_unfavorite, Icons.Filled.Favorite, go { vm.setFavorite(i, false) })
                        } else {
                            MenuItem(R.string.action_favorite, Icons.Filled.FavoriteBorder, go { vm.setFavorite(i, true) })
                        }
                        if (i.isPlaylist) {
                            MenuItem(R.string.online_save_playlist, Icons.AutoMirrored.Filled.PlaylistAdd, go { vm.savePlaylist(i.url, i.title) })
                        } else {
                            MenuItem(R.string.action_add_to_playlist, Icons.AutoMirrored.Filled.PlaylistAdd, go(onAddToPlaylist))
                        }
                        menuExtra { menu = false }
                    }
                }
                trailing?.invoke()
            }
        },
        colors = ListItemDefaults.colors(),
        modifier = Modifier.combinedClickable(
            onLongClick = { menu = true },
            onClick = { if (here is Here.Playing) vm.repo.togglePlay() else if (here == null) onPlay() },
        ),
    )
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
                Text(details(i), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                i.description?.let { Text(it) }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_close)) } },
    )
}

/** The Online tab: search, favourites, playlists and history of online videos played on the TV. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OnlineScreen(onPlaylist: (Long) -> Unit) {
    val vm: OnlineViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    var tab by rememberSaveable { mutableStateOf(OnlineTab.SEARCH) }
    var addressDialog by rememberSaveable { mutableStateOf<String?>(null) }
    var addTo by remember { mutableStateOf<List<OnlineItem>?>(null) }
    // Each list keeps its own filter; the search tab searches the web.
    val searches = OnlineTab.entries.associateWith { rememberListSearch() }
    val search = searches.getValue(tab)
    // A link shared to the app: look it up.
    val shared by vm.repo.sharedLink.collectAsStateWithLifecycle()
    LaunchedEffect(shared) {
        shared?.let {
            addressDialog = it
            vm.repo.shareLink(null)
        }
    }
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.online_title)) },
            actions = {
                HelpAction("online")
                if (tab != OnlineTab.SEARCH) SearchAction(search)
                IconButton(onClick = { addressDialog = "" }) { Icon(Icons.Filled.Link, stringResource(R.string.online_play_address)) }
            },
        )
        PrimaryTabRow(selectedTabIndex = tab.ordinal) {
            OnlineTab.entries.forEach { t ->
                Tab(selected = t == tab, onClick = { tab = t }, text = { Text(stringResource(t.label), maxLines = 2, textAlign = TextAlign.Center) })
            }
        }
        state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
                if (tab != OnlineTab.SEARCH) {
                    SearchField(search, stringResource(if (tab == OnlineTab.PLAYLISTS) R.string.playlists_search_hint else R.string.online_filter_hint))
                }
                val words = search.words
                when (tab) {
                    OnlineTab.SEARCH -> SearchTab(vm, state) { addTo = listOf(it) }
                    OnlineTab.FAVORITES -> VideoList(
                        vm,
                        state.favorites,
                        empty = R.string.online_favorites_empty,
                        listName = stringResource(R.string.online_tab_favorites),
                        onAddToPlaylist = { addTo = listOf(it) },
                        words = words,
                    )
                    OnlineTab.PLAYLISTS -> PlaylistsTab(vm, state.playlists, onPlaylist, words)
                    OnlineTab.HISTORY -> Column {
                        if (!state.history.isNullOrEmpty()) {
                            TextButton(onClick = { vm.clearHistory() }, modifier = Modifier.padding(horizontal = 8.dp)) {
                                Icon(Icons.Filled.DeleteSweep, null)
                                Text(stringResource(R.string.online_history_clear), Modifier.padding(start = 4.dp))
                            }
                        }
                        VideoList(
                            vm,
                            state.history,
                            empty = R.string.online_history_empty,
                            listName = stringResource(R.string.online_tab_history),
                            onAddToPlaylist = { addTo = listOf(it) },
                            words = words,
                            menuExtra = { i, dismiss ->
                                MenuItem(R.string.online_history_remove, Icons.Filled.Delete) { dismiss(); vm.clearHistory(i.url) }
                            },
                        )
                    }
                }
            }
        }
    }
    addressDialog?.let { initial ->
        AddressDialog(vm, initial, onDismiss = { addressDialog = null }, onAddToPlaylist = { addTo = it })
    }
    addTo?.let { items -> AddToOnlinePlaylistDialog(items) { addTo = null } }
}

@Composable
private fun SearchTab(vm: OnlineViewModel, state: OnlineUi, onAddToPlaylist: (OnlineItem) -> Unit) {
    var query by rememberSaveable { mutableStateOf(state.query) }
    val playlists = state.searchKind == "playlist"
    val mediathek = state.searchKind == "mediathek"
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val hasMediathek = snap.has(Part.MEDIATHEK)
    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = query,
            onValueChange = { query = it.take(200) },
            placeholder = {
                Text(
                    stringResource(
                        when {
                            playlists -> R.string.online_search_playlists_hint
                            mediathek -> R.string.online_search_mediathek_hint
                            else -> R.string.online_search_hint
                        },
                    ),
                )
            },
            singleLine = true,
            leadingIcon = { Icon(Icons.Filled.Search, null) },
            trailingIcon = {
                if (query.isNotEmpty()) IconButton(onClick = { query = "" }) { Icon(Icons.Filled.Clear, stringResource(R.string.action_clear)) }
            },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { vm.search(query) }),
            modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 8.dp),
        )
        // Videos, playlists or the Mediatheken; switching searches again.
        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(
                selected = state.searchKind == "video",
                onClick = { if (state.searchKind != "video") vm.search(query, "video") },
                label = { Text(stringResource(R.string.online_search_videos)) },
            )
            FilterChip(
                selected = playlists,
                onClick = { if (!playlists) vm.search(query, "playlist") },
                label = { Text(stringResource(R.string.online_search_playlists)) },
            )
            if (hasMediathek || mediathek) {
                FilterChip(
                    selected = mediathek,
                    onClick = { if (!mediathek) vm.search(query, "mediathek") },
                    label = { Text(stringResource(R.string.online_search_mediathek)) },
                )
            }
        }
        when {
            state.searching -> Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            state.searchError != null -> Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(state.searchError, color = MaterialTheme.colorScheme.error)
                Text(stringResource(R.string.online_error_hint), style = MaterialTheme.typography.bodySmall)
                OutlinedButton(onClick = { vm.search(query) }) { Text(stringResource(R.string.action_retry)) }
            }
            state.results == null -> Text(
                stringResource(
                    when {
                        playlists -> R.string.online_search_playlists_intro
                        mediathek -> R.string.online_search_mediathek_intro
                        else -> R.string.online_search_intro
                    },
                ),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(16.dp),
            )
            else -> VideoList(
                vm,
                state.results,
                empty = R.string.online_search_none,
                listName = stringResource(R.string.online_search_list, state.query),
                onAddToPlaylist = onAddToPlaylist,
            )
        }
    }
}

/**
 * A list of videos; tap plays from there on (the list plays through: the
 * videos shown, those that match [words] when filtered).
 */
@Composable
private fun VideoList(
    vm: OnlineViewModel,
    all: List<OnlineItem>?,
    empty: Int,
    listName: String,
    onAddToPlaylist: (OnlineItem) -> Unit,
    menuExtra: @Composable (OnlineItem, () -> Unit) -> Unit = { _, _ -> },
    words: List<String> = emptyList(),
) {
    val items = remember(all, words) { all?.matching(words) { listOf(it.title, it.channel) } }
    when {
        items == null -> Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        all.isNullOrEmpty() -> Text(
            stringResource(empty),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(16.dp),
        )
        items.isEmpty() -> NoMatches()
        else -> Box(Modifier.fillMaxSize()) {
            val list = rememberLazyListState()
            LazyColumn(Modifier.fillMaxSize(), state = list) {
                itemsIndexed(items, key = { i, it -> "$i:${it.url}" }) { index, i ->
                    VideoRow(
                        i,
                        vm,
                        onPlay = { vm.playFrom(items, index, listName) },
                        onAddToPlaylist = { onAddToPlaylist(i) },
                        menuExtra = { dismiss -> menuExtra(i, dismiss) },
                    )
                }
            }
            FastScrollbar(list, Modifier.align(Alignment.TopEnd))
        }
    }
}

@Composable
private fun PlaylistsTab(vm: OnlineViewModel, playlists: List<OnlinePlaylistInfo>?, onOpen: (Long) -> Unit, words: List<String>) {
    var newDialog by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        Button(onClick = { newDialog = true }, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
            Icon(Icons.Filled.Add, null)
            Text(stringResource(R.string.playlist_new), Modifier.padding(start = 4.dp))
        }
        when {
            playlists == null -> Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            playlists.isEmpty() -> Text(
                stringResource(R.string.online_playlists_empty),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(16.dp),
            )
            else -> Box(Modifier.fillMaxSize()) {
                val shown = remember(playlists, words) { playlists.matching(words) { listOf(it.name) } }
                if (shown.isEmpty()) NoMatches()
                val list = rememberLazyListState()
                LazyColumn(Modifier.fillMaxSize(), state = list) {
                    items(shown, key = { it.id }) { p ->
                        ListItem(
                            leadingContent = { Thumbnail(p.thumbnail) },
                            headlineContent = { Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            supportingContent = {
                                Text(playlistLine(p), maxLines = 1, overflow = TextOverflow.Ellipsis)
                            },
                            trailingContent = {
                                IconButton(onClick = { vm.repo.startCommand { force -> onlinePlayPlaylist(p.id, force = force) } }, enabled = p.length > 0) {
                                    Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play))
                                }
                            },
                            modifier = Modifier.clickable { onOpen(p.id) },
                        )
                    }
                }
                FastScrollbar(list, Modifier.align(Alignment.TopEnd))
            }
        }
    }
    if (newDialog) {
        NameDialog(R.string.playlist_new, "", onDismiss = { newDialog = false }) { name ->
            newDialog = false
            vm.createPlaylist(name, onOpen)
        }
    }
}

/** "12 videos · 1:02:03 · from youtube.com". */
@Composable
private fun playlistLine(p: OnlinePlaylistInfo): String = listOfNotNull(
    pluralStringResource(R.plurals.online_video_count, p.length, p.length),
    formatDuration(p.durationMs),
    sourceHost(p.source)?.let { stringResource(R.string.online_playlist_from, it) },
).joinToString(" · ")

/**
 * Play an address (pasted, or shared from another app): the player looks
 * it up first and says whether it is a video or a playlist.
 */
@Composable
private fun AddressDialog(vm: OnlineViewModel, initial: String, onDismiss: () -> Unit, onAddToPlaylist: (List<OnlineItem>) -> Unit) {
    var url by rememberSaveable { mutableStateOf(initial) }
    var found by remember { mutableStateOf<OnlineResolved?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    fun lookUp() {
        val u = url.trim()
        if (!isWebAddress(u)) return
        busy = true
        error = null
        found = null
        scope.launch {
            try {
                found = vm.repo.api!!.onlineResolve(u)
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                error = e.message ?: e.toString()
            }
            busy = false
        }
    }
    LaunchedEffect(Unit) { if (isWebAddress(initial)) lookUp() }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.online_play_address)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = url,
                    onValueChange = {
                        url = it.trim().take(2048)
                        found = null
                    },
                    label = { Text(stringResource(R.string.online_address)) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                    keyboardActions = KeyboardActions(onGo = { lookUp() }),
                    modifier = Modifier.fillMaxWidth(),
                )
                if (busy) CircularProgressIndicator(Modifier.align(Alignment.CenterHorizontally))
                error?.let {
                    Text(it, color = MaterialTheme.colorScheme.error)
                    Text(stringResource(R.string.online_error_hint), style = MaterialTheme.typography.bodySmall)
                }
                found?.let { r ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Thumbnail(r.item.thumbnail)
                        Column(Modifier.weight(1f)) {
                            Text(r.item.title, style = MaterialTheme.typography.titleSmall, maxLines = 3, overflow = TextOverflow.Ellipsis)
                            Text(
                                if (r.item.isPlaylist) {
                                    listOfNotNull(r.item.channel, pluralStringResource(R.plurals.online_video_count, r.entries.size, r.entries.size)).joinToString(" · ")
                                } else {
                                    details(r.item)
                                },
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                    }
                    val r2 = r
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (r2.item.isPlaylist) {
                            OutlinedButton(onClick = {
                                vm.savePlaylist(r2.item.url, r2.item.title)
                                onDismiss()
                            }, enabled = r2.entries.any { !it.isPlaylist }) { Text(stringResource(R.string.online_save_playlist)) }
                        } else {
                            OutlinedButton(onClick = { onAddToPlaylist(listOf(r2.item)); onDismiss() }) {
                                Text(stringResource(R.string.action_add_to_playlist))
                            }
                        }
                        IconButton(onClick = { vm.setFavorite(r2.item, !vm.isFavorite(r2.item.url)) }) {
                            Icon(
                                if (vm.isFavorite(r2.item.url)) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                                stringResource(R.string.action_favorite),
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            val r = found
            when {
                r == null -> TextButton(onClick = { lookUp() }, enabled = !busy && isWebAddress(url)) { Text(stringResource(R.string.online_look_up)) }
                r.item.isPlaylist -> TextButton(onClick = {
                    vm.repo.startCommand { force -> onlinePlayList(r.entries, r.start, r.item.title, force = force, isPlaylist = true) }
                    onDismiss()
                }, enabled = r.entries.isNotEmpty()) { Text(stringResource(R.string.online_play_all)) }
                else -> TextButton(onClick = { vm.play(r.item); onDismiss() }) { Text(stringResource(R.string.action_play)) }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** Add videos to one of the player's online playlists, or to a new one. */
@Composable
fun AddToOnlinePlaylistDialog(items: List<OnlineItem>, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val scope = rememberCoroutineScope()
    var playlists by remember { mutableStateOf<List<OnlinePlaylistInfo>?>(null) }
    var newName by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(Unit) { repo.exec { playlists = onlinePlaylists() } }
    val addedText = stringResource(R.string.msg_added_to_playlist)
    fun done(name: String) {
        repo.message(addedText.format(name))
        onDismiss()
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.action_add_to_playlist)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = newName,
                        onValueChange = { newName = it.take(200) },
                        label = { Text(stringResource(R.string.playlist_new)) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(
                        onClick = {
                            val n = newName.trim()
                            scope.launch { if (repo.exec { createOnlinePlaylist(n, items) }) done(n) }
                        },
                        enabled = newName.isNotBlank(),
                    ) { Icon(Icons.Filled.Add, stringResource(R.string.playlist_new)) }
                }
                val list = playlists
                if (list == null) {
                    CircularProgressIndicator(Modifier.align(Alignment.CenterHorizontally))
                } else {
                    LazyColumn(Modifier.heightIn(max = 320.dp)) {
                        items(list, key = { it.id }) { p ->
                            ListItem(
                                headlineContent = { Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                supportingContent = { Text(pluralStringResource(R.plurals.online_video_count, p.length, p.length)) },
                                modifier = Modifier.clickable {
                                    scope.launch { if (repo.exec { onlinePlaylistAdd(p.id, items) }) done(p.name) }
                                },
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

// ---- one playlist ----

/** An online playlist with its entries; [deleted] once it is gone. */
data class OnlinePlaylistUi(val detail: OnlinePlaylistDetail? = null, val error: String? = null, val deleted: Boolean = false)

/** Loads the online playlist of the route's [id]. */
class OnlinePlaylistViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    val repo = application.app.repository
    val id: Long = handle["id"] ?: 0L
    private val _state = MutableStateFlow(OnlinePlaylistUi())
    val state: StateFlow<OnlinePlaylistUi> = _state.asStateFlow()

    init {
        load()
        viewModelScope.launch { repo.onlineChanged.collect { if (it == null || it == "playlists") load() } }
    }

    fun load() {
        viewModelScope.launch {
            try {
                _state.value = OnlinePlaylistUi(repo.api!!.onlinePlaylist(id))
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                _state.value = if (e.status == 404) OnlinePlaylistUi(deleted = true) else _state.value.copy(error = e.message)
            } catch (e: Exception) {
                _state.value = _state.value.copy(error = e.message ?: e.toString())
            }
        }
    }

    private val version get() = _state.value.detail?.playlist?.version

    /** Edits carry the version shown; on a conflict, reload (the message says why). */
    private fun edit(block: suspend io.github.hofheinz.prmp.api.ApiClient.(Long?) -> Any?) {
        viewModelScope.launch {
            val v = version
            if (!repo.exec { block(v) }) load()
        }
    }

    fun remove(index: Int) = edit { v -> onlinePlaylistRemove(id, index, v) }
    fun move(from: Int, to: Int) = edit { v -> onlinePlaylistMove(id, from, to, v) }
    fun rename(name: String) = edit { _ -> renameOnlinePlaylist(id, name) }
    fun delete() = edit { _ -> deleteOnlinePlaylist(id) }

    /** Fetch the online playlist it was taken from anew (its videos replace the entries). */
    fun update() {
        val app = getApplication<Application>()
        val name = _state.value.detail?.playlist?.name.orEmpty()
        repo.message(app.getString(R.string.online_playlist_updating, name))
        repo.command {
            val p = updateOnlinePlaylist(id)
            repo.message(app.getString(R.string.msg_online_playlist_updated, p.name))
        }
    }
    fun play(index: Int, resume: Boolean = true) = repo.startCommand { force -> onlinePlayPlaylist(id, index, resume, force) }
}

/** One online playlist: play all or from an entry, reorder, remove, rename, delete. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OnlinePlaylistScreen(onBack: () -> Unit) {
    val vm: OnlinePlaylistViewModel = viewModel()
    val online: OnlineViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    var menu by remember { mutableStateOf(false) }
    var renameDialog by rememberSaveable { mutableStateOf(false) }
    var deleteDialog by rememberSaveable { mutableStateOf(false) }
    var addTo by remember { mutableStateOf<List<OnlineItem>?>(null) }
    val detail = state.detail
    LaunchedEffect(state.deleted) { if (state.deleted) onBack() }

    // Local copy, reordered while dragging (keys: entry index at load time).
    var entries by remember { mutableStateOf(emptyList<Pair<Int, OnlineItem>>()) }
    var dragging by remember { mutableStateOf(false) }
    LaunchedEffect(detail) { if (!dragging) entries = detail?.entries.orEmpty().mapIndexed { i, e -> i to e } }
    val list = rememberLazyListState()
    val reorder = rememberReorderState(
        list,
        onSwap = { a, b ->
            dragging = true
            val from = entries.indexOfFirst { it.first == a }
            val to = entries.indexOfFirst { it.first == b }
            if (from >= 0 && to >= 0) entries = entries.toMutableList().apply { add(to, removeAt(from)) }
        },
        onDrop = { key ->
            dragging = false
            val from = key as Int
            val to = entries.indexOfFirst { it.first == from }
            if (to >= 0 && to != from) vm.move(from, to) else entries = detail?.entries.orEmpty().mapIndexed { i, e -> i to e }
        },
    )
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = {
                Column {
                    Text(detail?.playlist?.name.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    detail?.playlist?.let { p ->
                        Text(playlistLine(p), style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("online")
                IconButton(onClick = { vm.play(0) }, enabled = entries.isNotEmpty()) {
                    Icon(Icons.Filled.PlayArrow, stringResource(R.string.online_play_all))
                }
                Box {
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        fun go(f: () -> Unit) = { menu = false; f() }
                        if (detail?.playlist?.source != null) {
                            MenuItem(R.string.online_playlist_update, Icons.Filled.Refresh, go { vm.update() })
                        }
                        MenuItem(R.string.action_rename, Icons.Filled.Edit, go { renameDialog = true })
                        MenuItem(R.string.action_delete, Icons.Filled.Delete, go { deleteDialog = true })
                    }
                }
            },
        )
        state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
        when {
            detail == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            entries.isEmpty() -> Text(stringResource(R.string.online_playlist_empty), Modifier.padding(16.dp))
            else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), state = list) {
                    items(entries, key = { it.first }, contentType = { "entry" }) { (key, e) ->
                        Box(reorderableItem(reorder, key, longPress = false)) {
                            VideoRow(
                                e,
                                online,
                                onPlay = { vm.play(key) },
                                onAddToPlaylist = { addTo = listOf(e) },
                                trailing = {
                                    Icon(
                                        Icons.Filled.DragHandle,
                                        stringResource(R.string.action_drag),
                                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.dragHandle(reorder, key).padding(horizontal = 4.dp, vertical = 12.dp),
                                    )
                                },
                                menuExtra = { dismiss ->
                                    MenuItem(R.string.action_play_from_here, Icons.Filled.PlayArrow) { dismiss(); vm.play(key) }
                                    MenuItem(R.string.action_move_to_end, Icons.Filled.VerticalAlignBottom) { dismiss(); vm.move(key, entries.size - 1) }
                                    MenuItem(R.string.action_remove_from_playlist, Icons.Filled.Delete) { dismiss(); vm.remove(key) }
                                },
                            )
                        }
                    }
                }
                FastScrollbar(list, Modifier.align(Alignment.TopEnd))
            }
        }
    }
    if (renameDialog) {
        NameDialog(R.string.action_rename, detail?.playlist?.name.orEmpty(), onDismiss = { renameDialog = false }) {
            renameDialog = false
            vm.rename(it)
        }
    }
    if (deleteDialog) {
        AlertDialog(
            onDismissRequest = { deleteDialog = false },
            title = { Text(stringResource(R.string.playlist_delete_title)) },
            text = { Text(stringResource(R.string.playlist_delete_text, detail?.playlist?.name.orEmpty())) },
            confirmButton = { TextButton(onClick = { deleteDialog = false; vm.delete() }) { Text(stringResource(R.string.action_delete)) } },
            dismissButton = { TextButton(onClick = { deleteDialog = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    addTo?.let { items -> AddToOnlinePlaylistDialog(items) { addTo = null } }
}
