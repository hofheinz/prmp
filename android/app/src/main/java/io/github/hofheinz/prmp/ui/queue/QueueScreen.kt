package io.github.hofheinz.prmp.ui.queue

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.filled.AutoAwesome
import androidx.compose.material.icons.filled.ClearAll
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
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
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.QueueEntry
import io.github.hofheinz.prmp.api.text
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.QueueLongPress
import io.github.hofheinz.prmp.data.SwipeAction
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.PlayingMark
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SwipeRow
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.components.rowColors
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.line
import io.github.hofheinz.prmp.ui.plural
import io.github.hofheinz.prmp.ui.toggleFavorite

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

    val inOrder = remember(queue) { queue?.inPlayOrder().orEmpty() }
    val order = rememberReordering(inOrder, QueueEntry::id, list) { e, to -> repo.exec { queueMove(e.id, to) } }

    fun playNext(e: QueueEntry) {
        val ci = order.items.indexOfFirst { it.id == current }
        val from = order.items.indexOfFirst { it.id == e.id }
        // The place counts after taking the entry out.
        order.move(e, if (from in 0..ci) ci else ci + 1)
    }
    fun play(e: QueueEntry) = repo.startCommand { force -> play(itemId = e.id, force = force) }
    fun moveToEnd(e: QueueEntry) = order.move(e, order.items.lastIndex)

    fun swipe(e: QueueEntry, a: SwipeAction) {
        val t = e.track
        when (a) {
            SwipeAction.NONE -> {}
            SwipeAction.REMOVE -> repo.unqueue(e, order.items.indexOfFirst { it.id == e.id })
            SwipeAction.PLAY_NOW -> play(e)
            SwipeAction.PLAY_NEXT -> playNext(e)
            SwipeAction.MOVE_TO_END -> moveToEnd(e)
            SwipeAction.FAVORITE -> if (t != null) repo.toggleFavorite(t)
            SwipeAction.SHOW_INFO -> if (t != null) nav.trackInfo(t.id)
        }
    }

    // Show the current track when the screen opens.
    LaunchedEffect(queue?.version != null) {
        val i = inOrder.indexOfFirst { it.id == current }
        if (i > 0) list.scrollToItem(i - 1)
    }

    val entries = order.items
    val length = remember(entries) { entries.sumOf { it.track?.durationMs ?: 0L } }
    val tracks = plural(R.plurals.count_tracks, entries.size) + (if (length > 0) " · " + formatDuration(length) else "")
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
            AppBar(stringResource(R.string.nav_queue), help = "queue", subtitle = count) { actions() }
        }
        when {
            queue == null -> Loading()
            entries.isEmpty() -> EmptyText(stringResource(R.string.queue_empty)) {
                OutlinedButton(onClick = nav::smartShuffle) { Text(stringResource(R.string.smart_title)) }
            }
            else -> ScrollList(list, handles = !longDrag) {
                items(entries, key = order.key, contentType = { "entry" }) { e ->
                    val isCurrent = e.id == current
                    val colors = rowColors(isCurrent)
                    SwipeRow(
                        prefs.swipeStartToEnd,
                        prefs.swipeEndToStart,
                        onAction = { swipe(e, it) },
                        modifier = reorderableItem(order.state, e.id, longPress = longDrag),
                    ) {
                        val t = e.track
                        if (t == null) {
                            ListItem(
                                leadingContent = { Cover(null, 128, Modifier.size(44.dp)) },
                                headlineContent = { Text(stringResource(R.string.queue_missing_track)) },
                                trailingContent = {
                                    IconButton(onClick = { swipe(e, SwipeAction.REMOVE) }) { Icon(Icons.Filled.Delete, stringResource(R.string.action_remove)) }
                                },
                                colors = colors,
                            )
                        } else {
                            TrackRow(
                                t,
                                onPlayFromHere = { play(e) },
                                supporting = t.line,
                                tap = TapAction.PLAY_FROM_HERE,
                                queueActions = false,
                                colors = colors,
                                longPress = TapAction.SHOW_MENU,
                                longPressEnabled = !longDrag,
                                onLongClick = prefs.queueLongPress.asSwipe()?.let { a -> { swipe(e, a) } },
                                mark = if (isCurrent) ({ PlayingMark() }) else null,
                                handle = if (longDrag) null else ({ DragHandle(order, e) }),
                            ) {
                                MenuItem(R.string.action_play_this, Icons.Filled.PlayArrow) { play(e) }
                                if (!isCurrent) MenuItem(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay) { playNext(e) }
                                MoveItems(order, e)
                                MenuItem(R.string.action_remove, Icons.Filled.Delete) { swipe(e, SwipeAction.REMOVE) }
                            }
                        }
                    }
                }
            }
        }
    }

    if (confirmClear) {
        ConfirmDialog(
            stringResource(R.string.queue_clear_title),
            stringResource(R.string.queue_clear_text),
            stringResource(R.string.action_clear_queue),
            onDismiss = { confirmClear = false },
        ) { repo.command { queueClear() } }
    }
}

/** Take [e], which is number [at], out of the queue; can be undone. */
private fun PlayerRepository.unqueue(e: QueueEntry, at: Int) = command {
    queueRemove(e.id)
    val t = e.track ?: return@command null
    removed(text(R.string.msg_removed, t.title)) {
        queueMove(queueAdd(tracks = listOf(t.id), mode = AddMode.END).firstItem, at.coerceAtLeast(0))
    }
}
