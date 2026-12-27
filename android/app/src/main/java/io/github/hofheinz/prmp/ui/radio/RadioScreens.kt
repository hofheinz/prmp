package io.github.hofheinz.prmp.ui.radio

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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.HeartBroken
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Radio
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.RadioStation
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.Lookup
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceChip
import io.github.hofheinz.prmp.ui.components.ClearHistory
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.HeartButton
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.PlayingMark
import io.github.hofheinz.prmp.ui.components.QueryField
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.SendError
import io.github.hofheinz.prmp.ui.components.TabPages
import io.github.hofheinz.prmp.ui.components.isWebAddress
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.rememberSending
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.components.rowColors
import java.util.Locale
import kotlinx.coroutines.launch

private enum class RadioTab(val label: Int) {
    FAVORITES(R.string.tab_favorites),
    SEARCH(R.string.tab_search),
    HISTORY(R.string.tab_history),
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

/** What to look for in the station directory. */
data class StationQuery(val text: String, val country: String?, val genre: String?)

/** The search and the stations played lately of the Radio tab; the favourites are [PlayerRepository.radioFavorites]. */
class RadioViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    val recent = Loader(repo, viewModelScope) { radioRecent() }
    private val search = Lookup<StationQuery, List<RadioStation>>(repo, viewModelScope) { radioSearch(it.text, it.country, it.genre).stations }
    val found = search.state

    init {
        recent.load()
        viewModelScope.launch { repo.radioChanged.collect { if (it == null || it == "recent") recent.load() } }
    }

    fun search(text: String, country: String?, genre: String?) {
        val q = StationQuery(text.trim(), country, genre)
        search.find(q.takeIf { it.text.isNotEmpty() || country != null || genre != null })
    }

    fun retrySearch() = search.retry()

    fun clearRecent(url: String? = null) = repo.command { clearRadioRecent(url) }
}

/** Play [s], from the favourites if it is one ([RadioStation.favId]). */
private fun PlayerRepository.play(s: RadioStation) {
    val id = s.favId
    startCommand { force -> if (id != null) radioPlayFavorite(id, force) else radioPlay(s, force) }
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
 * One station: tap plays it, the heart keeps it as a favourite (or not;
 * [onHeart] null: none), the [menu] (⋮ or a long press) offers the rest,
 * [handle] comes last. Two lines at most, so all rows are equally high.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun StationRow(
    s: RadioStation,
    playing: Boolean,
    onPlay: () -> Unit,
    onHeart: (() -> Unit)?,
    handle: @Composable () -> Unit = {},
    menu: (@Composable () -> Unit)? = null,
) {
    val more = rememberMenu()
    val details = stationDetails(s)
    val tags = s.tags.take(4).joinToString(", ")
    ListItem(
        leadingContent = { StationLogo(s, 48.dp) },
        headlineContent = {
            Text(s.name.ifBlank { s.url }, maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        supportingContent = {
            Text(listOf(details, tags).filter { it.isNotEmpty() }.joinToString(" · "), maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (playing) PlayingMark()
                if (onHeart != null) HeartButton(s.favId != null, onHeart)
                if (menu != null) MoreMenu(more, menu)
                handle()
            }
        },
        colors = rowColors(playing),
        modifier = Modifier.combinedClickable(onLongClick = if (menu != null) more::show else null, onClick = onPlay),
    )
}

/** The Radio tab: favourite stations, the directory's search, and the stations played lately. */
@Composable
fun RadioScreen() {
    val vm: RadioViewModel = viewModel()
    val repo = vm.repo
    val snap by repo.status.collectAsStateWithLifecycle()
    val favorites by repo.radioFavorites.state.collectAsStateWithLifecycle()
    val playing = snap?.status?.radio?.station?.url
    var tab by rememberSaveable { mutableStateOf(RadioTab.FAVORITES) }
    var adding by rememberSaveable { mutableStateOf(false) }
    // Favourites and history each keep their own filter; the search tab searches the directory.
    val searches = RadioTab.entries.associateWith { rememberListSearch() }
    LaunchedEffect(Unit) { repo.radioFavorites.load() }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.radio_title), help = "radio") {
            if (tab != RadioTab.SEARCH) SearchAction(searches.getValue(tab))
            IconButton(onClick = { adding = true }) { Icon(Icons.Filled.Add, stringResource(R.string.radio_add_station)) }
        }
        TabPages(RadioTab.entries, tab, RadioTab::label, { tab = it }) { page ->
            ContentColumn {
                val search = searches.getValue(page)
                if (page != RadioTab.SEARCH) SearchField(search, stringResource(R.string.radio_filter_hint))
                when (page) {
                    RadioTab.FAVORITES -> LoadBox(favorites, repo.radioFavorites::retry) { FavoritesTab(repo, it, playing, search.words) }
                    RadioTab.SEARCH -> SearchTab(vm, favorites.value.orEmpty(), playing)
                    RadioTab.HISTORY -> HistoryTab(vm, favorites.value.orEmpty(), playing, search.words)
                }
            }
        }
    }
    if (adding) AddStationDialog(repo) { adding = false }
}

