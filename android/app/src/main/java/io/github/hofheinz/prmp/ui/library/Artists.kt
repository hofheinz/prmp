package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.ImageSearch
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Artist
import io.github.hofheinz.prmp.api.ArtistCandidate
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.ArtistItems
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.LayoutToggle
import io.github.hofheinz.prmp.ui.components.LinkText
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.openUrl
import io.github.hofheinz.prmp.ui.plural

/**
 * A picture from the player (an artist's, or a picture to choose from),
 * with [placeholder] while loading or if there is none.
 */
@Composable
private fun PlayerImage(url: String?, modifier: Modifier, placeholder: @Composable (Modifier) -> Unit) {
    if (url == null) {
        placeholder(modifier)
        return
    }
    SubcomposeAsyncImage(
        model = url,
        contentDescription = null,
        contentScale = ContentScale.Crop,
        modifier = modifier,
        loading = { placeholder(Modifier.fillMaxSize()) },
        error = { placeholder(Modifier.fillMaxSize()) },
    )
}

@Composable
private fun PersonPlaceholder(modifier: Modifier) {
    Box(modifier.background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
        Icon(
            Icons.Filled.Person,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
            modifier = Modifier.fillMaxSize().padding(10.dp),
        )
    }
}

/**
 * The artist's picture, round: its own if it has one, else the cover of
 * its newest album, else a placeholder. [size]: the thumbnail asked for.
 */
@Composable
fun ArtistAvatar(a: Artist, size: Int, modifier: Modifier = Modifier) {
    val api = LocalContext.current.app.repository.api
    val m = modifier.aspectRatio(1f).clip(CircleShape)
    when {
        a.hasImage && api != null -> PlayerImage(api.artistImageUrl(a.name, size, a.imageVersion), m) { PersonPlaceholder(it) }
        a.covers.isNotEmpty() -> Cover(a.covers.first(), size, m, corner = 0.dp)
        else -> PersonPlaceholder(m)
    }
}

/** Up to four album covers in a square: 2×2 with four, else the first. */
@Composable
private fun CoverCollage(covers: List<String>, modifier: Modifier, shape: Shape) {
    val m = modifier.aspectRatio(1f).clip(shape)
    if (covers.size < 4) {
        Cover(covers.firstOrNull(), 512, m, corner = 0.dp)
        return
    }
    Column(m) {
        for (row in 0..1) {
            Row(Modifier.weight(1f)) {
                for (col in 0..1) Cover(covers[row * 2 + col], 256, Modifier.weight(1f), corner = 0.dp)
            }
        }
    }
}

/**
 * Above the artist's albums: the backdrop (fanart) if there is one, the
 * picture (round; without one the album covers, square) and, for a
 * downloaded picture, its author, licence and page.
 */
@Composable
private fun ArtistHeader(vm: ArtistViewModel) {
    val loaded by vm.info.collectAsStateWithLifecycle()
    val picture by vm.picture.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val api = ctx.app.repository.api
    val info = loaded.value ?: return
    val a = info.artist
    Column(Modifier.fillMaxWidth()) {
        if (a.hasFanart && api != null) {
            PlayerImage(api.artistImageUrl(a.name, 1024, a.imageVersion, fanart = true), Modifier.fillMaxWidth().aspectRatio(16f / 9f)) {
                Box(it.background(MaterialTheme.colorScheme.surfaceVariant))
            }
        }
        Row(Modifier.fillMaxWidth().padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(128.dp), contentAlignment = Alignment.Center) {
                when {
                    a.hasImage && api != null -> PlayerImage(api.artistImageUrl(a.name, 512, a.imageVersion), Modifier.fillMaxSize().clip(CircleShape)) {
                        PersonPlaceholder(it)
                    }
                    a.covers.isNotEmpty() -> CoverCollage(a.covers, Modifier.fillMaxSize(), RoundedCornerShape(8.dp))
                    else -> PersonPlaceholder(Modifier.fillMaxSize().clip(CircleShape))
                }
                if (picture.looking) CircularProgressIndicator()
            }
            Spacer(Modifier.width(16.dp))
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(plural(R.plurals.count_albums, a.albumCount), style = MaterialTheme.typography.titleSmall)
                val d = info.download
                when {
                    info.source == "download" && d != null -> {
                        val by = listOfNotNull(d.author, d.license).joinToString(" · ")
                        Note(stringResource(R.string.artist_picture_credit, by.ifEmpty { "?" }))
                        val small = MaterialTheme.typography.bodySmall
                        d.page?.let { LinkText(stringResource(R.string.artist_picture_source), small) { openUrl(ctx, it) } }
                        d.licenseUrl?.let { LinkText(stringResource(R.string.artist_picture_license), small) { openUrl(ctx, it) } }
                    }
                    info.source == "folder" -> Note(stringResource(R.string.artist_picture_from_folder))
                    d?.state == "none" -> Note(stringResource(R.string.artist_picture_none))
                }
            }
        }
    }
}

@Composable
private fun Note(text: String) =
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 4, overflow = TextOverflow.Ellipsis)

/** Pictures to choose from (found by the player, which keeps small copies). */
@Composable
private fun ChooseArtistPicture(vm: ArtistViewModel) {
    val ui by vm.picture.collectAsStateWithLifecycle()
    if (!ui.choosing) return
    val api = LocalContext.current.app.repository.api
    val list = ui.candidates
    AlertDialog(
        onDismissRequest = vm::closeChoice,
        title = { Text(stringResource(R.string.artist_picture_choose)) },
        text = {
            when {
                list == null -> Loading()
                list.isEmpty() -> Text(stringResource(R.string.artist_picture_none))
                else -> LazyColumn(Modifier.heightIn(max = 480.dp)) {
                    items(list, key = { "${it.mbid}/${it.file}" }) { c: ArtistCandidate ->
                        ListItem(
                            leadingContent = {
                                PlayerImage(api?.artistPreviewUrl(c.file), Modifier.size(64.dp).clip(RoundedCornerShape(6.dp))) { PersonPlaceholder(it) }
                            },
                            headlineContent = {
                                Text(
                                    listOfNotNull(c.artist, c.disambiguation).joinToString(" · "),
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            },
                            supportingContent = {
                                Text(
                                    listOfNotNull(c.author, c.license).joinToString(" · "),
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            },
                            modifier = Modifier.clickable { vm.lookup(c.mbid, c.file) },
                        )
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = vm::closeChoice) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** One album artist: picture and albums. */
@Composable
fun ArtistScreen(onBack: () -> Unit) {
    val vm: ArtistViewModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    val picture by vm.picture.collectAsStateWithLifecycle()
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    Column(Modifier.fillMaxSize()) {
        AppBar(vm.name, onBack, help = "music") {
            LayoutToggle(prefs.albumLayout) { l -> settings.update { it.copy(albumLayout = l) } }
            info.value?.let { i ->
                MoreMenu {
                    ArtistItems(i.artist)
                    HorizontalDivider()
                    val downloaded = i.source == "download"
                    if (!downloaded) MenuItem(R.string.artist_picture_lookup, Icons.Filled.ImageSearch, enabled = !picture.looking) { vm.lookup() }
                    MenuItem(R.string.artist_picture_choose, Icons.Filled.PhotoLibrary, enabled = !picture.looking, onClick = vm::choose)
                    if (downloaded) MenuItem(R.string.artist_picture_remove, Icons.Filled.Delete, onClick = vm::removePicture)
                }
            }
        }
        AlbumList(vm.albums, showArtist = false) { ArtistHeader(vm) }
    }
    ChooseArtistPicture(vm)
}
