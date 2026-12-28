package io.github.hofheinz.prmp.ui.photos

import android.app.Application
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.RotateLeft
import androidx.compose.material.icons.automirrored.filled.RotateRight
import androidx.compose.material.icons.filled.RestartAlt
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Photo
import io.github.hofheinz.prmp.api.PhotoAlbumDetail
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceChips
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.rememberLeaving
import kotlinx.coroutines.launch

/** How the route's photo is shown in its album, while that is changed. */
class PhotoEditViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val album: String = handle["album"] ?: ""
    private val index: Int = handle["index"] ?: 0

    /** Loaded once: what is saved is about the album as it was then, which its version makes sure of. */
    val detail = Loader(repo, viewModelScope) { photoAlbum(album) }

    /** As changed so far; null: not yet. */
    internal var edit by mutableStateOf<PhotoEdit?>(null)

    init {
        detail.load()
    }

    fun photo(d: PhotoAlbumDetail): Photo? = d.photos.getOrNull(index)

    /** Sends what is new; for a photo that has another size than before ([Photo.changed]) all of it, which settles that. */
    internal fun save(d: PhotoAlbumDetail, before: PhotoEdit, now: PhotoEdit, onSaved: () -> Unit) {
        val all = photo(d)?.changed == true
        viewModelScope.launch {
            val ok = repo.exec {
                editPhoto(
                    album,
                    index,
                    now.rotate.takeIf { all || it != before.rotate },
                    now.crop.toList().takeIf { all || it != before.crop.toList() || now.rotate != before.rotate },
                    now.caption.trim().takeIf { it != before.caption.trim() },
                    d.album.version,
                )
            }
            if (ok) onSaved()
        }
    }
}

/** Turn and crop a photo of an album, and give it a caption: for this album only, the photo itself stays as it is. */
@Composable
fun PhotoEditScreen(onBack: () -> Unit) {
    val vm: PhotoEditViewModel = viewModel()
    val state by vm.detail.state.collectAsStateWithLifecycle()
    LaunchedEffect(state.gone) { if (state.gone) onBack() }
    val d = state.value
    val p = d?.let(vm::photo)
    if (d == null || p == null || p.missing) {
        Column(Modifier.fillMaxSize()) {
            AppBar(stringResource(R.string.action_edit), onBack, help = "photos")
            LoadBox(state, vm.detail::retry) { EmptyText(stringResource(R.string.photo_missing_text)) }
        }
        return
    }
    val before = PhotoEdit.of(p)
    val now = vm.edit ?: before
    val aspect = (p.width ?: 3).toFloat() / (p.height ?: 2).coerceAtLeast(1)
    val changed = now.differs(before)
    val save = { vm.save(d, before, now, onBack) }
    val leave = rememberLeaving(changed, onSave = save, onBack = onBack)
    Column(Modifier.fillMaxSize().imePadding()) {
        AppBar(stringResource(R.string.action_edit), leave, help = "photos", subtitle = p.name) {
            TextButton(onClick = { if (changed || p.changed) save() else onBack() }) { Text(stringResource(R.string.action_save)) }
            MoreMenu {
                MenuItem(R.string.photo_reset, Icons.Filled.RestartAlt, enabled = now.rotate != 0 || !now.crop.whole) {
                    vm.edit = PhotoEdit(caption = now.caption)
                }
            }
        }
        CropPicture(p, now, aspect, Modifier.weight(1f).fillMaxWidth()) { vm.edit = now.copy(crop = it) }
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { vm.edit = now.turned(false, aspect) }) { Icon(Icons.AutoMirrored.Filled.RotateLeft, stringResource(R.string.photo_turn_left)) }
            IconButton(onClick = { vm.edit = now.turned(true, aspect) }) { Icon(Icons.AutoMirrored.Filled.RotateRight, stringResource(R.string.photo_turn_right)) }
            ChoiceChips(
                CropShape.entries,
                now.shape,
                {
                    stringResource(
                        when (it) {
                            CropShape.FREE -> R.string.crop_free
                            CropShape.WIDE -> R.string.crop_wide
                            CropShape.ORIGINAL -> R.string.crop_original
                        },
                    )
                },
                inset = false,
            ) { vm.edit = now.shaped(it, aspect) }
        }
        OutlinedTextField(
            value = now.caption,
            onValueChange = { vm.edit = now.copy(caption = it.take(500)) },
            label = { Text(stringResource(R.string.photo_caption)) },
            maxLines = 3,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        )
        Hint(stringResource(if (p.changed) R.string.photo_changed_text else R.string.photo_edit_hint))
    }
}

