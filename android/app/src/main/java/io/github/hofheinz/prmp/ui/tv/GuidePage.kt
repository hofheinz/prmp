package io.github.hofheinz.prmp.ui.tv

import android.app.Application
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.GuideDay
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.LocalDate
import java.time.ZoneId

/** A day of the illustrated TV guide: [data] once loaded, else [error] or on its way. */
data class GuidePageUi(
    val day: LocalDate,
    val data: GuideDay? = null,
    val error: String? = null,
    /** The last day the guide has anything for. */
    val last: LocalDate = day,
)

/** Loads the programmes of all channels, one TV day at a time; days seen are kept until the guide changes. */
class GuidePageViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val days = mutableMapOf<LocalDate, GuideDay>()
    private val _state = MutableStateFlow(GuidePageUi(tvDay(System.currentTimeMillis() / 1000)))
    val state: StateFlow<GuidePageUi> = _state.asStateFlow()
    private var loading: Job? = null

    init {
        load()
        viewModelScope.launch {
            repo.tvChanged.collect {
                days.clear()
                load()
            }
        }
    }

    fun show(day: LocalDate) {
        if (day == _state.value.day) return
        _state.update { it.copy(day = day, data = days[day], error = null) }
        if (days[day] == null) load()
    }

    /** The day shown, again; what is there stays until the new one arrives. */
    fun load() {
        val day = _state.value.day
        loading?.cancel()
        _state.update { it.copy(error = null) }
        loading = viewModelScope.launch {
            try {
                val from = DayPart.EARLY.start(day)
                val d = repo.api!!.guideDay(from, DayPart.NIGHT.end(day))
                days[day] = d
                val last = if (d.until > 0) tvDay(d.until - 1) else day
                _state.update { if (it.day == day) it.copy(data = d, last = last) else it }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { if (it.day == day) it.copy(error = e.message ?: e.toString()) else it }
            }
        }
    }
}

/** Heights of the channels' names and of the headings of the parts of the day. */
private val HEAD = 34.dp
private val BAR = 24.dp
private val PRIME_BAR = 28.dp

/**
 * The illustrated TV guide, like a printed one: a column for each channel,
 * side by side, with pictures and descriptions where there is room. The
 * parts of the day begin at the same height in all columns. [channels]: the
 * visible ones, in list order; [groups] and [group]: to show only some;
 * [narrow]: more columns at once. A tap on a programme opens its details
 * ([onProgramme]), one on a channel's name all of its programmes; the
 * button at the bottom opens the search ([onSearch]).
 */
@Composable
fun GuidePage(
    channels: List<Channel>,
    groups: List<String>,
    group: String?,
    onGroup: (String?) -> Unit,
    narrow: Boolean,
    recordings: List<Recording>,
    now: Long,
    onProgramme: (Channel, Programme) -> Unit,
    onChannel: (Channel) -> Unit,
    onSearch: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val vm: GuidePageViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val today = tvDay(now)
    // Opened yesterday and looked at again: today.
    LaunchedEffect(today) { if (state.day < today) vm.show(today) }
    val place = rememberPlace()
    Column(modifier.fillMaxSize()) {
        DayChips(today, state.day, state.last, groups, group, onGroup) { day ->
            if (place.goal == null) place.goal = Goal.SAME
            vm.show(day)
        }
        val data = state.data
        val columns = remember(data, channels, group) {
            val byId = channels.associateBy { it.id }
            data?.channels.orEmpty().mapNotNull { c -> byId[c.channel]?.takeIf { group == null || it.group == group }?.let { it to c.programmes } }
        }
        when {
            data == null && state.error != null -> Notice(state.error.orEmpty(), vm::load)
            data == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            columns.isEmpty() -> Notice(stringResource(if (data.fetched == 0L) R.string.guide_missing else R.string.guide_empty), null)
            else -> Page(columns, state.day, today, narrow, recordings, now, place, { vm.show(today) }, onProgramme, onChannel, onSearch)
        }
    }
}

/** Where to scroll to: as when opened, the same part of the day as before, now, or 20:15. */
private enum class Goal { FIRST, SAME, NOW, PRIME }

/** Where one is on the page; stays while another day is loaded. */
private class Place(val scroll: ScrollState, val across: LazyListState, goal: MutableState<Goal?>, part: MutableState<DayPart>) {
    /** Where to go once the page is set; null: there already. */
    var goal by goal

    /** The part of the day at the top, to come back to on another day. */
    var part by part
}

