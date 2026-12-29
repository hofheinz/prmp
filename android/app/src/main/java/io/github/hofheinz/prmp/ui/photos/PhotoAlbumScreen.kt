package io.github.hofheinz.prmp.ui.photos

import android.app.Application
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddPhotoAlternate
import androidx.compose.material.icons.filled.AddToPhotos
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.SelectAll
import androidx.compose.material.icons.filled.SwapVert
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Card
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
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
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.Photo
import io.github.hofheinz.prmp.api.PhotoAlbum
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.EditableList
import io.github.hofheinz.prmp.data.PhotoTarget
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.Row
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.plural

/** The album of the route's [id], loaded again when it or the library changes. */
class PhotoAlbumViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val id: String = handle["id"] ?: ""

    val list = EditableList(repo, viewModelScope, version = PhotoAlbum::version, identity = Photo::file) {
        photoAlbum(id).let { it.album to it.photos }
    }

    init {
        list.load()
        repo.whenPhotosChange(viewModelScope, { it.what != "settings" && (it.album == null || it.album == id) }) { list.load() }
    }

    /** Takes the photos with [keys] out of the album; can be undone for those that are in the library. */
    fun remove(keys: Set<Long>) {
        val rows = list.state.value.rows
        val out = rows.withIndex().filter { it.value.key in keys }
        if (out.isEmpty()) return
        // By their places as they are when this is sent: after the edits before it.
        val order = rows.indices.filter { rows[it].key !in keys }
        list.edit({ now -> now.filterNot { it.key in keys } }) { version ->
            photoAlbumOrder(id, order, version).also {
                val text = if (out.size == 1) repo.text(R.string.msg_removed, out[0].value.entry.title) else repo.text(R.string.photos_removed)
                val back = out.filterNot { it.value.entry.missing }
                if (back.isEmpty()) repo.message(text) else repo.removed(text) { putBack(back.map { it.index to it.value.entry }) }
            }
        }
    }

    /** Puts photos back to their places in the album, as they were shown there. */
    private suspend fun ApiClient.putBack(photos: List<Pair<Int, Photo>>) {
        for ((at, p) in photos) {
            val album = photoAlbumAdd(id, listOf(p.file), index = at)
            if (p.rotate != 0 || p.crop != null || !p.caption.isNullOrBlank()) editPhoto(id, at, p.rotate, p.crop, p.caption.orEmpty(), album.version)
        }
    }

    fun move(row: Row<Photo>, to: Int) = list.move(row.key, to) { from, at, version ->
        val order = list.state.value.info?.photos.let { n -> (0 until (n ?: 0)).toMutableList() }
        if (from !in order.indices) null else photoAlbumOrder(id, order.apply { add(at, removeAt(from)) }, version)
    }

    /** The photos new in the album's folder: add them, or never ask about them again. */
    fun takeNew(wanted: Boolean) = list.edit { version ->
        if (wanted) photoAlbumAdd(id, new = true, version = version) else changePhotoAlbum(id, skipNew = true, version = version)
    }
}

/** Says that this device belongs to whoever has the photo [library] on their computer: what it uploads, and what it may change. */
internal fun PlayerRepository.isMine(library: String) = command {
    uploadSenders().firstOrNull { it.you }?.let { setUploadLibrary(it.name, library) }
}