/** The photo, turned as [edit] says, with a frame around what is shown of it; [onCrop] while the frame is dragged. */
@Composable
private fun CropPicture(photo: Photo, edit: PhotoEdit, aspect: Float, modifier: Modifier, onCrop: (Crop) -> Unit) {
    val latest by rememberUpdatedState(edit)
    val crop by rememberUpdatedState(onCrop)
    val turned = edit.turnedAspect(aspect)
    val what = stringResource(R.string.photo_crop_frame)
    BoxWithConstraints(modifier.padding(GRIP / 2), contentAlignment = Alignment.Center) {
        val width = minOf(maxWidth, maxHeight * turned)
        val height = width / turned
        Box(Modifier.size(width, height), contentAlignment = Alignment.Center) {
            // The picture as it is in the library, turned here: that follows the button at once.
            val sideways = edit.rotate % 180 != 0
            PhotoImage(
                photo.copy(rotate = 0, crop = null),
                1080,
                Modifier.requiredSize(if (sideways) height else width, if (sideways) width else height).graphicsLayer { rotationZ = edit.rotate.toFloat() },
                fill = false,
                description = photo.title,
            )
            Canvas(
                Modifier.fillMaxSize().semantics { contentDescription = what }.pointerInput(turned) {
                    var grip: CropGrip? = null
                    var from = Crop.WHOLE
                    var moved = Offset.Zero
                    detectDragGestures(
                        onDragStart = { at ->
                            from = latest.crop
                            moved = Offset.Zero
                            grip = CropGrip.at(from, at.x / size.width, at.y / size.height, GRIP.toPx() / size.width, GRIP.toPx() / size.height)
                        },
                    ) { change, by ->
                        val g = grip ?: return@detectDragGestures
                        change.consume()
                        moved += by
                        crop(from.dragged(g, moved.x / size.width, moved.y / size.height, latest.ratio(aspect)))
                    }
                },
            ) { frame(edit.crop) }
        }
    }
}

/** How far from an edge of the frame a finger may be to take it. */
private val GRIP = 32.dp

private fun DrawScope.frame(c: Crop) {
    val r = Rect(c.left * size.width, c.top * size.height, c.right * size.width, c.bottom * size.height)
    val dim = Color.Black.copy(alpha = 0.6f)
    drawRect(dim, Offset.Zero, Size(size.width, r.top))
    drawRect(dim, Offset(0f, r.bottom), Size(size.width, size.height - r.bottom))
    drawRect(dim, Offset(0f, r.top), Size(r.left, r.height))
    drawRect(dim, Offset(r.right, r.top), Size(size.width - r.right, r.height))
    val thin = 1.dp.toPx()
    val line = Color.White.copy(alpha = 0.5f)
    for (i in 1..2) {
        val x = r.left + r.width * i / 3
        val y = r.top + r.height * i / 3
        drawLine(line, Offset(x, r.top), Offset(x, r.bottom), thin)
        drawLine(line, Offset(r.left, y), Offset(r.right, y), thin)
    }
    // A dark line around the white one: it is seen on any photo.
    drawRect(Color.Black, r.topLeft, r.size, style = Stroke(4.dp.toPx()))
    drawRect(Color.White, r.topLeft, r.size, style = Stroke(2.dp.toPx()))
    val dot = 7.dp.toPx()
    for (x in listOf(r.left, r.center.x, r.right)) for (y in listOf(r.top, r.center.y, r.bottom)) {
        if (x == r.center.x && y == r.center.y) continue
        drawCircle(Color.Black, dot + thin, Offset(x, y))
        drawCircle(Color.White, dot, Offset(x, y))
    }
}
