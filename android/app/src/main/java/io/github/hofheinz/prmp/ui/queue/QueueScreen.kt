package io.github.hofheinz.prmp.ui.queue

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.filled.AutoAwesome
import androidx.compose.material.icons.filled.ClearAll
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.VerticalAlignBottom
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.QueueEntry
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.QueueLongPress
import io.github.hofheinz.prmp.data.SwipeAction
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.MenuItem
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.SwipeRow
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.dragHandle
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.plural

/**
 * The queue: a tab of Music ([inMusic]: its actions in a bar of its own
 * below the tabs) or, on wide screens, a panel beside the other screens.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QueueScreen(inMusic: Boolean = false) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val nav = LocalNavigator.current
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val queue by repo.queue.collectAsStateWithLifecycle()
    val snap by repo.status.collectAsStateWithLifecycle()
    var confirmClear by rememberSaveable { mutableStateOf(false) }
    val current = snap?.status?.current?.itemId ?: queue?.currentItem
    val shuffled = queue?.playOrder != null
    val list = rememberLazyListState()
    val longDrag = prefs.queueLongPress == QueueLongPress.REORDER

    // Local copy in play order, reordered while dragging.
    var entries by remember { mutableStateOf(emptyList<QueueEntry>()) }
    var dragging by remember { mutableStateOf(false) }
    LaunchedEffect(queue) { if (!dragging) entries = queue?.inPlayOrder().orEmpty() }
    val reorder = rememberReorderState(
        list,
        onSwap = { a, b ->
            dragging = true
            val from = entries.indexOfFirst { it.id == a }
            val to = entries.indexOfFirst { it.id == b }
            if (from >= 0 && to >= 0) entries = entries.toMutableList().apply { add(to, removeAt(from)) }
        },
        onDrop = { key ->
            dragging = false
            val id = key as Long
            val to = entries.indexOfFirst { it.id == id }
            val from = queue?.inPlayOrder()?.indexOfFirst { it.id == id } ?: -1
            if (to >= 0 && to != from) repo.command { queueMove(id, to) } else entries = queue?.inPlayOrder().orEmpty()
        },
    )

    fun move(e: QueueEntry, to: Int) = repo.command { queueMove(e.id, to.coerceAtLeast(0)) }
    fun playNext(e: QueueEntry) {
        val order = queue?.inPlayOrder().orEmpty()
        val ci = order.indexOfFirst { it.id == current }
        val from = order.indexOfFirst { it.id == e.id }
        // to_index counts positions after removing the item.
        move(e, if (from in 0..ci) ci else ci + 1)
    }
    fun play(e: QueueEntry) = repo.startCommand { force -> play(itemId = e.id, force = force) }
    fun remove(e: QueueEntry) = repo.command { queueRemove(e.id) }
    fun moveToEnd(e: QueueEntry) = move(e, entries.size)

    fun swipe(e: QueueEntry, a: SwipeAction) {
        val t = e.track
        when (a) {
            SwipeAction.NONE -> {}
            SwipeAction.REMOVE -> remove(e)
            SwipeAction.PLAY_NOW -> play(e)
            SwipeAction.PLAY_NEXT -> playNext(e)
            SwipeAction.MOVE_TO_END -> moveToEnd(e)
            SwipeAction.FAVORITE -> if (t != null) {
                repo.setFavorite(FavKind.TRACK, t.id.toString(), t.favoriteKey, !repo.isFavorite(FavKind.TRACK, t.favoriteKey))
            }
            SwipeAction.SHOW_INFO -> if (t != null) nav.trackInfo(t.id)
        }
    }

    // Show the current track when the screen opens.
    LaunchedEffect(queue?.version != null) {
        val i = queue?.inPlayOrder().orEmpty().indexOfFirst { it.id == current }
        if (i > 0) list.scrollToItem(i - 1)
    }

    val tracks = plural(R.plurals.count_tracks, entries.size)
    val count = if (shuffled) stringResource(R.string.queue_count_shuffled, tracks) else tracks
    val actions: @Composable () -> Unit = {
        IconButton(onClick = nav::smartShuffle) {
            Icon(Icons.Filled.AutoAwesome, stringResource(R.string.smart_title))
        }
        IconButton(onClick = { nav.addToPlaylist(PlaylistSource(fromQueue = true)) }, enabled = entries.isNotEmpty()) {
            Icon(Icons.AutoMirrored.Filled.PlaylistAdd, stringResource(R.string.action_save_queue))
        }
        IconButton(onClick = { confirmClear = true }, enabled = entries.isNotEmpty()) {
            Icon(Icons.Filled.ClearAll, stringResource(R.string.action_clear_queue))
        }
    }
    Column(Modifier.fillMaxSize()) {
        if (inMusic) {
            // Below the tabs of Music (whose help button opens the queue's help).
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(count, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.weight(1f))
                actions()
            }
        } else {
            AppBar(
                title = {
                    Column {
                        Text(stringResource(R.string.nav_queue))
                        Text(count, style = MaterialTheme.typography.bodySmall)
                    }
                },
                actions = {
                    HelpAction("queue")
                    actions()
                },
            )
        }
        if (entries.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(stringResource(R.string.queue_empty))
                    androidx.compose.material3.TextButton(onClick = nav::smartShuffle) { Text(stringResource(R.string.smart_title)) }
                }
            }
        } else {
            LazyColumn(Modifier.fillMaxSize(), state = list) {
                items(entries, key = { it.id }, contentType = { "entry" }) { e ->
                    val isCurrent = e.id == current
                    val colors = if (isCurrent) {
                        ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.secondaryContainer)
                    } else {
                        ListItemDefaults.colors()
                    }
                    SwipeRow(
                        prefs.swipeStartToEnd,
                        prefs.swipeEndToStart,
                        onAction = { swipe(e, it) },
                        modifier = reorderableItem(reorder, e.id, longPress = longDrag),
                    ) {
                        val t = e.track
                        if (t == null) {
                            ListItem(
                                leadingContent = { Cover(null, 128, Modifier.size(44.dp)) },
                                headlineContent = { Text(stringResource(R.string.queue_missing_track)) },
                                trailingContent = {
                                    IconButton(onClick = { remove(e) }) { Icon(Icons.Filled.Delete, stringResource(R.string.action_remove)) }
                                },
                                colors = colors,
                            )
                        } else {
                            TrackRow(
                                t,
                                onPlayFromHere = { play(e) },
                                supporting = listOf(t.artist, t.album).filter { it.isNotEmpty() }.joinToString(" · "),
                                tap = TapAction.PLAY_FROM_HERE,
                                queueActions = false,
                                colors = colors,
                                longPress = TapAction.SHOW_MENU,
                                longPressEnabled = !longDrag,
                                onLongClick = prefs.queueLongPress.asSwipe()?.let { a -> { swipe(e, a) } },
                                trailing = {
                                    if (isCurrent) {
                                        Icon(Icons.Filled.GraphicEq, stringResource(R.string.queue_current), tint = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(end = 8.dp))
                                    }
                                    if (!longDrag) {
                                        Icon(
                                            Icons.Filled.DragHandle,
                                            stringResource(R.string.action_drag),
                                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.dragHandle(reorder, e.id).padding(horizontal = 8.dp, vertical = 12.dp),
                                        )
                                    }
                                },
                                menuExtra = { dismiss ->
                                    MenuItem(R.string.action_play_this, Icons.Filled.PlayArrow) { dismiss(); play(e) }
                                    if (!isCurrent) MenuItem(R.string.action_play_next, Icons.Filled.PlayArrow) { dismiss(); playNext(e) }
                                    MenuItem(R.string.action_move_to_end, Icons.Filled.VerticalAlignBottom) { dismiss(); moveToEnd(e) }
                                    MenuItem(R.string.action_remove, Icons.Filled.Delete) { dismiss(); remove(e) }
                                },
                            )
                        }
                    }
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
