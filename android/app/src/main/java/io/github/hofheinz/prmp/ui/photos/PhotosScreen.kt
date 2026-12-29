package io.github.hofheinz.prmp.ui.photos

import android.app.Application
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.CloudUpload
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.School
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.PhotoAlbum
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.TabPages
import io.github.hofheinz.prmp.ui.plural
import kotlinx.coroutines.launch

/** The tabs of the photos. */
enum class PhotosTab(val label: Int) {
    ALBUMS(R.string.photos_albums),
    FOLDERS(R.string.photos_folders),
}

/** The albums of photos on the player, loaded again whenever they change there. */
class PhotoAlbumsViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val albums = Loader(repo, viewModelScope) { photoAlbums() }

    init {
        albums.load()
        // The library's changes, too: they decide what is new, changed or missing.
        repo.whenPhotosChange(viewModelScope, { it.what != "settings" }) { albums.load() }
    }

    fun create(title: String, library: String?, onCreated: (String) -> Unit) {
        viewModelScope.launch { repo.ask { createPhotoAlbum(title, library = library) }?.let { onCreated(it.id) } }
    }
}

/** The Photos tab: the albums, and the library folder by folder; at the top the slideshow, while there is one. */
@Composable
fun PhotosScreen(tab: PhotosTab, onTab: (PhotosTab) -> Unit) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val vm: PhotoAlbumsViewModel = viewModel()
    val snap by repo.status.collectAsStateWithLifecycle()
    val scan by repo.photoScan.collectAsStateWithLifecycle()
    var naming by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.nav_photos), help = "photos", subtitle = scan?.let { plural(R.plurals.photos_scanning, it.seen) }) {
            if (tab == PhotosTab.ALBUMS) {
                IconButton(onClick = { naming = true }) { Icon(Icons.Filled.Add, stringResource(R.string.photos_album_new)) }
            }
            MoreMenu {
                MenuItem(R.string.photos_settings, Icons.Filled.Settings) { nav.photos(SlideshowSettingsRoute) }
                if (snap.has(Part.PHOTO_UPLOADS)) MenuItem(R.string.upload_title, Icons.Filled.CloudUpload) { nav.photos(PhotoUploadRoute) }
                MenuItem(R.string.send_title, Icons.Filled.QrCode2, onClick = nav::sendToComputer)
                if (snap.has(Part.PHOTO_LIBRARIES)) MenuItem(R.string.photo_guide, Icons.Filled.Computer) { nav.photos(PhotoGuideRoute) }
                MenuItem(R.string.tutorials, Icons.Filled.School) { nav.photos(PhotoTutorialsRoute) }
                MenuItem(R.string.photos_rescan, Icons.Filled.Refresh, enabled = scan == null) { repo.command { rescanPhotos() } }
            }
        }
        snap?.status?.slideshow?.let { SlideshowBar(it) }
        TabPages(PhotosTab.entries, tab, { it.label }, onTab) { t ->
            when (t) {
                PhotosTab.ALBUMS -> Albums(vm, explain = snap.has(Part.PHOTO_LIBRARIES)) { naming = true }
                PhotosTab.FOLDERS -> LibraryRoot()
            }
        }
    }
    if (naming) {
        NewAlbumDialog(stringResource(R.string.photos_album_new), myLibrary(), onDismiss = { naming = false }) { title, library ->
            vm.create(title, library) { nav.photos(PhotoAlbumRoute(it)) }
        }
    }
}

/**
 * Albums by whose they are: those of the library of whoever uses this device,
 * those for everyone (null: the player's own), then those of other libraries
 * by their names; within one as the player has them.
 */
internal fun byLibrary(albums: List<PhotoAlbum>): List<Pair<String?, List<PhotoAlbum>>> =
    albums.groupBy { it.library }.toList().sortedWith(
        compareBy({ (library, of) -> if (library == null) 1 else if (of.first().ours) 0 else 2 }, { it.first?.lowercase() }),
    )

