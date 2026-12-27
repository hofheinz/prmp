package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.LocalTopPlayer
import io.github.hofheinz.prmp.ui.components.TOP_PLAYER_LEAST

/** Search the music library for albums and tracks. */
@Composable
fun SearchScreen(onBack: () -> Unit, onAlbum: (String) -> Unit) {
    val vm: SearchViewModel = viewModel()
    val query by vm.query.collectAsStateWithLifecycle()
    val result by vm.result.collectAsStateWithLifecycle()
    val error by vm.error.collectAsStateWithLifecycle()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }

    Column(Modifier.fillMaxSize()) {
        val player = LocalTopPlayer.current
        Row(Modifier.padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) }
            OutlinedTextField(
                value = query,
                onValueChange = { vm.query.value = it.take(200) },
                placeholder = { Text(stringResource(R.string.search_hint)) },
                singleLine = true,
                trailingIcon = {
                    if (query.isNotEmpty()) {
                        IconButton(onClick = { vm.query.value = "" }) { Icon(Icons.Filled.Clear, stringResource(R.string.action_clear)) }
                    }
                },
                modifier = Modifier.weight(1f).focusRequester(focus),
            )
            if (player != null) Box(Modifier.padding(start = 12.dp, end = 4.dp).width(TOP_PLAYER_LEAST + 40.dp)) { player() }
        }
        error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
        val r = result ?: return@Column
        if (r.albums.isEmpty() && r.tracks.isEmpty()) {
            Text(stringResource(R.string.search_nothing), modifier = Modifier.padding(16.dp))
            return@Column
        }
        LazyColumn(Modifier.fillMaxSize()) {
            if (r.albums.isNotEmpty()) {
                item {
                    Text(stringResource(R.string.tab_albums), style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(16.dp, 8.dp))
                    LazyRow(Modifier.fillMaxWidth()) {
                        items(r.albums, key = { it.id }) { a ->
                            Column(Modifier.width(140.dp).padding(8.dp).clickable { onAlbum(a.id) }) {
                                Cover(a.id, 256, Modifier.fillMaxWidth())
                                Text(a.title, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                Text(a.albumartist, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
            }
            if (r.tracks.isNotEmpty()) {
                item { Text(stringResource(R.string.search_tracks), style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(16.dp, 8.dp)) }
                items(r.tracks, key = { it.id }) { t ->
                    TrackRow(
                        t,
                        onPlayFromHere = { vm.playTrack(t) },
                        supporting = listOf(t.artist, t.album).filter { it.isNotEmpty() }.joinToString(" · "),
                    )
                }
            }
        }
    }
}