@Composable
private fun rememberPlace(): Place {
    val scroll = rememberScrollState()
    val across = rememberLazyListState()
    val goal = rememberSaveable { mutableStateOf<Goal?>(Goal.FIRST) }
    val part = rememberSaveable { mutableStateOf(DayPart.PRIME) }
    return remember(scroll, across) { Place(scroll, across, goal, part) }
}

@Composable
private fun Notice(text: String, onRetry: (() -> Unit)?) {
    Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant)
        if (onRetry != null) Button(onClick = onRetry) { Text(stringResource(R.string.action_retry)) }
    }
}

/** The days the guide has, and before them the channels' groups, if there are several. */
@Composable
private fun DayChips(
    today: LocalDate,
    day: LocalDate,
    last: LocalDate,
    groups: List<String>,
    group: String?,
    onGroup: (String?) -> Unit,
    onDay: (LocalDate) -> Unit,
) {
    val days = remember(today, last, day) { generateSequence(today) { it.plusDays(1) }.takeWhile { it <= maxOf(last, day) }.take(15).toList() }
    val state = rememberLazyListState()
    val first = if (groups.size > 1) 1 else 0
    LaunchedEffect(day, first) { state.animateScrollToItem((days.indexOf(day) + first - 1).coerceAtLeast(0)) }
    LazyRow(state = state, contentPadding = PaddingValues(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (first > 0) {
            item {
                var open by remember { mutableStateOf(false) }
                Box {
                    FilterChip(
                        selected = group != null,
                        onClick = { open = true },
                        label = { Text(group ?: stringResource(R.string.guide_all_channels), maxLines = 1) },
                        trailingIcon = { Icon(Icons.Filled.ArrowDropDown, null) },
                    )
                    DropdownMenu(open, onDismissRequest = { open = false }) {
                        (listOf(null) + groups).forEach { g ->
                            DropdownMenuItem(
                                text = { Text(g ?: stringResource(R.string.guide_all_channels), fontWeight = if (g == group) FontWeight.Bold else null) },
                                onClick = {
                                    open = false
                                    onGroup(g)
                                },
                            )
                        }
                    }
                }
            }
        }
        items(days, key = { it.toEpochDay() }) { d ->
            FilterChip(selected = d == day, onClick = { onDay(d) }, label = { Text(dayLabel(d.midnight(), today.midnight())) })
        }
    }
}

private fun LocalDate.midnight(): Long = atStartOfDay(ZoneId.systemDefault()).toEpochSecond()

/** Wide enough for a printed column; wider if all channels fit in anyway. */
private fun columnWidth(available: Dp, narrow: Boolean, channels: Int): Dp {
    val base = when {
        narrow -> if (available >= 600.dp) 136.dp else 124.dp
        else -> if (available >= 600.dp) 188.dp else 166.dp
    }
    return if (base * channels >= available) base else minOf(available / channels, base * 1.6f)
}

/** The page once its data are there: set in the background, then drawn. */
@Composable
private fun Page(
    columns: List<Pair<Channel, List<Programme>>>,
    day: LocalDate,
    today: LocalDate,
    narrow: Boolean,
    recordings: List<Recording>,
    now: Long,
    place: Place,
    onToday: () -> Unit,
    onProgramme: (Channel, Programme) -> Unit,
    onChannel: (Channel) -> Unit,
    onSearch: () -> Unit,
) {
    val background = MaterialTheme.colorScheme.background
    val colors = remember(background) {
        if (background.luminance() >= 0.5f) PageColors.LIGHT
        else if (background.luminance() == 0f) PageColors.DARK.copy(page = background)
        else PageColors.DARK
    }
    val density = LocalDensity.current
    val resolver = LocalFontFamilyResolver.current
    val direction = LocalLayoutDirection.current
    val resources = LocalResources.current
    val locale = LocalLocale.current.platformLocale
    val scroll = place.scroll
    val across = place.across
    BoxWithConstraints(Modifier.fillMaxSize().background(colors.page)) {
        val width = columnWidth(maxWidth, narrow, columns.size)
        val words = remember(resources, locale, clock24) {
            PageWords(
                kinds = Kind.entries.associateWith { resources.getString(it.label) },
                episode = { n -> n.toIntOrNull()?.let { resources.getString(R.string.video_episode_n, it) } ?: n },
                until = { resources.getString(R.string.tv_guide_until, it) },
                hours24 = clock24 ?: true,
                locale = locale,
            )
        }
        // The last page set stays until the next one is (no flicker when the guide is renewed).
        val set by produceState<SetPage?>(null, columns, day, width, narrow, colors, words, density, resolver) {
            val next = withContext(Dispatchers.Default) {
                val setter = PageSetter(TextMeasurer(resolver, density, direction, cacheSize = 0), density, width, narrow, colors, words, day)
                val parts = with(density) { setter.parts(columns.map { it.second }, BAR.roundToPx(), PRIME_BAR.roundToPx()) }
                SetPage(day, columns, setter, parts, width)
            }
            // The columns seen first are there at once.
            for (i in 0..(maxWidth / width).toInt()) next.place(across.firstVisibleItemIndex + i)
            value = next
        }
        val page = set
        if (page == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            return@BoxWithConstraints
        }
        val margin = with(density) { 12.dp.roundToPx() }
        val view = with(density) { (maxHeight - HEAD).roundToPx() }
        val at by remember(page) { derivedStateOf { page.parts.parts.lastOrNull { it.top <= scroll.value + margin }?.part ?: DayPart.EARLY } }
        LaunchedEffect(page.day, at, place.goal) { if (place.goal == null) place.part = at }
        suspend fun find(goal: Goal): Int? = when (goal) {
            Goal.NOW -> page.nowAt(now, across.firstVisibleItemIndex)?.minus(margin)
            Goal.PRIME -> page.parts[DayPart.PRIME]?.top
            Goal.SAME -> page.parts[place.part]?.top
            Goal.FIRST -> if (page.day == tvDay(now) && now >= DayPart.LATE.start(page.day)) find(Goal.NOW) else find(Goal.PRIME)
        }
        LaunchedEffect(page, place.goal) {
            val goal = place.goal
            if (goal == null || page.day != day) return@LaunchedEffect
            find(goal)?.let { y ->
                // Not before the page has its height.
                snapshotFlow { scroll.maxValue }.first { it != Int.MAX_VALUE && it >= page.parts.height - view }
                if (goal == Goal.FIRST || goal == Goal.SAME) scroll.scrollTo(y) else scroll.animateScrollTo(y)
            }
            place.goal = null
        }
        Column(Modifier.fillMaxSize()) {
            Heads(page, across, colors, onChannel)
            Box(Modifier.weight(1f).verticalScroll(scroll)) {
                Columns(page, across, scroll, view, colors, recordings, now, onProgramme, onChannel)
            }
        }
        Surface(
            shape = RoundedCornerShape(50),
            color = MaterialTheme.colorScheme.primaryContainer,
            contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
            shadowElevation = 4.dp,
            modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 12.dp),
        ) {
            Row(Modifier.height(48.dp), verticalAlignment = Alignment.CenterVertically) {
                // Here too: the top bar has gone once one scrolls down.
                IconButton(onClick = onSearch) { Icon(Icons.Filled.Search, stringResource(R.string.action_search)) }
                VerticalDivider(Modifier.height(24.dp), color = MaterialTheme.colorScheme.onPrimaryContainer.copy(alpha = 0.3f))
                TextButton(onClick = {
                    place.goal = Goal.NOW
                    if (day != today) onToday()
                }) { Text(stringResource(R.string.guide_now), color = MaterialTheme.colorScheme.onPrimaryContainer) }
                VerticalDivider(Modifier.height(24.dp), color = MaterialTheme.colorScheme.onPrimaryContainer.copy(alpha = 0.3f))
                TextButton(onClick = { place.goal = Goal.PRIME }) {
                    Text(words.time(timeOn(day, 20 * 60 + 15)), color = MaterialTheme.colorScheme.onPrimaryContainer)
                }
            }
        }
    }
}

