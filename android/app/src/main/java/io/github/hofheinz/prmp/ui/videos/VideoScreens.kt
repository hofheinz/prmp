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
import androidx.compose.foundation.layout.heightIn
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
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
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
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.LayoutToggle
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.app
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VideosScreen(onVideo: (Long) -> Unit, onSeries: (String) -> Unit = {}, header: @Composable () -> Unit = {}) {
    val vm: VideosViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val sort by vm.sort.collectAsStateWithLifecycle()
    var sortMenu by remember { mutableStateOf(false) }
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    val search = rememberListSearch()
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.videos_films)) },
            actions = {
                HelpAction("videos")
                SearchAction(search)
                LayoutToggle(prefs.videoLayout) { l -> settings.update { it.copy(videoLayout = l) } }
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
        if (state.videos.isNotEmpty()) SearchField(search, stringResource(R.string.videos_search_hint))
        val words = search.words
        val entries = remember(state.videos, words) { groupVideos(state.videos.matching(words, ::videoSearchFields)) }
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
            entries.isEmpty() -> NoMatches()
            else -> Box(Modifier.fillMaxSize()) {
                val open = { e: VideoEntry ->
                    when (e) {
                        is VideoEntry.Single -> onVideo(e.video.id)
                        is VideoEntry.Group -> if (e.discs.size == 1) onVideo(e.first.id) else onSeries(e.first.groupKey)
                    }
                }
                // By year: the year; titles are ordered by a sort title not known here.
                val label: ((Int) -> String?)? = if (sort == "year") { i -> when (val e = entries.getOrNull(i)) {
                    is VideoEntry.Single -> e.video.year?.toString()
                    is VideoEntry.Group -> e.first.year?.toString()
                    null -> null
                }  } else null
                when (prefs.videoLayout) {
                    LibraryLayout.LIST -> {
                        val listState = rememberLazyListState()
                        LazyColumn(Modifier.fillMaxSize(), state = listState) {
                            items(entries, key = { it.key }) { e -> VideoRow(e) { open(e) } }
                        }
                        FastScrollbar(listState, Modifier.align(Alignment.TopEnd), label = label)
                    }
                    LibraryLayout.TILES -> {
                        val gridState = rememberLazyGridState()
                        LazyVerticalGrid(
                            columns = GridCells.Adaptive(132.dp),
                            contentPadding = PaddingValues(12.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            verticalArrangement = Arrangement.spacedBy(16.dp),
                            modifier = Modifier.fillMaxSize(),
                            state = gridState,
                        ) {
                            items(entries, key = { it.key }) { e ->
                                when (e) {
                                    is VideoEntry.Single -> VideoCard(e.video) { open(e) }
                                    is VideoEntry.Group -> SeriesCard(e) { open(e) }
                                }
                            }
                        }
                        FastScrollbar(gridState, Modifier.align(Alignment.TopEnd), label = label)
                    }
                }
            }
        }
    }
}

/**
 * What the search of the films looks at: the title, the original title,
 * the year and the file or folder name (without the folders above it).
 */
fun videoSearchFields(v: Video): List<String?> = listOf(v.title, v.originalTitle, v.year?.toString(), v.path.substringAfterLast('/'))

