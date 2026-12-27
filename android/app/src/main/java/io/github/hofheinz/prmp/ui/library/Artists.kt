package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.grid.itemsIndexed as gridItemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Artist
import io.github.hofheinz.prmp.api.ArtistCandidate
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.LayoutToggle
import io.github.hofheinz.prmp.ui.components.indexLetter
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.rememberMusicBrainzOpener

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

/** The Artists tab: rows or tiles (as the albums), more pages near the end. */
@Composable
fun ArtistsList(artists: Paged<Artist>, loadMore: () -> Unit, retry: () -> Unit, onArtist: (String) -> Unit) {
    val prefs by LocalContext.current.app.settings.state.collectAsStateWithLifecycle()
    val label: (Int) -> String? = { i -> artists.items.getOrNull(i)?.let { indexLetter(it.sortName.ifBlank { it.name }) } }
    val total = artists.total.takeIf { it >= 0 }
    Box(Modifier.fillMaxSize()) {
        when (prefs.albumLayout) {
            LibraryLayout.LIST -> {
                val listState = rememberLazyListState()
                LazyColumn(Modifier.fillMaxSize(), state = listState) {
                    itemsIndexed(artists.items, key = { i, a -> "$i/${a.name}" }) { i, a ->
                        if (i >= artists.items.size - 40) loadMore()
                        ListItem(
                            headlineContent = { Text(a.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            supportingContent = { Text(pluralStringResource(R.plurals.album_count, a.albumCount, a.albumCount)) },
                            leadingContent = { ArtistAvatar(a, 128, Modifier.size(48.dp)) },
                            modifier = Modifier.clickable { onArtist(a.name) },
                        )
                    }
                    item { PagerFooter(artists, retry) }
                }
                FastScrollbar(listState, Modifier.align(Alignment.TopEnd), totalItems = total, label = label)
            }
            LibraryLayout.TILES -> {
                val gridState = rememberLazyGridState()
                LazyVerticalGrid(
                    columns = GridCells.Adaptive(120.dp),
                    contentPadding = PaddingValues(12.dp),
                    modifier = Modifier.fillMaxSize(),
                    state = gridState,
                ) {
                    gridItemsIndexed(artists.items, key = { i, a -> "$i/${a.name}" }) { i, a ->
                        if (i >= artists.items.size - 40) loadMore()
                        Column(
                            Modifier.clip(RoundedCornerShape(8.dp)).clickable { onArtist(a.name) }.padding(8.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            ArtistAvatar(a, 256, Modifier.fillMaxWidth())
                            Text(
                                a.name,
                                style = MaterialTheme.typography.bodyMedium,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                                textAlign = TextAlign.Center,
                                modifier = Modifier.padding(top = 6.dp),
                            )
                            Text(
                                pluralStringResource(R.plurals.album_count, a.albumCount, a.albumCount),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                            )
                        }
                    }
                    item(span = { GridItemSpan(maxLineSpan) }) { PagerFooter(artists, retry) }
                }
                FastScrollbar(gridState, Modifier.align(Alignment.TopEnd), totalItems = total, label = label)
            }
        }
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
    val ui by vm.ui.collectAsStateWithLifecycle()
    val api = LocalContext.current.app.repository.api
    val uri = LocalUriHandler.current
    // Nothing until the player answered (and nothing from older players).
    val info = ui.info ?: return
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
                if (ui.looking) CircularProgressIndicator()
            }
            Spacer(Modifier.width(16.dp))
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                val n = a.albumCount
                Text(pluralStringResource(R.plurals.album_count, n, n), style = MaterialTheme.typography.titleSmall)
                val d = info.download
                when {
                    info.source == "download" && d != null -> {
                        val by = listOfNotNull(d.author, d.license).joinToString(" · ")
                        Text(
                            stringResource(R.string.artist_picture_credit, by.ifEmpty { "?" }),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 4,
                            overflow = TextOverflow.Ellipsis,
                        )
                        d.page?.let { page ->
                            Text(
                                stringResource(R.string.artist_picture_source),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.clickable { runCatching { uri.openUri(page) } },
                            )
                        }
                    }
                    info.source == "folder" -> Text(
                        stringResource(R.string.artist_picture_from_folder),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    d?.state == "none" -> Text(
                        stringResource(R.string.artist_picture_none),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

/** Pictures to choose from (found by the player, which keeps small copies). */
@Composable
private fun ChooseArtistPicture(vm: ArtistViewModel) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    if (!ui.choosing) return
    val api = LocalContext.current.app.repository.api
    val list = ui.candidates
    AlertDialog(
        onDismissRequest = vm::closeChoice,
        title = { Text(stringResource(R.string.artist_picture_choose)) },
        text = {
            when {
                list == null -> Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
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
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ArtistScreen(onBack: () -> Unit, onAlbum: (String) -> Unit) {
    val vm: ArtistViewModel = viewModel()
    val albums by vm.albums.collectAsStateWithLifecycle()
    val ui by vm.ui.collectAsStateWithLifecycle()
    val openMb = rememberMusicBrainzOpener()
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    val mbid = albums.items.firstNotNullOfOrNull { it.albumartistMbid?.takeIf { m -> !m.contains(';') } }
    var menu by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(vm.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("music")
                LayoutToggle(prefs.albumLayout) { l -> settings.update { it.copy(albumLayout = l) } }
                if (mbid != null) {
                    IconButton(onClick = { openMb(MbKind.ARTIST, mbid) }) { Icon(Icons.Filled.Info, stringResource(R.string.mb_open_artist)) }
                }
                // Players that keep pictures of artists answered.
                if (ui.info != null) {
                    Box {
                        IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            val downloaded = ui.info?.source == "download"
                            if (!downloaded) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.artist_picture_lookup)) },
                                    enabled = !ui.looking,
                                    onClick = { menu = false; vm.lookup() },
                                )
                            }
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.artist_picture_choose)) },
                                enabled = !ui.looking,
                                onClick = { menu = false; vm.choose() },
                            )
                            if (downloaded) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.artist_picture_remove)) },
                                    onClick = { menu = false; vm.removePicture() },
                                )
                            }
                        }
                    }
                }
            },
        )
        AlbumGrid(albums, vm::more, vm::retry, onAlbum, showArtist = false, header = { ArtistHeader(vm) })
    }
    ChooseArtistPicture(vm)
}