/** One album of photos: look at them, choose several, put them in order, add more; show it on the TV. */
@Composable
fun PhotoAlbumScreen(onBack: () -> Unit) {
    val vm: PhotoAlbumViewModel = viewModel()
    val repo = LocalContext.current.app.repository
    val export = LocalContext.current.app.photoExport
    val nav = LocalNavigator.current
    val mine = myLibrary()
    val state by vm.list.state.collectAsStateWithLifecycle()
    var asking by rememberSaveable { mutableStateOf<AskAlbum?>(null) }
    var arranging by rememberSaveable { mutableStateOf(false) }
    var adding by rememberSaveable { mutableStateOf(false) }
    var marked by rememberSaveable { mutableStateOf(listOf<Long>()) }
    val a = state.info
    val rows = state.rows
    // Some of them may be gone since.
    val chosen = marked.filter { k -> rows.any { it.key == k } }
    val clear = { marked = emptyList() }

    LaunchedEffect(state.gone) { if (state.gone) onBack() }
    BackHandler(enabled = chosen.isNotEmpty() || arranging) {
        clear()
        arranging = false
    }

    Column(Modifier.fillMaxSize()) {
        when {
            // Without the help button: on a narrow phone the number would be cut off.
            chosen.isNotEmpty() -> AppBar(plural(R.plurals.photos_chosen, chosen.size), clear) {
                val photos = rows.filter { it.key in chosen }.map { it.entry }
                ShareButton(photos)
                IconButton(onClick = { adding = true }) { Icon(Icons.Filled.AddToPhotos, stringResource(R.string.photos_add_to_album)) }
                MoreMenu {
                    MenuItem(R.string.photos_choose_all, Icons.Filled.SelectAll) { marked = rows.map { it.key } }
                    MenuItem(R.string.photos_save, Icons.Filled.Download, enabled = photos.any { !it.missing }) { export.start(photos, PhotoTarget.DEVICE) }
                    if (a?.ours == true) {
                        MenuItem(R.string.photos_remove, Icons.Filled.Delete) {
                            vm.remove(chosen.toSet())
                            clear()
                        }
                    }
                }
            }
            arranging -> AppBar(stringResource(R.string.photos_arrange), { arranging = false }, help = "photos", subtitle = a?.title) {
                TextButton(onClick = { arranging = false }) { Text(stringResource(R.string.action_done)) }
            }
            else -> AppBar(a?.title.orEmpty(), onBack, help = "photos", subtitle = a?.let { plural(R.plurals.count_photos, it.photos) }) {
                if (a == null) return@AppBar
                IconButton(onClick = { repo.showOnTv(album = a.id) }, enabled = a.photos > a.missing) {
                    Icon(Icons.Filled.Tv, stringResource(R.string.pages_show_on_tv))
                }
                if (a.ours) {
                    // For an album of a library: from that one.
                    val from = mine?.library?.takeIf { it.name == a.library }?.folder.orEmpty()
                    IconButton(onClick = { nav.photos(PhotoFolderRoute(from, into = a.id)) }) {
                        Icon(Icons.Filled.AddPhotoAlternate, stringResource(R.string.photos_add))
                    }
                }
                MoreMenu {
                    AlbumItems(a, between = {
                        MenuItem(R.string.photos_arrange, Icons.Filled.SwapVert, enabled = rows.size > 1) { arranging = true }
                    }) { asking = it }
                }
            }
        }
        val error = state.error
        when {
            a == null && error != null -> LoadError(error, vm.list::retry)
            a == null -> Loading()
            rows.isEmpty() && a.new == 0 && a.ours -> EmptyText(stringResource(R.string.photos_album_empty))
            arranging -> Arrange(vm, rows)
            else -> Photos(vm, a, rows, chosen) { marked = it }
        }
    }
    if (a != null) AlbumDialog(a, asking) { asking = null }
    if (adding) {
        AddToAlbumDialog(rows.filter { it.key in chosen && !it.entry.missing }.map { it.entry.file }, onDone = clear) { adding = false }
    }
}

