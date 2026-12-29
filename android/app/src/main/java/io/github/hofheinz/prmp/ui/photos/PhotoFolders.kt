package io.github.hofheinz.prmp.ui.photos

import android.app.Application
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddToPhotos
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.PhotoAlbum
import androidx.compose.material.icons.filled.SelectAll
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Photo
import io.github.hofheinz.prmp.api.PhotoAlbum
import io.github.hofheinz.prmp.api.PhotoFolder
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.PhotoTarget
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AddToListDialog
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.ListChoice
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.plural
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.launch

/**
 * What the route says of the photo library: a folder, the library itself (in
 * the Photos tab), or the photos in no album; loaded again when it changes.
 * With [into], photos are chosen here for that album.
 */
class PhotoFolderViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val folder: String = handle["folder"] ?: ""
    val loose: Boolean = handle["loose"] ?: false
    val into: String? = handle["into"]

    val content = Loader(repo, viewModelScope) { if (loose) PhotoFolder(photos = loosePhotos()) else photoFolder(folder) }

    /** The album the photos chosen are for. */
    val target = Loader(repo, viewModelScope) { photoAlbum(into.orEmpty()).album }

    init {
        content.load()
        if (into != null) target.load()
        repo.whenPhotosChange(viewModelScope, { it.what != "settings" && (loose || it.what != "albums") }) { content.load() }
    }

    /** Make an album of this folder. */
    fun makeAlbum(title: String, library: String?, onCreated: (String) -> Unit) {
        viewModelScope.launch { repo.ask { createPhotoAlbum(title, folder = folder, library = library) }?.let { onCreated(it.id) } }
    }

    /** Add [files], or all of this folder (null), to the album they are chosen for. */
    fun add(files: List<String>?, onDone: (PhotoAlbum) -> Unit) {
        val album = into ?: return
        viewModelScope.launch {
            repo.ask { if (files == null) photoAlbumAdd(album, folder = folder) else photoAlbumAdd(album, files) }?.let(onDone)
        }
    }
}

/** The library itself, in the Photos tab. */
@Composable
internal fun LibraryRoot() {
    val vm: PhotoFolderViewModel = viewModel()
    var chosen by rememberSaveable { mutableStateOf(listOf<String>()) }
    BackHandler(enabled = chosen.isNotEmpty()) { chosen = emptyList() }
    Column(Modifier.fillMaxSize()) {
        // The tab's own bar stays; what can be done with the photos chosen is below it.
        if (chosen.isNotEmpty()) ChosenActions(vm, chosen, inline = true) { chosen = it }
        FolderContent(vm, chosen) { chosen = it }
    }
}

/** A folder of the library, or the photos in no album; [onAdded] when photos were added to the album they were chosen for. */
@Composable
fun PhotoFolderScreen(onBack: () -> Unit, onAdded: () -> Unit) {
    val vm: PhotoFolderViewModel = viewModel()
    val repo = LocalContext.current.app.repository
    val target by vm.target.state.collectAsStateWithLifecycle()
    val content by vm.content.state.collectAsStateWithLifecycle()
    var chosen by rememberSaveable { mutableStateOf(listOf<String>()) }
    val choosing = chosen.isNotEmpty()
    val clear = { chosen = emptyList() }
    BackHandler(enabled = choosing, onBack = clear)
    // The folder is gone, or empty now.
    LaunchedEffect(content.gone) { if (content.gone) onBack() }
    val title = when {
        choosing -> plural(R.plurals.photos_chosen, chosen.size)
        vm.loose -> stringResource(R.string.photos_loose)
        vm.folder.isEmpty() -> stringResource(R.string.photos_library)
        else -> vm.folder.substringAfterLast('/')
    }
    val where = vm.folder.substringBeforeLast('/', "").takeIf { it.isNotEmpty() && !choosing }
    val adding = vm.into?.let { stringResource(R.string.photos_for_album, target.value?.title.orEmpty()) }
    Column(Modifier.fillMaxSize()) {
        // While photos are chosen without the help button: on a narrow phone the number would be cut off.
        AppBar(title, if (choosing) clear else onBack, help = "photos".takeUnless { choosing }, subtitle = adding ?: where) {
            val photos = content.value?.photos.orEmpty()
            if (vm.into != null && photos.isNotEmpty()) {
                IconButton(onClick = { chosen = photos.map { it.file } }) { Icon(Icons.Filled.SelectAll, stringResource(R.string.photos_choose_all)) }
            }
            if (choosing) {
                if (vm.into == null) {
                    ChosenActions(vm, chosen) { chosen = it }
                } else {
                    TextButton(onClick = {
                        vm.add(chosen) { a ->
                            repo.message(R.string.msg_added_to_playlist, a.title)
                            onAdded()
                        }
                    }) { Text(stringResource(R.string.action_add)) }
                }
            }
        }
        FolderContent(vm, chosen, onAdded) { chosen = it }
    }
}

