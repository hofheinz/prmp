package io.github.hofheinz.prmp.ui.videos

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.FormatListNumbered
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.RemoveDone
import androidx.compose.material.icons.filled.Replay
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.TimerOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.DiscTitles
import io.github.hofheinz.prmp.api.Video
import io.github.hofheinz.prmp.api.VideoDetails
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.data.Loaded
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.CONTENT_WIDTH
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LayoutToggle
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.Menu
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.PlayingMark
import io.github.hofheinz.prmp.ui.components.Poster
import io.github.hofheinz.prmp.ui.components.QueryField
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SortMenu
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rowColors
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.openUrl
import io.github.hofheinz.prmp.ui.plural

/** The Films tab: [onVideo] opens a film or disc, [onSeries] an entry of several. */
@Composable
fun VideosScreen(onVideo: (Long) -> Unit, onSeries: (String) -> Unit) {
    val vm: VideosViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val sort by vm.sort.collectAsStateWithLifecycle()
    val playing by vm.playing.collectAsStateWithLifecycle(null)
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    val search = rememberListSearch()
    val scanning = state.value?.scanning == true
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.videos_films), help = "videos") {
            SearchAction(search)
            LayoutToggle(prefs.videoLayout) { l -> settings.update { it.copy(videoLayout = l) } }
            SortMenu(VideoSort.entries, sort, VideoSort::label, vm::setSort)
            MoreMenu { MenuItem(R.string.action_rescan, Icons.Filled.Refresh, enabled = !scanning, onClick = vm::rescan) }
        }
        if (scanning) LinearProgressIndicator(Modifier.fillMaxWidth().height(2.dp))
        LoadBox(state, vm::retry) { library ->
            if (library.videos.isNotEmpty()) SearchField(search, stringResource(R.string.videos_search_hint))
            val words = search.words
            val entries = remember(library.videos, words) { groupVideos(library.videos.matching(words, ::videoSearchFields)) }
            val open = { e: VideoEntry -> if (e.discs.size == 1) onVideo(e.first.id) else onSeries(e.key) }
            // By year: the year; titles are ordered by a sort title not known here.
            val label: ((Int) -> String?)? = if (sort == VideoSort.YEAR) ({ i -> entries.getOrNull(i)?.first?.year?.toString() }) else null
            when {
                library.videos.isEmpty() -> EmptyText(stringResource(R.string.videos_empty))
                entries.isEmpty() -> NoMatches()
                prefs.videoLayout == LibraryLayout.LIST -> ScrollList(label = label) {
                    items(entries, key = { it.key }) { e -> EntryItem(e, e.discs.any { it.id == playing }, tile = false, vm) { open(e) } }
                }
                else -> Box(Modifier.fillMaxSize()) {
                    val grid = rememberLazyGridState()
                    LazyVerticalGrid(
                        columns = GridCells.Adaptive(132.dp),
                        contentPadding = PaddingValues(12.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalArrangement = Arrangement.spacedBy(16.dp),
                        modifier = Modifier.fillMaxSize(),
                        state = grid,
                    ) {
                        items(entries, key = { it.key }) { e -> EntryItem(e, e.discs.any { it.id == playing }, tile = true, vm) { open(e) } }
                    }
                    FastScrollbar(grid, Modifier.align(Alignment.TopEnd), label = label)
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

/**
 * A film or series in the list, as a [tile] with a large poster or as a
 * row: tap opens it, a long press (or the row's ⋮) offers to play it.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun EntryItem(e: VideoEntry, playing: Boolean, tile: Boolean, vm: VideosViewModel, onOpen: () -> Unit) {
    val menu = rememberMenu()
    val single = e.discs.size == 1
    val v = e.next
    val entries = @Composable {
        // Of several discs the menu plays the one that comes next, and says which.
        val what = if (v.series) discLabel(v) else discRowLabel(v, e.kinds.size > 1)
        VideoMenu(v, what.takeUnless { single }, { vm.play(v.id, it) }, if (single) ({ vm.reset(v.id) }) else null)
    }
    val click = Modifier.combinedClickable(onLongClick = menu::show, onClick = onOpen)
    val seen = seenShare(v.resumeMs, v.resumeLengthMs)
    val line = listOfNotNull(
        entryLine(e),
        // The bar shows it, where the player knows how far.
        if (v.resumeMs != null && seen == null) stringResource(R.string.video_started) else null,
    ).joinToString(" · ")
    if (tile) Box {
        Column(click.fillMaxWidth()) {
            Box {
                VideoPoster(e.first, 256, Modifier.fillMaxWidth())
                if (playing || e.watched) Surface(Modifier.align(Alignment.TopEnd).padding(6.dp), shape = CircleShape) {
                    Row(Modifier.padding(2.dp)) {
                        if (playing) PlayingMark()
                        if (e.watched) WatchedMark()
                    }
                }
            }
            SeenBar(seen)
            Spacer(Modifier.height(6.dp))
            Text(e.first.title, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(line, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Menu(menu, entries)
    } else ListItem(
        headlineContent = { Text(e.first.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        supportingContent = { Text(line, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingContent = {
            Column(Modifier.width(40.dp)) {
                VideoPoster(e.first, 128, Modifier.fillMaxWidth(), corner = 4.dp)
                SeenBar(seen, Modifier.padding(top = 2.dp))
            }
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (playing) PlayingMark()
                if (e.watched) WatchedMark()
                MoreMenu(menu, entries)
            }
        },
        colors = rowColors(playing),
        modifier = click,
    )
}

/**
 * The menu of a film or disc: play it, and take back that it was watched
 * ([onReset]; null: not offered). [what] names it where several are meant.
 */
@Composable
fun VideoMenu(v: Video, what: String?, onPlay: (resume: Boolean) -> Unit, onReset: (() -> Unit)?) {
    MenuItem(listOfNotNull(playLabel(v.resumeMs), what).joinToString(" · "), Icons.Filled.PlayArrow) { onPlay(true) }
    if (v.resumeMs != null) {
        MenuItem(if (v.series) R.string.video_first_episode else R.string.video_from_start, Icons.Filled.Replay) { onPlay(false) }
    }
    if (onReset != null) ResetItem(v.watched, v.resumeMs != null, onReset)
}

/** "Resume at 12:34" for something left at [resumeMs], else "Play". */
@Composable
fun playLabel(resumeMs: Long?): String =
    if (resumeMs != null) stringResource(R.string.video_resume_at, formatDuration(resumeMs)) else stringResource(R.string.action_play)

/** In a menu: take back that something was [watched], or was only [started]. */
@Composable
fun ResetItem(watched: Boolean, started: Boolean, onReset: () -> Unit) {
    if (watched) MenuItem(R.string.video_reset, Icons.Filled.RemoveDone, onClick = onReset)
    else if (started) MenuItem(R.string.video_forget_position, Icons.Filled.TimerOff, onClick = onReset)
}

/** The poster of [v] in a list; it is loaded again once details came, and with them perhaps a poster. */
@Composable
fun VideoPoster(v: Video, size: Int, modifier: Modifier = Modifier, corner: Dp = 6.dp) =
    Poster(v.id, v.hasPoster, size, modifier, corner, version = v.added + (if (v.hasDetails) 1 else 0))

/** Watched to the end. */
@Composable
fun WatchedMark() {
    Icon(Icons.Filled.CheckCircle, stringResource(R.string.video_watched), tint = MaterialTheme.colorScheme.primary)
}

/** How much was seen of something left at [resumeMs], 0 to 1; null: nothing, or its length is not known. */
fun seenShare(resumeMs: Long?, lengthMs: Long?): Float? =
    if (resumeMs == null || lengthMs == null || lengthMs <= 0) null else (resumeMs.toFloat() / lengthMs).coerceIn(0f, 1f)

/** The bar of something started: how much of it was seen ([seenShare]; null: no bar). */
@Composable
fun SeenBar(share: Float?, modifier: Modifier = Modifier) {
    if (share != null) LinearProgressIndicator(progress = { share }, modifier = modifier.fillMaxWidth().height(3.dp), drawStopIndicator = {})
}

/**
 * Below an entry's title: a film's year, kinds of disc and how many discs or
 * files; a series' seasons and discs.
 */
@Composable
private fun entryLine(e: VideoEntry): String? = when {
    !e.series -> listOfNotNull(e.first.year?.toString(), kindsLabel(e.kinds), if (e.discs.size > 1) discCount(e.discs) else null)
    e.discs.size == 1 -> listOfNotNull(discLabel(e.first))
    else -> listOfNotNull(e.seasons.firstOrNull()?.let { seasonsLabel(it, e.seasons.last()) }, discCount(e.discs))
}.joinToString(" · ").ifEmpty { null }

/** "3 discs", or "2 videos" where some are files. */
@Composable
fun discCount(discs: List<Video>): String =
    plural(if (discs.all { it.kind != "file" }) R.plurals.video_discs else R.plurals.video_count, discs.size)

@Composable
fun kindLabel(kind: String): String? = when (kind) {
    "bluray" -> stringResource(R.string.video_kind_bluray)
    "dvd" -> stringResource(R.string.video_kind_dvd)
    else -> null
}

/** "Blu-ray / DVD"; null for files alone. */
@Composable
fun kindsLabel(kinds: List<String>): String? = kinds.mapNotNull { kindLabel(it) }.joinToString(" / ").ifEmpty { null }

/** One film or disc: its poster and details, play buttons and titles; [onPlaying] opens Now playing. */
@Composable
fun VideoScreen(onBack: () -> Unit, onPlaying: () -> Unit) {
    val vm: VideoViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val titles by vm.titles.collectAsStateWithLifecycle()
    var numbering by rememberSaveable { mutableStateOf(false) }
    var finding by rememberSaveable { mutableStateOf(false) }
    var forgetting by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        val v = state.value?.video
        AppBar(v?.title.orEmpty(), onBack, help = if (v?.series == true) "videos-series" else "videos") {
            val d = state.value?.details
            val episodes = v?.series == true && titles.value?.episodes?.isNotEmpty() == true
            val watched = v?.watched == true || titles.value?.titles?.any { it.watched } == true
            val started = v?.resumeMs != null || titles.value?.titles?.any { it.resumeMs != null } == true
            if (v != null && (d != null || episodes || watched || started)) MoreMenu {
                if (episodes) MenuItem(R.string.video_set_first_episode, Icons.Filled.FormatListNumbered) { numbering = true }
                ResetItem(watched, started) { vm.reset() }
                if (d != null) {
                    if ((v.imdb ?: d.imdb) != null) MenuItem(R.string.video_lookup_again, Icons.Filled.Refresh) { vm.lookup() }
                    if (v.imdb == null) MenuItem(R.string.video_find_other, Icons.Filled.Search) { finding = true }
                    MenuItem(R.string.video_forget_details, Icons.Filled.Delete) { forgetting = true }
                }
            }
        }
        LoadBox(state, vm::retry) { info ->
            val d = info.details
            val poster = @Composable { width: Dp ->
                // A new one comes with details, or with other details.
                Poster(info.video.id, info.video.hasPoster, 512, Modifier.width(width), corner = 10.dp, version = d?.fetched ?: 0)
            }
            val body = @Composable {
                VideoBody(vm, info.video, d, titles, onFind = { finding = true }, onOpen = onPlaying, numbering, onNumbering = { numbering = it })
            }
            BoxWithConstraints(Modifier.fillMaxSize()) {
                if (maxWidth > 700.dp) {
                    Row(Modifier.fillMaxSize().padding(horizontal = 24.dp), horizontalArrangement = Arrangement.spacedBy(32.dp)) {
                        Box(Modifier.padding(top = 24.dp)) { poster(280.dp) }
                        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(vertical = 24.dp).widthIn(max = CONTENT_WIDTH)) {
                            Headline(info.video, d)
                            Spacer(Modifier.height(12.dp))
                            body()
                        }
                    }
                } else {
                    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                            poster(140.dp)
                            Column(Modifier.weight(1f)) { Headline(info.video, d) }
                        }
                        Spacer(Modifier.height(16.dp))
                        body()
                    }
                }
            }
            if (finding) FindVideoDialog(vm, info.video) { finding = false }
        }
    }
    if (forgetting) {
        ConfirmDialog(
            stringResource(R.string.video_forget_title),
            stringResource(R.string.video_forget_text),
            stringResource(R.string.action_remove),
            onDismiss = { forgetting = false },
            onConfirm = vm::clearDetails,
        )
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

/** Below the headline: play buttons, plot, titles or episodes, details. */
@Composable
private fun VideoBody(
    vm: VideoViewModel,
    v: Video,
    d: VideoDetails?,
    titles: Loaded<DiscTitles>,
    onFind: () -> Unit,
    onOpen: () -> Unit,
    numbering: Boolean,
    onNumbering: (Boolean) -> Unit,
) {
    val here = rememberVideoHere(v.id)
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        if (here != null) PlayingButtons(here, onOpen)
        if (v.series) {
            if (here == null) SeriesPlayButtons(v, titles.value) { vm.play(it) }
        } else if (here !is Here.Starting) {
            if (here == null) Button(onClick = { vm.play(true) }) { IconText(Icons.Filled.PlayArrow, playLabel(v.resumeMs)) }
            if (here != null || v.resumeMs != null) {
                OutlinedButton(onClick = { vm.play(false) }) { IconText(Icons.Filled.Replay, stringResource(R.string.video_from_start)) }
            }
        }
    }
    if (!v.series && v.kind != "file") FilmTitles(vm, here, titles)
    v.plot?.let { Text(it, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 16.dp)) }
    if (v.series) EpisodeList(vm, v, here, titles, d?.inSeriesOrder(titles.value?.seriesOrder), numbering, onNumbering)
    Spacer(Modifier.height(16.dp))
    NfoLine(v)
    if (d != null) Facts(v, d) else LookupButton(vm, v, onFind)
}

