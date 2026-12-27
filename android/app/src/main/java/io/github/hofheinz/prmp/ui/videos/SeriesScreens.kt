package io.github.hofheinz.prmp.ui.videos

import io.github.hofheinz.prmp.app
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayCircle
import androidx.compose.material.icons.filled.VideoLibrary
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.RadioButton
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.DiscTitles
import io.github.hofheinz.prmp.api.EpisodeInfo
import io.github.hofheinz.prmp.api.TitleInfo
import io.github.hofheinz.prmp.api.Video
import io.github.hofheinz.prmp.api.VideoDetails
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.Poster
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import androidx.compose.foundation.lazy.rememberLazyListState
import io.github.hofheinz.prmp.ui.plural

/**
 * One entry of the video grid: a film, or the videos of one work
 * ([Video.groupKey]): a series' discs, a film's discs, or its copies (as
 * DVD and Blu-ray, or twice), each with its own playback state.
 */
sealed interface VideoEntry {
    val key: String

    data class Single(val video: Video) : VideoEntry {
        override val key get() = "v${video.id}"
    }

    data class Group(val discs: List<Video>) : VideoEntry {
        override val key get() = "s${discs.first().groupKey}"
        val first: Video get() = discs.first()
        val series: Boolean get() = discs.any { it.series }
        val watched: Boolean get() = discs.all { it.watched }
        val seasons: List<Int> get() = discs.flatMap { d -> d.season?.let { it..(d.lastSeason ?: it) }?.toList().orEmpty() }.distinct().sorted()
        val kinds: List<String> get() = discs.map { it.kind }.distinct()
    }
}

private fun kindOrder(kind: String) = when (kind) {
    "bluray" -> 0
    "dvd" -> 1
    else -> 2
}

/**
 * A group's videos in order: by season (a disc of seasons 5 and 6 after
 * those of season 5 alone, before those of season 6), Blu-ray before DVD
 * before files, by disc, by file.
 */
fun sortDiscs(discs: List<Video>): List<Video> =
    discs.sortedWith(compareBy({ it.season ?: 0 }, { it.lastSeason ?: it.season ?: 0 }, { kindOrder(it.kind) }, { it.disc ?: 0 }, { it.path }))

/**
 * Videos of one work become one entry, where the first of them stood; a
 * series' only disc too (it opens the disc), a film alone not.
 */
fun groupVideos(videos: List<Video>): List<VideoEntry> {
    val groups = videos.groupBy { it.groupKey }
    val seen = mutableSetOf<String>()
    return videos.mapNotNull { v ->
        val g = groups.getValue(v.groupKey)
        when {
            !seen.add(v.groupKey) -> null
            g.size == 1 && !v.series -> VideoEntry.Single(v)
            else -> VideoEntry.Group(sortDiscs(g))
        }
    }
}

/**
 * A row of a group: its disc ("Disc 2"), with its kind where the group
 * has several or it has no disc number ("Disc 1 · Blu-ray", "DVD").
 */
@Composable
private fun discRowLabel(v: Video, mixed: Boolean): String = listOfNotNull(
    v.disc?.let { stringResource(R.string.video_disc, it) },
    if (mixed || (v.disc == null && !v.series)) kindLabel(v.kind) ?: stringResource(R.string.video_kind_file) else null,
).joinToString(" · ").ifEmpty { v.title }

/** "Season 2 · disc 3" ("Seasons 5–6 · disc 1"), or what is known of it. */
@Composable
fun discLabel(v: Video): String? = when {
    v.season != null && v.lastSeason != null && v.disc != null -> stringResource(R.string.video_seasons_disc, v.season, v.lastSeason, v.disc)
    v.season != null && v.lastSeason != null -> seasonsLabel(v.season, v.lastSeason)
    v.season != null && v.disc != null -> stringResource(R.string.video_season_disc, v.season, v.disc)
    v.season != null -> stringResource(R.string.video_season, v.season)
    v.disc != null -> stringResource(R.string.video_disc, v.disc)
    else -> null
}