/** A day set in columns; each column is placed when it comes near. */
private class SetPage(
    val day: LocalDate,
    val columns: List<Pair<Channel, List<Programme>>>,
    private val setter: PageSetter,
    val parts: PageParts,
    val width: Dp,
) {
    /** What the columns are headed with. */
    val names = headNames(columns.map { it.first.name })

    private val placed = mutableStateMapOf<Long, Map<DayPart, PlacedPart>>()

    operator fun get(channel: Channel): Map<DayPart, PlacedPart>? = placed[channel.id]

    /** Place column [i], in the background. */
    suspend fun place(i: Int) {
        val (channel, list) = columns.getOrNull(i) ?: return
        if (channel.id in placed) return
        val column = withContext(Dispatchers.Default) { setter.column(list, parts) }
        placed[channel.id] = column
    }

    /** Forget the columns far from [near]: their texts take memory. */
    fun keep(near: IntRange) {
        val ids = columns.withIndex().filter { it.index in near }.mapTo(HashSet()) { it.value.first.id }
        placed.keys.filter { it !in ids }.forEach(placed::remove)
    }

    /** The top of what is on at [t] in column [i] and the ones beside it, whichever is highest. */
    suspend fun nowAt(t: Long, i: Int): Int? {
        val part = partAt(day, t)?.let { parts[it] } ?: return null
        for (k in i until i + 3) place(k)
        val tops = columns.drop(i).take(3).mapNotNull { (c, _) ->
            placed[c.id]?.get(part.part)?.list?.lastOrNull { it.entry.programme.runsAt(t) }?.y
        }
        return part.content + (tops.minOrNull() ?: 0)
    }
}

