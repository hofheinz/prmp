package io.github.hofheinz.prmp.ui.playlists

import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.launchPicker
import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.FileDownload
import androidx.compose.material.icons.filled.FileUpload
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Queue
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.VerticalAlignBottom
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.help.HelpAction
import androidx.compose.material.icons.filled.DragHandle
import io.github.hofheinz.prmp.ui.components.dragHandle
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.data.QueueLongPress
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.PlaylistDetail
import io.github.hofheinz.prmp.api.PlaylistEntry
import io.github.hofheinz.prmp.api.PlaylistQueueResult
import io.github.hofheinz.prmp.api.PlaylistSummary
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.SwipeAction
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.MenuItem
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.SwipeRow
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.formatDuration
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.ListSearch
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.plural

// ---- list of playlists ----

/** All playlists (null: not loaded). */
data class PlaylistsUi(val items: List<PlaylistSummary>? = null, val error: String? = null)

/** Lists, creates and imports playlists; reloads when they change. */
class PlaylistsViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application.app
    private val repo = app.repository
    private val _state = MutableStateFlow(PlaylistsUi())
    val state: StateFlow<PlaylistsUi> = _state.asStateFlow()

    init {
        load()
        viewModelScope.launch { repo.playlistsChanged.collect { load() } }
    }

    fun load() {
        viewModelScope.launch {
            _state.value = try {
                PlaylistsUi(repo.api!!.playlists())
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                PlaylistsUi(_state.value.items, e.message ?: e.toString())
            }
        }
    }

    fun create(name: String, onCreated: (Long) -> Unit) {
        viewModelScope.launch {
            var id = 0L
            if (repo.exec { id = createPlaylist(name).id }) onCreated(id)
        }
    }

    /** Import an M3U/M3U8 file picked by the user. */
    fun import(uri: Uri) {
        viewModelScope.launch {
            val ctx = getApplication<Application>()
            val text = try {
                withContext(Dispatchers.IO) {
                    ctx.contentResolver.openInputStream(uri)?.use { s ->
                        val out = java.io.ByteArrayOutputStream()
                        val buf = ByteArray(16 * 1024)
                        while (true) {
                            val n = s.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                            require(out.size() <= MAX_IMPORT) { ctx.getString(R.string.playlist_import_too_big) }
                        }
                        out.toString(Charsets.UTF_8.name())
                    }
                }
            } catch (e: Exception) {
                repo.message(e.message ?: e.toString())
                return@launch
            } ?: return@launch
            val name = uri.lastPathSegment?.substringAfterLast('/')?.substringBeforeLast('.')
                ?.takeIf { it.isNotBlank() && !text.contains("#PLAYLIST:") }
            repo.exec {
                val r = importPlaylist(text, name)
                repo.message(
                    ctx.getString(
                        R.string.playlist_imported,
                        r.playlist.name,
                        ctx.plural(R.plurals.playlist_imported_entries, r.playlist.length),
                        ctx.plural(R.plurals.playlist_imported_missing, r.missing),
                    ),
                )
            }
        }
    }

    companion object {
        const val MAX_IMPORT = 900 * 1024
    }
}