/** "Season 5" or "Seasons 5–6". */
@Composable
fun seasonsLabel(first: Int, last: Int?): String =
    if (last == null || last == first) stringResource(R.string.video_season, first) else stringResource(R.string.video_seasons, first, last)

@Composable
private fun episodeRange(t: DiscTitles?): String? {
    val numbered = t?.episodes?.filter { it.episode != null } ?: return null
    val own = numbered.filter { it.season == null }
    // A disc without a season of its own, or of several: "S5 E7 – S6 E2".
    if (own.isEmpty()) {
        val f = numbered.firstOrNull() ?: return null
        val l = numbered.last()
        if (f.season == null || l.season == null) return null
        val end = l.lastEpisode ?: l.episode!!
        return when {
            f.season == l.season && end == f.episode -> episodePos(f.season, f.episode!!)
            f.season == l.season -> episodePos(f.season, f.episode!!) + "–" + end
            else -> episodePos(f.season, f.episode!!) + " – " + episodePos(l.season, end)
        }
    }
    val first = own.firstOrNull()?.episode ?: return null
    val last = own.last().let { it.lastEpisode ?: it.episode!! }
    return if (last == first) stringResource(R.string.video_episode_n, first) else stringResource(R.string.video_episodes_range, first, last)
}

/** A series or a film with several discs or copies: its discs and episodes; [onDisc] opens one. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SeriesScreen(onBack: () -> Unit, onDisc: (Long) -> Unit) {
    val vm: SeriesViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val first = state.discs.firstOrNull()
    val series = state.discs.any { it.series }
    // Several kinds (DVD and Blu-ray): each row says which.
    val mixed = state.discs.map { it.kind }.distinct().size > 1
    val labels = state.discs.associate { it.id to discRowLabel(it, mixed) }
    // Rows that would read alike (the same disc twice) show their file.
    val alike = labels.values.groupingBy { it }.eachCount().filterValues { it > 1 }.keys
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(first?.title.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction(if (series) "videos-series" else "videos") },
        )
        when {
            state.error != null && first == null -> Column(Modifier.padding(24.dp)) {
                Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                Button(onClick = vm::load) { Text(stringResource(R.string.action_retry)) }
            }
            first == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { if (state.loading) CircularProgressIndicator() }
            else -> Box(Modifier.fillMaxSize()) {
            val listState = rememberLazyListState()
            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(16.dp)) {
                item {
                    Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        Poster(first.id, first.hasPoster, 512, Modifier.width(120.dp), corner = 8.dp, version = first.added + (if (first.hasDetails) 1 else 0))
                        Column(Modifier.weight(1f)) {
                            Text(first.title, style = MaterialTheme.typography.titleLarge)
                            Text(
                                listOfNotNull(
                                    first.year?.toString(),
                                    state.discs.map { it.kind }.distinct().mapNotNull { kindLabel(it) }.joinToString(" / ").ifEmpty { null }.takeUnless { series },
                                    if (series) pluralStringResource(R.plurals.video_discs, state.discs.size, state.discs.size) else discCount(state.discs),
                                ).joinToString(" · "),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.primary,
                            )
                            state.details?.description?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                        }
                    }
                    first.plot?.let {
                        Spacer(Modifier.height(12.dp))
                        Text(it, style = MaterialTheme.typography.bodyMedium)
                    }
                }
                for ((seasons, discs) in state.discs.groupBy { it.season to it.lastSeason }) {
                    val (season, lastSeason) = seasons
                    // A film's discs and copies: one list without a heading.
                    if (series) item(key = "season$season-$lastSeason") {
                        Text(
                            season?.let { seasonsLabel(it, lastSeason) } ?: stringResource(R.string.video_episodes),
                            style = MaterialTheme.typography.titleMedium,
                            modifier = Modifier.padding(top = 20.dp, bottom = 4.dp),
                        )
                    }
                    items(discs, key = { it.id }) { d ->
                        val t = state.titles[d.id]
                        // A title holding several episodes: its own name, else the guide's
                        // names combined ("Pilot" for "Pilot (1)" and "Pilot (2)").
                        val names = t?.episodes?.mapNotNull { e ->
                            e.name ?: state.details?.inSeriesOrder(t?.seriesOrder)?.episodesName(e.season ?: d.season, e.episode, e.lastEpisode)
                        }.orEmpty()
                        val label = labels.getValue(d.id)
                        ListItem(
                            headlineContent = { Text(label) },
                            supportingContent = {
                                val range = episodeRange(t)
                                val text = listOfNotNull(
                                    d.path.substringAfterLast('/').takeIf { label in alike },
                                    listOfNotNull(range, names.takeIf { it.isNotEmpty() }?.joinToString(", ")).joinToString(": ").ifEmpty { null },
                                    d.resumeMs?.takeUnless { d.series }?.let { stringResource(R.string.video_resume_at, formatDuration(it)) },
                                ).joinToString("\n")
                                if (text.isNotEmpty()) Text(text, maxLines = 3, overflow = TextOverflow.Ellipsis)
                            },
                            trailingContent = {
                                when {
                                    d.watched -> Icon(Icons.Filled.CheckCircle, stringResource(R.string.video_watched), tint = MaterialTheme.colorScheme.primary)
                                    t != null && t.episodes.any { it.watched || it.resumeMs != null } -> {
                                        val done = t.episodes.count { it.watched }
                                        Text("$done/${t.episodes.size}", style = MaterialTheme.typography.labelMedium)
                                    }
                                }
                            },
                            modifier = Modifier.clickable { onDisc(d.id) },
                        )
                        HorizontalDivider()
                    }
                }
            }
            FastScrollbar(listState, Modifier.align(Alignment.TopEnd))
            }
        }
    }
}

/** Buttons for a disc of a series: continue with the next episode, or from the first. */
@Composable
fun SeriesPlayButtons(v: Video, t: DiscTitles?, onOpen: () -> Unit, onPlay: (resume: Boolean) -> Unit) {
    rememberVideoHere(v.id)?.let { here ->
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { PlayingButtons(here, onOpen) }
        return
    }
    val eps = t?.episodes.orEmpty()
    val resumeTitle = eps.firstOrNull { it.id == v.resumeTitle }?.takeIf { v.resumeMs != null }
    val next = resumeTitle ?: eps.firstOrNull { !it.watched }
    val started = eps.any { it.watched || it.resumeMs != null }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = { onPlay(true) }) {
            Icon(androidx.compose.material.icons.Icons.Filled.PlayCircle, null)
            Spacer(Modifier.width(6.dp))
            val n = next?.episode
            val at = if (resumeTitle != null) v.resumeMs else next?.resumeMs
            Text(
                when {
                    n == null || !started -> stringResource(R.string.action_play)
                    at != null -> stringResource(R.string.video_continue_episode_at, n, formatDuration(at))
                    else -> stringResource(R.string.video_continue_episode, n)
                },
            )
        }
        if (started) {
            TextButton(onClick = { onPlay(false) }) { Text(stringResource(R.string.video_first_episode)) }
        }
    }
}