/** What can be done with the photos [chosen]; [inline]: in a line that also says how many, for a screen whose top bar is taken. */
@Composable
private fun ChosenActions(vm: PhotoFolderViewModel, chosen: List<String>, inline: Boolean = false, onChoose: (List<String>) -> Unit) {
    val export = LocalContext.current.app.photoExport
    var adding by rememberSaveable { mutableStateOf(false) }
    val content by vm.content.state.collectAsStateWithLifecycle()
    val all = content.value?.photos.orEmpty()
    // In the order they are shown, not the one they were tapped in.
    val marks = chosen.toSet()
    val photos = all.filter { it.file in marks }
    val buttons = @Composable {
        ShareButton(photos)
        IconButton(onClick = { adding = true }) { Icon(Icons.Filled.AddToPhotos, stringResource(R.string.photos_add_to_album)) }
        MoreMenu {
            MenuItem(R.string.photos_choose_all, Icons.Filled.SelectAll) { onChoose(all.map { it.file }) }
            MenuItem(R.string.photos_save, Icons.Filled.Download) { export.start(photos, PhotoTarget.DEVICE) }
        }
    }
    if (inline) {
        Row(Modifier.padding(start = 4.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { onChoose(emptyList()) }) { Icon(Icons.Filled.Close, stringResource(R.string.action_cancel)) }
            Text(plural(R.plurals.photos_chosen, chosen.size), Modifier.weight(1f))
            buttons()
        }
    } else {
        buttons()
    }
    if (adding) AddToAlbumDialog(photos.map { it.file }, onDone = { onChoose(emptyList()) }) { adding = false }
}

/** Add [files] to an existing or a new album. */
@Composable
internal fun AddToAlbumDialog(files: List<String>, onDone: () -> Unit = {}, onDismiss: () -> Unit) {
    val res = LocalResources.current
    val repo = LocalContext.current.app.repository
    val mine = myLibrary()?.takeIf { it.canHave(files) }
    var everyone by rememberSaveable { mutableStateOf(false) }
    AddToListDialog(
        stringResource(R.string.photos_add_to_album),
        load = {
            val yours = repo.askMyLibrary()?.takeIf { it.canHave(files) }?.library?.name
            photoAlbums().filter { it.ours && (it.library == null || it.library == yours) }.map {
                val whose = if (yours == null) null else res.getString(if (it.library == null) R.string.photos_for_everyone else R.string.photos_album_mine)
                ListChoice(it.id, it.title, listOfNotNull(res.plural(R.plurals.count_photos, it.photos), whose).joinToString(" · "))
            }
        },
        onNew = { createPhotoAlbum(it, files, library = mine?.library?.name.takeIf { !everyone }) },
        onPick = { photoAlbumAdd(it, files) },
        onDismiss = onDismiss,
        new = stringResource(R.string.photos_album_new),
        extra = { if (mine != null) ForWhom(everyone) { everyone = it } },
        onDone = onDone,
    )
}

