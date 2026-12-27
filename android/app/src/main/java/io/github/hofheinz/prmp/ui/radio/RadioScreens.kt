package io.github.hofheinz.prmp.ui.radio

import androidx.compose.ui.text.style.TextAlign
import android.app.Application
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Radio
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.StarBorder
import androidx.compose.material.icons.filled.VerticalAlignTop
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.RadioStation
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.MenuItem
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.dragHandle
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.online.isWebAddress
import io.github.hofheinz.prmp.ui.playlists.NameDialog
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.Locale

private enum class RadioTab(val label: Int) {
    FAVORITES(R.string.radio_tab_favorites),
    SEARCH(R.string.radio_tab_search),
    RECENT(R.string.radio_tab_recent),
}

/** Genres offered as search chips: the directory's tag and the label. */
private val GENRES = listOf(
    "pop" to R.string.radio_genre_pop,
    "rock" to R.string.radio_genre_rock,
    "jazz" to R.string.radio_genre_jazz,
    "classical" to R.string.radio_genre_classical,
    "news" to R.string.radio_genre_news,
    "electronic" to R.string.radio_genre_electronic,
    "oldies" to R.string.radio_genre_oldies,
    "talk" to R.string.radio_genre_talk,
)

/** The Radio tab: favourites, recent stations and search (null: not loaded). */
data class RadioUi(
    val favorites: List<RadioStation>? = null,
    val recent: List<RadioStation>? = null,
    val searching: Boolean = false,
    val results: List<RadioStation>? = null,
    val searchError: String? = null,
    val error: String? = null,
)

/** Loads the Radio tab's lists and reloads each when it changes on the player. */
class RadioViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _state = MutableStateFlow(RadioUi())
    val state: StateFlow<RadioUi> = _state.asStateFlow()

    init {
        load(null)
        viewModelScope.launch { repo.radioChanged.collect { load(it) } }
    }

    /** Load the favourites and/or the recent stations (`what`; null: both). */
    fun load(what: String?) {
        viewModelScope.launch {
            val api = repo.api ?: return@launch
            try {
                if (what == null || what == "favorites") {
                    val favs = api.radioFavorites()
                    _state.update { it.copy(favorites = favs, results = it.results?.let { r -> mark(r, favs) }, error = null) }
                }
                if (what == null || what == "recent") _state.update { it.copy(recent = api.radioRecent(), error = null) }
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                _state.update { it.copy(error = e.message ?: e.toString()) }
            }
        }
    }

    /** Search results with the favourites' ids (a star changes them). */
    private fun mark(list: List<RadioStation>, favs: List<RadioStation>): List<RadioStation> = list.map { s ->
        val f = favs.firstOrNull { it.url == s.url || (s.uuid != null && it.uuid == s.uuid) }
        s.copy(favId = f?.favId, hasLogo = f?.hasLogo ?: false)
    }

    fun search(query: String, country: String?, tag: String?) {
        val q = query.trim()
        if (q.isEmpty() && country == null && tag == null) return
        _state.update { it.copy(searching = true, searchError = null) }
        viewModelScope.launch {
            try {
                val r = repo.api!!.radioSearch(q, country, tag)
                _state.update { it.copy(searching = false, results = r.stations) }
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                _state.update { it.copy(searching = false, searchError = e.message ?: e.toString()) }
            }
        }
    }

    fun play(s: RadioStation) {
        val id = s.favId
        if (id != null) repo.startCommand { force -> radioPlayFavorite(id, force) } else repo.startCommand { force -> radioPlay(s, force) }
    }

    fun playUrl(url: String, name: String?) = repo.startCommand { force -> radioPlayUrl(url, name, force) }

    fun isFavorite(s: RadioStation): Boolean = favoriteOf(s) != null

    private fun favoriteOf(s: RadioStation): RadioStation? =
        _state.value.favorites?.firstOrNull { it.url == s.url || (s.uuid != null && it.uuid == s.uuid) }

    fun setFavorite(s: RadioStation, on: Boolean) {
        viewModelScope.launch {
            val ok = if (on) {
                repo.exec { addRadioFavorite(s) }
            } else {
                val id = s.favId ?: favoriteOf(s)?.favId ?: return@launch
                repo.exec { removeRadioFavorite(id) }
            }
            if (ok) {
                repo.message(getApplication<Application>().getString(if (on) R.string.msg_favorite_added else R.string.msg_favorite_removed))
                load("favorites")
            }
        }
    }

    fun rename(id: Long, name: String) = edit { changeRadioFavorite(id, name = name) }
    fun remove(id: Long) = edit { removeRadioFavorite(id) }
    fun move(id: Long, to: Int) = edit { moveRadioFavorite(id, to) }
    fun clearRecent(url: String? = null) = repo.command { clearRadioRecent(url) }

    private fun edit(block: suspend io.github.hofheinz.prmp.api.ApiClient.() -> Any?) {
        viewModelScope.launch {
            repo.exec(block)
            load("favorites")
        }
    }

    fun addByUrl(name: String, url: String) {
        viewModelScope.launch {
            if (repo.exec { addRadioFavorite(RadioStation(name = name, url = url)) }) {
                repo.message(getApplication<Application>().getString(R.string.msg_favorite_added))
                load("favorites")
            }
        }
    }
}