/** The titles of a disc of a series: episodes with names and summaries, then the rest. */
@Composable
fun EpisodeList(
    v: Video,
    t: DiscTitles?,
    loading: Boolean,
    details: VideoDetails?,
    onPlayTitle: (title: Long, resume: Boolean) -> Unit,
    onReset: (title: Long) -> Unit,
    onFirstEpisode: (Int?) -> Unit,
    numbering: Boolean,
    onNumbering: (Boolean) -> Unit,
    onTitleEpisode: (title: Long, episode: Int?, season: Int?, count: Int) -> Unit = { _, _, _, _ -> },
    /** The player keeps episode numbers per title. */
    perTitle: Boolean = false,
    /** The player takes episodes of other seasons (0.6.11). */
    otherSeasons: Boolean = false,
    /** The player names titles and takes titles holding several episodes (0.7.3). */
    titleNames: Boolean = false,
    onTitleName: (title: Long, name: String?) -> Unit = { _, _ -> },
) {
    var others by rememberSaveable { mutableStateOf(false) }
    val here = rememberVideoHere(v.id)
    // The title whose episode number is being set.
    var numberTitle by rememberSaveable { mutableStateOf<Long?>(null) }
    // The title being named.
    var nameTitle by rememberSaveable { mutableStateOf<Long?>(null) }
    // A disc without a season (0.7.10), or of several (0.7.12), is
    // numbered by its titles (season and episode); the next titles count
    // on from there.
    val seasonless = (v.season == null || v.lastSeason != null) && perTitle
    val startNumbering: (Boolean) -> Unit = { open ->
        if (open && seasonless) numberTitle = t?.episodes?.firstOrNull()?.id else onNumbering(open)
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(R.string.video_episodes), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
        if (t != null && t.firstEpisodeFrom == "guessed" && !t.episodesSet) {
            TextButton(onClick = { startNumbering(true) }) { Text(stringResource(R.string.video_set_first_episode)) }
        }
    }
    when {
        t == null && loading -> Row(verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.video_titles_loading), style = MaterialTheme.typography.bodySmall)
        }
        t == null || !t.known -> Text(stringResource(R.string.video_titles_unknown), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        else -> {
            NumberingBasis(t, startNumbering)
            if (seasonless && v.season == null && t.episodes.isNotEmpty() && t.episodes.all { it.episode == null }) {
                Text(
                    stringResource(R.string.video_seasonless_hint),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.clickable { startNumbering(true) }.padding(vertical = 4.dp),
                )
            }
            for (e in t.episodes) {
                EpisodeRow(
                    v, e, details, here?.title(e.id), onPlayTitle, onReset,
                    label = titleLabel(t, e.id),
                    onNumber = if (perTitle) ({ numberTitle = e.id }) else null,
                    onName = if (titleNames) ({ nameTitle = e.id }) else null,
                )
            }
            SeasonCountNote(t)
            GuideSeasonsNote(v, t, details)
            if (t.others.isNotEmpty()) {
                OtherTitles(t, others, onToggle = { others = !others }, onPlayTitle = onPlayTitle, onNumber = if (perTitle) ({ numberTitle = it }) else null)
            }
            if (details?.episodes?.isNotEmpty() == true) {
                Text(stringResource(R.string.video_episodes_source), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
    val numbered = numberTitle?.let { id -> t?.titles?.firstOrNull { it.id == id } }
    if (numbered != null && t != null) {
        // Which title holds each episode now, to show it in the list.
        val holders = t.episodes.filter { it.id != numbered.id && it.episode != null }
            .associate { ((it.season ?: v.season ?: 0) to it.episode!!) to titleLabel(t, it.id) }
        TitleEpisodeDialog(
            label = titleLabel(t, numbered.id),
            current = numbered.episode,
            currentSeason = numbered.season ?: v.season,
            discSeason = v.season,
            isEpisode = numbered.role == "episode",
            guide = details?.episodes.orEmpty(),
            holders = holders,
            otherSeasons = otherSeasons,
            currentCount = numbered.episodeCount,
            counts = titleNames,
            onDismiss = { numberTitle = null },
            onSet = { n, season, count ->
                numberTitle = null
                onTitleEpisode(numbered.id, n, season?.takeIf { otherSeasons && it != v.season }, count)
            },
        )
    }
    val named = nameTitle?.let { id -> t?.titles?.firstOrNull { it.id == id } }
    if (named != null && t != null) {
        val guide = details?.episodesName(named.season ?: v.season, named.episode, named.lastEpisode)
        TitleNameDialog(
            label = titleLabel(t, named.id),
            current = named.name,
            guide = guide,
            onDismiss = { nameTitle = null },
            onSet = {
                nameTitle = null
                onTitleName(named.id, it)
            },
        )
    }
    if (numbering && t != null && !seasonless) {
        FirstEpisodeDialog(v.season ?: 1, t.firstEpisode ?: 1, onDismiss = { onNumbering(false) }, onSet = {
            onNumbering(false)
            onFirstEpisode(it)
        })
    }
}

@Composable
private fun EpisodeRow(
    v: Video,
    e: TitleInfo,
    details: VideoDetails?,
    here: Here?,
    onPlayTitle: (title: Long, resume: Boolean) -> Unit,
    onReset: (title: Long) -> Unit,
    /** The title's own name ("Title 3"), for one without a number or name. */
    label: String,
    onNumber: (() -> Unit)?,
    onName: (() -> Unit)?,
) {
    val info = details?.episode(e.season ?: v.season, e.episode)
    // A title that holds several episodes: their names as one.
    val name = e.name ?: details?.episodesName(e.season ?: v.season, e.episode, e.lastEpisode) ?: info?.name
    var expanded by rememberSaveable(e.id) { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    val repo = LocalContext.current.app.repository
    val click = {
        when (here) {
            null -> onPlayTitle(e.id, true)
            is Here.Playing -> repo.togglePlay()
            Here.Starting -> {}
        }
    }
    Column(Modifier.fillMaxWidth().clickable(onClick = click).padding(vertical = 8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                val through = e.lastEpisode?.let { "–$it" }.orEmpty()
                val number = if (e.season != null && e.episode != null) stringResource(R.string.video_season_episode, e.season, e.episode) + through else e.episode?.let { "$it$through" }
                Text(
                    listOfNotNull(number, name ?: e.episode?.takeIf { e.season == null }?.let { stringResource(R.string.video_episode_n, it) + through })
                        .distinct().joinToString(" · ").ifEmpty { label },
                    style = MaterialTheme.typography.bodyLarge,
                )
                Text(
                    listOfNotNull(hereNote(here), e.lengthMs?.let(::formatDuration), info?.airdate).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = if (here != null) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (here != null) RowPlayButton(here) {}
            if (e.watched) Icon(Icons.Filled.CheckCircle, stringResource(R.string.video_watched), tint = MaterialTheme.colorScheme.primary)
            Box {
                IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.video_episode_from_start)) }, onClick = { menu = false; onPlayTitle(e.id, false) })
                    if (e.watched || e.resumeMs != null) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.video_episode_reset)) }, onClick = { menu = false; onReset(e.id) })
                    }
                    if (onNumber != null) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.video_episode_number)) }, onClick = { menu = false; onNumber() })
                    }
                    if (onName != null) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.video_title_rename)) }, onClick = { menu = false; onName() })
                    }
                }
            }
        }
        val len = e.lengthMs
        if (e.resumeMs != null && len != null && len > 0) {
            LinearProgressIndicator(progress = { (e.resumeMs.toFloat() / len).coerceIn(0f, 1f) }, modifier = Modifier.fillMaxWidth().padding(top = 4.dp), drawStopIndicator = {})
        }
        info?.summary?.let { s ->
            Text(
                s,
                style = MaterialTheme.typography.bodySmall,
                maxLines = if (expanded) Int.MAX_VALUE else 3,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(top = 4.dp).widthIn(max = 720.dp).clickable { expanded = !expanded },
            )
        }
    }
    HorizontalDivider()
}