/** Playlists tab of the library, filtered by [search]. */
@Composable
fun PlaylistsList(onOpen: (Long) -> Unit, search: ListSearch) {
    val vm: PlaylistsViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    var newDialog by rememberSaveable { mutableStateOf(false) }
    val ctx = LocalContext.current
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(vm::import) }

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { newDialog = true }) {
                Icon(Icons.Filled.Add, null)
                Text(stringResource(R.string.playlist_new), Modifier.padding(start = 4.dp))
            }
            OutlinedButton(onClick = { pick.launchPicker(ctx, arrayOf("audio/x-mpegurl", "audio/mpegurl", "application/vnd.apple.mpegurl", "text/plain", "application/octet-stream")) }) {
                Icon(Icons.Filled.FileUpload, null)
                Text(stringResource(R.string.playlist_import), Modifier.padding(start = 4.dp))
            }
        }
        state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
        val all = state.items
        if (!all.isNullOrEmpty()) SearchField(search, stringResource(R.string.playlists_search_hint))
        val words = search.words
        val items = remember(all, words) { all?.matching(words) { listOf(it.name) } }
        when {
            items == null && state.error == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            all.isNullOrEmpty() -> Text(stringResource(R.string.playlists_empty), Modifier.padding(16.dp))
            items.isNullOrEmpty() -> NoMatches()
            else -> Box(Modifier.fillMaxSize()) {
                val listState = rememberLazyListState()
                LazyColumn(Modifier.fillMaxSize(), state = listState) {
                    items(items, key = { it.id }) { p ->
                        ListItem(
                            leadingContent = { Icon(Icons.AutoMirrored.Filled.QueueMusic, null) },
                            headlineContent = { Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            supportingContent = {
                                Text(pluralStringResource(R.plurals.track_count, p.length, p.length) + " · " + formatDuration(p.durationMs))
                            },
                            modifier = Modifier.clickable { onOpen(p.id) },
                        )
                    }
                }
                FastScrollbar(listState, Modifier.align(Alignment.TopEnd))
            }
        }
    }
    if (newDialog) {
        NameDialog(R.string.playlist_new, "", onDismiss = { newDialog = false }) { name ->
            newDialog = false
            vm.create(name, onOpen)
        }
    }
}

