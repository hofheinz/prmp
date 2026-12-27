package io.github.hofheinz.prmp.ui.info

import android.app.Application
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.OpenInNew
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SuggestionChip
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.api.MbidMatches
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.MbException
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.data.MbPage
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.openUrl
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** The MusicBrainz screen: the page, what the library has for it, or an error. */
data class MbUi(val page: MbPage? = null, val local: MbidMatches? = null, val error: String? = null)

/** Loads the MusicBrainz page of the route's [kind] and [id], and what the library has for it. */
class MusicBrainzViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val app = application.app
    val kind: MbKind = MbKind.of(handle["kind"] ?: "") ?: MbKind.RELEASE
    val id: String = handle["id"] ?: ""
    private val _state = MutableStateFlow(MbUi())
    val state: StateFlow<MbUi> = _state.asStateFlow()

    init {
        load()
    }

    fun load() {
        _state.value = MbUi()
        viewModelScope.launch {
            // What the player's library has for this ID (no network beyond the player).
            val repo = app.repository
            val local = if (repo.status.value.has(Part.MUSIC)) runCatching { repo.api?.byMbid(id) }.getOrNull() else null
            _state.value = _state.value.copy(local = local)
            _state.value = try {
                _state.value.copy(page = app.musicBrainz.page(kind, id))
            } catch (e: CancellationException) {
                throw e
            } catch (e: MbException) {
                _state.value.copy(error = app.getString(e.text))
            } catch (e: Exception) {
                _state.value.copy(error = app.getString(R.string.mb_error, e.message ?: e.toString()))
            }
        }
    }
}

/** The string resource naming this kind of entity. */
fun MbKind.label(): Int = when (this) {
    MbKind.ARTIST -> R.string.mb_artist
    MbKind.RELEASE_GROUP -> R.string.mb_release_group
    MbKind.RELEASE -> R.string.mb_release
    MbKind.RECORDING -> R.string.mb_recording
    MbKind.WORK -> R.string.mb_work
}

private fun linkLabel(type: String): Int? = when (type) {
    "official homepage" -> R.string.mb_link_homepage
    "wikipedia" -> R.string.mb_link_wikipedia
    "wikidata" -> R.string.mb_link_wikidata
    "discogs" -> R.string.mb_link_discogs
    "streaming", "free streaming", "streaming music" -> R.string.mb_link_streaming
    "purchase for download", "download for free", "purchase for mail-order" -> R.string.mb_link_shop
    else -> null
}

private const val SHORT_LIST = 30