/** All albums; [explain]: with a few words on where the photos come from, until they were read once. */
@Composable
private fun Albums(vm: PhotoAlbumsViewModel, explain: Boolean, onNew: () -> Unit) {
    val state by vm.albums.state.collectAsStateWithLifecycle()
    val ui = LocalContext.current.app.settings
    val prefs by ui.state.collectAsStateWithLifecycle()
    LoadBox(state, vm.albums::retry) { all ->
        val groups = remember(all) { byLibrary(all) }
        PhotoGrid(cell = ALBUM) {
            if (explain && !prefs.photosExplained) wide("explain") { GuideCard { ui.update { it.copy(photosExplained = true) } } }
            if (all.isEmpty()) {
                wide("empty") {
                    EmptyText(stringResource(R.string.photos_albums_empty)) {
                        OutlinedButton(onClick = onNew) { Text(stringResource(R.string.photos_album_new)) }
                    }
                }
            }
            for ((library, albums) in groups) {
                // Without copied libraries there is nothing to tell apart.
                if (library != null || groups.size > 1) {
                    wide("of:${library.orEmpty()}") {
                        val whose = when {
                            library == null -> stringResource(R.string.photos_for_everyone)
                            albums.first().ours -> stringResource(R.string.photos_albums_mine)
                            else -> stringResource(R.string.photos_albums_of, library)
                        }
                        SectionTitle(whose, inset = false)
                    }
                }
                items(albums, key = { it.id }) { AlbumTile(it) }
            }
        }
    }
}

@Composable
private fun AlbumTile(a: PhotoAlbum) {
    val nav = LocalNavigator.current
    var asking by rememberSaveable { mutableStateOf<AskAlbum?>(null) }
    CoverTile(a.cover, a.title, plural(R.plurals.count_photos, a.photos), a.note(), menu = { AlbumItems(a) { asking = it } }) {
        nav.photos(PhotoAlbumRoute(a.id))
    }
    AlbumDialog(a, asking) { asking = null }
}

/** What is asked about an album before it is done. */
internal enum class AskAlbum { RENAME, DELETE }

/** Whether an album can be changed here: one of a library is changed on its owner's devices. */
internal val PhotoAlbum.ours: Boolean get() = changeable ?: (library == null)

/** The menu entries of an album, wherever one is shown; [between] go before renaming and deleting it, if it can be changed here. */
@Composable
internal fun AlbumItems(a: PhotoAlbum, between: @Composable () -> Unit = {}, onAsk: (AskAlbum) -> Unit) {
    val repo = LocalContext.current.app.repository
    val some = a.photos > a.missing
    MenuItem(R.string.pages_show_on_tv, Icons.Filled.Tv, enabled = some) { repo.showOnTv(album = a.id) }
    MenuItem(R.string.photos_show_shuffled, Icons.Filled.Shuffle, enabled = some) { repo.showOnTv(album = a.id, shuffle = true) }
    if (!a.ours) return
    between()
    MenuItem(R.string.action_rename, Icons.Filled.Edit) { onAsk(AskAlbum.RENAME) }
    MenuItem(R.string.action_delete, Icons.Filled.Delete) { onAsk(AskAlbum.DELETE) }
}

/** The dialog for what is [asking] about [a]. */
@Composable
internal fun AlbumDialog(a: PhotoAlbum, asking: AskAlbum?, onDismiss: () -> Unit) {
    val repo = LocalContext.current.app.repository
    when (asking) {
        null -> {}
        AskAlbum.RENAME -> NameDialog(stringResource(R.string.action_rename), a.title, onDismiss = onDismiss) { title ->
            repo.command { changePhotoAlbum(a.id, title = title, version = a.version) }
        }
        AskAlbum.DELETE -> ConfirmDialog(
            stringResource(R.string.photos_album_delete_title),
            stringResource(if (a.library == null) R.string.photos_album_delete_text else R.string.photos_album_delete_mine, a.title),
            stringResource(R.string.action_delete),
            onDismiss,
        ) { repo.command { deletePhotoAlbum(a.id, a.version) } }
    }
}
