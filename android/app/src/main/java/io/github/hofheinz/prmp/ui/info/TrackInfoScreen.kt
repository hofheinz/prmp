package io.github.hofheinz.prmp.ui.info

import android.app.Application
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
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
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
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
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.smart.Reasons
import io.github.hofheinz.prmp.ui.smart.SmartExplanation
import io.github.hofheinz.prmp.ui.smart.signed
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.TrackDetail
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.rememberMusicBrainzOpener
import io.github.hofheinz.prmp.ui.PlaylistSource
import io.github.hofheinz.prmp.ui.components.Cover
import io.github.hofheinz.prmp.ui.enqueue
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.playNow
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** The track info screen: the track with all its tags, or an error. */
data class TrackInfoUi(val detail: TrackDetail? = null, val error: String? = null)

/** Loads the track of the route's [id] with its tags. */
class TrackInfoViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val id: Long = handle["id"] ?: 0L
    private val _state = MutableStateFlow(TrackInfoUi())
    val state: StateFlow<TrackInfoUi> = _state.asStateFlow()

    init {
        load()
    }

    fun load() {
        viewModelScope.launch {
            _state.value = try {
                TrackInfoUi(repo.api!!.track(id))
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                TrackInfoUi(error = e.message ?: e.toString())
            }
        }
    }
}

/** MusicBrainz pages for the IDs a track is tagged with. */
private data class MbLink(val label: Int, val kind: MbKind, val id: String)

/** All tags of a track and its file (route [io.github.hofheinz.prmp.ui.TrackInfoRoute]). */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun TrackInfoScreen(onBack: () -> Unit) {
    val vm: TrackInfoViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val nav = LocalNavigator.current
    val favs by repo.favorites.collectAsStateWithLifecycle()
    val next = stringResource(R.string.msg_play_next)
    val added = stringResource(R.string.msg_added)

    val openMb = rememberMusicBrainzOpener()
    val inApp = ctx.app.settings.state.collectAsStateWithLifecycle().value.onlineMetadata

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.info_title)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("track-info") },
        )
        val d = state.detail
        when {
            state.error != null -> Column(Modifier.padding(24.dp)) {
                Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                Button(onClick = vm::load) { Text(stringResource(R.string.action_retry)) }
            }
            d == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            else -> {
                val t = d.track
                val fav = favs?.keys?.contains("track:${t.favoriteKey}") == true
                val mb = listOfNotNull(
                    t.recordingMbid?.let { MbLink(R.string.mb_recording, MbKind.RECORDING, it) },
                    t.releaseMbid?.let { MbLink(R.string.mb_release, MbKind.RELEASE, it) },
                    t.releaseGroupMbid?.let { MbLink(R.string.mb_release_group, MbKind.RELEASE_GROUP, it) },
                    t.artistMbid?.let { MbLink(R.string.mb_artist, MbKind.ARTIST, it) },
                )
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                LazyColumn(Modifier.widthIn(max = 840.dp).fillMaxSize()) {
                    item {
                        Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                            Cover(t.albumId, 512, Modifier.size(140.dp), corner = 8.dp)
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text(t.title, style = MaterialTheme.typography.titleLarge)
                                Text(
                                    t.artist,
                                    style = MaterialTheme.typography.titleMedium,
                                    color = MaterialTheme.colorScheme.primary,
                                    modifier = Modifier.clickable(enabled = t.albumartist.isNotEmpty()) { nav.artist(t.albumartist) },
                                )
                                Text(
                                    t.album,
                                    style = MaterialTheme.typography.bodyLarge,
                                    modifier = Modifier.clickable(enabled = t.albumId.isNotEmpty()) { nav.album(t.albumId) },
                                )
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
                    item {
                        FlowRow(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Chip(R.string.action_play_now, Icons.Filled.PlayArrow) { repo.playNow(listOf(t.id)) }
                            Chip(R.string.action_play_next, Icons.AutoMirrored.Filled.PlaylistPlay) { repo.enqueue(listOf(t.id), AddMode.NEXT, next) }
                            Chip(R.string.action_add_to_queue, Icons.Filled.Queue) { repo.enqueue(listOf(t.id), AddMode.END, added) }
                            Chip(R.string.action_add_to_playlist, Icons.AutoMirrored.Filled.PlaylistAdd) { nav.addToPlaylist(PlaylistSource(tracks = listOf(t.id))) }
                            Chip(R.string.action_lyrics, Icons.Filled.Lyrics) { nav.lyrics(t.id) }
                            if (favs != null) {
                                Chip(
                                    if (fav) R.string.action_unfavorite else R.string.action_favorite,
                                    if (fav) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                                ) { repo.setFavorite(FavKind.TRACK, t.id.toString(), t.favoriteKey, !fav) }
                            }
                        }
                    }
                    if (repo.status.value?.status?.server?.capabilities?.contains("catalog") == true) {
                        item(key = "smart") {
                            SmartExplanation(t.id) { scored ->
                                Header(R.string.smart_title)
                                Text(
                                    stringResource(R.string.smart_score, signed(scored.score)),
                                    style = MaterialTheme.typography.bodyMedium,
                                    modifier = Modifier.padding(horizontal = 16.dp),
                                )
                                Reasons(scored, Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
                            }
                        }
                    }
                    if (mb.isNotEmpty()) {
                        item { Header(R.string.info_musicbrainz) }
                        items(mb) { l ->
                            ListItem(
                                headlineContent = { Text(stringResource(l.label)) },
                                supportingContent = { Text(l.id, fontFamily = FontFamily.Monospace, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                trailingContent = { Icon(if (inApp) Icons.AutoMirrored.Filled.KeyboardArrowRight else Icons.AutoMirrored.Filled.OpenInNew, null) },
                                modifier = Modifier.clickable { openMb(l.kind, l.id) },
                            )
                        }
                    }
                    item { Header(R.string.info_tags) }
                    items(d.tags) { kv ->
                        ListItem(
                            overlineContent = { Text(kv.getOrNull(0).orEmpty()) },
                            headlineContent = { SelectionContainer { Text(kv.getOrNull(1).orEmpty()) } },
                        )
                    }
                    item {
                        ListItem(
                            overlineContent = { Text(stringResource(R.string.info_file)) },
                            headlineContent = { SelectionContainer { Text(t.path, fontFamily = FontFamily.Monospace) } },
                        )
                    }
                    t.format?.let { f ->
                        item {
                            ListItem(
                                overlineContent = { Text(stringResource(R.string.info_format)) },
                                headlineContent = { Text(formatName(f)) },
                            )
                        }
                    }
                }
                }
            }
        }
    }
}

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
private fun Header(text: Int) {
    Text(
        stringResource(text),
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, top = 20.dp, bottom = 4.dp),
    )
}

@Composable
private fun Chip(label: Int, icon: ImageVector, onClick: () -> Unit) {
    AssistChip(onClick = onClick, label = { Text(stringResource(label)) }, leadingIcon = { Icon(icon, null, Modifier.size(18.dp)) })
}