/** A small MusicBrainz browser: one entity, its facts and links to related entities. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun MusicBrainzScreen(onBack: () -> Unit) {
    val vm: MusicBrainzViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val nav = LocalNavigator.current
    var expanded by rememberSaveable { mutableStateOf(emptySet<Int>()) }

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = {
                Column {
                    Text(state.page?.title ?: stringResource(vm.kind.label()), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        stringResource(R.string.mb_kind_on_musicbrainz, stringResource(vm.kind.label())),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("musicbrainz")
                IconButton(onClick = { openUrl(ctx, vm.kind.webUrl(vm.id)) }) {
                    Icon(Icons.AutoMirrored.Filled.OpenInNew, stringResource(R.string.mb_open_website))
                }
            },
        )
        val page = state.page
        val local = state.local
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(Modifier.widthIn(max = 840.dp).fillMaxSize()) {
                if (page != null) {
                    item {
                        Column(Modifier.padding(16.dp)) {
                            SelectionContainer { Text(page.title, style = MaterialTheme.typography.headlineSmall) }
                            if (page.subtitle.isNotEmpty()) {
                                Text(page.subtitle, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary)
                            }
                            if (page.disambiguation.isNotEmpty()) {
                                Text(
                                    page.disambiguation,
                                    style = MaterialTheme.typography.bodyMedium,
                                    fontStyle = FontStyle.Italic,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
                // Links back into the player's library.
                if (local != null && (local.albums.isNotEmpty() || local.tracks.isNotEmpty() || local.artist != null)) {
                    item { Header(stringResource(R.string.mb_in_library)) }
                    local.artist?.let { name ->
                        item {
                            ListItem(
                                leadingContent = { Icon(Icons.Filled.Person, null) },
                                headlineContent = { Text(name) },
                                supportingContent = { Text(stringResource(R.string.mb_open_artist_in_library)) },
                                modifier = Modifier.clickable { nav.artist(name) },
                            )
                        }
                    }
                    items(local.albums, key = { "la:" + it.id }) { a ->
                        ListItem(
                            leadingContent = { Cover(a.id, 128, Modifier.size(44.dp)) },
                            headlineContent = { Text(a.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            supportingContent = { Text(listOfNotNull(a.albumartist, a.year).joinToString(" · "), maxLines = 1) },
                            modifier = Modifier.clickable { nav.album(a.id) },
                        )
                    }
                    items(local.tracks, key = { "lt:" + it.id }) { t ->
                        ListItem(
                            leadingContent = { Icon(Icons.Filled.LibraryMusic, null) },
                            headlineContent = { Text(t.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            supportingContent = {
                                Text(listOf(t.artist, t.album, formatDuration(t.durationMs)).filter { it.isNotEmpty() }.joinToString(" · "), maxLines = 1)
                            },
                            modifier = Modifier.clickable { nav.trackInfo(t.id) },
                        )
                    }
                }
                when {
                    state.error != null -> item {
                        Column(Modifier.padding(24.dp).fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                            Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                            Button(onClick = vm::load, modifier = Modifier.padding(top = 8.dp)) { Text(stringResource(R.string.action_retry)) }
                        }
                    }
                    page == null -> item {
                        Box(Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                    }
                    else -> {
                        items(page.facts) { f ->
                            ListItem(
                                overlineContent = { Text(stringResource(f.label)) },
                                headlineContent = { SelectionContainer { Text(f.value) } },
                            )
                        }
                        if (page.tags.isNotEmpty()) {
                            item {
                                FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    for (t in page.tags) SuggestionChip(onClick = {}, label = { Text(t) })
                                }
                            }
                        }
                        page.sections.forEachIndexed { si, sec ->
                            item(key = "h$si") {
                                Header(if (sec.arg != null) stringResource(sec.title, sec.arg) else stringResource(sec.title))
                            }
                            val all = si in expanded || sec.entries.size <= SHORT_LIST + 5
                            val shown = if (all) sec.entries else sec.entries.take(SHORT_LIST)
                            items(shown.size, key = { "e$si:$it" }) { i ->
                                val e = shown[i]
                                ListItem(
                                    headlineContent = { Text(e.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                                    supportingContent = if (e.subtitle.isNotEmpty()) {
                                        { Text(e.subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                                    } else {
                                        null
                                    },
                                    modifier = Modifier.clickable(enabled = e.id.isNotEmpty()) { nav.musicBrainz(e.kind, e.id) },
                                )
                            }
                            if (!all) {
                                item(key = "m$si") {
                                    TextButton(onClick = { expanded = expanded + si }, modifier = Modifier.padding(start = 8.dp)) {
                                        Text(stringResource(R.string.mb_show_all, sec.entries.size))
                                    }
                                }
                            }
                        }
                        if (page.links.isNotEmpty()) {
                            item { Header(stringResource(R.string.mb_links)) }
                            items(page.links) { l ->
                                val host = l.url.substringAfter("://").substringBefore('/').removePrefix("www.")
                                ListItem(
                                    headlineContent = { Text(linkLabel(l.type)?.let { stringResource(it) } ?: l.type.replaceFirstChar { it.uppercase() }) },
                                    supportingContent = { Text(host, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    trailingContent = { Icon(Icons.AutoMirrored.Filled.OpenInNew, null) },
                                    modifier = Modifier.clickable { openUrl(ctx, l.url) },
                                )
                            }
                        }
                        item {
                            Text(
                                stringResource(R.string.mb_attribution),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(16.dp),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Header(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, top = 20.dp, bottom = 4.dp),
    )
}
