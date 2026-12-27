package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.OpenInNew
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.AlbumMenu
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.ui.rememberMusicBrainzOpener
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import androidx.compose.foundation.lazy.rememberLazyListState

/** One album (route [io.github.hofheinz.prmp.ui.AlbumRoute]): cover, details and tracks. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AlbumScreen(onBack: () -> Unit, onArtist: (String) -> Unit) {
    val vm: AlbumViewModel = viewModel()
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val favs by repo.favorites.collectAsStateWithLifecycle()
    val state by vm.state.collectAsStateWithLifecycle()
    val detail = state.detail
    val openMb = rememberMusicBrainzOpener()
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(detail?.album?.title.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("music") },
        )
        when {
            state.error != null -> Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                Button(onClick = vm::load) { Text(stringResource(R.string.action_retry)) }
            }
            detail == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            else -> BoxWithConstraints(Modifier.fillMaxSize()) {
                val a = detail.album
                val info: @Composable () -> Unit = {
                    Text(a.title, style = MaterialTheme.typography.titleLarge)
                    Text(
                        a.albumartist,
                        style = MaterialTheme.typography.titleMedium,
                        color = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.clickable { onArtist(a.albumartist) },
                    )
                    Text(
                        listOfNotNull(
                            a.year,
                            pluralStringResource(R.plurals.track_count, a.trackCount, a.trackCount),
                            formatDuration(a.durationMs),
                        ).joinToString(" · "),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.padding(top = 8.dp),
                    ) {
                        Button(onClick = vm::playAlbum) {
                            Icon(Icons.Filled.PlayArrow, null)
                            Text(stringResource(R.string.action_play), Modifier.padding(start = 4.dp))
                        }
                        IconButton(onClick = vm::shuffle) { Icon(Icons.Filled.Shuffle, stringResource(R.string.action_shuffle_play)) }
                        if (favs != null) {
                            val fav = favs?.keys?.contains("album:${a.favoriteKey}") == true
                            IconButton(onClick = { repo.setFavorite(FavKind.ALBUM, a.id, a.favoriteKey, !fav) }) {
                                Icon(
                                    if (fav) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                                    stringResource(if (fav) R.string.action_unfavorite else R.string.action_favorite),
                                )
                            }
                        }
                        var menu by remember { mutableStateOf(false) }
                        Box {
                            IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                            AlbumMenu(a, menu) { menu = false }
                        }
                    }
                    a.releaseMbid?.let { mbid ->
                        TextButton(onClick = { openMb(MbKind.RELEASE, mbid) }) {
                            Icon(Icons.AutoMirrored.Filled.OpenInNew, null, Modifier.size(18.dp))
                            Text(stringResource(R.string.mb_open_release), Modifier.padding(start = 4.dp))
                        }
                    }
                }
                val tracks: LazyListScope.() -> Unit = {
                    val multiDisc = detail.album.discCount > 1
                    itemsIndexed(detail.tracks, key = { _, t -> t.id }) { i, t ->
                        if (multiDisc && (i == 0 || detail.tracks[i - 1].discNo != t.discNo)) {
                            Text(
                                stringResource(R.string.disc_n, t.discNo ?: 1),
                                style = MaterialTheme.typography.titleSmall,
                                color = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = 4.dp),
                            )
                        }
                        TrackRow(
                            t,
                            onPlayFromHere = { vm.playFrom(i) },
                            number = t.trackNo?.toString().orEmpty(),
                            supporting = t.artist.takeIf { it != detail.album.albumartist },
                        )
                    }
                }
                val width = maxWidth
                if (width >= 840.dp) {
                    // Wide screens: cover and details on the left, tracks on the right.
                    Row(Modifier.fillMaxSize()) {
                        Column(
                            Modifier.width(minOf(width * 0.4f, 420.dp)).fillMaxHeight().verticalScroll(rememberScrollState()).padding(24.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Cover(a.id, 1024, Modifier.fillMaxWidth().aspectRatio(1f), corner = 12.dp)
                            Spacer(Modifier.height(12.dp))
                            info()
                        }
                        Box(Modifier.weight(1f).fillMaxHeight()) {
                            val listState = rememberLazyListState()
                            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(vertical = 12.dp)) { tracks() }
                            FastScrollbar(listState, Modifier.align(Alignment.TopEnd))
                        }
                    }
                } else {
                    Box(Modifier.fillMaxSize()) {
                        val listState = rememberLazyListState()
                        LazyColumn(Modifier.fillMaxSize(), state = listState) {
                            item {
                                Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                                    Cover(a.id, 512, Modifier.size(160.dp), corner = 8.dp)
                                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) { info() }
                                }
                            }
                            tracks()
                        }
                        FastScrollbar(listState, Modifier.align(Alignment.TopEnd))
                    }
                }
            }
        }
    }
}

