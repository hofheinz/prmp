package io.github.hofheinz.prmp.ui.playlists

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row as LayoutRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.FileDownload
import androidx.compose.material.icons.filled.FileUpload
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Queue
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.PlaylistEntry
import io.github.hofheinz.prmp.api.PlaylistSummary
import io.github.hofheinz.prmp.api.text
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.EditableList
import io.github.hofheinz.prmp.data.FileException
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.QueueLongPress
import io.github.hofheinz.prmp.data.Row
import io.github.hofheinz.prmp.data.SwipeAction
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.data.readText
import io.github.hofheinz.prmp.data.writeText
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.AddMenu
import io.github.hofheinz.prmp.ui.components.AddToListDialog
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.ListChoice
import io.github.hofheinz.prmp.ui.components.ListSearch
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.SwipeRow
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.enqueue
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.launchPicker
import io.github.hofheinz.prmp.ui.line
import io.github.hofheinz.prmp.ui.playNow
import io.github.hofheinz.prmp.ui.plural
import io.github.hofheinz.prmp.ui.queuePlaylist
import io.github.hofheinz.prmp.ui.toggleFavorite
import kotlinx.coroutines.launch

// ---- list of playlists ----

/** Lists, creates and imports playlists; loads them again when they change. */
class PlaylistsViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val lists = Loader(repo, viewModelScope) { playlists() }

    init {
        lists.load()
        viewModelScope.launch { repo.playlistsChanged.collect { lists.load() } }
    }

    fun create(name: String, onCreated: (Long) -> Unit) {
        viewModelScope.launch { repo.ask { createPlaylist(name) }?.let { onCreated(it.id) } }
    }

    /** Import an M3U/M3U8 file picked by the user. */
    fun import(uri: Uri) {
        viewModelScope.launch {
            val ctx = getApplication<Application>()
            val text = try {
                ctx.readText(uri, MAX_IMPORT)
            } catch (e: FileException) {
                return@launch repo.message(e.text)
            }
            val name = uri.lastPathSegment?.substringAfterLast('/')?.substringBeforeLast('.')
                ?.takeIf { it.isNotBlank() && !text.contains("#PLAYLIST:") }
            val r = repo.ask { importPlaylist(text, name) } ?: return@launch
            repo.message(
                R.string.playlist_imported,
                r.playlist.name,
                ctx.plural(R.plurals.playlist_imported_entries, r.playlist.length),
                ctx.plural(R.plurals.playlist_imported_missing, r.missing),
            )
        }
    }

    private companion object {
        const val MAX_IMPORT = 900 * 1024
    }
}

/** What is asked about a playlist before it is done. */
private enum class Asking { RENAME, REPLACE, DELETE }

/** The dialog for what is [asking] about [p]. */
@Composable
private fun PlaylistDialog(p: PlaylistSummary, asking: Asking?, onDismiss: () -> Unit) {
    val repo = LocalContext.current.app.repository
    when (asking) {
        null -> {}
        Asking.RENAME -> NameDialog(stringResource(R.string.action_rename), p.name, onDismiss = onDismiss) { name ->
            repo.command { renamePlaylist(p.id, name) }
        }
        Asking.REPLACE -> ConfirmDialog(
            stringResource(R.string.action_replace_with_queue),
            stringResource(R.string.playlist_replace_text, p.name),
            stringResource(R.string.action_replace),
            onDismiss,
        ) { repo.command { playlistReplace(p.id, fromQueue = true) } }
        Asking.DELETE -> ConfirmDialog(
            stringResource(R.string.playlist_delete_title),
            stringResource(R.string.playlist_delete_text, p.name),
            stringResource(R.string.action_delete),
            onDismiss,
        ) { repo.command { deletePlaylist(p.id) } }
    }
}

private val PlaylistSummary.line: String
    @Composable get() = plural(R.plurals.count_tracks, length) + " · " + formatDuration(durationMs)

/** The + of the Playlists tab: a new playlist, or one from a file. */
@Composable
fun PlaylistActions() {
    val vm: PlaylistsViewModel = viewModel()
    val ctx = LocalContext.current
    val nav = LocalNavigator.current
    var naming by rememberSaveable { mutableStateOf(false) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(vm::import) }
    AddMenu {
        MenuItem(R.string.playlist_new, Icons.AutoMirrored.Filled.PlaylistAdd) { naming = true }
        MenuItem(R.string.playlist_import, Icons.Filled.FileUpload) {
            pick.launchPicker(ctx, arrayOf("audio/x-mpegurl", "audio/mpegurl", "application/vnd.apple.mpegurl", "text/plain", "application/octet-stream"))
        }
    }
    if (naming) NameDialog(stringResource(R.string.playlist_new), onDismiss = { naming = false }) { vm.create(it, nav::playlist) }
}