/** No details yet: the player looks them up by the IMDb ID; without one, the user picks the film from a search. */
@Composable
private fun LookupButton(vm: VideoViewModel, v: Video, onFind: () -> Unit) {
    val looking by vm.looking.collectAsStateWithLifecycle()
    val find = v.imdb == null
    FilledTonalButton(onClick = { if (find) onFind() else vm.lookup() }, enabled = !looking) {
        if (looking) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Icon(Icons.Filled.Search, null)
        Spacer(Modifier.width(8.dp))
        Text(stringResource(if (find) R.string.video_find else if (v.series) R.string.video_lookup_series else R.string.video_lookup))
    }
    Hint(
        stringResource(if (find) R.string.video_find_hint else if (v.series) R.string.video_lookup_series_hint else R.string.video_lookup_hint),
        inset = false,
    )
}

/**
 * The titles of a film disc, on demand (a Blu-ray is opened to read them):
 * play any of them, or make one the main title (played by default) when the
 * player picked the wrong one.
 */
@Composable
private fun FilmTitles(vm: VideoViewModel, here: Here?, titles: Loaded<DiscTitles>) {
    var open by rememberSaveable { mutableStateOf(false) }
    if (!open) {
        TextButton(onClick = { open = true }) { Text(stringResource(R.string.video_titles)) }
        return
    }
    LaunchedEffect(Unit) { vm.showTitles() }
    SectionTitle(stringResource(R.string.video_titles), inset = false)
    LoadBox(titles, vm::retryTitles) { t ->
        if (!t.known || t.titles.isEmpty()) {
            Hint(stringResource(R.string.video_titles_unreadable), inset = false)
            return@LoadBox
        }
        Hint(
            stringResource(
                when {
                    t.mainTitleSet -> R.string.video_main_set
                    t.mainAmbiguous -> R.string.video_main_ambiguous
                    else -> R.string.video_main_guessed
                },
            ),
            inset = false,
        )
        for (title in t.titles) {
            val main = title.id == t.mainTitle
            TitleRow(vm, title, here?.title(title.id), titleLabel(t, title.id), if (main) stringResource(R.string.video_main_title) else null) {
                if (!main) MenuItem(R.string.video_make_main, Icons.Filled.Star) { vm.setMainTitle(title.id) }
            }
        }
        if (t.mainTitleSet) TextButton(onClick = { vm.setMainTitle(null) }) { Text(stringResource(R.string.video_main_reset)) }
    }
}

