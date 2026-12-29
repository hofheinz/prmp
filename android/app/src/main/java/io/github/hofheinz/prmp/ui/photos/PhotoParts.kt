package io.github.hofheinz.prmp.ui.photos

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.BrokenImage
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.HideImage
import androidx.compose.material.icons.filled.Image
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Photo
import io.github.hofheinz.prmp.api.PhotoAlbum
import io.github.hofheinz.prmp.api.PhotoLibrary
import io.github.hofheinz.prmp.api.PhotosInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PhotosChange
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.ui.components.ChoiceRow
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.Menu
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.dateTime
import io.github.hofheinz.prmp.ui.plural
import java.time.LocalDateTime
import java.time.ZoneId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable

// The screens of photos (see the routes in the main scaffold). An album's
// ID and a folder are names of files: any text, also an empty one.
sealed interface PhotoRoute

/** An album. */
@Serializable data class PhotoAlbumRoute(val id: String) : PhotoRoute

/** A folder of the library, or the photos in no album ([loose]); [into]: to choose photos for that album. */
@Serializable data class PhotoFolderRoute(val folder: String = "", val loose: Boolean = false, val into: String? = null) : PhotoRoute

/** One photo, large, among those of its [album], of its [folder], or in no album ([loose]): number [index] of the album, else [file]. */
@Serializable data class PhotoViewRoute(
    val album: String? = null,
    val folder: String = "",
    val loose: Boolean = false,
    val index: Int = 0,
    val file: String = "",
) : PhotoRoute

/** Turning and cropping photo [index] of [album]. */
@Serializable data class PhotoEditRoute(val album: String, val index: Int) : PhotoRoute

/** How the slideshow goes, and the library. */
@Serializable data object SlideshowSettingsRoute : PhotoRoute

/** How photos get here, in a drawing and a few words. */
@Serializable data object PhotoGuideRoute : PhotoRoute

/** Sending this device's photos to the player. */
@Serializable data object PhotoUploadRoute : PhotoRoute

/** The tutorials, and the one being done. */
@Serializable data object PhotoTutorialsRoute : PhotoRoute

/** The least width of a photo and of an album in a grid. */
private val PHOTO = 104.dp
internal val ALBUM = 150.dp

/** Which size of a picture to ask for, to show it at [width]. */
@Composable
internal fun thumbSize(width: Dp): Int = if (with(LocalDensity.current) { width.toPx() } > 200) 480 else 240

/**
 * [photo] from the player, as it is turned and cropped in its album; a sign in
 * its place if it is not there. [size]: the longer edge
 * fetched, in pixels. It fills [modifier]'s size, cut to it if [fill].
 */