/**
 * The titles that are no episodes ("play all", extras): a section of its own,
 * with their number and what they are, opened with a tap.
 */
@Composable
private fun OtherTitles(
    t: DiscTitles,
    open: Boolean,
    onToggle: () -> Unit,
    onPlayTitle: (title: Long, resume: Boolean) -> Unit,
    onNumber: ((Long) -> Unit)?,
) {
    val playAll = t.others.count { it.role == "play_all" }
    val extras = t.others.size - playAll
    OutlinedCard(onClick = onToggle, modifier = Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp)) {
        Row(Modifier.padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Filled.VideoLibrary, null, tint = MaterialTheme.colorScheme.primary)
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.video_other_titles_n, t.others.size), style = MaterialTheme.typography.titleMedium)
                Text(
                    listOfNotNull(
                        if (playAll > 0) stringResource(R.string.video_play_all) else null,
                        if (extras > 0) pluralStringResource(R.plurals.video_extras_n, extras, extras) else null,
                    ).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Icon(
                if (open) Icons.Filled.ExpandLess else Icons.Filled.ExpandMore,
                stringResource(if (open) R.string.video_other_titles_hide else R.string.video_other_titles_show),
            )
        }
        if (open) for (o in t.others) {
            HorizontalDivider()
            ListItem(
                headlineContent = {
                    Text(if (o.role == "play_all") stringResource(R.string.video_play_all) else titleLabel(t, o.id))
                },
                supportingContent = {
                    Text(
                        listOfNotNull(
                            if (o.role == "play_all") titleLabel(t, o.id) else null,
                            o.lengthMs?.let(::formatDuration),
                            if (o.role == "extra") stringResource(R.string.video_extra) else null,
                        ).joinToString(" · "),
                    )
                },
                trailingContent = onNumber?.let { number ->
                    { TextButton(onClick = { number(o.id) }) { Text(stringResource(R.string.video_make_episode)) } }
                },
                colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                modifier = Modifier.clickable { onPlayTitle(o.id, true) },
            )
        }
    }
}

