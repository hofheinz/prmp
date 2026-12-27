package io.github.hofheinz.prmp.ui.info

import android.app.Application
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.OpenInNew
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Queue
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.api.TrackDetail
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.components.LinkText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.label
import io.github.hofheinz.prmp.ui.date
import io.github.hofheinz.prmp.ui.enqueue
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.holds
import io.github.hofheinz.prmp.ui.playNow
import io.github.hofheinz.prmp.ui.rememberMusicBrainzOpener
import io.github.hofheinz.prmp.ui.smart.Reasons
import io.github.hofheinz.prmp.ui.smart.SmartExplanation
import io.github.hofheinz.prmp.ui.smart.signed
import io.github.hofheinz.prmp.ui.toggleFavorite
import io.github.hofheinz.prmp.ui.videos.title
import kotlinx.coroutines.launch

/** Loads the track of the route's [id] with its tags, again when the library changes. */
class TrackInfoViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val id: Long = handle["id"] ?: 0L
    val detail = Loader(repo, viewModelScope) { track(id) }

    init {
        detail.load()
        viewModelScope.launch { repo.libraryChanged.collect { detail.load() } }
    }
}

/** The MusicBrainz pages for the IDs [t] is tagged with. */
private fun mbLinks(t: Track): List<Pair<MbKind, String>> = listOf(
    MbKind.RECORDING to t.recordingMbid,
    MbKind.RELEASE to t.releaseMbid,
    MbKind.RELEASE_GROUP to t.releaseGroupMbid,
    MbKind.ARTIST to t.artistMbid,
).mapNotNull { (kind, id) -> id?.let { kind to it } }

/** All tags of a track and its file (route [io.github.hofheinz.prmp.ui.TrackInfoRoute]). */
@Composable
fun TrackInfoScreen(onBack: () -> Unit) {
    val vm: TrackInfoViewModel = viewModel()
    val state by vm.detail.state.collectAsStateWithLifecycle()
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.info_title), onBack, help = "track-info")
        LoadBox(state, vm.detail::retry) { d -> ContentColumn { TrackInfo(d) } }
    }
}

@Composable
private fun TrackInfo(d: TrackDetail) {
    val openMb = rememberMusicBrainzOpener()
    val inApp = LocalContext.current.app.settings.state.collectAsStateWithLifecycle().value.onlineMetadata
    val t = d.track
    val mb = remember(t) { mbLinks(t) }
    ScrollList {
        item { Heading(t) }
        item { Actions(t) }
        item(key = "smart") {
            SmartExplanation(t.id) { scored ->
                SectionTitle(stringResource(R.string.smart_title))
                Text(
                    stringResource(R.string.smart_score, signed(scored.score)),
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(horizontal = 16.dp),
                )
                Reasons(scored, Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
            }
        }
        if (mb.isNotEmpty()) {
            item { SectionTitle(stringResource(R.string.info_musicbrainz)) }
            items(mb) { (kind, id) ->
                ListItem(
                    headlineContent = { Text(stringResource(kind.label())) },
                    supportingContent = { Text(id, fontFamily = FontFamily.Monospace, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    trailingContent = { Icon(if (inApp) Icons.AutoMirrored.Filled.KeyboardArrowRight else Icons.AutoMirrored.Filled.OpenInNew, null) },
                    modifier = Modifier.clickable { openMb(kind, id) },
                )
            }
        }
        item { SectionTitle(stringResource(R.string.info_tags)) }
        items(d.tags) { Fact(it.getOrNull(0).orEmpty(), it.getOrNull(1).orEmpty()) }
        item { Fact(stringResource(R.string.info_file), t.path, FontFamily.Monospace) }
        t.format?.let { item { Fact(stringResource(R.string.info_format), formatName(it)) } }
    }
}

/** The cover, and what the track is. */
@Composable
private fun Heading(t: Track) {
    val nav = LocalNavigator.current
    Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        Cover(t.albumId, 512, Modifier.size(140.dp), corner = 8.dp)
        Column(Modifier.weight(1f)) {
            Text(t.title, style = MaterialTheme.typography.titleLarge)
            LinkText(t.artist, MaterialTheme.typography.titleMedium, onClick = t.albumartist.ifEmpty { null }?.let { { nav.artist(it) } })
            LinkText(t.album, MaterialTheme.typography.bodyLarge, onClick = t.albumId.ifEmpty { null }?.let { { nav.album(it) } })
            Text(
                listOfNotNull(
                    t.date?.take(4),
                    t.genre,
                    t.trackNo?.let { n -> if (t.discNo != null && t.discNo > 1) "${t.discNo}-$n" else "#$n" },
                    formatDuration(t.durationMs),
                ).joinToString(" · "),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** What can be done with the track. */
@Composable
private fun Actions(t: Track) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val favs by repo.favorites.collectAsStateWithLifecycle()
    FlowRow(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Chip(R.string.action_play_now, Icons.Filled.PlayArrow) { repo.playNow(listOf(t.id)) }
        Chip(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay) { repo.enqueue(listOf(t.id), AddMode.NEXT) }
        Chip(R.string.action_add_to_queue, Icons.Filled.Queue) { repo.enqueue(listOf(t.id), AddMode.END) }
        Chip(R.string.action_add_to_playlist, Icons.AutoMirrored.Filled.PlaylistAdd) { nav.addToPlaylist(PlaylistSource(tracks = listOf(t.id))) }
        if (favs != null) {
            val on = favs.holds(FavKind.TRACK, t.favoriteKey)
            Chip(
                if (on) R.string.action_unfavorite else R.string.action_favorite,
                if (on) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
            ) { repo.toggleFavorite(t) }
        }
        Chip(R.string.action_lyrics, Icons.Filled.Lyrics) { nav.lyrics(t.id) }
    }
}

/** One thing known of a track or a page: its [name] above, and the [value], which can be copied. */
@Composable
internal fun Fact(name: String, value: String, font: FontFamily? = null) = ListItem(
    overlineContent = { Text(name) },
    headlineContent = { SelectionContainer { Text(value, fontFamily = font) } },
)

private fun formatName(f: String) = when (f) {
    "opus" -> "Opus"
    "vorbis" -> "Ogg Vorbis"
    "flac" -> "FLAC"
    "mp3" -> "MP3"
    "aac" -> "AAC"
    "aax" -> "Audible (AAX)"
    else -> f
}

@Composable
private fun Chip(label: Int, icon: ImageVector, onClick: () -> Unit) {
    AssistChip(onClick = onClick, label = { Text(stringResource(label)) }, leadingIcon = { Icon(icon, null, Modifier.size(18.dp)) })
}