/** Playlists tab of the library, filtered by [search]. */
@Composable
fun PlaylistsList(search: ListSearch) {
    val vm: PlaylistsViewModel = viewModel()
    val state by vm.lists.state.collectAsStateWithLifecycle()
    LoadBox(state, vm.lists::retry) { all ->
        if (all.isEmpty()) return@LoadBox EmptyText(stringResource(R.string.playlists_empty))
        SearchField(search, stringResource(R.string.playlists_search_hint))
        val words = search.words
        val shown = remember(all, words) { all.matching(words) { listOf(it.name) } }
        if (shown.isEmpty()) NoMatches() else ScrollList { items(shown, key = { it.id }) { PlaylistRow(it) } }
    }
}

@Composable
private fun PlaylistRow(p: PlaylistSummary) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val menu = rememberMenu()
    var asking by rememberSaveable { mutableStateOf<Asking?>(null) }
    ListItem(
        leadingContent = { Icon(Icons.AutoMirrored.Filled.QueueMusic, null) },
        headlineContent = { Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = { Text(p.line) },
        trailingContent = {
            LayoutRow {
                IconButton(onClick = { repo.queuePlaylist(p.id, AddMode.REPLACE) }, enabled = p.length > 0) {
                    Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play))
                }
                MoreMenu(menu) {
                    QueueItems(p)
                    MenuItem(R.string.action_rename, Icons.Filled.Edit) { asking = Asking.RENAME }
                    MenuItem(R.string.action_delete, Icons.Filled.Delete) { asking = Asking.DELETE }
                }
            }
        },
        modifier = Modifier.combinedClickable(onLongClick = menu::show) { nav.playlist(p.id) },
    )
    PlaylistDialog(p, asking) { asking = null }
}

/** The menu entries that add a playlist to the queue. */
@Composable
private fun QueueItems(p: PlaylistSummary) {
    val repo = LocalContext.current.app.repository
    MenuItem(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay, enabled = p.length > 0) { repo.queuePlaylist(p.id, AddMode.NEXT) }
    MenuItem(R.string.action_add_to_queue, Icons.Filled.Queue, enabled = p.length > 0) { repo.queuePlaylist(p.id, AddMode.END) }
}

// ---- one playlist ----

/** The playlist of the route's [id], loaded again when it or the library changes. */
class PlaylistViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val id: Long = handle["id"] ?: 0L

    val list = EditableList(
        repo,
        viewModelScope,
        version = PlaylistSummary::version,
        identity = { e: PlaylistEntry -> "${e.track?.id}|${e.path}|${e.title}" },
    ) { playlist(id).let { it.playlist to it.entries } }

    init {
        list.load()
        viewModelScope.launch { repo.playlistsChanged.collect { if (it == null || it == id) list.load() } }
        viewModelScope.launch { repo.libraryChanged.collect { list.load() } }
    }

    /** Takes out [row]; can be undone unless its track is gone. */
    fun remove(row: Row<PlaylistEntry>) = list.remove(row.key) { at, version ->
        playlistRemove(id, at, version).also {
            val t = row.entry.track
            val text = repo.text(R.string.msg_removed, t?.title ?: row.entry.title.orEmpty())
            if (t == null) repo.message(text) else repo.removed(text) { playlistAdd(id, listOf(t.id), index = at) }
        }
    }

    fun move(row: Row<PlaylistEntry>, to: Int) = list.move(row.key, to) { from, at, version -> playlistMove(id, from, at, version) }

    /** Play the playlist from the entry at [start], or its beginning. */
    fun play(start: Int? = null) = repo.queuePlaylist(id, AddMode.REPLACE, start)

    fun shuffle() {
        viewModelScope.launch { if (repo.exec { setOptions(shuffle = true) }) play() }
    }

    /** Write the M3U8 export to a file the user picked. */
    fun export(uri: Uri) {
        viewModelScope.launch {
            val text = repo.ask { exportPlaylist(id) } ?: return@launch
            repo.message(if (getApplication<Application>().writeText(uri, text)) R.string.playlist_exported else R.string.file_unwritable)
        }
    }
}