/** Search Wikidata by title (prefilled from the disc) and pick the film or series. */
@Composable
private fun FindVideoDialog(vm: VideoViewModel, v: Video, onDismiss: () -> Unit) {
    var query by rememberSaveable { mutableStateOf(listOfNotNull(v.title, v.year?.toString()).joinToString(" ")) }
    val hits by vm.hits.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { if (hits.query == null) vm.search(query) }
    val close = {
        vm.clearSearch()
        onDismiss()
    }
    AlertDialog(
        onDismissRequest = close,
        title = { Text(stringResource(R.string.video_find)) },
        text = {
            Column {
                QueryField(query, { query = it }, stringResource(R.string.video_find_query), inset = false) { vm.search(query) }
                val found = hits.result
                when {
                    hits.busy -> Loading()
                    hits.error != null -> LoadError(hits.error.orEmpty(), vm::retrySearch)
                    found == null -> {}
                    found.isEmpty() -> EmptyText(stringResource(R.string.video_find_none))
                    else -> LazyColumn(Modifier.heightIn(max = 360.dp)) {
                        items(found, key = { it.qid }) { h ->
                            ListItem(
                                headlineContent = { Text(listOfNotNull(h.label, h.year?.let { "($it)" }).joinToString(" ")) },
                                supportingContent = h.description?.let { { Text(it, maxLines = 2, overflow = TextOverflow.Ellipsis) } },
                                modifier = Modifier.clickable {
                                    close()
                                    vm.lookup(h.imdb)
                                },
                            )
                        }
                    }
                }
                Hint(stringResource(R.string.video_find_privacy), inset = false)
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = close) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** What was looked up: who and what, the summary, and where it comes from. */
@Composable
private fun Facts(v: Video, d: VideoDetails) {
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
    d.summary?.takeIf { it != v.plot }?.let {
        Text(it, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 12.dp))
    }
    val ctx = LocalContext.current
    Row(Modifier.padding(top = 8.dp)) {
        d.wikipediaUrl?.let { url ->
            TextButton(onClick = { openUrl(ctx, url) }) { Text(stringResource(R.string.video_wikipedia)) }
        }
        (v.imdb ?: d.imdb)?.let { id ->
            TextButton(onClick = { openUrl(ctx, "https://www.imdb.com/title/$id/") }) { Text("IMDb") }
        }
    }
    Text(stringResource(R.string.video_details_source), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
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