/** The channels' names, above the columns and moving with them. */
@Composable
private fun Heads(page: SetPage, across: LazyListState, colors: PageColors, onChannel: (Channel) -> Unit) {
    val width = with(LocalDensity.current) { page.width.roundToPx() }
    val shown by remember(page) {
        derivedStateOf {
            val i = across.layoutInfo.visibleItemsInfo
            if (i.isEmpty()) 0..minOf(4, page.columns.lastIndex) else i.first().index..minOf(i.last().index, page.columns.lastIndex)
        }
    }
    Box(
        Modifier.fillMaxWidth().height(HEAD).background(colors.head).clip(RectangleShape)
            .scrollable(across, Orientation.Horizontal, reverseDirection = true),
    ) {
        for (i in shown) {
            val channel = page.columns[i].first
            Box(
                Modifier.offset { IntOffset(i * width - (across.firstVisibleItemIndex * width + across.firstVisibleItemScrollOffset), 0) }
                    .width(page.width).fillMaxHeight()
                    .clickable(onClickLabel = stringResource(R.string.guide_channel_all)) { onChannel(channel) }
                    .semantics { heading() }
                    .padding(start = PageSetter.PAD_START, end = 4.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                Text(
                    page.names[i],
                    style = TextStyle(fontFamily = Condensed, fontWeight = FontWeight.ExtraBold, fontSize = 17.sp),
                    color = colors.onHead,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** All columns, and over them the headings of the parts of the day, which stay when the columns move sideways. */
@Composable
private fun Columns(
    page: SetPage,
    across: LazyListState,
    scroll: ScrollState,
    view: Int,
    colors: PageColors,
    recordings: List<Recording>,
    now: Long,
    onProgramme: (Channel, Programme) -> Unit,
    onChannel: (Channel) -> Unit,
) {
    val density = LocalDensity.current
    val height = with(density) { page.parts.height.toDp() }
    // Only the parts of the day on screen or close to it are there.
    val near by remember(page, view) {
        derivedStateOf {
            val from = scroll.value - view / 2
            val to = scroll.value + view * 3 / 2
            page.parts.parts.filter { it.bottom > from && it.top < to }.map { it.part }
        }
    }
    LaunchedEffect(page) {
        snapshotFlow { across.firstVisibleItemIndex to across.layoutInfo.visibleItemsInfo.size.coerceAtLeast(3) }.collect { (first, n) ->
            // Those on screen first, then the ones to either side.
            for (i in (first..first + n) + (first + n + 1..first + 2 * n) + (first - n until first)) page.place(i)
            page.keep(first - 3 * n..first + 4 * n)
        }
    }
    val prime = page.parts[DayPart.PRIME]
    Box(
        Modifier.fillMaxWidth().height(height).drawBehind {
            if (prime != null) drawRect(colors.prime, Offset(0f, prime.top.toFloat()), Size(size.width, (prime.bottom - prime.top).toFloat()))
        },
    ) {
        LazyRow(Modifier.fillMaxSize(), state = across) {
            itemsIndexed(page.columns, key = { _, (c, _) -> c.id }) { _, (channel, list) ->
                Box(
                    Modifier.width(page.width).fillMaxHeight().semantics { isTraversalGroup = true }.drawBehind {
                        drawRect(colors.rule, Offset(size.width - 1f, 0f), Size(1f, size.height))
                    },
                ) {
                    val placed = page[channel]
                    if (placed != null) {
                        for (part in page.parts.parts) {
                            if (part.part !in near) continue
                            val cells = placed[part.part] ?: continue
                            for (cell in cells.list) {
                                val p = cell.entry.programme
                                Cell(cell, part.content, colors, now, recordings.of(channel.id, p, list)) { onProgramme(channel, p) }
                            }
                            if (cells.left > 0) {
                                Text(
                                    pluralStringResource(R.plurals.guide_more, cells.left, cells.left),
                                    style = TextStyle(fontFamily = Condensed, fontSize = 12.sp, fontWeight = FontWeight.Medium),
                                    color = colors.grey,
                                    maxLines = 1,
                                    modifier = Modifier.offset { IntOffset(0, part.bottom - 26.dp.roundToPx()) }.width(page.width).height(24.dp)
                                        .clickable { onChannel(channel) }.padding(start = PageSetter.PAD_START, top = 3.dp),
                                )
                            }
                        }
                    }
                }
            }
        }
        for (part in page.parts.parts) {
            val main = part.part == DayPart.PRIME
            Box(
                Modifier.offset { IntOffset(0, part.top) }.fillMaxWidth().height(if (main) PRIME_BAR else BAR)
                    .background(if (main) colors.primeBar else colors.bar).semantics { heading() }.padding(horizontal = PageSetter.PAD_START),
                contentAlignment = Alignment.CenterStart,
            ) {
                Text(
                    partLabel(part.part, page.day),
                    style = TextStyle(fontFamily = Condensed, fontWeight = FontWeight.ExtraBold, fontSize = if (main) 17.sp else 13.5.sp),
                    color = if (main) colors.onPrimeBar else colors.onBar,
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
private fun partLabel(part: DayPart, day: LocalDate): String = when (part) {
    DayPart.EARLY -> stringResource(R.string.guide_part_early)
    DayPart.MORNING -> stringResource(R.string.guide_part_morning)
    DayPart.AFTERNOON -> stringResource(R.string.guide_part_afternoon)
    DayPart.EARLY_EVENING -> stringResource(R.string.guide_part_early_evening)
    DayPart.PRIME -> stringResource(R.string.guide_part_prime, printTime(timeOn(day, 20 * 60 + 15), clock24 ?: true, LocalLocale.current.platformLocale))
    DayPart.LATE -> stringResource(R.string.guide_part_late)
    DayPart.NIGHT -> stringResource(R.string.guide_part_night)
}

/** One programme on the page, [top] below the page's start plus its own place. */
@Composable
private fun Cell(cell: Placed, top: Int, colors: PageColors, now: Long, rec: Recording?, onClick: () -> Unit) {
    val p = cell.entry.programme
    val on = p.runsAt(now)
    val density = LocalDensity.current
    val says = cellText(p, on, rec)
    Box(
        Modifier.offset { IntOffset(0, top + cell.y) }.fillMaxWidth().height(with(density) { cell.height.toDp() })
            .clickable(onClick = onClick)
            .semantics { contentDescription = says }
            // What is over steps back.
            .then(if (p.stop <= now) Modifier.alpha(0.5f) else Modifier)
            .drawBehind {
                val x = PageSetter.PAD_START.toPx()
                for ((text, y) in cell.texts) drawText(text, topLeft = Offset(x, y.toFloat()))
                if (on) drawRect(colors.now, Offset(0f, 0f), Size(3.dp.toPx(), size.height))
                if (rec != null) {
                    val line = cell.texts.firstOrNull { it.second == cell.titleY }?.first?.getLineBottom(0) ?: 0f
                    drawCircle(colors.now, 3.5.dp.toPx(), Offset(x / 2 + if (on) 1.dp.toPx() else 0f, cell.titleY + line / 2))
                }
            },
    ) {
        if (cell.picture > 0) {
            GuidePicture(
                p,
                RoundedCornerShape(3.dp),
                colors.picture,
                Modifier.padding(start = PageSetter.PAD_START, end = PageSetter.PAD_END).fillMaxWidth()
                    .height(with(density) { cell.picture.toDp() }),
            )
        }
    }
}

/** What a screen reader says of a programme. */
@Composable
private fun cellText(p: Programme, on: Boolean, rec: Recording?): String = listOfNotNull(
    clock(p.start),
    p.title,
    p.kindOf?.let { stringResource(it.label) },
    p.subtitle,
    stringResource(R.string.tv_guide_until, clock(p.stop)),
    if (on) stringResource(R.string.guide_on_now) else null,
    rec?.let { stringResource(if (it.state == "recording") R.string.rec_label_recording else R.string.rec_label_planned) },
).joinToString(", ")
