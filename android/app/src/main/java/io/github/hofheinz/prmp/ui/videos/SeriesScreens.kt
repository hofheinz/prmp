package io.github.hofheinz.prmp.ui.videos

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.FormatListNumbered
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Replay
import androidx.compose.material.icons.filled.VideoLibrary
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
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
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loaded
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceChips
import io.github.hofheinz.prmp.ui.components.ChoiceRow
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.PlayingMark
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rowColors
import io.github.hofheinz.prmp.ui.formatDuration
import io.github.hofheinz.prmp.ui.plural

/**
 * One entry of the list of films: the videos of one work
 * ([Video.groupKey]), in order. A film is mostly one video; its discs or
 * copies (as DVD and Blu-ray, or twice) and the discs of a series are
 * several, each with its own playback state.
 */
data class VideoEntry(val discs: List<Video>) {
    val first: Video get() = discs.first()
    val key: String get() = first.groupKey
    val series: Boolean get() = discs.any { it.series }
    val watched: Boolean get() = discs.all { it.watched }
    val seasons: List<Int> get() = discs.flatMap { d -> d.season?.let { it..(d.lastSeason ?: it) }?.toList().orEmpty() }.distinct().sorted()
    val kinds: List<String> get() = discs.map { it.kind }.distinct()

    /**
     * What to go on with: the last disc that was started, after one seen to
     * its end the next. Copies of a film do not follow each other.
     */
    val next: Video get() {
        val last = discs.indexOfLast { it.watched || it.resumeMs != null }
        val v = discs.getOrNull(last) ?: return first
        return when {
            v.resumeMs != null -> v
            v.season == null && v.disc == null -> first
            else -> discs.getOrNull(last + 1) ?: first
        }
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

/** Videos of one work become one entry, where the first of them stood. */
fun groupVideos(videos: List<Video>): List<VideoEntry> = videos.groupBy { it.groupKey }.values.map { VideoEntry(sortDiscs(it)) }

/**
 * A row of a group: its disc ("Disc 2"), with its kind where the group
 * has several ([mixed]) or it has no disc number ("Disc 1 · Blu-ray", "DVD").
 */
@Composable
fun discRowLabel(v: Video, mixed: Boolean): String = listOfNotNull(
    v.disc?.let { stringResource(R.string.video_disc, it) },
    if (mixed || (v.disc == null && !v.series)) kindLabel(v.kind) ?: stringResource(R.string.video_kind_file) else null,
).joinToString(" · ").ifEmpty { v.title }

/** "Season 2 · disc 3" ("Seasons 5–6 · disc 1"), or what is known of it. */
@Composable
fun discLabel(v: Video): String? = when {
    v.season != null && v.lastSeason != null && v.disc != null -> stringResource(R.string.video_seasons_disc, v.season, v.lastSeason, v.disc)
    v.season != null && v.disc != null -> stringResource(R.string.video_season_disc, v.season, v.disc)
    v.season != null -> seasonsLabel(v.season, v.lastSeason)
    v.disc != null -> stringResource(R.string.video_disc, v.disc)
    else -> null
}

/** "Season 5" or "Seasons 5–6". */
@Composable
fun seasonsLabel(first: Int, last: Int?): String =
    if (last == null || last == first) stringResource(R.string.video_season, first) else stringResource(R.string.video_seasons, first, last)

/** Which episodes a disc holds: "Episodes 5–8", or "S5 E7 – S6 E2" without a season of its own, or of several. */
@Composable
private fun episodeRange(t: DiscTitles?): String? {
    val numbered = t?.episodes?.filter { it.episode != null } ?: return null
    val own = numbered.filter { it.season == null }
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
    val first = own.first().episode!!
    val last = own.last().let { it.lastEpisode ?: it.episode!! }
    return if (last == first) stringResource(R.string.video_episode_n, first) else stringResource(R.string.video_episodes_range, first, last)
}

/** The name of a title of disc [v]: the one given to it, else the [guide]'s (of several episodes as one: "Pilot" for "Pilot (1)" and "Pilot (2)"). */
private fun TitleInfo.nameOn(v: Video, guide: VideoDetails?): String? = name ?: guide?.episodesName(season ?: v.season, episode, lastEpisode)

/** A series, or a film of several discs or copies: its discs with their episodes; [onDisc] opens one. */
@Composable
fun SeriesScreen(onBack: () -> Unit, onDisc: (Long) -> Unit) {
    val vm: SeriesViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val more by vm.more.collectAsStateWithLifecycle()
    val e = state.value?.discs?.takeIf { it.isNotEmpty() }?.let(::VideoEntry)
    Column(Modifier.fillMaxSize()) {
        AppBar(e?.first?.title.orEmpty(), onBack, help = if (e?.series == true) "videos-series" else "videos")
        LoadBox(state, vm::retry) {
            if (e == null) {
                EmptyText(stringResource(R.string.error_not_found))
                return@LoadBox
            }
            // Several kinds (DVD and Blu-ray): each row says which.
            val labels = e.discs.associate { it.id to discRowLabel(it, e.kinds.size > 1) }
            // Rows that would read alike (the same disc twice) show their file.
            val alike = labels.values.groupingBy { it }.eachCount().filterValues { it > 1 }.keys
            ScrollList(contentPadding = PaddingValues(vertical = 16.dp)) {
                item(key = "head") { SeriesHead(e, more.details) }
                for ((seasons, discs) in e.discs.groupBy { it.season to it.lastSeason }) {
                    val (season, last) = seasons
                    // A film's discs and copies: one list without a heading.
                    if (e.series) item(key = "season$season-$last") {
                        SectionTitle(season?.let { seasonsLabel(it, last) } ?: stringResource(R.string.video_episodes))
                    }
                    items(discs, key = { it.id }) { d ->
                        val label = labels.getValue(d.id)
                        DiscRow(vm, d, label, d.path.substringAfterLast('/').takeIf { label in alike }, more.titles[d.id], more.details) { onDisc(d.id) }
                    }
                }
            }
        }
    }
}

@Composable
private fun SeriesHead(e: VideoEntry, d: VideoDetails?) {
    val v = e.first
    Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            VideoPoster(v, 512, Modifier.width(120.dp), corner = 8.dp)
            Column(Modifier.weight(1f)) {
                Text(v.title, style = MaterialTheme.typography.titleLarge)
                Text(
                    listOfNotNull(v.year?.toString(), kindsLabel(e.kinds).takeUnless { e.series }, discCount(e.discs)).joinToString(" · "),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
                d?.description?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            }
        }
        v.plot?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
    }
}

/** A disc or copy: its episodes, how far it was seen; tap opens it, ⋮ or a long press plays it. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun DiscRow(vm: SeriesViewModel, v: Video, label: String, file: String?, t: DiscTitles?, details: VideoDetails?, onOpen: () -> Unit) {
    val menu = rememberMenu()
    val here = rememberVideoHere(v.id)
    val seen = t?.episodes?.count { it.watched } ?: 0
    val names = remember(v, t, details) {
        val guide = details?.inSeriesOrder(t?.seriesOrder)
        t?.episodes.orEmpty().mapNotNull { it.nameOn(v, guide) }.joinToString(", ").ifEmpty { null }
    }
    val lines = listOfNotNull(
        file,
        listOfNotNull(episodeRange(t), names).joinToString(": ").ifEmpty { null },
        if (!v.watched && seen > 0) stringResource(R.string.video_watched_of, seen, t?.episodes?.size ?: 0) else null,
        v.resumeMs?.takeUnless { v.series }?.let { playLabel(it) },
    )
    ListItem(
        headlineContent = { Text(label) },
        supportingContent = {
            Column {
                for (l in lines) Text(l, maxLines = 3, overflow = TextOverflow.Ellipsis)
                SeenBar(seenShare(v.resumeMs, v.resumeLengthMs), Modifier.padding(top = 4.dp).widthIn(max = 240.dp))
            }
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (here != null) PlayingMark()
                if (v.watched) WatchedMark()
                MoreMenu(menu) { VideoMenu(v, null, { vm.play(v.id, it) }, { vm.reset(v.id) }) }
            }
        },
        colors = rowColors(here != null),
        modifier = Modifier.combinedClickable(onLongClick = menu::show, onClick = onOpen),
    )
    HorizontalDivider()
}

/** Buttons for a disc of a series: go on with the next episode, or from the first. */
@Composable
fun SeriesPlayButtons(v: Video, t: DiscTitles?, onPlay: (resume: Boolean) -> Unit) {
    val eps = t?.episodes.orEmpty()
    val left = eps.firstOrNull { it.id == v.resumeTitle }?.takeIf { v.resumeMs != null }
    val next = left ?: eps.firstOrNull { !it.watched }
    val started = eps.any { it.watched || it.resumeMs != null }
    val n = next?.episode
    val at = if (left != null) v.resumeMs else next?.resumeMs
    Button(onClick = { onPlay(true) }) {
        IconText(
            Icons.Filled.PlayArrow,
            when {
                n == null || !started -> stringResource(R.string.action_play)
                at != null -> stringResource(R.string.video_continue_episode_at, n, formatDuration(at))
                else -> stringResource(R.string.video_continue_episode, n)
            },
        )
    }
    if (started) OutlinedButton(onClick = { onPlay(false) }) { IconText(Icons.Filled.Replay, stringResource(R.string.video_first_episode)) }
}

/** The titles of a disc of a series: its episodes with names and summaries, then the rest; [guide] the details with its episodes. */
@Composable
fun EpisodeList(
    vm: VideoViewModel,
    v: Video,
    here: Here?,
    titles: Loaded<DiscTitles>,
    guide: VideoDetails?,
    numbering: Boolean,
    onNumbering: (Boolean) -> Unit,
) {
    // The titles whose number and name are being set.
    var numbered by rememberSaveable { mutableStateOf<Long?>(null) }
    var named by rememberSaveable { mutableStateOf<Long?>(null) }
    var others by rememberSaveable { mutableStateOf(false) }
    SectionTitle(stringResource(R.string.video_episodes), inset = false)
    LoadBox(titles, vm::retryTitles) { t ->
        if (!t.known) {
            Hint(stringResource(R.string.video_titles_unknown), inset = false)
            return@LoadBox
        }
        // A disc without a season, or of several, is numbered by its titles
        // (season and episode); the titles after one count on from it.
        val seasonless = v.season == null || v.lastSeason != null
        val unnumbered = v.season == null && t.episodes.isNotEmpty() && t.episodes.all { it.episode == null }
        val estimated = t.firstEpisodeFrom == "guessed" && !t.episodesSet
        NumberingBasis(t)
        if (unnumbered) Hint(stringResource(R.string.video_seasonless_hint), inset = false)
        if (unnumbered || estimated) TextButton(onClick = { onNumbering(true) }) { Text(stringResource(R.string.video_set_first_episode)) }
        val edit = @Composable { id: Long ->
            MenuItem(R.string.video_episode_number, Icons.Filled.FormatListNumbered) { numbered = id }
            MenuItem(R.string.action_rename, Icons.Filled.Edit) { named = id }
        }
        for (e in t.episodes) {
            val info = guide?.episode(e.season ?: v.season, e.episode)
            TitleRow(vm, e, here?.title(e.id), episodeLabel(v, t, e, guide), info?.airdate, info?.summary) { edit(e.id) }
        }
        SeasonCountNote(t)
        GuideSeasonsNote(v, t, guide)
        if (t.others.isNotEmpty()) OtherTitles(vm, t, here, others, { others = !others }, edit)
        if (!guide?.episodes.isNullOrEmpty()) {
            Text(stringResource(R.string.video_episodes_source), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (numbering && !seasonless) {
            FirstEpisodeDialog(v.season, t.firstEpisode ?: 1, { onNumbering(false) }, vm::setFirstEpisode)
        }
        val id = numbered ?: if (numbering && seasonless) t.episodes.firstOrNull()?.id else null
        t.titles.firstOrNull { it.id == id }?.let { e ->
            TitleEpisodeDialog(
                v, t, e, guide?.episodes.orEmpty(),
                onDismiss = {
                    numbered = null
                    onNumbering(false)
                },
            ) { n, season, count -> vm.setTitleEpisode(e.id, n, season?.takeIf { it != v.season }, count) }
        }
        t.titles.firstOrNull { it.id == named }?.let { e ->
            NameDialog(
                stringResource(R.string.video_title_rename_title, titleLabel(t, e.id)),
                e.nameOn(v, guide).orEmpty(),
                valid = { true },
                onDismiss = { named = null },
                extra = { Hint(stringResource(R.string.video_title_rename_text), inset = false) },
            ) { vm.setTitleName(e.id, it.ifEmpty { null }) }
        }
    }
}

/** An episode's number and name: "5 · The Cage", "Season 5, episode 7 · …" of another season than the disc's; without either, its title. */
@Composable
private fun episodeLabel(v: Video, t: DiscTitles, e: TitleInfo, guide: VideoDetails?): String {
    val name = e.nameOn(v, guide)
    val through = e.lastEpisode?.let { "–$it" }.orEmpty()
    val number = when {
        e.episode == null -> null
        e.season != null -> stringResource(R.string.video_season_episode, e.season, e.episode) + through
        name != null -> "${e.episode}$through"
        else -> stringResource(R.string.video_episode_n, e.episode) + through
    }
    return listOfNotNull(number, name).joinToString(" · ").ifEmpty { titleLabel(t, e.id) }
}

/**
 * One title of a disc: its [name], below it whether it plays, its length
 * and a [note], how much of it was seen, and a [summary]. Tap plays it from
 * where it was left, or pauses it; its menu (⋮ or a long press) has [entries] of
 * its own between playing it and taking back that it was watched.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TitleRow(
    vm: VideoViewModel,
    t: TitleInfo,
    here: Here?,
    name: String,
    note: String? = null,
    summary: String? = null,
    entries: @Composable () -> Unit,
) {
    val repo = LocalContext.current.app.repository
    val menu = rememberMenu()
    var expanded by rememberSaveable(t.id) { mutableStateOf(false) }
    val seen = seenShare(t.resumeMs, t.lengthMs)
    Column(
        Modifier.fillMaxWidth().combinedClickable(onLongClick = menu::show) {
            when (here) {
                null -> vm.play(true, t.id)
                is Here.Playing -> repo.togglePlay()
                is Here.Starting -> repo.onItsWay(here.what)
            }
        }.padding(vertical = 8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(name, style = MaterialTheme.typography.bodyLarge)
                Text(
                    listOfNotNull(
                        hereNote(here),
                        t.lengthMs?.let(::formatDuration),
                        note,
                        if (t.resumeMs != null && seen == null) stringResource(R.string.video_started) else null,
                    ).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = if (here != null) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (here != null) RowPlayButton(here)
            if (t.watched) WatchedMark()
            MoreMenu(menu) {
                if (here == null) MenuItem(playLabel(t.resumeMs), Icons.Filled.PlayArrow) { vm.play(true, t.id) }
                if (here != null || t.resumeMs != null) MenuItem(R.string.video_from_start, Icons.Filled.Replay) { vm.play(false, t.id) }
                entries()
                ResetItem(t.watched, t.resumeMs != null) { vm.reset(t.id) }
            }
        }
        SeenBar(seen, Modifier.padding(top = 4.dp))
        if (summary != null) {
            Text(
                summary,
                style = MaterialTheme.typography.bodySmall,
                maxLines = if (expanded) Int.MAX_VALUE else 3,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.combinedClickable(onLongClick = menu::show) { expanded = !expanded }.padding(vertical = 4.dp),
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
    vm: VideoViewModel,
    t: DiscTitles,
    here: Here?,
    open: Boolean,
    onToggle: () -> Unit,
    edit: @Composable (Long) -> Unit,
) {
    val playAll = t.others.count { it.role == "play_all" }
    val extras = t.others.size - playAll
    OutlinedCard(onClick = onToggle, modifier = Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp)) {
        Row(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Filled.VideoLibrary, null, tint = MaterialTheme.colorScheme.primary)
            Column(Modifier.weight(1f).padding(horizontal = 16.dp)) {
                Text(stringResource(R.string.video_other_titles_n, t.others.size), style = MaterialTheme.typography.titleMedium)
                Text(
                    listOfNotNull(
                        if (playAll > 0) stringResource(R.string.video_play_all) else null,
                        if (extras > 0) plural(R.plurals.video_extras_n, extras) else null,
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
    }
    if (open) for (o in t.others) {
        val title = titleLabel(t, o.id)
        val role = stringResource(if (o.role == "play_all") R.string.video_play_all else R.string.video_extra)
        TitleRow(vm, o, here?.title(o.id), o.name ?: title, listOfNotNull(title.takeIf { o.name != null }, role).joinToString(" · ")) { edit(o.id) }
    }
}

/** A remark about the episodes of a disc. */
@Composable
private fun Note(text: String, color: Color = MaterialTheme.colorScheme.onSurfaceVariant) =
    Text(text, style = MaterialTheme.typography.bodySmall, color = color, modifier = Modifier.padding(vertical = 4.dp))

/** The discs of the season hold more episodes than the episode guide lists: an extra may count as one. */
@Composable
private fun SeasonCountNote(t: DiscTitles) {
    val c = t.seasonCount ?: return
    if (c.guide > 0 && c.episodes > c.guide) {
        Note(stringResource(R.string.video_season_count_more, c.episodes, c.guide), MaterialTheme.colorScheme.error)
    }
}

/**
 * The episode guide numbers the seasons otherwise than the discs (TVmaze
 * numbers some series' seasons by year): how the names are found, or why
 * there are none.
 */
@Composable
private fun GuideSeasonsNote(v: Video, t: DiscTitles, details: VideoDetails?) {
    val season = v.season ?: return
    val order = t.seriesOrder
    if (order != null) {
        val (g0, g1) = order.guideSeasons.takeIf { it.size == 2 } ?: return
        val seasons = if (g0 == g1) g0.toString() else "$g0–$g1"
        val onDiscs = order.seasons.lastOrNull()?.getOrNull(2)
        if (onDiscs == null || order.seasons.none { it.firstOrNull() == season }) {
            Note(stringResource(R.string.video_guide_order_gap, seasons))
        } else {
            val text = stringResource(R.string.video_guide_order, seasons, plural(R.plurals.count_episodes, onDiscs), plural(R.plurals.count_episodes, order.guide))
            Note(if (order.exact) text else text + " " + stringResource(R.string.video_guide_order_estimated))
        }
    } else {
        val guide = details?.episodes.orEmpty().map { it.season }.distinct().sorted()
        if (guide.isEmpty() || guide.any { it in season..(v.lastSeason ?: season) }) return
        Note(stringResource(R.string.video_guide_no_season, season, if (guide.size == 1) guide[0].toString() else "${guide.first()}–${guide.last()}"))
    }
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
 * is missing.
 */
@Composable
private fun NumberingBasis(t: DiscTitles) {
    if (t.episodesSet || t.firstEpisodeFrom == "set" || t.episodeBasis.isEmpty()) return
    val discs = t.episodeBasis.map { b ->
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
    Note(stringResource(if (t.firstEpisodeFrom == "guessed") R.string.video_basis_guessed else R.string.video_basis_counted, discs))
}

/** A field for a number of at most [digits] digits. */
@Composable
private fun NumberField(value: String, digits: Int, label: String?, modifier: Modifier = Modifier, onChange: (String) -> Unit) = OutlinedTextField(
    value = value,
    onValueChange = { onChange(it.filter(Char::isDigit).take(digits)) },
    label = label?.let { { Text(it) } },
    singleLine = true,
    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
    modifier = modifier,
)

/**
 * Set the episode of title [e] of disc [v]: picked from the season's
 * episodes ([guide], the episode guide's), or a number typed in; no episode
 * (0), or counted (null). The season can be another than the disc's, and
 * one title can hold several episodes. [onSet] gets episode, season and count.
 */
@Composable
private fun TitleEpisodeDialog(
    v: Video,
    t: DiscTitles,
    e: TitleInfo,
    guide: List<EpisodeInfo>,
    onDismiss: () -> Unit,
    onSet: (Int?, Int?, Int) -> Unit,
) {
    var text by rememberSaveable { mutableStateOf(e.episode?.toString().orEmpty()) }
    var count by rememberSaveable { mutableIntStateOf(e.episodeCount) }
    var seasonText by rememberSaveable { mutableStateOf((e.season ?: v.season)?.toString().orEmpty()) }
    val n = text.toIntOrNull()?.takeIf { it >= 1 }
    val season = seasonText.toIntOrNull() ?: v.season
    val seasons = (guide.map { it.season } + listOfNotNull(v.season)).distinct().sorted()
    val listed = guide.filter { it.season == season }.sortedBy { it.number }
    // Which title holds each episode now, to show it in the list.
    val holders = t.episodes.filter { it.id != e.id && it.episode != null }
        .associate { ((it.season ?: v.season ?: 0) to it.episode!!) to titleLabel(t, it.id) }
    // On small screens the dialog scrolls as a whole (so its buttons stay
    // reachable) and the list of episodes takes at most a third of it.
    val windowHeight = LocalWindowInfo.current.containerSize.height
    val listHeight = minOf(260.dp, with(LocalDensity.current) { windowHeight.toDp() } / 3)
    fun set(n: Int?, season: Int?, count: Int) {
        onDismiss()
        onSet(n, season, count)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.video_episode_number_title, titleLabel(t, e.id))) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(stringResource(R.string.video_episode_number_text))
                Spacer(Modifier.height(8.dp))
                if (seasons.size > 1) {
                    ChoiceChips(seasons, season, { stringResource(R.string.video_season, it ?: 0) }, inset = false) { seasonText = it.toString() }
                }
                if (listed.isNotEmpty()) {
                    Text(stringResource(R.string.video_pick_episode), style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(top = 4.dp))
                    LazyColumn(Modifier.heightIn(max = listHeight)) {
                        items(listed, key = { it.number }) { g ->
                            ChoiceRow(
                                listOfNotNull(g.number.toString(), g.name).joinToString(" · "),
                                selected = n == g.number,
                                detail = holders[g.season to g.number]?.let { stringResource(R.string.video_episode_taken, it) },
                            ) { text = g.number.toString() }
                        }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
                    NumberField(seasonText, 3, stringResource(R.string.video_pick_season), Modifier.width(96.dp)) { seasonText = it }
                    NumberField(text, 4, stringResource(R.string.video_pick_number), Modifier.width(120.dp)) { text = it }
                }
                // A double-length pilot the guide lists as two episodes.
                Text(stringResource(R.string.video_title_episode_count), style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(top = 8.dp))
                ChoiceChips((1..4).toList(), count, { it.toString() }, inset = false) { count = it }
                FlowRow {
                    if (e.role == "episode") TextButton(onClick = { set(0, null, 1) }) { Text(stringResource(R.string.video_no_episode)) }
                    TextButton(onClick = { set(null, null, 1) }) { Text(stringResource(R.string.video_count_again)) }
                }
            }
        },
        confirmButton = { TextButton(onClick = { set(n, season, count) }, enabled = n != null) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** Set the number of the first episode on a disc of [season]; null: counted. */
@Composable
private fun FirstEpisodeDialog(season: Int, current: Int, onDismiss: () -> Unit, onSet: (Int?) -> Unit) {
    var text by rememberSaveable { mutableStateOf(current.toString()) }
    val n = text.toIntOrNull()
    fun set(first: Int?) {
        onDismiss()
        onSet(first)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.video_first_episode_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.video_first_episode_text, season))
                NumberField(text, 4, null) { text = it }
                TextButton(onClick = { set(null) }) { Text(stringResource(R.string.video_count_again)) }
            }
        },
        confirmButton = { TextButton(onClick = { set(n) }, enabled = n != null) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