/** A dialog asking for a name ([title] a string resource); OK gives it trimmed, only if not blank. */
@Composable
fun NameDialog(title: Int, initial: String, onDismiss: () -> Unit, onOk: (String) -> Unit) {
    var name by rememberSaveable { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(title)) },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it.take(200) },
                label = { Text(stringResource(R.string.playlist_name)) },
                singleLine = true,
            )
        },
        confirmButton = { TextButton(onClick = { onOk(name.trim()) }, enabled = name.isNotBlank()) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

// ---- one playlist ----

/**
 * An entry of the shown playlist with a [key] of its own: the entry's index
 * changes when entries are moved or removed, the key does not, so the list
 * can tell the rows apart while they move.
 */
data class PlaylistRow(val key: Long, val entry: PlaylistEntry)

/**
 * [entries] as rows, with the keys of the same entries in [old] (the same
 * track, path and title; repeated ones in order) and keys from [newKey] for
 * the rest.
 */
internal fun keyRows(entries: List<PlaylistEntry>, old: List<PlaylistRow>, newKey: () -> Long): List<PlaylistRow> {
    fun PlaylistEntry.identity() = "${track?.id}|$path|$title"
    val free = HashMap<String, ArrayDeque<Long>>()
    old.forEach { free.getOrPut(it.entry.identity()) { ArrayDeque() }.addLast(it.key) }
    return entries.map { PlaylistRow(free[it.identity()]?.removeFirstOrNull() ?: newKey(), it) }
}

/** One playlist with its entries ([rows], in order); [deleted] once it is gone. */
data class PlaylistUi(
    val detail: PlaylistDetail? = null,
    val rows: List<PlaylistRow> = emptyList(),
    val error: String? = null,
    val deleted: Boolean = false,
)

/**
 * Loads and edits the playlist of the route's [id]; reloads when it or the
 * library changes.
 *
 * Moves and removals are shown at once, numbered as the player numbers
 * them, and sent one after the other, each with the version the one before
 * returned: quick edits in a row neither wait for a reload nor run into a
 * version conflict. Loads that started before an edit are dropped; once the
 * last edit is done (or one fails) the playlist is loaded again.
 */
class PlaylistViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val id: Long = handle["id"] ?: 0L
    private val _state = MutableStateFlow(PlaylistUi())
    val state: StateFlow<PlaylistUi> = _state.asStateFlow()

    private val edits = Mutex()
    private var pending = 0
    private var generation = 0
    private var failed = 0
    private var nextKey = 0L

    init {
        load()
        viewModelScope.launch { repo.playlistsChanged.collect { if (it == null || it == id) load() } }
        viewModelScope.launch { repo.libraryChanged.collect { load() } }
    }

    fun load() {
        val gen = generation
        viewModelScope.launch {
            try {
                val d = repo.api!!.playlist(id)
                if (gen != generation || pending > 0) return@launch
                _state.value = PlaylistUi(d, keyed(d.entries, _state.value.rows))
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                _state.value = if (e.status == 404) PlaylistUi(deleted = true) else _state.value.copy(error = e.message)
            } catch (e: Exception) {
                _state.value = _state.value.copy(error = e.message ?: e.toString())
            }
        }
    }

    private fun keyed(entries: List<PlaylistEntry>, old: List<PlaylistRow>) = keyRows(entries, old) { nextKey++ }

    /**
     * Shows [local] at once (if given), then sends [block] with the version
     * the edits before it left; on a conflict or error, edits still waiting
     * are dropped and the playlist is loaded again.
     */
    private fun edit(
        local: ((List<PlaylistRow>) -> List<PlaylistRow>)? = null,
        block: suspend io.github.hofheinz.prmp.api.ApiClient.(Long?) -> Any?,
    ) {
        generation++
        pending++
        if (local != null) {
            _state.update { s ->
                val rows = local(s.rows).mapIndexed { i, r -> if (r.entry.index == i) r else r.copy(entry = r.entry.copy(index = i)) }
                s.copy(rows = rows, detail = s.detail?.copy(entries = rows.map { it.entry }))
            }
        }
        val epoch = failed
        viewModelScope.launch {
            try {
                edits.withLock {
                    if (epoch != failed) return@withLock
                    var result: Any? = null
                    val v = _state.value.detail?.playlist?.version
                    if (repo.exec { block(v).also { result = it } }) {
                        (result as? PlaylistSummary)?.let { p -> _state.update { it.copy(detail = it.detail?.copy(playlist = p)) } }
                    } else {
                        failed++
                    }
                }
            } finally {
                pending--
                if (pending == 0) {
                    generation++
                    load()
                }
            }
        }
    }

    /** Removes the entry with [key]. */
    fun remove(key: Long) {
        val at = _state.value.rows.indexOfFirst { it.key == key }
        if (at < 0) return
        edit({ rows -> rows.filterNot { it.key == key } }) { v -> playlistRemove(id, at, v) }
    }

    /** Moves the entry with [key] to position [to] (counted as the player does: after taking it out). */
    fun move(key: Long, to: Int) {
        val rows = _state.value.rows
        val from = rows.indexOfFirst { it.key == key }
        val at = to.coerceIn(0, (rows.size - 1).coerceAtLeast(0))
        if (from < 0 || from == at) return
        edit({ r -> r.toMutableList().apply { add(at, removeAt(from)) } }) { v -> playlistMove(id, from, at, v) }
    }

    fun rename(name: String) = edit { _ -> renamePlaylist(id, name) }
    fun delete() = edit { _ -> deletePlaylist(id) }
    fun replaceWithQueue() = edit { v -> playlistReplace(id, fromQueue = true, version = v) }

    /** Queue the playlist ([mode]) and play entry [start] (null: first, or nothing for END/NEXT). */
    fun queue(mode: AddMode, start: Int?) {
        val play = repo.addThenPlay<PlaylistQueueResult> { r ->
            when {
                start != null -> r.itemIds.getOrNull(start) ?: r.itemIds.firstOrNull { it != null }
                mode == AddMode.REPLACE -> r.firstItem
                else -> null
            }
        }
        play { playlistQueue(id, mode) }
    }

    fun shuffle() {
        viewModelScope.launch {
            if (repo.exec { setOptions(shuffle = true) }) queue(AddMode.REPLACE, null)
        }
    }

    /** Write the M3U8 export to a file the user picked. */
    fun export(uri: Uri) {
        viewModelScope.launch {
            val ctx = getApplication<Application>()
            var text = ""
            if (!repo.exec { text = exportPlaylist(id) }) return@launch
            try {
                withContext(Dispatchers.IO) {
                    ctx.contentResolver.openOutputStream(uri, "wt")?.use { it.write(text.toByteArray(Charsets.UTF_8)) }
                }
                repo.message(ctx.getString(R.string.playlist_exported))
            } catch (e: Exception) {
                repo.message(e.message ?: e.toString())
            }
        }
    }
}

