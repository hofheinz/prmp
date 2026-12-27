package io.github.hofheinz.prmp.ui.info

import android.app.Application
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.OpenInNew
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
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
import io.github.hofheinz.prmp.api.MbidMatches
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loaded
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.MbException
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.data.MbPage
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.library.AlbumRow
import io.github.hofheinz.prmp.ui.line
import io.github.hofheinz.prmp.ui.openUrl
import io.github.hofheinz.prmp.ui.playNow
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Loads the MusicBrainz page of the route's [kind] and [id], and what the library has for it. */
class MusicBrainzViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val app = application.app
    val kind: MbKind = MbKind.of(handle["kind"] ?: "") ?: MbKind.RELEASE
    val id: String = handle["id"] ?: ""
    private val _page = MutableStateFlow(Loaded<MbPage>())
    val page: StateFlow<Loaded<MbPage>> = _page.asStateFlow()

    /** What the player's library has for this ID (no network beyond the player). */
    private val matches = Loader(app.repository, viewModelScope) { byMbid(id) }
    val local: StateFlow<Loaded<MbidMatches>> = matches.state

    init {
        if (app.repository.status.value.has(Part.MUSIC)) matches.load()
        load()
    }

    fun load() {
        _page.value = Loaded()
        viewModelScope.launch {
            _page.value = try {
                Loaded(app.musicBrainz.page(kind, id))
            } catch (e: CancellationException) {
                throw e
            } catch (e: MbException) {
                Loaded(error = app.getString(e.text))
            } catch (_: Exception) {
                Loaded(error = app.getString(R.string.mb_error))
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
@Composable
fun MusicBrainzScreen(onBack: () -> Unit) {
    val vm: MusicBrainzViewModel = viewModel()
    val state by vm.page.collectAsStateWithLifecycle()
    val local by vm.local.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    var expanded by rememberSaveable { mutableStateOf(emptySet<Int>()) }
    val kind = stringResource(vm.kind.label())
    val page = state.value

    Column(Modifier.fillMaxSize()) {
        AppBar(page?.title ?: kind, onBack, help = "musicbrainz", subtitle = stringResource(R.string.mb_kind_on_musicbrainz, kind)) {
            IconButton(onClick = { openUrl(ctx, vm.kind.webUrl(vm.id)) }) {
                Icon(Icons.AutoMirrored.Filled.OpenInNew, stringResource(R.string.mb_open_website))
            }
        }
        ContentColumn {
            ScrollList {
                if (page != null) item { Heading(page) }
                local.value?.let { inLibrary(it) }
                val error = state.error
                when {
                    page != null -> page(page, expanded) { expanded = expanded + it }
                    error != null -> item { LoadError(error, vm::load) }
                    else -> item { Loading() }
                }
            }
        }
    }
}

@Composable
private fun Heading(page: MbPage) {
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

/** The way back into the player's library. */
private fun LazyListScope.inLibrary(local: MbidMatches) {
    val artist = local.artist
    if (local.albums.isEmpty() && local.tracks.isEmpty() && artist == null) return
    item { SectionTitle(stringResource(R.string.mb_in_library)) }
    if (artist != null) {
        item {
            val nav = LocalNavigator.current
            ListItem(
                leadingContent = { Icon(Icons.Filled.Person, null) },
                headlineContent = { Text(artist) },
                supportingContent = { Text(stringResource(R.string.mb_open_artist_in_library)) },
                modifier = Modifier.clickable { nav.artist(artist) },
            )
        }
    }
    items(local.albums, key = { "la:" + it.id }) { AlbumRow(it) }
    items(local.tracks, key = { "lt:" + it.id }) { t ->
        val repo = LocalContext.current.app.repository
        TrackRow(t, onPlayFromHere = { repo.playNow(listOf(t.id)) }, supporting = t.line)
    }
}

/** What MusicBrainz says: facts, tags, lists of related entities ([expanded]: those shown in full) and links. */
private fun LazyListScope.page(page: MbPage, expanded: Set<Int>, onExpand: (Int) -> Unit) {
    items(page.facts) { Fact(stringResource(it.label), it.value) }
    if (page.tags.isNotEmpty()) item { Fact(stringResource(R.string.mb_tags), page.tags.joinToString(" · ")) }
    page.sections.forEachIndexed { si, sec ->
        item(key = "h$si") { SectionTitle(if (sec.arg != null) stringResource(sec.title, sec.arg) else stringResource(sec.title)) }
        val all = si in expanded || sec.entries.size <= SHORT_LIST + 5
        val shown = if (all) sec.entries else sec.entries.take(SHORT_LIST)
        items(shown.size, key = { "e$si:$it" }) { i ->
            val nav = LocalNavigator.current
            val e = shown[i]
            ListItem(
                headlineContent = { Text(e.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                supportingContent = if (e.subtitle.isEmpty()) null else ({ Text(e.subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis) }),
                modifier = Modifier.clickable(enabled = e.id.isNotEmpty()) { nav.musicBrainz(e.kind, e.id) },
            )
        }
        if (!all) {
            item(key = "m$si") {
                TextButton(onClick = { onExpand(si) }, modifier = Modifier.padding(start = 8.dp)) { Text(stringResource(R.string.mb_show_all, sec.entries.size)) }
            }
        }
    }
    if (page.links.isNotEmpty()) {
        item { SectionTitle(stringResource(R.string.mb_links)) }
        items(page.links) { l ->
            val ctx = LocalContext.current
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
