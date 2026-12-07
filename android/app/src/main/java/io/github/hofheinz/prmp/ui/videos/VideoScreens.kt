package io.github.hofheinz.prmp.ui.videos

import android.content.Intent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Sort
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Replay
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.api.Video
import io.github.hofheinz.prmp.api.VideoDetails
import io.github.hofheinz.prmp.ui.components.Poster
import io.github.hofheinz.prmp.ui.formatDuration

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VideosScreen(onVideo: (Long) -> Unit, onSeries: (String) -> Unit = {}, header: @Composable () -> Unit = {}) {
    val vm: VideosViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val sort by vm.sort.collectAsStateWithLifecycle()
    var sortMenu by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.nav_videos)) },
            actions = {
                HelpAction("videos")
                if (state.scanning) CircularProgressIndicator(Modifier.size(24.dp).padding(2.dp), strokeWidth = 2.dp)
                IconButton(onClick = vm::rescan, enabled = !state.scanning) { Icon(Icons.Filled.Refresh, stringResource(R.string.action_rescan)) }
                Box {
                    IconButton(onClick = { sortMenu = true }) { Icon(Icons.AutoMirrored.Filled.Sort, stringResource(R.string.action_sort)) }
                    DropdownMenu(expanded = sortMenu, onDismissRequest = { sortMenu = false }) {
                        for ((key, label) in listOf("title" to R.string.sort_title, "added" to R.string.sort_added, "year" to R.string.sort_year)) {
                            DropdownMenuItem(
                                text = { Text(stringResource(label)) },
                                leadingIcon = { if (key == sort) Icon(Icons.Filled.CheckCircle, null) },
                                onClick = {
                                    sortMenu = false
                                    vm.setSort(key)
                                },
                            )
                        }
                    }
                }
            },
        )
        header()
        when {
            state.error != null && state.videos.isEmpty() -> Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                Button(onClick = { vm.load() }) { Text(stringResource(R.string.action_retry)) }
            }
            state.loading && state.videos.isEmpty() -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            state.videos.isEmpty() -> Text(
                stringResource(R.string.videos_empty),
                modifier = Modifier.padding(24.dp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            else -> LazyVerticalGrid(
                columns = GridCells.Adaptive(132.dp),
                contentPadding = PaddingValues(12.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
                modifier = Modifier.fillMaxSize(),
            ) {
                items(groupVideos(state.videos), key = { it.key }) { e ->
                    when (e) {
                        is VideoEntry.Single -> VideoCard(e.video) { onVideo(e.video.id) }
                        is VideoEntry.Series -> SeriesCard(e) { if (e.discs.size == 1) onVideo(e.first.id) else onSeries(e.first.seriesKey) }
                    }
                }
            }
        }
    }
}