/** The discs of the season hold more episodes than the episode guide lists: an extra may count as one. */
@Composable
private fun SeasonCountNote(t: DiscTitles) {
    val c = t.seasonCount ?: return
    if (c.guide <= 0 || c.episodes <= c.guide) return
    Text(
        stringResource(R.string.video_season_count_more, c.episodes, c.guide),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.error,
        modifier = Modifier.padding(vertical = 4.dp),
    )
}

/**
 * The episode guide numbers the seasons otherwise than the discs (TVmaze
 * numbers some series' seasons by year): how the names are found, or why
 * there are none (0.7.13).
 */
@Composable
private fun GuideSeasonsNote(v: Video, t: DiscTitles, details: VideoDetails?) {
    val season = v.season ?: return
    val order = t.seriesOrder
    val text = if (order != null) {
        val (g0, g1) = order.guideSeasons.takeIf { it.size == 2 } ?: return
        val seasons = if (g0 == g1) g0.toString() else "$g0–$g1"
        val onDiscs = order.seasons.lastOrNull()?.getOrNull(2)
        when {
            onDiscs == null || order.seasons.none { it.firstOrNull() == season } -> stringResource(R.string.video_guide_order_gap, seasons)
            else -> stringResource(
                R.string.video_guide_order,
                seasons,
                plural(R.plurals.count_episodes, onDiscs),
                plural(R.plurals.count_episodes, order.guide),
            ) +
                (if (!order.exact) " " + stringResource(R.string.video_guide_order_estimated) else "")
        }
    } else {
        val guide = details?.episodes.orEmpty().map { it.season }.distinct().sorted()
        if (guide.isEmpty() || guide.any { it in season..(v.lastSeason ?: season) }) return
        val seasons = if (guide.size == 1) guide[0].toString() else "${guide.first()}–${guide.last()}"
        stringResource(R.string.video_guide_no_season, season, seasons)
    }
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(vertical = 4.dp))
}