@Composable
internal fun PhotoImage(photo: Photo?, size: Int, modifier: Modifier = Modifier, fill: Boolean = true, description: String? = null) {
    val ctx = LocalContext.current
    val api = ctx.app.repository.api
    // Around a photo that is shown whole there is nothing.
    Box(if (fill) modifier.background(MaterialTheme.colorScheme.surfaceVariant) else modifier, contentAlignment = Alignment.Center) {
        val tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f)
        if (photo == null || photo.missing || api == null) {
            Icon(if (photo == null) Icons.Filled.Image else Icons.Filled.HideImage, description, Modifier.fillMaxSize(0.5f), tint = tint)
        } else {
            val small = thumbSize(PHOTO)
            AsyncImage(
                // Until a large one is there: the one from the grid.
                model = remember(api, photo, size, small) {
                    ImageRequest.Builder(ctx).data(api.photoUrl(photo, size)).placeholderMemoryCacheKey(api.photoUrl(photo, small)).build()
                },
                contentDescription = description,
                contentScale = if (fill) ContentScale.Crop else ContentScale.Fit,
                error = rememberVectorPainter(Icons.Filled.BrokenImage),
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

/** What a photo is called: its caption, else the file's name. */
internal val Photo.title: String get() = caption?.takeIf { it.isNotBlank() } ?: name

/** When it was taken (by the camera's clock), as this device writes it; null: not known. */
internal val Photo.takenText: String? get() = takenAt(taken)?.let { dateTime(it.atZone(ZoneId.systemDefault()).toEpochSecond()) }

/** The time in [text], `2026-07-12T12:39:10`; null if it is none. */
internal fun takenAt(text: String?): LocalDateTime? = text?.let { runCatching { LocalDateTime.parse(it) }.getOrNull() }

/**
 * A photo as a square in a grid. While some are being chosen, [chosen] says
 * whether this one is; a tick shows it.
 */
@Composable
internal fun PhotoTile(photo: Photo, chosen: Boolean?, onLongClick: () -> Unit, onClick: () -> Unit) {
    val name = remember(photo) { listOfNotNull(photo.title, photo.takenText).joinToString(", ") }
    val frame = if (chosen == true) Modifier.border(3.dp, MaterialTheme.colorScheme.primary, RoundedCornerShape(6.dp)) else Modifier
    Box(
        Modifier.aspectRatio(1f).clip(RoundedCornerShape(6.dp)).then(frame)
            .combinedClickable(onLongClickLabel = stringResource(R.string.photos_choose), onLongClick = onLongClick, onClick = onClick)
            .semantics {
                contentDescription = name
                if (chosen != null) selected = chosen
            },
    ) {
        PhotoImage(photo, thumbSize(PHOTO), Modifier.fillMaxSize())
        Row(Modifier.align(Alignment.BottomEnd).padding(4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            if (photo.changed) Mark(Icons.Filled.Edit, R.string.photo_changed)
            if (photo.missing) Mark(Icons.Filled.HideImage, R.string.photo_missing)
        }
        if (chosen != null) {
            Box(
                Modifier.align(Alignment.TopStart).padding(4.dp).size(24.dp)
                    .background(if (chosen) MaterialTheme.colorScheme.primary else Color.Black.copy(alpha = 0.35f), CircleShape)
                    .border(1.5.dp, Color.White, CircleShape),
                contentAlignment = Alignment.Center,
            ) { if (chosen) Icon(Icons.Filled.Check, null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onPrimary) }
        }
    }
}

/** A sign on a picture, called [text]. */
@Composable
private fun Mark(icon: ImageVector, text: Int) {
    Box(Modifier.size(22.dp).background(Color.Black.copy(alpha = 0.55f), CircleShape), contentAlignment = Alignment.Center) {
        Icon(icon, stringResource(text), Modifier.size(14.dp), tint = Color.White)
    }
}

/** A folder or an album as a tile: its [cover], [name], and a [line] or two about it; [menu] opens with a long press. */
@Composable
internal fun CoverTile(cover: Photo?, name: String, line: String, note: String? = null, menu: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    val state = rememberMenu()
    Column(
        Modifier.clip(MaterialTheme.shapes.small)
            .combinedClickable(onLongClick = if (menu != null) state::show else null, onClick = onClick)
            .padding(4.dp),
    ) {
        if (menu != null) Menu(state, menu)
        PhotoImage(cover, 480, Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(6.dp)))
        Text(name, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
        Text(line, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        note?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.primary, maxLines = 2, overflow = TextOverflow.Ellipsis) }
    }
}

/** What there is to say about an album besides how many photos it has: "3 new, 1 changed"; null: nothing. */
@Composable
internal fun PhotoAlbum.note(): String? = listOfNotNull(
    new.takeIf { it > 0 && ours }?.let { plural(R.plurals.photos_new, it) },
    changed.takeIf { it > 0 }?.let { plural(R.plurals.photos_changed, it) },
    missing.takeIf { it > 0 }?.let { plural(R.plurals.photos_missing, it) },
).joinToString(", ").ifEmpty { null }

/** Photos side by side, at least [PHOTO] wide (or [cell]), with a bar to scroll by. */
@Composable
internal fun PhotoGrid(
    modifier: Modifier = Modifier,
    state: LazyGridState = rememberLazyGridState(),
    cell: Dp = PHOTO,
    label: ((Int) -> String?)? = null,
    content: LazyGridScope.() -> Unit,
) {
    Box(modifier.fillMaxSize()) {
        LazyVerticalGrid(
            GridCells.Adaptive(cell),
            Modifier.fillMaxSize(),
            state,
            contentPadding = PaddingValues(start = 8.dp, end = 8.dp, bottom = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
            content = content,
        )
        FastScrollbar(state, Modifier.align(Alignment.TopEnd), label = label)
    }
}

/** Something in a [PhotoGrid] as wide as the screen. */
internal fun LazyGridScope.wide(key: String, content: @Composable () -> Unit) =
    item(key = key, span = { GridItemSpan(maxLineSpan) }, contentType = key) { content() }

/**
 * [load] whenever the photos change so that [which] it is about; many changes
 * in a row (the player looks through the library, photos arrive) at most
 * once a second.
 */
internal fun PlayerRepository.whenPhotosChange(scope: CoroutineScope, which: (PhotosChange) -> Boolean = { true }, load: () -> Unit) {
    scope.launch {
        photosChanged.filter(which).conflate().collect {
            load()
            delay(1000)
        }
    }
}

/** The [library] of whoever uses this device; [uploads]: the folder in which photos of phones wait for the computers. */
internal data class MyLibrary(val library: PhotoLibrary, val uploads: String?) {
    /** Whether an album of the library can have [files]: photos of it, or on their way to it. (Whose those are, the player knows.) */
    fun canHave(files: List<String>): Boolean = files.all { f ->
        f.startsWith("${library.folder}/") || (uploads != null && f.startsWith("$uploads/"))
    }

    companion object {
        fun of(libraries: List<PhotoLibrary>?, photos: PhotosInfo?): MyLibrary? =
            libraries?.firstOrNull { it.yours }?.let { MyLibrary(it, photos?.uploads) }
    }
}

/** The library whose albums can be changed on this device; null: nobody has said whose device it is, or there is none. */
@Composable
internal fun myLibrary(): MyLibrary? {
    val repo = LocalContext.current.app.repository
    val libraries by repo.photoLibraries.state.collectAsStateWithLifecycle()
    val photos by repo.photos.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { repo.askMyLibrary() }
    return remember(libraries, photos) { MyLibrary.of(libraries.value, photos.value) }
}

/** [myLibrary], asked for if that was not done before. */
internal suspend fun PlayerRepository.askMyLibrary(): MyLibrary? {
    if (photos.state.value.value == null) photos.refresh()
    if (photoLibraries.state.value.value == null) photoLibraries.refresh()
    return MyLibrary.of(photoLibraries.state.value.value, photos.state.value.value)
}

/** Whether a new album is in one's own library or for [everyone]. */
@Composable
internal fun ForWhom(everyone: Boolean, onPick: (Boolean) -> Unit) {
    Column {
        ChoiceRow(stringResource(R.string.photos_album_mine), !everyone, detail = stringResource(R.string.photos_album_mine_text)) { onPick(false) }
        ChoiceRow(stringResource(R.string.photos_for_everyone), everyone, detail = stringResource(R.string.photos_for_everyone_text)) { onPick(true) }
    }
}

/** Asks for the name of a new album, and with a library of one's own ([mine]) whether it is in that: then [onOk] has its name. */
@Composable
internal fun NewAlbumDialog(title: String, mine: MyLibrary?, initial: String = "", onDismiss: () -> Unit, onOk: (title: String, library: String?) -> Unit) {
    var everyone by rememberSaveable { mutableStateOf(false) }
    NameDialog(title, initial, onDismiss = onDismiss, extra = { if (mine != null) ForWhom(everyone) { everyone = it } }) {
        onOk(it, mine?.library?.name.takeIf { !everyone })
    }
}

/** Shows [album] or [folder] (with the folders in it) on the TV, from the photo at [index] or [file] on. */
internal fun PlayerRepository.showOnTv(album: String? = null, folder: String? = null, index: Int? = null, file: String? = null, shuffle: Boolean? = null) =
    startCommand { force -> showPhotos(album, folder, index, file, shuffle, force) }