/** What the filter of the favourites and the history looks at. */
private fun stationSearchFields(s: RadioStation): List<String?> = listOf(s.name, s.country, s.language) + s.tags

/**
 * The favourites: tap plays, the handle reorders, the menu renames or
 * removes. While filtered by [words] there is nothing to drag.
 */
@Composable
private fun FavoritesTab(repo: PlayerRepository, favorites: List<RadioStation>, playing: String?, words: List<String>) {
    val list = rememberLazyListState()
    val order = rememberReordering(favorites, { it.favId ?: it.url }, list) { s, to ->
        repo.exec { repo.radioFavorites.show(moveRadioFavorite(s.favId ?: return@exec null, to)) }
    }
    var renaming by remember { mutableStateOf<RadioStation?>(null) }
    val filtered = words.isNotEmpty()
    val shown = remember(order.items, words) { order.items.matching(words, ::stationSearchFields) }
    when {
        favorites.isEmpty() -> EmptyText(stringResource(R.string.radio_favorites_empty))
        shown.isEmpty() -> NoMatches()
        else -> ScrollList(list, handles = !filtered) {
            items(shown, key = order.key, contentType = { "station" }) { s ->
                Box(if (filtered) Modifier else reorderableItem(order.state, order.key(s), longPress = false)) {
                    StationRow(
                        s,
                        playing = s.url == playing,
                        onPlay = { repo.play(s) },
                        onHeart = null,
                        handle = { if (!filtered) DragHandle(order, s) },
                    ) {
                        MenuItem(R.string.action_play, Icons.Filled.PlayArrow) { repo.play(s) }
                        MenuItem(R.string.action_rename, Icons.Filled.Edit) { renaming = s }
                        if (!filtered) MoveItems(order, s)
                        MenuItem(R.string.action_unfavorite, Icons.Filled.HeartBroken) { repo.setFavorite(s, false) }
                    }
                }
            }
        }
    }
    renaming?.let { s ->
        NameDialog(stringResource(R.string.action_rename), s.name, onDismiss = { renaming = null }) { name ->
            repo.command {
                changeRadioFavorite(s.favId ?: return@command null, name = name)
                repo.radioFavorites.refresh()
            }
        }
    }
}

/** [stations] with the ids and logos of those among the [favorites]. */
private fun marked(stations: List<RadioStation>, favorites: List<RadioStation>): List<RadioStation> = stations.map { s ->
    val f = favorites.firstOrNull(s::sameAs)
    s.copy(favId = f?.favId, hasLogo = f?.hasLogo == true)
}