/** A film or series as a list row: small poster, title, what the tile shows below it. */
@Composable
private fun VideoRow(e: VideoEntry, onClick: () -> Unit) {
    val v = when (e) {
        is VideoEntry.Single -> e.video
        is VideoEntry.Group -> e.first
    }
    val watched = when (e) {
        is VideoEntry.Single -> v.watched
        is VideoEntry.Group -> e.watched
    }
    val resume = when (e) {
        is VideoEntry.Single -> v.resumeMs != null
        is VideoEntry.Group -> e.discs.any { it.resumeMs != null }
    }
    ListItem(
        headlineContent = { Text(v.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            val line = when (e) {
                is VideoEntry.Single -> videoLine(v)
                is VideoEntry.Group -> seriesLine(e)
            }
            if (line.isNotEmpty()) Text(line, maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        leadingContent = {
            Column(Modifier.width(40.dp)) {
                Poster(v.id, v.hasPoster, 128, Modifier.fillMaxWidth(), corner = 4.dp, version = v.added + (if (v.hasDetails) 1 else 0))
                if (resume) {
                    LinearProgressIndicator(progress = { 1f }, modifier = Modifier.fillMaxWidth().padding(top = 2.dp).height(3.dp), drawStopIndicator = {})
                }
            }
        },
        trailingContent = if (watched) ({
            Icon(Icons.Filled.CheckCircle, stringResource(R.string.video_watched), tint = MaterialTheme.colorScheme.primary)
        }) else null,
        modifier = Modifier.clickable(onClick = onClick),
    )
}

/** Below a film's title: year and disc kind. */
@Composable
private fun videoLine(v: Video): String = listOfNotNull(v.year?.toString(), kindLabel(v.kind)).joinToString(" · ")

/**
 * Below a group's title: a series' seasons and discs; a film's year,
 * disc kinds and how many discs or files.
 */
@Composable
private fun seriesLine(e: VideoEntry.Group): String {
    if (!e.series) return listOfNotNull(
        e.first.year?.toString(),
        e.kinds.mapNotNull { kindLabel(it) }.joinToString(" / ").ifEmpty { null },
        discCount(e.discs),
    ).joinToString(" · ")
    val seasons = e.seasons
    return listOfNotNull(
        when (seasons.size) {
            0 -> null
            1 -> stringResource(R.string.video_season, seasons[0])
            else -> seasonsLabel(seasons.first(), seasons.last())
        },
        if (e.discs.size > 1) discCount(e.discs) else discLabel(e.first),
    ).joinToString(" · ")
}

/** "3 discs", or "2 videos" where some are files. */
@Composable
fun discCount(discs: List<Video>): String =
    if (discs.all { it.kind != "file" }) pluralStringResource(R.plurals.video_discs, discs.size, discs.size)
    else pluralStringResource(R.plurals.video_count, discs.size, discs.size)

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
            videoLine(v),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun SeriesCard(e: VideoEntry.Group, onClick: () -> Unit) {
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
        Text(
            seriesLine(e),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
fun kindLabel(kind: String): String? = when (kind) {
    "bluray" -> stringResource(R.string.video_kind_bluray)
    "dvd" -> stringResource(R.string.video_kind_dvd)
    else -> null
}

/** One video: poster, details, play or resume, and a disc's titles; [onPlaying] once it starts. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VideoScreen(onBack: () -> Unit, onPlaying: () -> Unit) {
    val vm: VideoViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val v = state.info?.video
    val details = state.info?.details
    var menu by remember { mutableStateOf(false) }
    var numbering by remember { mutableStateOf(false) }
    var finding by remember { mutableStateOf(false) }
    if (finding && v != null) {
        FindVideoDialog(
            v, state.searching, state.hits, state.looking,
            onSearch = vm::search,
            onPick = { imdb -> vm.lookup(imdb); finding = false },
            onDismiss = { vm.clearSearch(); finding = false },
        )
    }
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(v?.title.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction(if (v?.series == true) "videos-series" else "videos")
                if (v != null) Box {
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        if (details != null) {
                            if ((v.imdb ?: details.imdb) != null) {
                                DropdownMenuItem(text = { Text(stringResource(R.string.video_lookup_again)) }, onClick = { menu = false; vm.lookup() })
                            }
                            if (v.imdb == null) {
                                DropdownMenuItem(text = { Text(stringResource(R.string.video_find_other)) }, onClick = { menu = false; finding = true })
                            }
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
                    VideoBody(v, details, state.looking, onLookup = { vm.lookup() }, onFind = { finding = true }, onPlay = { resume ->
                        vm.play(resume)
                    }, onOpen = onPlaying, series = {
                        if (v.series) {
                            SeriesPlayButtons(v, state.titles, onOpen = onPlaying) { resume ->
                                vm.play(resume)
                            }
                            Spacer(Modifier.height(16.dp))
                            v.plot?.let {
                                Text(it, style = MaterialTheme.typography.bodyMedium)
                                Spacer(Modifier.height(16.dp))
                            }
                            EpisodeList(
                                v, state.titles, state.titlesLoading, details?.inSeriesOrder(state.titles?.seriesOrder),
                                onPlayTitle = { title, resume ->
                                    vm.play(resume, title)
                                },
                                onReset = vm::resetTitle,
                                onFirstEpisode = vm::setFirstEpisode,
                                onTitleEpisode = vm::setTitleEpisode,
                                perTitle = vm.titleEpisodes,
                                otherSeasons = vm.metadataFiles,
                                titleNames = vm.titleNames,
                                onTitleName = vm::setTitleName,
                                numbering = numbering,
                                onNumbering = { numbering = it },
                            )
                            Spacer(Modifier.height(16.dp))
                        }
                    }, filmTitles = {
                        if (v.kind != "file") {
                            FilmTitles(
                                rememberVideoHere(v.id),
                                state.titles, state.titlesLoading,
                                onShow = vm::showTitles,
                                onPlayTitle = { title ->
                                    vm.play(false, title)
                                },
                                onMain = vm::setMainTitle,
                            )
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
    onFind: () -> Unit,
    onPlay: (resume: Boolean) -> Unit,
    onOpen: () -> Unit,
    series: @Composable () -> Unit,
    filmTitles: @Composable () -> Unit = {},
) {
    val ctx = LocalContext.current
    BoxWithConstraints {
        if (maxWidth > 500.dp) Column { Headline(v, d) }
    }
    Spacer(Modifier.height(12.dp))
    val here = rememberVideoHere(v.id)
    if (v.series) series() else FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (here != null) {
            PlayingButtons(here, onOpen)
            if (here is Here.Playing) {
                OutlinedButton(onClick = { onPlay(false) }) {
                    Icon(Icons.Filled.Replay, null)
                    Spacer(Modifier.width(6.dp))
                    Text(stringResource(R.string.video_from_start))
                }
            }
        } else if (v.resumeMs != null) {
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
        filmTitles()
        Spacer(Modifier.height(16.dp))
        v.plot?.let {
            Text(it, style = MaterialTheme.typography.bodyMedium)
            Spacer(Modifier.height(16.dp))
        }
    }
    NfoLine(v)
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
            (v.imdb ?: d.imdb)?.let { id ->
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
    } else {
        // No IMDb ID on the disc: search by title, the user picks the film.
        FilledTonalButton(onClick = onFind, enabled = !looking) {
            if (looking) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Icon(Icons.Filled.Search, null)
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.video_find))
        }
        Text(
            stringResource(R.string.video_find_hint),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp).widthIn(max = 480.dp),
        )
    }
}

/**
 * The titles of a film disc, on demand: play any of them, or make one the
 * main title (played by default) when the player picked the wrong one.
 */
@Composable
private fun FilmTitles(
    here: Here?,
    titles: io.github.hofheinz.prmp.api.DiscTitles?,
    loading: Boolean,
    onShow: () -> Unit,
    onPlayTitle: (Long) -> Unit,
    onMain: (Long?) -> Unit,
) {
    if (titles == null) {
        Spacer(Modifier.height(4.dp))
        TextButton(onClick = onShow, enabled = !loading) {
            if (loading) {
                CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                Spacer(Modifier.width(8.dp))
            }
            Text(stringResource(R.string.video_titles_show))
        }
        return
    }
    Spacer(Modifier.height(12.dp))
    Text(stringResource(R.string.video_titles), style = MaterialTheme.typography.titleSmall)
    when {
        !titles.known || titles.titles.isEmpty() -> Text(
            stringResource(R.string.video_titles_unreadable),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        else -> {
            Text(
                stringResource(
                    when {
                        titles.mainTitleSet -> R.string.video_main_set
                        titles.mainAmbiguous -> R.string.video_main_ambiguous
                        else -> R.string.video_main_guessed
                    },
                ),
                style = MaterialTheme.typography.bodySmall,
                color = if (titles.mainAmbiguous) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(vertical = 4.dp).widthIn(max = 480.dp),
            )
            titles.titles.forEach { t ->
                val main = t.id == titles.mainTitle
                val th = here?.title(t.id)
                ListItem(
                    headlineContent = {
                        Text(
                            listOfNotNull(
                                titleLabel(titles, t.id),
                                t.lengthMs?.let(::formatDuration),
                                if (main) stringResource(R.string.video_main_title) else null,
                            ).joinToString(" · "),
                            fontWeight = if (main) androidx.compose.ui.text.font.FontWeight.Bold else null,
                        )
                    },
                    supportingContent = (hereNote(th) ?: t.resumeMs?.let { stringResource(R.string.video_resume_at, formatDuration(it)) })?.let {
                        { Text(it, color = if (th != null) MaterialTheme.colorScheme.primary else androidx.compose.ui.graphics.Color.Unspecified) }
                    },
                    trailingContent = {
                        Row {
                            if (!main) {
                                TextButton(onClick = { onMain(t.id) }) { Text(stringResource(R.string.video_make_main)) }
                            }
                            RowPlayButton(th) { onPlayTitle(t.id) }
                        }
                    },
                    modifier = Modifier.widthIn(max = 560.dp),
                )
            }
            if (titles.mainTitleSet) {
                TextButton(onClick = { onMain(null) }) { Text(stringResource(R.string.video_main_reset)) }
            }
        }
    }
}

/** Search Wikidata by title (prefilled from the disc) and pick the film or series. */
@Composable
private fun FindVideoDialog(
    v: Video,
    searching: Boolean,
    hits: List<io.github.hofheinz.prmp.api.VideoHit>?,
    looking: Boolean,
    onSearch: (String) -> Unit,
    onPick: (imdb: String) -> Unit,
    onDismiss: () -> Unit,
) {
    var query by remember { mutableStateOf(listOfNotNull(v.title, v.year?.toString()).joinToString(" ")) }
    LaunchedEffect(Unit) { if (hits == null) onSearch(query) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.video_find)) },
        text = {
            Column {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    singleLine = true,
                    label = { Text(stringResource(R.string.video_find_query)) },
                    trailingIcon = {
                        IconButton(onClick = { onSearch(query) }, enabled = !searching && query.isNotBlank()) {
                            Icon(Icons.Filled.Search, stringResource(R.string.action_search))
                        }
                    },
                    keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Search),
                    keyboardActions = androidx.compose.foundation.text.KeyboardActions(onSearch = { if (query.isNotBlank()) onSearch(query) }),
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(8.dp))
                when {
                    searching -> Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                    hits == null -> {}
                    hits.isEmpty() -> Text(stringResource(R.string.video_find_none), style = MaterialTheme.typography.bodyMedium)
                    else -> Column(Modifier.heightIn(max = 360.dp).verticalScroll(rememberScrollState())) {
                        hits.forEach { h ->
                            ListItem(
                                headlineContent = { Text(listOfNotNull(h.label, h.year?.let { "($it)" }).joinToString(" ")) },
                                supportingContent = h.description?.let { { Text(it, maxLines = 2, overflow = TextOverflow.Ellipsis) } },
                                modifier = Modifier.clickable(enabled = !looking) { onPick(h.imdb) },
                            )
                        }
                    }
                }
                Text(
                    stringResource(R.string.video_find_privacy),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 8.dp),
                )
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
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

/** Which .nfo file the player read, the IMDb ID from it, or why it gave nothing. */
@Composable
private fun NfoLine(v: Video) {
    val text = when {
        v.nfo == null -> stringResource(R.string.video_nfo_none)
        v.nfoProblem != null -> stringResource(R.string.video_nfo_problem, v.nfo, v.nfoProblem)
        else -> stringResource(R.string.video_nfo_read, v.nfo, v.imdb.orEmpty())
    }
    Text(
        text,
        style = MaterialTheme.typography.labelSmall,
        color = if (v.nfoProblem != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(bottom = 8.dp),
    )
}
