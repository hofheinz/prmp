package io.github.hofheinz.prmp.ui.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.OpenInNew
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Album
import io.github.hofheinz.prmp.api.AlbumDetail
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.ui.AlbumItems
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.TrackRow
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.HeartButton
import io.github.hofheinz.prmp.ui.components.LinkText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.holds
import io.github.hofheinz.prmp.ui.plural
import io.github.hofheinz.prmp.ui.rememberMusicBrainzOpener
import io.github.hofheinz.prmp.ui.videos.discCount
import io.github.hofheinz.prmp.ui.videos.title

/** One album (route [io.github.hofheinz.prmp.ui.AlbumRoute]): cover, details and tracks. */
@Composable
fun AlbumScreen(onBack: () -> Unit) {
    val vm: AlbumViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    Column(Modifier.fillMaxSize()) {
        AppBar(state.value?.album?.title.orEmpty(), onBack, help = "music")
        LoadBox(state, vm::retry) { detail ->
            BoxWithConstraints(Modifier.fillMaxSize()) {
                val width = maxWidth
                if (width >= 840.dp) {
                    // Wide screens: cover and details on the left, tracks on the right.
                    Row(Modifier.fillMaxSize()) {
                        Column(
                            Modifier.width(minOf(width * 0.4f, 420.dp)).fillMaxHeight().verticalScroll(rememberScrollState()).padding(24.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Cover(detail.album.id, 1024, Modifier.fillMaxWidth(), corner = 12.dp)
                            Spacer(Modifier.height(12.dp))
                            AlbumFacts(detail.album, vm)
                        }
                        ScrollList(modifier = Modifier.weight(1f), contentPadding = PaddingValues(vertical = 12.dp)) { tracks(detail, vm::play) }
                    }
                } else {
                    ScrollList {
                        item(key = "album") {
                            Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                                Cover(detail.album.id, 512, Modifier.size(160.dp), corner = 8.dp)
                                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) { AlbumFacts(detail.album, vm) }
                            }
                        }
                        tracks(detail, vm::play)
                    }
                }
            }
        }
    }
}

/** What the album is and what to do with it, beside or below its cover. */
@Composable
private fun AlbumFacts(a: Album, vm: AlbumViewModel) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val favs by repo.favorites.collectAsStateWithLifecycle()
    val openMb = rememberMusicBrainzOpener()
    Text(a.title, style = MaterialTheme.typography.titleLarge)
    LinkText(a.albumartist, MaterialTheme.typography.titleMedium) { nav.artist(a.albumartist) }
    Text(
        listOfNotNull(a.year, plural(R.plurals.count_tracks, a.trackCount), formatDuration(a.durationMs)).joinToString(" · "),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    FlowRow(Modifier.padding(top = 8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
        Button(onClick = { vm.play() }, Modifier.padding(end = 8.dp)) {
            Icon(Icons.Filled.PlayArrow, null)
            Text(stringResource(R.string.action_play), Modifier.padding(start = 4.dp))
        }
        IconButton(onClick = vm::shuffle) { Icon(Icons.Filled.Shuffle, stringResource(R.string.action_shuffle_play)) }
        if (favs != null) {
            val on = favs.holds(FavKind.ALBUM, a.favoriteKey)
            HeartButton(on) { repo.setFavorite(FavKind.ALBUM, a.id, a.favoriteKey, !on) }
        }
        MoreMenu { AlbumItems(a) }
    }
    a.releaseMbid?.let { mbid ->
        TextButton(onClick = { openMb(MbKind.RELEASE, mbid) }) {
            Icon(Icons.AutoMirrored.Filled.OpenInNew, null, Modifier.size(18.dp))
            Text(stringResource(R.string.mb_open_release), Modifier.padding(start = 4.dp))
        }
    }
}

private fun LazyListScope.tracks(d: AlbumDetail, play: (Int) -> Unit) {
    itemsIndexed(d.tracks, key = { _, t -> t.id }) { i, t ->
        if (d.album.discCount > 1 && (i == 0 || d.tracks[i - 1].discNo != t.discNo)) {
            SectionTitle(stringResource(R.string.disc_n, t.discNo ?: 1))
        }
        TrackRow(
            t,
            onPlayFromHere = { play(i) },
            number = t.trackNo?.toString().orEmpty(),
            supporting = t.artist.takeIf { it != d.album.albumartist },
        )
    }
}
