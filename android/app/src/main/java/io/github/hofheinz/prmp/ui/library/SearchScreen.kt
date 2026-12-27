package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.SearchResult
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.QueryField
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.line
import io.github.hofheinz.prmp.ui.playNow

/** Search the music library for artists, albums and tracks. */
@Composable
fun SearchScreen(onBack: () -> Unit) {
    val vm: SearchViewModel = viewModel()
    val found by vm.found.collectAsStateWithLifecycle()
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { if (vm.query.isEmpty()) focus.requestFocus() }

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = {
                QueryField(vm.query, vm::type, stringResource(R.string.search_hint), Modifier.focusRequester(focus), inset = false) { keyboard?.hide() }
            },
            onBack = onBack,
            help = "music",
        )
        val r = found.result
        val error = found.error
        when {
            error != null -> LoadError(error, vm::retry)
            r == null -> if (found.busy) Loading()
            r.artists.isEmpty() && r.albums.isEmpty() && r.tracks.isEmpty() -> NoMatches()
            else -> Results(r)
        }
    }
}

@Composable
private fun Results(r: SearchResult) {
    val repo = LocalContext.current.app.repository
    ScrollList {
        if (r.artists.isNotEmpty()) {
            item(key = "artists") { SectionTitle(stringResource(R.string.tab_artists)) }
            items(r.artists, key = { "r:" + it.name }) { ArtistRow(it) }
        }
        if (r.albums.isNotEmpty()) {
            item(key = "albums") {
                SectionTitle(stringResource(R.string.tab_albums))
                LazyRow(contentPadding = PaddingValues(horizontal = 10.dp)) {
                    items(r.albums, key = { it.id }) { AlbumTile(it, Modifier.width(140.dp)) }
                }
            }
        }
        if (r.tracks.isNotEmpty()) {
            item(key = "tracks") { SectionTitle(stringResource(R.string.search_tracks)) }
            items(r.tracks, key = { "t:" + it.id }) { t -> TrackRow(t, onPlayFromHere = { repo.playNow(listOf(t.id)) }, supporting = t.line) }
        }
    }
}