/** One playlist: play or queue it, reorder and remove entries, rename, export, delete. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlaylistScreen(onBack: () -> Unit) {
    val vm: PlaylistViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val nav = LocalNavigator.current
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    var menu by remember { mutableStateOf(false) }
    var renameDialog by rememberSaveable { mutableStateOf(false) }
    var deleteDialog by rememberSaveable { mutableStateOf(false) }
    val detail = state.detail
    val export = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("audio/x-mpegurl")) { uri -> uri?.let(vm::export) }

    LaunchedEffect(state.deleted) { if (state.deleted) onBack() }

    // While an entry is dragged: the rows in the order shown (the dragged
    // one where it is held), sent as one move when it is dropped.
    var dragRows by remember { mutableStateOf<List<PlaylistRow>?>(null) }
    val rows = dragRows ?: state.rows
    val list = rememberLazyListState()
    val reorder = rememberReorderState(
        list,
        onSwap = { a, b ->
            val cur = dragRows ?: state.rows
            val from = cur.indexOfFirst { it.key == a }
            val to = cur.indexOfFirst { it.key == b }
            if (from >= 0 && to >= 0) dragRows = cur.toMutableList().apply { add(to, removeAt(from)) }
        },
        onDrop = { key ->
            val to = dragRows?.indexOfFirst { it.key == key } ?: -1
            // Moved locally by the view model before the rows are dropped:
            // the list never shows the old order in between.
            if (to >= 0) vm.move(key as Long, to)
            dragRows = null
        },
    )

    fun swipe(r: PlaylistRow, a: SwipeAction) {
        val t = r.entry.track
        when (a) {
            SwipeAction.NONE -> {}
            SwipeAction.REMOVE -> vm.remove(r.key)
            SwipeAction.MOVE_TO_END -> vm.move(r.key, rows.size - 1)
            SwipeAction.PLAY_NOW -> if (t != null) repo.addAndPlay { queueAdd(tracks = listOf(t.id), mode = AddMode.NEXT) }
            SwipeAction.PLAY_NEXT -> if (t != null) repo.command { queueAdd(tracks = listOf(t.id), mode = AddMode.NEXT) }
            SwipeAction.FAVORITE -> if (t != null) {
                repo.setFavorite(FavKind.TRACK, t.id.toString(), t.favoriteKey, !repo.isFavorite(FavKind.TRACK, t.favoriteKey))
            }
            SwipeAction.SHOW_INFO -> if (t != null) nav.trackInfo(t.id)
        }
    }

    val longDrag = prefs.queueLongPress == QueueLongPress.REORDER
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = {
                Column {
                    Text(detail?.playlist?.name.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    detail?.playlist?.let { p ->
                        Text(
                            pluralStringResource(R.plurals.track_count, p.length, p.length) + " · " + formatDuration(p.durationMs),
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("playlists")
                IconButton(onClick = { vm.queue(AddMode.REPLACE, null) }, enabled = rows.isNotEmpty()) {
                    Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play))
                }
                Box {
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        fun go(f: () -> Unit) = { menu = false; f() }
                        MenuItem(R.string.action_shuffle_play, Icons.Filled.Shuffle, go(vm::shuffle))
                        MenuItem(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay, go { vm.queue(AddMode.NEXT, null) })
                        MenuItem(R.string.action_add_to_queue, Icons.Filled.Queue, go { vm.queue(AddMode.END, null) })
                        MenuItem(R.string.action_replace_with_queue, Icons.AutoMirrored.Filled.QueueMusic, go(vm::replaceWithQueue))
                        MenuItem(R.string.action_rename, Icons.Filled.Edit, go { renameDialog = true })
                        MenuItem(R.string.action_export, Icons.Filled.FileDownload, go { export.launchPicker(ctx, "${detail?.playlist?.name ?: "playlist"}.m3u8") })
                        MenuItem(R.string.action_delete, Icons.Filled.Delete, go { deleteDialog = true })
                    }
                }
            },
        )
        state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
        when {
            detail == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            rows.isEmpty() -> Text(stringResource(R.string.playlist_empty), Modifier.padding(16.dp))
            else -> LazyColumn(Modifier.fillMaxSize(), state = list) {
                items(rows, key = { it.key }, contentType = { "entry" }) { r ->
                    val e = r.entry
                    SwipeRow(
                        prefs.swipeStartToEnd,
                        prefs.swipeEndToStart,
                        onAction = { swipe(r, it) },
                        modifier = reorderableItem(reorder, r.key, longPress = longDrag),
                    ) {
                        val t = e.track
                        if (t == null) {
                            ListItem(
                                leadingContent = { Icon(Icons.Filled.Warning, null, Modifier.size(44.dp).padding(10.dp)) },
                                headlineContent = { Text(e.title ?: e.path.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                supportingContent = { Text(stringResource(R.string.playlist_missing, e.artist.orEmpty()), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                trailingContent = {
                                    IconButton(onClick = { vm.remove(r.key) }) { Icon(Icons.Filled.Delete, stringResource(R.string.action_remove)) }
                                },
                            )
                        } else {
                            TrackRow(
                                t,
                                onPlayFromHere = { vm.queue(AddMode.REPLACE, e.index) },
                                supporting = listOf(t.artist, t.album).filter { it.isNotEmpty() }.joinToString(" · "),
                                longPress = TapAction.SHOW_MENU,
                                longPressEnabled = !longDrag,
                                onLongClick = prefs.queueLongPress.asSwipe()?.let { a -> { swipe(r, a) } },
                                trailing = if (longDrag) {
                                    null
                                } else {
                                    {
                                        Icon(
                                            Icons.Filled.DragHandle,
                                            stringResource(R.string.action_drag),
                                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.dragHandle(reorder, r.key).padding(horizontal = 8.dp, vertical = 12.dp),
                                        )
                                    }
                                },
                                menuExtra = { dismiss ->
                                    MenuItem(R.string.action_play_from_here, Icons.Filled.PlayArrow) { dismiss(); vm.queue(AddMode.REPLACE, e.index) }
                                    MenuItem(R.string.action_move_to_end, Icons.Filled.VerticalAlignBottom) { dismiss(); vm.move(r.key, rows.size - 1) }
                                    MenuItem(R.string.action_remove_from_playlist, Icons.Filled.Delete) { dismiss(); vm.remove(r.key) }
                                },
                            )
                        }
                    }
                }
            }
        }
    }

    if (renameDialog) {
        NameDialog(R.string.action_rename, detail?.playlist?.name.orEmpty(), onDismiss = { renameDialog = false }) {
            renameDialog = false
            vm.rename(it)
        }
    }
    if (deleteDialog) {
        AlertDialog(
            onDismissRequest = { deleteDialog = false },
            title = { Text(stringResource(R.string.playlist_delete_title)) },
            text = { Text(stringResource(R.string.playlist_delete_text, detail?.playlist?.name.orEmpty())) },
            confirmButton = { TextButton(onClick = { deleteDialog = false; vm.delete() }) { Text(stringResource(R.string.action_delete)) } },
            dismissButton = { TextButton(onClick = { deleteDialog = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

// ---- "add to playlist" dialog ----

/** Add [source] to an existing or a new playlist. */
@Composable
fun AddToPlaylistDialog(source: PlaylistSource, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val scope = rememberCoroutineScope()
    var playlists by remember { mutableStateOf<List<PlaylistSummary>?>(null) }
    var newName by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(Unit) { repo.exec { playlists = playlists() } }

    val addedText = stringResource(R.string.msg_added_to_playlist)
    fun done(name: String) {
        repo.message(addedText.format(name))
        onDismiss()
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(if (source.fromQueue) R.string.action_save_queue else R.string.action_add_to_playlist)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = newName,
                        onValueChange = { newName = it.take(200) },
                        label = { Text(stringResource(R.string.playlist_new)) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(
                        onClick = {
                            val n = newName.trim()
                            scope.launch {
                                if (repo.exec { createPlaylist(n, source.tracks, source.album, source.fromQueue) }) done(n)
                            }
                        },
                        enabled = newName.isNotBlank(),
                    ) { Icon(Icons.Filled.Add, stringResource(R.string.playlist_new)) }
                }
                val list = playlists
                if (list == null) {
                    CircularProgressIndicator(Modifier.align(Alignment.CenterHorizontally))
                } else {
                    LazyColumn(Modifier.heightIn(max = 320.dp)) {
                        items(list, key = { it.id }) { p ->
                            ListItem(
                                headlineContent = { Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                supportingContent = { Text(pluralStringResource(R.plurals.track_count, p.length, p.length)) },
                                modifier = Modifier.clickable {
                                    scope.launch {
                                        if (repo.exec { playlistAdd(p.id, source.tracks, source.album, source.fromQueue) }) done(p.name)
                                    }
                                },
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