/** One playlist: play or queue it, reorder and remove entries, rename, export, delete. */
@Composable
fun PlaylistScreen(onBack: () -> Unit) {
    val vm: PlaylistViewModel = viewModel()
    val state by vm.list.state.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    var asking by rememberSaveable { mutableStateOf<Asking?>(null) }
    val p = state.info
    val export = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("audio/x-mpegurl")) { uri -> uri?.let(vm::export) }

    LaunchedEffect(state.gone) { if (state.gone) onBack() }

    Column(Modifier.fillMaxSize()) {
        AppBar(p?.name.orEmpty(), onBack, help = "playlists", subtitle = p?.line) {
            if (p == null) return@AppBar
            IconButton(onClick = { vm.play() }, enabled = p.length > 0) { Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play)) }
            MoreMenu {
                MenuItem(R.string.action_shuffle_play, Icons.Filled.Shuffle, enabled = p.length > 0, onClick = vm::shuffle)
                QueueItems(p)
                MenuItem(R.string.action_replace_with_queue, Icons.Filled.SwapHoriz) { asking = Asking.REPLACE }
                MenuItem(R.string.action_rename, Icons.Filled.Edit) { asking = Asking.RENAME }
                MenuItem(R.string.action_export, Icons.Filled.FileDownload) { export.launchPicker(ctx, "${p.name}.m3u8") }
                MenuItem(R.string.action_delete, Icons.Filled.Delete) { asking = Asking.DELETE }
            }
        }
        val error = state.error
        when {
            p == null && error != null -> LoadError(error, vm.list::retry)
            p == null -> Loading()
            state.rows.isEmpty() -> EmptyText(stringResource(R.string.playlist_empty))
            else -> Entries(vm, state.rows)
        }
    }
    if (p != null) PlaylistDialog(p, asking) { asking = null }
}

@Composable
private fun Entries(vm: PlaylistViewModel, rows: List<Row<PlaylistEntry>>) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val nav = LocalNavigator.current
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val longDrag = prefs.queueLongPress == QueueLongPress.REORDER
    val order = rememberReordering(rows, { it.key }) { row, to ->
        vm.move(row, to)
        true
    }

    fun swipe(r: Row<PlaylistEntry>, a: SwipeAction) {
        val t = r.entry.track
        when (a) {
            SwipeAction.NONE -> {}
            SwipeAction.REMOVE -> vm.remove(r)
            SwipeAction.MOVE_TO_END -> order.move(r, rows.lastIndex)
            SwipeAction.PLAY_NOW -> if (t != null) repo.playNow(listOf(t.id))
            SwipeAction.PLAY_NEXT -> if (t != null) repo.enqueue(listOf(t.id), AddMode.NEXT)
            SwipeAction.FAVORITE -> if (t != null) repo.toggleFavorite(t)
            SwipeAction.SHOW_INFO -> if (t != null) nav.trackInfo(t.id)
        }
    }

    ScrollList(order.list, handles = !longDrag) {
        itemsIndexed(order.items, key = { _, r -> r.key }, contentType = { _, _ -> "entry" }) { i, r ->
            SwipeRow(
                prefs.swipeStartToEnd,
                prefs.swipeEndToStart,
                onAction = { swipe(r, it) },
                modifier = reorderableItem(order.state, r.key, longPress = longDrag),
            ) {
                val e = r.entry
                val t = e.track
                if (t == null) {
                    ListItem(
                        leadingContent = { Icon(Icons.Filled.Warning, null, Modifier.size(44.dp).padding(10.dp)) },
                        headlineContent = { Text(e.title ?: e.path.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        supportingContent = { Text(stringResource(R.string.not_in_library, e.artist.orEmpty()).trim(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        trailingContent = {
                            IconButton(onClick = { vm.remove(r) }) { Icon(Icons.Filled.Delete, stringResource(R.string.action_remove)) }
                        },
                    )
                } else {
                    TrackRow(
                        t,
                        onPlayFromHere = { vm.play(i) },
                        supporting = t.line,
                        longPress = TapAction.SHOW_MENU,
                        longPressEnabled = !longDrag,
                        onLongClick = prefs.queueLongPress.asSwipe()?.let { a -> { swipe(r, a) } },
                        handle = if (longDrag) null else ({ DragHandle(order, r) }),
                    ) {
                        MenuItem(R.string.action_play_from_here, Icons.Filled.PlayArrow) { vm.play(i) }
                        MoveItems(order, r)
                        MenuItem(R.string.action_remove_from_playlist, Icons.Filled.Delete) { vm.remove(r) }
                    }
                }
            }
        }
    }
}

// ---- "add to playlist" dialog ----

/** Add [source] to an existing or a new playlist. */
@Composable
fun AddToPlaylistDialog(source: PlaylistSource, onDismiss: () -> Unit) {
    val res = LocalResources.current
    AddToListDialog(
        stringResource(if (source.fromQueue) R.string.action_save_queue else R.string.action_add_to_playlist),
        load = { playlists().map { ListChoice(it.id, it.name, res.plural(R.plurals.count_tracks, it.length)) } },
        onNew = { createPlaylist(it, source.tracks, source.album, source.fromQueue) },
        onPick = { playlistAdd(it, source.tracks, source.album, source.fromQueue) },
        onDismiss = onDismiss,
    )
}