@Composable
private fun VideoCard(v: Video, onClick: () -> Unit) {
    Column(Modifier.clickable(onClick = onClick)) {
        Box {
            Poster(v.id, v.hasPoster, 256, Modifier.fillMaxWidth(), version = v.added + (if (v.hasDetails) 1 else 0))
            if (v.watched) {
                Icon(
                    Icons.Filled.CheckCircle,
                    stringResource(R.string.video_watched),
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.align(Alignment.TopEnd).padding(6.dp),
                )
            }
        }
        if (v.resumeMs != null) {
            LinearProgressIndicator(progress = { 1f }, modifier = Modifier.fillMaxWidth().height(3.dp), drawStopIndicator = {})
        }
        Spacer(Modifier.height(6.dp))
        Text(v.title, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(
            listOfNotNull(v.year?.toString(), kindLabel(v.kind)).joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun SeriesCard(e: VideoEntry.Series, onClick: () -> Unit) {
    val v = e.first
    Column(Modifier.clickable(onClick = onClick)) {
        Box {
            Poster(v.id, v.hasPoster, 256, Modifier.fillMaxWidth(), version = v.added + (if (v.hasDetails) 1 else 0))
            if (e.watched) {
                Icon(
                    Icons.Filled.CheckCircle,
                    stringResource(R.string.video_watched),
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.align(Alignment.TopEnd).padding(6.dp),
                )
            }
        }
        if (e.discs.any { it.resumeMs != null }) {
            LinearProgressIndicator(progress = { 1f }, modifier = Modifier.fillMaxWidth().height(3.dp), drawStopIndicator = {})
        }
        Spacer(Modifier.height(6.dp))
        Text(v.title, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        val seasons = e.seasons
        Text(
            listOfNotNull(
                when (seasons.size) {
                    0 -> null
                    1 -> stringResource(R.string.video_season, seasons[0])
                    else -> "${stringResource(R.string.video_season, seasons.first())}–${seasons.last()}"
                },
                if (e.discs.size > 1) androidx.compose.ui.res.pluralStringResource(R.plurals.video_discs, e.discs.size, e.discs.size) else discLabel(v),
            ).joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun kindLabel(kind: String): String? = when (kind) {
    "bluray" -> stringResource(R.string.video_kind_bluray)
    "dvd" -> stringResource(R.string.video_kind_dvd)
    else -> null
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VideoScreen(onBack: () -> Unit, onPlaying: () -> Unit) {
    val vm: VideoViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val v = state.info?.video
    val details = state.info?.details
    var menu by remember { mutableStateOf(false) }
    var numbering by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(v?.title.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction(if (v?.series == true) "videos-series" else "videos")
                if (v != null) Box {
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        if (v.imdb != null && details != null) {
                            DropdownMenuItem(text = { Text(stringResource(R.string.video_lookup_again)) }, onClick = { menu = false; vm.lookup() })
                            DropdownMenuItem(text = { Text(stringResource(R.string.video_forget_details)) }, onClick = { menu = false; vm.clearDetails() })
                        }
                        if (v.series && state.titles?.episodes?.isNotEmpty() == true) {
                            DropdownMenuItem(text = { Text(stringResource(R.string.video_set_first_episode)) }, onClick = { menu = false; numbering = true })
                        }
                        if (v.resumeMs != null || v.watched || state.titles?.titles?.any { it.watched || it.resumeMs != null } == true) {
                            DropdownMenuItem(text = { Text(stringResource(R.string.video_reset)) }, onClick = { menu = false; vm.resetState() })
                        }
                    }
                }
            },
        )
        when {
            state.error != null && v == null -> Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                Button(onClick = vm::load) { Text(stringResource(R.string.action_retry)) }
            }
            v == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            else -> BoxWithConstraints(Modifier.fillMaxSize()) {
                val wide = maxWidth > 700.dp
                val poster: @Composable (Modifier) -> Unit = { m -> Poster(v.id, v.hasPoster, 512, m, corner = 10.dp, version = state.posterVersion) }
                val body: @Composable () -> Unit = {
                    VideoBody(v, details, state.looking, onLookup = vm::lookup, onPlay = { resume ->
                        vm.play(resume)
                        onPlaying()
                    }, series = {
                        if (v.series) {
                            SeriesPlayButtons(v, state.titles) { resume ->
                                vm.play(resume)
                                onPlaying()
                            }
                            Spacer(Modifier.height(16.dp))
                            v.plot?.let {
                                Text(it, style = MaterialTheme.typography.bodyMedium)
                                Spacer(Modifier.height(16.dp))
                            }
                            EpisodeList(
                                v, state.titles, state.titlesLoading, details,
                                onPlayTitle = { title, resume ->
                                    vm.play(resume, title)
                                    onPlaying()
                                },
                                onReset = vm::resetTitle,
                                onFirstEpisode = vm::setFirstEpisode,
                                numbering = numbering,
                                onNumbering = { numbering = it },
                            )
                            Spacer(Modifier.height(16.dp))
                        }
                    })
                }
                if (wide) {
                    Row(Modifier.fillMaxSize().padding(24.dp), horizontalArrangement = Arrangement.spacedBy(32.dp)) {
                        poster(Modifier.width(280.dp))
                        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) { body() }
                    }
                } else {
                    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                            poster(Modifier.width(140.dp))
                            Column(Modifier.weight(1f)) { Headline(v, details) }
                        }
                        Spacer(Modifier.height(16.dp))
                        body()
                    }
                }
            }
        }
    }
}

@Composable
private fun Headline(v: Video, d: VideoDetails?) {
    Text(v.title, style = MaterialTheme.typography.titleLarge)
    val original = v.originalTitle ?: d?.label
    if (original != null && original != v.title) {
        Text(original, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    Text(
        listOfNotNull(
            discLabel(v),
            v.year?.toString(),
            d?.durationMin?.takeUnless { v.series }?.let { stringResource(R.string.video_minutes, it) },
            kindLabel(v.kind),
        ).joinToString(" · "),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.primary,
    )
    d?.description?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
}

@Composable
private fun VideoBody(
    v: Video,
    d: VideoDetails?,
    looking: Boolean,
    onLookup: () -> Unit,
    onPlay: (resume: Boolean) -> Unit,
    series: @Composable () -> Unit,
) {
    val ctx = LocalContext.current
    BoxWithConstraints {
        if (maxWidth > 500.dp) Column { Headline(v, d) }
    }
    Spacer(Modifier.height(12.dp))
    if (v.series) series() else FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (v.resumeMs != null) {
            Button(onClick = { onPlay(true) }) {
                Icon(Icons.Filled.PlayArrow, null)
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.video_resume_at, formatDuration(v.resumeMs)))
            }
            OutlinedButton(onClick = { onPlay(false) }) {
                Icon(Icons.Filled.Replay, null)
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.video_from_start))
            }
        } else {
            Button(onClick = { onPlay(false) }) {
                Icon(Icons.Filled.PlayArrow, null)
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.action_play))
            }
        }
    }
    if (!v.series) {
        Spacer(Modifier.height(16.dp))
        v.plot?.let {
            Text(it, style = MaterialTheme.typography.bodyMedium)
            Spacer(Modifier.height(16.dp))
        }
    }
    if (d != null) {
        Facts(d)
        d.summary?.takeIf { it != v.plot }?.let {
            Spacer(Modifier.height(12.dp))
            Text(it, style = MaterialTheme.typography.bodyMedium)
        }
        Spacer(Modifier.height(8.dp))
        Row {
            d.wikipediaUrl?.let { url ->
                TextButton(onClick = { ctx.startActivity(Intent(Intent.ACTION_VIEW, url.toUri())) }) { Text(stringResource(R.string.video_wikipedia)) }
            }
            v.imdb?.let { id ->
                TextButton(onClick = { ctx.startActivity(Intent(Intent.ACTION_VIEW, "https://www.imdb.com/title/$id/".toUri())) }) { Text("IMDb") }
            }
        }
        Text(stringResource(R.string.video_details_source), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    } else if (v.imdb != null) {
        // Looked up only when asked: the request goes from this device to Wikidata and Wikipedia.
        FilledTonalButton(onClick = onLookup, enabled = !looking) {
            if (looking) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Icon(Icons.Filled.Refresh, null)
            Spacer(Modifier.width(8.dp))
            Text(stringResource(if (v.series) R.string.video_lookup_series else R.string.video_lookup))
        }
        Text(
            stringResource(if (v.series) R.string.video_lookup_series_hint else R.string.video_lookup_hint),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp).widthIn(max = 480.dp),
        )
    }
}

@Composable
private fun Facts(d: VideoDetails) {
    @Composable
    fun fact(label: Int, values: List<String>) {
        if (values.isEmpty()) return
        Row(Modifier.padding(vertical = 2.dp)) {
            Text(stringResource(label), style = MaterialTheme.typography.labelLarge, modifier = Modifier.width(110.dp))
            Text(values.joinToString(", "), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        }
    }
    fact(R.string.video_directors, d.directors)
    fact(R.string.video_cast, d.cast)
    fact(R.string.video_genres, d.genres)
    fact(R.string.video_countries, d.countries)
    fact(R.string.video_released, listOfNotNull(d.releaseDate))
}
