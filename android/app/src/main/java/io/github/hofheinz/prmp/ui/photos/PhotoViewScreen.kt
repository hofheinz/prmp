package io.github.hofheinz.prmp.ui.photos

import android.app.Application
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddToPhotos
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Crop
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.AsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Photo
import io.github.hofheinz.prmp.api.PhotoAlbum
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.PhotoTarget
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu

/** The photos to look through, large: those of an album, of a folder or in no album; loaded again when they change. */
class PhotoViewViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val albumId: String? = handle["album"]
    private val folder: String = handle["folder"] ?: ""
    private val loose: Boolean = handle["loose"] ?: false
    private val index: Int = handle["index"] ?: 0
    private val file: String = handle["file"] ?: ""

    /** The album they are in (null: none), and the photos. */
    class Shown(val album: PhotoAlbum?, val photos: List<Photo>)

    val shown = Loader(repo, viewModelScope) {
        when {
            albumId != null -> photoAlbum(albumId).let { Shown(it.album, it.photos) }
            loose -> Shown(null, loosePhotos())
            else -> Shown(null, photoFolder(folder).photos)
        }
    }

    init {
        shown.load()
        repo.whenPhotosChange(viewModelScope, { it.what != "settings" && (albumId == null || it.album == null || it.album == albumId) }) { shown.load() }
    }

    /** Where to begin. */
    fun start(s: Shown): Int = (if (albumId != null) index else s.photos.indexOfFirst { it.file == file }).coerceIn(0, s.photos.lastIndex)

    /** Shows the photos on the TV from [p] on: the album, or the folder it is in. */
    fun showOnTv(p: Photo) = if (albumId != null) repo.showOnTv(album = albumId, index = p.index) else repo.showOnTv(folder = p.folder, file = p.file)

    /** Takes [p] out of the album, for good or until that is undone. */
    fun remove(album: PhotoAlbum, p: Photo) = repo.command {
        photoAlbumOrder(album.id, (0 until album.photos).filter { it != p.index }, album.version)
        val text = repo.text(R.string.msg_removed, p.title)
        if (p.missing) {
            repo.message(text)
        } else {
            repo.removed(text) {
                val a = photoAlbumAdd(album.id, listOf(p.file), index = p.index)
                if (p.rotate != 0 || p.crop != null || !p.caption.isNullOrBlank()) editPhoto(a.id, p.index, p.rotate, p.crop, p.caption.orEmpty(), a.version)
            }
        }
    }
}

/** A photo as large as the screen; swiping leads to the one before and after it. */
@Composable
fun PhotoViewScreen(onBack: () -> Unit) {
    val vm: PhotoViewViewModel = viewModel()
    val state by vm.shown.state.collectAsStateWithLifecycle()
    LaunchedEffect(state.gone) { if (state.gone) onBack() }
    val s = state.value
    if (s == null || s.photos.isEmpty()) {
        Column(Modifier.fillMaxSize()) {
            AppBar("", onBack, help = "photos")
            LoadBox(state, vm.shown::retry) { EmptyText(stringResource(R.string.photos_none_left)) }
        }
    } else {
        Pages(vm, s, onBack)
    }
}

@Composable
private fun Pages(vm: PhotoViewViewModel, s: PhotoViewViewModel.Shown, onBack: () -> Unit) {
    val nav = LocalNavigator.current
    val export = LocalContext.current.app.photoExport
    val pager = rememberPagerState(initialPage = vm.start(s)) { s.photos.size }
    val p = s.photos.getOrNull(pager.currentPage) ?: return
    val album = s.album
    var adding by rememberSaveable { mutableStateOf<String?>(null) }
    Column(Modifier.fillMaxSize()) {
        AppBar(p.title, onBack, help = "photos", subtitle = stringResource(R.string.photos_position, pager.currentPage + 1, s.photos.size)) {
            IconButton(onClick = { vm.showOnTv(p) }, enabled = !p.missing) { Icon(Icons.Filled.Tv, stringResource(R.string.photos_show_from_here)) }
            ShareButton(listOf(p))
            if (album?.ours == true) {
                IconButton(onClick = { nav.photos(PhotoEditRoute(album.id, p.index)) }, enabled = !p.missing) {
                    Icon(Icons.Filled.Crop, stringResource(R.string.photo_edit))
                }
            }
            MoreMenu {
                MenuItem(R.string.photos_add_to_album, Icons.Filled.AddToPhotos, enabled = !p.missing) { adding = p.file }
                MenuItem(R.string.photos_copy, Icons.Filled.ContentCopy, enabled = !p.missing) { export.start(listOf(p), PhotoTarget.CLIPBOARD) }
                MenuItem(R.string.photos_save, Icons.Filled.Download, enabled = !p.missing) { export.start(listOf(p), PhotoTarget.DEVICE) }
                if (album != null) {
                    MenuItem(R.string.photos_open_folder, Icons.Filled.Folder, enabled = !p.missing) { nav.photos(PhotoFolderRoute(p.folder)) }
                    if (album.ours) MenuItem(R.string.photos_remove, Icons.Filled.Delete) { vm.remove(album, p) }
                }
            }
        }
        // Photos beside the one shown are fetched ahead.
        HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth(), beyondViewportPageCount = 1, pageSpacing = 16.dp, key = { i -> s.photos.getOrNull(i)?.let { "$i ${it.file}" } ?: i }) { i ->
            s.photos.getOrNull(i)?.let { LargePhoto(it, i == pager.currentPage) }
        }
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            if (p.missing) Text(stringResource(R.string.photo_missing_text), color = MaterialTheme.colorScheme.error)
            if (p.changed) Text(stringResource(R.string.photo_changed_text))
            Text(
                listOfNotNull(p.takenText, p.width?.let { w -> p.height?.let { h -> stringResource(R.string.photo_size, w, h) } }, p.file).joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
    adding?.let { AddToAlbumDialog(listOf(it)) { adding = null } }
}

/** All of [photo]; two fingers enlarge it. Once it is larger, or not [current] any more, that changes what is fetched, or ends it. */
@Composable
private fun LargePhoto(photo: Photo, current: Boolean) {
    var scale by remember(photo, current) { mutableFloatStateOf(1f) }
    var offset by remember(photo, current) { mutableStateOf(Offset.Zero) }
    BoxWithConstraints(Modifier.fillMaxSize().clipToBounds(), contentAlignment = Alignment.Center) {
        val w = constraints.maxWidth.toFloat()
        val h = constraints.maxHeight.toFloat()
        val zoom = rememberTransformableState { change, pan, _ ->
            scale = (scale * change).coerceIn(1f, 6f)
            val x = w * (scale - 1) / 2
            val y = h * (scale - 1) / 2
            offset = Offset((offset.x + pan.x).coerceIn(-x, x), (offset.y + pan.y).coerceIn(-y, y))
        }
        val api = LocalContext.current.app.repository.api
        val layer = Modifier.fillMaxSize()
            .transformable(zoom, canPan = { scale > 1f })
            .graphicsLayer { scaleX = scale; scaleY = scale; translationX = offset.x; translationY = offset.y }
        PhotoImage(photo, 1080, layer, fill = false, description = photo.title)
        // The same with more detail, over it as soon as it is there.
        if (scale > 1.3f && !photo.missing && api != null) {
            AsyncImage(
                api.photoUrl(photo, 2160),
                null,
                Modifier.fillMaxSize().graphicsLayer { scaleX = scale; scaleY = scale; translationX = offset.x; translationY = offset.y },
                contentScale = ContentScale.Fit,
            )
        }
    }
}
