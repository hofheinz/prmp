package io.github.hofheinz.prmp.ui.queue

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ClearAll
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.QueueEntry
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.formatDuration

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QueueScreen() {
    val repo = LocalContext.current.app.repository
    val queue by repo.queue.collectAsStateWithLifecycle()
    val snap by repo.status.collectAsStateWithLifecycle()
    var confirmClear by rememberSaveable { mutableStateOf(false) }
    val entries = queue?.inPlayOrder().orEmpty()
    val current = snap?.status?.current?.itemId ?: queue?.currentItem
    val shuffled = queue?.playOrder != null
    val list = rememberLazyListState()

    // Show the current track when the screen opens.
    LaunchedEffect(queue?.version != null) {
        val i = entries.indexOfFirst { it.id == current }
        if (i > 0) list.scrollToItem(i - 1)
    }

    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = {
                Column {
                    Text(stringResource(R.string.nav_queue))
                    Text(
                        if (shuffled) stringResource(R.string.queue_count_shuffled, entries.size) else stringResource(R.string.queue_count, entries.size),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            },
            actions = {
                IconButton(onClick = { confirmClear = true }, enabled = entries.isNotEmpty()) {
                    Icon(Icons.Filled.ClearAll, stringResource(R.string.action_clear_queue))
                }
            },
        )
        if (entries.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Text(stringResource(R.string.queue_empty)) }
        } else {
            LazyColumn(Modifier.fillMaxSize(), state = list) {
                itemsIndexed(entries, key = { _, e -> e.id }) { i, e ->
                    QueueRow(
                        e,
                        isCurrent = e.id == current,
                        canMove = !shuffled,
                        onPlay = { repo.startCommand { force -> play(itemId = e.id, force = force) } },
                        onPlayNext = {
                            val ci = queue?.items?.indexOfFirst { it.id == current } ?: -1
                            val from = queue?.items?.indexOfFirst { it.id == e.id } ?: i
                            // to_index counts positions after removing the item.
                            val to = if (from <= ci) ci else ci + 1
                            repo.command { queueMove(e.id, to.coerceAtLeast(0)) }
                        },
                        onRemove = { repo.command { queueRemove(e.id) } },
                    )
                }
            }
        }
    }

    if (confirmClear) {
        AlertDialog(
            onDismissRequest = { confirmClear = false },
            title = { Text(stringResource(R.string.queue_clear_title)) },
            text = { Text(stringResource(R.string.queue_clear_text)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmClear = false
                    repo.command { queueClear() }
                }) { Text(stringResource(R.string.action_clear_queue)) }
            },
            dismissButton = { TextButton(onClick = { confirmClear = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

@Composable
private fun QueueRow(
    e: QueueEntry,
    isCurrent: Boolean,
    canMove: Boolean,
    onPlay: () -> Unit,
    onPlayNext: () -> Unit,
    onRemove: () -> Unit,
) {
    val t = e.track
    var menu by remember { mutableStateOf(false) }
    ListItem(
        leadingContent = { Cover(t?.albumId, 128, Modifier.size(44.dp)) },
        headlineContent = {
            Text(t?.title ?: stringResource(R.string.queue_missing_track), maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        supportingContent = { Text(listOfNotNull(t?.artist, t?.album).joinToString(" · "), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        trailingContent = {
            Box {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (isCurrent) Icon(Icons.Filled.GraphicEq, stringResource(R.string.queue_current), tint = MaterialTheme.colorScheme.primary)
                    Text(formatDuration(t?.durationMs), style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 8.dp))
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.action_play)) }, onClick = { menu = false; onPlay() })
                    if (canMove && !isCurrent) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.action_play_next)) }, onClick = { menu = false; onPlayNext() })
                    }
                    DropdownMenuItem(text = { Text(stringResource(R.string.action_remove)) }, onClick = { menu = false; onRemove() })
                }
            }
        },
        colors = if (isCurrent) ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.secondaryContainer) else ListItemDefaults.colors(),
        modifier = Modifier.clickable(onClick = onPlay),
    )
}