@Composable
private fun SearchTab(vm: RadioViewModel, favorites: List<RadioStation>, playing: String?) {
    var query by rememberSaveable { mutableStateOf("") }
    // This device's country, as a filter (off at first).
    val locale = LocalLocale.current.platformLocale
    val country = remember(locale) { locale.country.takeIf { it.length == 2 } }
    var local by rememberSaveable { mutableStateOf(false) }
    var genre by rememberSaveable { mutableStateOf<String?>(null) }
    val found by vm.found.collectAsStateWithLifecycle()
    fun go() = vm.search(query, if (local) country else null, genre)
    Column(Modifier.fillMaxSize()) {
        QueryField(query, { query = it }, stringResource(R.string.radio_search_hint), onSearch = ::go)
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (country != null) {
                ChoiceChip(stringResource(R.string.radio_only_country, countryName(country, locale)), local) { local = !local; go() }
            }
            GENRES.forEach { (tag, label) ->
                ChoiceChip(stringResource(label), genre == tag) { genre = if (genre == tag) null else tag; go() }
            }
        }
        val results = found.result
        when {
            found.busy -> Loading()
            found.error != null -> LoadError(found.error.orEmpty(), vm::retrySearch)
            results == null -> EmptyText(stringResource(R.string.radio_search_intro))
            results.isEmpty() -> EmptyText(stringResource(R.string.radio_search_none))
            else -> StationList(vm.repo, marked(results, favorites), playing)
        }
    }
}

/** Search results or stations played: tap plays, the heart keeps it. */
@Composable
private fun StationList(repo: PlayerRepository, stations: List<RadioStation>, playing: String?, menu: (@Composable (RadioStation) -> Unit)? = null) {
    ScrollList {
        items(stations, key = { it.url }) { s ->
            StationRow(
                s,
                playing = s.url == playing,
                onPlay = { repo.play(s) },
                onHeart = { repo.setFavorite(s, s.favId == null) },
                menu = menu?.let { m -> { m(s) } },
            )
        }
    }
}

@Composable
private fun HistoryTab(vm: RadioViewModel, favorites: List<RadioStation>, playing: String?, words: List<String>) {
    val recent by vm.recent.state.collectAsStateWithLifecycle()
    LoadBox(recent, vm.recent::retry) { all ->
        val shown = remember(all, favorites, words) { marked(all.matching(words, ::stationSearchFields), favorites) }
        Column(Modifier.fillMaxSize()) {
            if (all.isNotEmpty()) ClearHistory(R.string.radio_recent_clear_text) { vm.clearRecent() }
            when {
                all.isEmpty() -> EmptyText(stringResource(R.string.radio_recent_empty))
                shown.isEmpty() -> NoMatches()
                else -> StationList(vm.repo, shown, playing) { s ->
                    MenuItem(R.string.action_play, Icons.Filled.PlayArrow) { vm.repo.play(s) }
                    MenuItem(R.string.history_remove, Icons.Filled.Delete) { vm.clearRecent(s.url) }
                }
            }
        }
    }
}

/** A station by its stream address: play it, or keep it as a favourite (closes once the player has it). */
@Composable
private fun AddStationDialog(repo: PlayerRepository, onDismiss: () -> Unit) {
    var name by rememberSaveable { mutableStateOf("") }
    var url by rememberSaveable { mutableStateOf("") }
    val ok = isWebAddress(url)
    val sending = rememberSending()
    AlertDialog(
        onDismissRequest = onDismiss,
        // What was typed is not lost by a tap beside the form.
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { Text(stringResource(R.string.radio_add_station)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(200) },
                    label = { Text(stringResource(R.string.name_label)) },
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
                SendError(sending)
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    sending.send({
                        repo.message(R.string.msg_favorite_added)
                        onDismiss()
                    }) { addRadioFavorite(RadioStation(name = name.trim(), url = url)) }
                },
                enabled = ok && !sending.busy,
            ) { Text(stringResource(R.string.action_favorite)) }
        },
        dismissButton = {
            Row {
                TextButton(onClick = { repo.startCommand { force -> radioPlayUrl(url, name.trim().ifEmpty { null }, force) }; onDismiss() }, enabled = ok) {
                    Text(stringResource(R.string.action_play))
                }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
            }
        },
    )
}
