package io.github.hofheinz.prmp.ui.online

import android.app.Application
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PlaylistRemove
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.OnlineItem
import io.github.hofheinz.prmp.api.OnlinePlaylistInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.EditableList
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.Row
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MenuState
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.reorderableItem
import kotlinx.coroutines.launch

/** The online playlist of the route's [id] and its entries. */
class OnlinePlaylistViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    val repo = application.app.repository
    val id: Long = handle["id"] ?: 0L
    private val list = EditableList(repo, viewModelScope, OnlinePlaylistInfo::version, OnlineItem::url) {
        onlinePlaylist(id).let { it.playlist to it.entries }
    }
    val state = list.state

    init {
        list.load()
        viewModelScope.launch { repo.onlineChanged.collect { if (it == null || it == "playlists") list.load() } }
    }

    fun retry() = list.retry()
    fun play(index: Int, resume: Boolean = true) = repo.startCommand { force -> onlinePlayPlaylist(id, index, resume, force) }
    fun rename(name: String) = list.edit { renameOnlinePlaylist(id, name) }
    fun move(key: Long, to: Int) = list.move(key, to) { from, at, v -> onlinePlaylistMove(id, from, at, v) }

    /** Takes [row] out; it can be put back in its place. */
    fun remove(row: Row<OnlineItem>) = list.remove(row.key) { index, v ->
        onlinePlaylistRemove(id, index, v).also {
            repo.removed(repo.text(R.string.msg_removed, row.entry.title)) { onlinePlaylistAdd(id, listOf(row.entry), index) }
        }
    }
}

/** Fetch the online playlist [p] was taken from anew (its videos replace the entries). */
private fun PlayerRepository.fetchAgain(p: OnlinePlaylistInfo) {
    message(R.string.online_playlist_updating, p.name)
    command { message(R.string.msg_online_playlist_updated, updateOnlinePlaylist(p.id).name) }
}

/**
 * The menu of the online playlist [p], on its row ([onPlay] plays it) and on
 * its own screen, which has a button for that.
 */
@Composable
internal fun PlaylistMenu(
    p: OnlinePlaylistInfo,
    repo: PlayerRepository,
    menu: MenuState = rememberMenu(),
    onPlay: (() -> Unit)? = null,
    onRename: (String) -> Unit = { name -> repo.command { renameOnlinePlaylist(p.id, name) } },
) {
    var renaming by rememberSaveable { mutableStateOf(false) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    MoreMenu(menu) {
        if (onPlay != null) MenuItem(R.string.online_play_all, Icons.Filled.PlayArrow, enabled = p.length > 0, onClick = onPlay)
        if (p.source != null) MenuItem(R.string.online_playlist_update, Icons.Filled.Refresh) { repo.fetchAgain(p) }
        MenuItem(R.string.action_rename, Icons.Filled.Edit) { renaming = true }
        MenuItem(R.string.action_delete, Icons.Filled.Delete) { deleting = true }
    }
    if (renaming) NameDialog(stringResource(R.string.action_rename), p.name, onDismiss = { renaming = false }, onOk = onRename)
    if (deleting) {
        ConfirmDialog(
            stringResource(R.string.playlist_delete_title),
            stringResource(R.string.playlist_delete_text, p.name),
            stringResource(R.string.action_delete),
            onDismiss = { deleting = false },
        ) { repo.command { deleteOnlinePlaylist(p.id) } }
    }
}

/** One online playlist: play all or from an entry on, reorder, remove, rename, delete. */
@Composable
fun OnlinePlaylistScreen(onBack: () -> Unit) {
    val vm: OnlinePlaylistViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val favorites = rememberFavoriteUrls(vm.repo)
    var addTo by remember { mutableStateOf<OnlineItem?>(null) }
    LaunchedEffect(state.gone) { if (state.gone) onBack() }
    val list = rememberLazyListState()
    val order = rememberReordering(state.rows, { it.key }, list) { row, to ->
        vm.move(row.key, to)
        true
    }
    val info = state.info
    val error = state.error
    Column(Modifier.fillMaxSize()) {
        AppBar(info?.name.orEmpty(), onBack, help = "online", subtitle = info?.let { playlistLine(it) }) {
            if (info != null) {
                IconButton(onClick = { vm.play(0) }, enabled = state.rows.isNotEmpty()) {
                    Icon(Icons.Filled.PlayArrow, stringResource(R.string.online_play_all))
                }
                PlaylistMenu(info, vm.repo, onRename = vm::rename)
            }
        }
        ContentColumn {
            when {
                info == null -> if (error != null) LoadError(error, vm::retry) else Loading()
                state.rows.isEmpty() -> EmptyText(stringResource(R.string.online_playlist_empty))
                else -> ScrollList(list, handles = true) {
                    items(order.items, key = { it.key }, contentType = { "entry" }) { row ->
                        Box(reorderableItem(order.state, row.key, longPress = false)) {
                            OnlineRow(
                                row.entry,
                                row.entry.url in favorites,
                                onAddToPlaylist = { addTo = it },
                                handle = { DragHandle(order, row) },
                                ownItems = {
                                    MoveItems(order, row)
                                    MenuItem(R.string.action_remove_from_playlist, Icons.Filled.PlaylistRemove) { vm.remove(row) }
                                },
                            ) { resume -> vm.play(order.items.indexOfFirst { it.key == row.key }, resume) }
                        }
                    }
                }
            }
        }
    }
    addTo?.let { AddToOnlinePlaylistDialog(it) { addTo = null } }
}