@Composable
private fun Photos(vm: PhotoAlbumViewModel, a: PhotoAlbum, rows: List<Row<Photo>>, chosen: List<Long>, onChoose: (List<Long>) -> Unit) {
    val nav = LocalNavigator.current
    fun toggle(r: Row<Photo>) = onChoose(if (r.key in chosen) chosen - r.key else chosen + r.key)
    PhotoGrid {
        a.library?.let { wide("library") { Column { Whose(a, it) } } }
        if (a.new > 0 && a.ours) wide("new") { NewPhotos(vm, a) }
        if (a.changed > 0) wide("changed") { Hint(plural(R.plurals.photos_changed_hint, a.changed)) }
        if (a.missing > 0) wide("missing") { Hint(plural(R.plurals.photos_missing_hint, a.missing)) }
        items(rows, key = { it.key }, contentType = { "photo" }) { r ->
            PhotoTile(r.entry, if (chosen.isEmpty()) null else r.key in chosen, onLongClick = { toggle(r) }) {
                if (chosen.isEmpty()) nav.photos(PhotoViewRoute(album = a.id, index = r.entry.index)) else toggle(r)
            }
        }
    }
}

/** Whose album it is that belongs to a [library]; asks whether that person uses this device, until someone has answered. */
@Composable
private fun Whose(a: PhotoAlbum, library: String) {
    val repo = LocalContext.current.app.repository
    val ui = LocalContext.current.app.settings
    val prefs by ui.state.collectAsStateWithLifecycle()
    if (a.ours) {
        Hint(stringResource(R.string.photos_of_mine))
        return
    }
    val all by repo.photoLibraries.state.collectAsStateWithLifecycle()
    Hint(stringResource(R.string.photos_of_library, library))
    // (A player from before 1.5 does not say whether it can be changed.)
    if (!prefs.askWhose || a.changeable == null || all.value?.any { it.yours } != false) return
    Card(Modifier.padding(vertical = 8.dp)) {
        Column(Modifier.padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 4.dp)) {
            Text(stringResource(R.string.photos_is_mine_text), Modifier.padding(end = 8.dp))
            Row {
                TextButton(onClick = { repo.isMine(library) }) { Text(stringResource(R.string.photos_is_mine)) }
                TextButton(onClick = { ui.update { it.copy(askWhose = false) } }) { Text(stringResource(R.string.photos_not_mine)) }
            }
        }
    }
}

/** What became of the folder the album was made from: it has more photos now. */
@Composable
private fun NewPhotos(vm: PhotoAlbumViewModel, a: PhotoAlbum) {
    Card(Modifier.padding(vertical = 8.dp)) {
        Column(Modifier.padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 4.dp)) {
            Text(pluralStringResource(R.plurals.photos_new_in_folder, a.new, a.new, a.folder.orEmpty().ifEmpty { stringResource(R.string.photos_library) }))
            Row {
                TextButton(onClick = { vm.takeNew(true) }) { Text(stringResource(R.string.action_add)) }
                TextButton(onClick = { vm.takeNew(false) }) { Text(stringResource(R.string.photos_not_wanted)) }
            }
        }
    }
}

/** The photos as a list, to be put in order. */
@Composable
private fun Arrange(vm: PhotoAlbumViewModel, rows: List<Row<Photo>>) {
    val order = rememberReordering(rows, { it.key }) { row, to ->
        vm.move(row, to)
        true
    }
    ScrollList(order.list, handles = true) {
        items(order.items, key = { it.key }) { r ->
            val menu = rememberMenu()
            ListItem(
                leadingContent = { PhotoImage(r.entry, thumbSize(72.dp), Modifier.size(72.dp).clip(MaterialTheme.shapes.small)) },
                headlineContent = { Text(r.entry.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                supportingContent = { Text(r.entry.takenText ?: stringResource(if (r.entry.missing) R.string.photo_missing else R.string.photo_no_date), maxLines = 1) },
                trailingContent = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        MoreMenu(menu) {
                            MoveItems(order, r)
                            MenuItem(R.string.photos_remove, Icons.Filled.Delete) { vm.remove(setOf(r.key)) }
                        }
                        DragHandle(order, r)
                    }
                },
                modifier = reorderableItem(order.state, r.key, longPress = false).clickable { menu.show() },
            )
        }
    }
}
