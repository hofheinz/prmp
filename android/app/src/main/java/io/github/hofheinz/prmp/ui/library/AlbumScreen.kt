package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.formatDuration

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AlbumScreen(onBack: () -> Unit, onArtist: (String) -> Unit) {
    val vm: AlbumViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val detail = state.detail
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(detail?.album?.title.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
        )
        when {
            state.error != null -> Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                Button(onClick = vm::load) { Text(stringResource(R.string.action_retry)) }
            }
            detail == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            else -> LazyColumn(Modifier.fillMaxSize()) {
                item {
                    val a = detail.album
                    Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        Cover(a.id, 512, Modifier.size(160.dp), corner = 8.dp)
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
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
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
                                Button(onClick = vm::playAlbum) {
                                    Icon(Icons.Filled.PlayArrow, null)
                                    Text(stringResource(R.string.action_play), Modifier.padding(start = 4.dp))
                                }
                                var menu by remember { mutableStateOf(false) }
                                Box {
                                    OutlinedButton(onClick = { menu = true }) {
                                        Icon(Icons.AutoMirrored.Filled.PlaylistAdd, null)
                                        Text(stringResource(R.string.action_add), Modifier.padding(start = 4.dp))
                                    }
                                    QueueMenu(menu, { menu = false }) { mode -> vm.addAlbum(mode) }
                                }
                            }
                        }
                    }
                }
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
                        showArtist = t.artist != detail.album.albumartist,
                        onClick = { vm.playFrom(i) },
                        onAdd = { mode -> vm.addTrack(t, mode) },
                    )
                }
            }
        }
    }
}

/** "Play next" / "Add to queue" menu. */
@Composable
fun QueueMenu(expanded: Boolean, onDismiss: () -> Unit, onPick: (AddMode) -> Unit) {
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss) {
        DropdownMenuItem(text = { Text(stringResource(R.string.action_play_next)) }, onClick = { onDismiss(); onPick(AddMode.NEXT) })
        DropdownMenuItem(text = { Text(stringResource(R.string.action_add_to_queue)) }, onClick = { onDismiss(); onPick(AddMode.END) })
    }
}

@Composable
fun TrackRow(t: Track, showArtist: Boolean, onClick: () -> Unit, onAdd: (AddMode) -> Unit, showAlbum: Boolean = false) {
    var menu by remember { mutableStateOf(false) }
    ListItem(
        leadingContent = if (showAlbum) {
            { Cover(t.albumId, 128, Modifier.size(40.dp)) }
        } else {
            {
                Text(
                    t.trackNo?.toString().orEmpty(),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.width(28.dp),
                )
            }
        },
        headlineContent = { Text(t.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = when {
            showAlbum -> ({ Text("${t.artist} · ${t.album}", maxLines = 1, overflow = TextOverflow.Ellipsis) })
            showArtist -> ({ Text(t.artist, maxLines = 1, overflow = TextOverflow.Ellipsis) })
            else -> null
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(formatDuration(t.durationMs), style = MaterialTheme.typography.bodySmall)
                Box {
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    QueueMenu(menu, { menu = false }, onAdd)
                }
            }
        },
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick),
    )
}