/** "S2 E5", or just the number without a season. */
@Composable
private fun episodePos(season: Int?, episode: Int): String =
    if (season == null) episode.toString() else stringResource(R.string.video_episode_pos, season, episode)

/** How a title is named: Blu-ray playlists by number, other titles counted from 1. */
@Composable
fun titleLabel(playlists: Boolean, id: Long): String =
    if (playlists) stringResource(R.string.video_playlist_n, id) else stringResource(R.string.video_title_n, id + 1)

@Composable
fun titleLabel(t: DiscTitles, id: Long): String = titleLabel(t.playlists, id)

/**
 * How the first episode number of the disc was found: counted on from the
 * earlier discs (which ones, with their numbers), or estimated because one
 * is missing (tap to correct).
 */
@Composable
private fun NumberingBasis(t: DiscTitles, onNumbering: (Boolean) -> Unit) {
    if (t.episodesSet || t.firstEpisodeFrom == "set") return
    val guessed = t.firstEpisodeFrom == "guessed"
    if (t.episodeBasis.isEmpty()) {
        // An older player: it only says that the numbers are guessed.
        if (guessed) {
            Text(
                stringResource(R.string.video_numbering_guessed),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.clickable { onNumbering(true) }.padding(vertical = 4.dp),
            )
        }
        return
    }
    val items = t.episodeBasis.map { b ->
        // A disc of other seasons: "Season 5 · disc 2", "Seasons 5–6 · disc 1".
        val disc = b.seasons?.takeIf { it.size == 2 }?.let { (f, l) ->
            if (f == l) stringResource(R.string.video_season_disc, f, b.disc) else stringResource(R.string.video_seasons_disc, f, l, b.disc)
        } ?: stringResource(R.string.video_disc, b.disc)
        val first = episodePos(b.firstSeason, b.first)
        // Within one season the last needs no season again ("S1 E4–6").
        val last = if (b.lastSeason == b.firstSeason) b.last.toString() else episodePos(b.lastSeason, b.last)
        when {
            b.from == "set" -> stringResource(R.string.video_basis_item_set, disc, episodePos(b.lastSeason, b.last))
            b.last < b.first && b.lastSeason == b.firstSeason -> stringResource(R.string.video_basis_item_none, disc)
            b.from == "guessed" -> stringResource(R.string.video_basis_item_guessed, disc, first, last)
            else -> stringResource(R.string.video_basis_item, disc, first, last)
        }
    }.joinToString(", ")
    Text(
        stringResource(if (guessed) R.string.video_basis_guessed else R.string.video_basis_counted, items),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = (if (guessed) Modifier.clickable { onNumbering(true) } else Modifier).padding(vertical = 4.dp),
    )
}