/** What [vm] has: a line of buttons for all of it, its folders, its photos. */
@Composable
private fun FolderContent(vm: PhotoFolderViewModel, chosen: List<String>, onAdded: () -> Unit = {}, onChoose: (List<String>) -> Unit) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val state by vm.content.state.collectAsStateWithLifecycle()
    val info by repo.photos.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { repo.photos.load() }
    val root = vm.folder.isEmpty() && !vm.loose
    val month = remember { DateTimeFormatter.ofPattern("LLL yyyy") }
    LoadBox(state, vm.content::retry) { f ->
        if (f.folders.isEmpty() && f.photos.isEmpty()) {
            EmptyText(stringResource(if (vm.loose) R.string.photos_loose_empty else R.string.photos_library_empty))
            return@LoadBox
        }
        val marks = remember(chosen) { chosen.toSet() }
        val picking = marks.isNotEmpty() || vm.into != null
        fun toggle(p: Photo) = onChoose(if (p.file in marks) chosen - p.file else chosen + p.file)
        // What comes before the photos, for the scroll bar's label.
        val loose = info.value?.loose ?: 0
        val before = 1 + (if (root) 1 else 0) + f.folders.size
        PhotoGrid(label = { i -> f.photos.getOrNull(i - before)?.let { takenAt(it.taken) }?.let(month::format) }) {
            wide("top") { FolderButtons(vm, onAdded) }
            if (root) {
                item(key = "loose") {
                    CoverTile(null, stringResource(R.string.photos_loose), plural(R.plurals.count_photos, loose)) {
                        nav.photos(PhotoFolderRoute(loose = true, into = vm.into))
                    }
                }
            }
            items(f.folders, key = { "/" + it.folder }, contentType = { "folder" }) { d ->
                CoverTile(
                    d.cover,
                    d.name,
                    plural(R.plurals.count_photos, d.photos),
                    menu = { MenuItem(R.string.pages_show_on_tv, Icons.Filled.Tv) { repo.showOnTv(folder = d.folder) } },
                ) { nav.photos(PhotoFolderRoute(d.folder, into = vm.into)) }
            }
            items(f.photos, key = { it.file }, contentType = { "photo" }) { p ->
                PhotoTile(p, if (picking) p.file in marks else null, onLongClick = { toggle(p) }) {
                    if (picking) toggle(p) else nav.photos(PhotoViewRoute(folder = vm.folder, loose = vm.loose, file = p.file))
                }
            }
        }
    }
}

/** What can be done with a folder as a whole: show it, make an album of it, or add it to the album it is chosen for. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun FolderButtons(vm: PhotoFolderViewModel, onAdded: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    var naming by rememberSaveable { mutableStateOf(false) }
    FlowRow(Modifier.padding(horizontal = 4.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        when {
            vm.into != null -> {
                Hint(stringResource(R.string.photos_into_hint), inset = false)
                if (vm.folder.isNotEmpty()) {
                    OutlinedButton(onClick = {
                        vm.add(null) { a ->
                            repo.message(R.string.msg_added_to_playlist, a.title)
                            onAdded()
                        }
                    }) { ButtonText(Icons.Filled.Check, R.string.photos_add_folder) }
                }
            }
            vm.loose -> Hint(stringResource(R.string.photos_loose_hint), inset = false)
            else -> {
                Button(onClick = { repo.showOnTv(folder = vm.folder) }) {
                    ButtonText(Icons.Filled.Tv, if (vm.folder.isEmpty()) R.string.photos_show_all else R.string.pages_show_on_tv)
                }
                if (vm.folder.isNotEmpty()) {
                    OutlinedButton(onClick = { naming = true }) { ButtonText(Icons.Filled.PhotoAlbum, R.string.photos_make_album) }
                }
            }
        }
    }
    if (naming) {
        val mine = myLibrary()?.takeIf { it.canHave(listOf("${vm.folder}/")) }
        NewAlbumDialog(stringResource(R.string.photos_make_album), mine, vm.folder.substringAfterLast('/'), onDismiss = { naming = false }) { title, library ->
            vm.makeAlbum(title, library) { nav.photos(PhotoAlbumRoute(it)) }
        }
    }
}

/** An icon and a text in a button. */
@Composable
internal fun ButtonText(icon: ImageVector, text: Int) {
    Icon(icon, null, Modifier.padding(end = ButtonDefaults.IconSpacing))
    Text(stringResource(text))
}