/** A station's logo (favourites: kept by the player), or a radio icon. */
@Composable
fun StationLogo(s: RadioStation?, size: Dp, modifier: Modifier = Modifier) {
    val api = LocalContext.current.app.repository.api
    val m = modifier.size(size).clip(MaterialTheme.shapes.small)
    val fallback = @Composable {
        Box(Modifier.size(size).background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.Radio, null, Modifier.size(size * 0.6f), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    val id = s?.favId
    if (id == null || !s.hasLogo || api == null) {
        Box(m) { fallback() }
    } else {
        SubcomposeAsyncImage(
            model = api.radioLogoUrl(id),
            contentDescription = null,
            contentScale = ContentScale.Fit,
            modifier = m,
            error = { fallback() },
            loading = { fallback() },
        )
    }
}

/** A country's name by its ISO code, in [locale]'s language. */
private fun countryName(code: String, locale: Locale): String = Locale("", code).getDisplayCountry(locale).ifBlank { code }

/** "Germany · MP3 · 128 kbit/s" */
@Composable
fun stationDetails(s: RadioStation, codec: String? = s.codec, bitrate: Int? = s.bitrate): String = listOfNotNull(
    s.countrycode?.let { cc -> countryName(cc, LocalLocale.current.platformLocale) } ?: s.country,
    codec?.takeIf { it.isNotBlank() },
    bitrate?.takeIf { it > 0 }?.let { stringResource(R.string.radio_kbps, it) },
).joinToString(" · ")

/**
 * One station: tap plays it, the star keeps it as a favourite (or not), the
 * menu offers the rest. Two lines at most, so all rows are equally high.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun StationRow(
    s: RadioStation,
    playing: Boolean,
    favorite: Boolean,
    onPlay: () -> Unit,
    onStar: (() -> Unit)?,
    trailing: (@Composable () -> Unit)? = null,
    menu: (@Composable (dismiss: () -> Unit) -> Unit)? = null,
) {
    var open by remember { mutableStateOf(false) }
    val details = stationDetails(s)
    val tags = s.tags.take(4).joinToString(", ")
    ListItem(
        leadingContent = { StationLogo(s, 48.dp) },
        headlineContent = {
            Text(
                s.name.ifBlank { s.url },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                fontWeight = if (playing) FontWeight.Bold else null,
                color = if (playing) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
            )
        },
        supportingContent = {
            Text(listOf(details, tags).filter { it.isNotEmpty() }.joinToString(" · "), maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (onStar != null) {
                    IconButton(onClick = onStar) {
                        if (favorite) {
                            Icon(Icons.Filled.Star, stringResource(R.string.action_unfavorite), tint = MaterialTheme.colorScheme.primary)
                        } else {
                            Icon(Icons.Filled.StarBorder, stringResource(R.string.action_favorite))
                        }
                    }
                }
                if (menu != null) {
                    Box {
                        IconButton(onClick = { open = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                        DropdownMenu(expanded = open, onDismissRequest = { open = false }) { menu { open = false } }
                    }
                }
                trailing?.invoke()
            }
        },
        colors = ListItemDefaults.colors(),
        modifier = Modifier.combinedClickable(onLongClick = { if (menu != null) open = true }, onClick = onPlay),
    )
}

/** The Radio tab: favourite stations, the directory's search, and the stations played lately. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RadioScreen() {
    val vm: RadioViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val playingUrl = snap?.status?.radio?.station?.url
    var tab by rememberSaveable { mutableStateOf(RadioTab.FAVORITES) }
    var addDialog by rememberSaveable { mutableStateOf(false) }
    // Favourites and recent stations each keep their own filter; the search tab searches the directory.
    val searches = RadioTab.entries.associateWith { rememberListSearch() }
    val search = searches.getValue(tab)
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.radio_title)) },
            actions = {
                HelpAction("radio")
                if (tab != RadioTab.SEARCH) SearchAction(search)
                IconButton(onClick = { addDialog = true }) { Icon(Icons.Filled.Add, stringResource(R.string.radio_add_station)) }
            },
        )
        PrimaryTabRow(selectedTabIndex = tab.ordinal) {
            RadioTab.entries.forEach { t ->
                Tab(selected = t == tab, onClick = { tab = t }, text = { Text(stringResource(t.label), maxLines = 2, textAlign = TextAlign.Center) })
            }
        }
        state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
                if (tab != RadioTab.SEARCH) SearchField(search, stringResource(R.string.radio_filter_hint))
                when (tab) {
                    RadioTab.FAVORITES -> FavoritesTab(vm, state.favorites, playingUrl, search.words)
                    RadioTab.SEARCH -> SearchTab(vm, state, playingUrl)
                    RadioTab.RECENT -> RecentTab(vm, state, playingUrl, search.words)
                }
            }
        }
    }
    if (addDialog) AddStationDialog(vm) { addDialog = false }
}

@Composable
private fun Loading() {
    Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
}

@Composable
private fun Empty(text: Int) {
    Text(stringResource(text), color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(16.dp))
}

/** What the filter of the favourites and recent stations looks at. */
private fun stationSearchFields(s: RadioStation): List<String?> = listOf(s.name, s.country, s.language) + s.tags

/**
 * The favourites: tap plays, the handle reorders, the menu renames or
 * removes. While filtered by [words] there is nothing to drag.
 */
@Composable
private fun FavoritesTab(vm: RadioViewModel, favorites: List<RadioStation>?, playingUrl: String?, words: List<String>) {
    // Local copy, reordered while dragging (keys: favourite ids).
    var entries by remember { mutableStateOf(emptyList<RadioStation>()) }
    var dragging by remember { mutableStateOf(false) }
    LaunchedEffect(favorites) { if (!dragging) entries = favorites.orEmpty() }
    var renaming by remember { mutableStateOf<RadioStation?>(null) }
    val list = rememberLazyListState()
    val reorder = rememberReorderState(
        list,
        onSwap = { a, b ->
            dragging = true
            val from = entries.indexOfFirst { it.favId == a }
            val to = entries.indexOfFirst { it.favId == b }
            if (from >= 0 && to >= 0) entries = entries.toMutableList().apply { add(to, removeAt(from)) }
        },
        onDrop = { key ->
            dragging = false
            val id = key as Long
            val to = entries.indexOfFirst { it.favId == id }
            val from = favorites.orEmpty().indexOfFirst { it.favId == id }
            if (to >= 0 && to != from) vm.move(id, to) else entries = favorites.orEmpty()
        },
    )
    val filtered = words.isNotEmpty()
    val shown = remember(entries, words) { entries.matching(words, ::stationSearchFields) }
    when {
        favorites == null -> Loading()
        entries.isEmpty() -> Empty(R.string.radio_favorites_empty)
        filtered && shown.isEmpty() -> NoMatches()
        else -> Box(Modifier.fillMaxSize()) {
            LazyColumn(Modifier.fillMaxSize(), state = list) {
                items(shown, key = { it.favId ?: it.url }, contentType = { "station" }) { s ->
                    val id = s.favId ?: return@items
                    Box(if (filtered) Modifier else reorderableItem(reorder, id, longPress = false)) {
                        StationRow(
                            s,
                            playing = s.url == playingUrl,
                            favorite = true,
                            onPlay = { vm.play(s) },
                            onStar = null,
                            trailing = {
                                if (!filtered) Icon(
                                    Icons.Filled.DragHandle,
                                    stringResource(R.string.action_drag),
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.dragHandle(reorder, id).padding(horizontal = 4.dp, vertical = 12.dp),
                                )
                            },
                            menu = { dismiss ->
                                MenuItem(R.string.action_play, Icons.Filled.PlayArrow) { dismiss(); vm.play(s) }
                                MenuItem(R.string.action_rename, Icons.Filled.Edit) { dismiss(); renaming = s }
                                if (entries.firstOrNull() != s) {
                                    MenuItem(R.string.action_move_to_top, Icons.Filled.VerticalAlignTop) { dismiss(); vm.move(id, 0) }
                                }
                                MenuItem(R.string.action_unfavorite, Icons.Filled.Delete) { dismiss(); vm.remove(id) }
                            },
                        )
                    }
                }
            }
            FastScrollbar(list, Modifier.align(Alignment.TopEnd))
        }
    }
    renaming?.let { s ->
        NameDialog(R.string.action_rename, s.name, onDismiss = { renaming = null }) { name ->
            renaming = null
            s.favId?.let { vm.rename(it, name) }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SearchTab(vm: RadioViewModel, state: RadioUi, playingUrl: String?) {
    var query by rememberSaveable { mutableStateOf("") }
    // This device's country, as a filter (off at first).
    val locale = LocalLocale.current.platformLocale
    val country = remember(locale) { locale.country.takeIf { it.length == 2 } }
    var local by rememberSaveable { mutableStateOf(false) }
    var genre by rememberSaveable { mutableStateOf<String?>(null) }
    fun go() = vm.search(query, if (local) country else null, genre)
    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = query,
            onValueChange = { query = it.take(100) },
            placeholder = { Text(stringResource(R.string.radio_search_hint)) },
            singleLine = true,
            leadingIcon = { Icon(Icons.Filled.Search, null) },
            trailingIcon = {
                if (query.isNotEmpty()) IconButton(onClick = { query = "" }) { Icon(Icons.Filled.Clear, stringResource(R.string.action_clear)) }
            },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { go() }),
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        )
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (country != null) {
                val name = countryName(country, locale)
                FilterChip(
                    selected = local,
                    onClick = { local = !local; go() },
                    label = { Text(stringResource(R.string.radio_only_country, name)) },
                )
            }
            GENRES.forEach { (tag, label) ->
                FilterChip(
                    selected = genre == tag,
                    onClick = { genre = if (genre == tag) null else tag; go() },
                    label = { Text(stringResource(label)) },
                )
            }
        }
        when {
            state.searching -> Loading()
            state.searchError != null -> Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(state.searchError, color = MaterialTheme.colorScheme.error)
                OutlinedButton(onClick = { go() }) { Text(stringResource(R.string.action_retry)) }
            }
            state.results == null -> Text(
                stringResource(R.string.radio_search_intro),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(16.dp),
            )
            state.results.isEmpty() -> Empty(R.string.radio_search_none)
            else -> StationList(vm, state.results, playingUrl)
        }
    }
}