/**
 * Set the episode of one title: picked from the season's episodes (from the
 * episode guide), or a number typed in; no episode (0), or counted (null).
 * With [otherSeasons] the season can be another than the disc's.
 */
@Composable
private fun TitleEpisodeDialog(
    label: String,
    current: Int?,
    currentSeason: Int?,
    discSeason: Int?,
    isEpisode: Boolean,
    guide: List<EpisodeInfo>,
    holders: Map<Pair<Int, Int>, String>,
    otherSeasons: Boolean,
    /** Episodes the title holds now. */
    currentCount: Int = 1,
    /** The player takes titles holding several episodes. */
    counts: Boolean = false,
    onDismiss: () -> Unit,
    onSet: (Int?, Int?, Int) -> Unit,
) {
    var text by rememberSaveable { mutableStateOf(current?.toString().orEmpty()) }
    var count by rememberSaveable { mutableStateOf(currentCount) }
    var seasonText by rememberSaveable { mutableStateOf((currentSeason ?: discSeason)?.toString().orEmpty()) }
    val n = text.trim().toIntOrNull()?.takeIf { it in 1..9999 }
    val season = seasonText.trim().toIntOrNull()?.takeIf { it in 0..999 } ?: discSeason
    val seasons = (guide.map { it.season } + listOfNotNull(discSeason)).distinct().sorted()
    val listed = guide.filter { it.season == season }.sortedBy { it.number }
    // On small screens the dialog scrolls as a whole (so its buttons stay
    // reachable) and the list of episodes takes at most a third of it.
    val windowHeight = androidx.compose.ui.platform.LocalWindowInfo.current.containerSize.height
    val listHeight = minOf(260.dp, with(androidx.compose.ui.platform.LocalDensity.current) { windowHeight.toDp() } / 3)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.video_episode_number_title, label)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(stringResource(R.string.video_episode_number_text))
                Spacer(Modifier.height(8.dp))
                if (otherSeasons && seasons.size > 1) {
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        for (s in seasons) {
                            FilterChip(
                                selected = s == season,
                                onClick = { seasonText = s.toString() },
                                label = { Text(stringResource(R.string.video_season, s)) },
                            )
                        }
                    }
                }
                if (listed.isNotEmpty()) {
                    Text(stringResource(R.string.video_pick_episode), style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(top = 4.dp))
                    LazyColumn(Modifier.heightIn(max = listHeight)) {
                        items(listed, key = { "${it.season}/${it.number}" }) { e ->
                            val holder = holders[e.season to e.number]
                            ListItem(
                                headlineContent = { Text(listOfNotNull(e.number.toString(), e.name).joinToString(" · "), maxLines = 2, overflow = TextOverflow.Ellipsis) },
                                supportingContent = holder?.let { { Text(stringResource(R.string.video_episode_taken, it)) } },
                                leadingContent = { RadioButton(selected = n == e.number && season == e.season, onClick = null) },
                                modifier = Modifier.clickable {
                                    text = e.number.toString()
                                    seasonText = e.season.toString()
                                },
                            )
                        }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
                    if (otherSeasons) {
                        OutlinedTextField(
                            value = seasonText,
                            onValueChange = { seasonText = it.filter(Char::isDigit).take(3) },
                            label = { Text(stringResource(R.string.video_pick_season)) },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                            modifier = Modifier.width(96.dp),
                        )
                    }
                    OutlinedTextField(
                        value = text,
                        onValueChange = { text = it.filter(Char::isDigit).take(4) },
                        label = { Text(stringResource(R.string.video_pick_number)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.width(120.dp),
                    )
                }
                if (counts) {
                    // A double-length pilot the guide lists as two episodes.
                    Text(stringResource(R.string.video_title_episode_count), style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(top = 8.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        for (c in 1..4) {
                            FilterChip(selected = c == count, onClick = { count = c }, label = { Text(c.toString()) })
                        }
                    }
                }
                Row {
                    if (isEpisode) TextButton(onClick = { onSet(0, null, 1) }) { Text(stringResource(R.string.video_no_episode)) }
                    TextButton(onClick = { onSet(null, null, 1) }) { Text(stringResource(R.string.video_count_again)) }
                }
            }
        },
        confirmButton = { TextButton(onClick = { onSet(n, season, count) }, enabled = n != null) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/**
 * Name a title, e.g. a double episode the guide lists as two parts; the
 * name from the episode guide again with [guide] (null: none).
 */
@Composable
private fun TitleNameDialog(label: String, current: String?, guide: String?, onDismiss: () -> Unit, onSet: (String?) -> Unit) {
    var text by rememberSaveable { mutableStateOf(current ?: guide.orEmpty()) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.video_title_rename_title, label)) },
        text = {
            Column {
                Text(stringResource(R.string.video_title_rename_text))
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it.take(200) },
                    label = { Text(stringResource(R.string.video_title_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (current != null) {
                    TextButton(onClick = { onSet(null) }) { Text(stringResource(R.string.video_title_name_guide)) }
                }
            }
        },
        confirmButton = { TextButton(onClick = { onSet(text.trim().ifEmpty { null }) }) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

@Composable
private fun FirstEpisodeDialog(season: Int, current: Int, onDismiss: () -> Unit, onSet: (Int?) -> Unit) {
    var text by rememberSaveable { mutableStateOf(current.toString()) }
    val n = text.trim().toIntOrNull()?.takeIf { it in 0..9999 }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.video_first_episode_title)) },
        text = {
            Column {
                Text(stringResource(R.string.video_first_episode_text, season))
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it.filter(Char::isDigit).take(4) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                )
            }
        },
        confirmButton = { TextButton(onClick = { onSet(n) }, enabled = n != null) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = {
            Row {
                TextButton(onClick = { onSet(null) }) { Text(stringResource(R.string.video_count_again)) }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
            }
        },
    )
}