/** Search results or recent stations: tap plays, the star keeps it. */
@Composable
private fun StationList(
    vm: RadioViewModel,
    stations: List<RadioStation>,
    playingUrl: String?,
    menu: (@Composable (RadioStation, () -> Unit) -> Unit)? = null,
) {
    Box(Modifier.fillMaxSize()) {
        val list = rememberLazyListState()
        LazyColumn(Modifier.fillMaxSize(), state = list) {
            items(stations, key = { it.url }) { s ->
                val favorite = vm.isFavorite(s)
                StationRow(
                    s,
                    playing = s.url == playingUrl,
                    favorite = favorite,
                    onPlay = { vm.play(s) },
                    onStar = { vm.setFavorite(s, !favorite) },
                    menu = menu?.let { m -> { dismiss -> m(s, dismiss) } },
                )
            }
        }
        FastScrollbar(list, Modifier.align(Alignment.TopEnd))
    }
}

@Composable
private fun RecentTab(vm: RadioViewModel, state: RadioUi, playingUrl: String?, words: List<String>) {
    val recent = state.recent
    val shown = remember(recent, words) { recent?.matching(words, ::stationSearchFields) }
    Column(Modifier.fillMaxSize()) {
        if (!recent.isNullOrEmpty()) {
            TextButton(onClick = { vm.clearRecent() }, modifier = Modifier.padding(horizontal = 8.dp)) {
                Icon(Icons.Filled.DeleteSweep, null)
                Text(stringResource(R.string.radio_recent_clear), Modifier.padding(start = 4.dp))
            }
        }
        when {
            recent == null -> Loading()
            recent.isEmpty() -> Empty(R.string.radio_recent_empty)
            shown.isNullOrEmpty() -> NoMatches()
            else -> StationList(vm, shown, playingUrl) { s, dismiss ->
                MenuItem(R.string.action_play, Icons.Filled.PlayArrow) { dismiss(); vm.play(s) }
                MenuItem(R.string.radio_recent_remove, Icons.Filled.Delete) { dismiss(); vm.clearRecent(s.url) }
            }
        }
    }
}

/** A station by its stream address: play it, or keep it as a favourite. */
@Composable
private fun AddStationDialog(vm: RadioViewModel, onDismiss: () -> Unit) {
    var name by rememberSaveable { mutableStateOf("") }
    var url by rememberSaveable { mutableStateOf("") }
    val ok = isWebAddress(url)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.radio_add_station)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(200) },
                    label = { Text(stringResource(R.string.radio_station_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it.trim().take(2048) },
                    label = { Text(stringResource(R.string.radio_stream_address)) },
                    singleLine = true,
                    isError = url.isNotEmpty() && !ok,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done),
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(stringResource(R.string.radio_stream_address_hint), style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = {
            TextButton(onClick = { vm.addByUrl(name.trim(), url); onDismiss() }, enabled = ok) { Text(stringResource(R.string.action_favorite)) }
        },
        dismissButton = {
            Row {
                TextButton(onClick = { vm.playUrl(url, name.trim().ifEmpty { null }); onDismiss() }, enabled = ok) {
                    Text(stringResource(R.string.action_play))
                }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
            }
        },
    )
}
