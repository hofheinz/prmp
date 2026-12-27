package io.github.hofheinz.prmp.ui.tv

import androidx.compose.animation.animateContentSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.OndemandVideo
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Surface
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.derivedStateOf
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.delay
import java.text.DateFormat
import java.util.Calendar
import java.util.Date

/** Unix seconds, renewed every [everyMs]. */
@Composable
fun rememberNow(everyMs: Long = 30_000): Long {
    val now by produceState(System.currentTimeMillis() / 1000) {
        while (true) {
            delay(everyMs)
            value = System.currentTimeMillis() / 1000
        }
    }
    return now
}

/**
 * Whether times are shown with 24 hours, as set in Android (Settings →
 * Date & time), which the language's own format does not follow; set by
 * the app when it starts or comes back to the front.
 */
@Volatile
var clock24: Boolean? = null

/** Time of day of [t] (Unix seconds), short, in this device's format (12 or 24 hours) and time zone. */
fun clock(t: Long): String {
    val key = Triple(java.util.Locale.getDefault(), java.util.TimeZone.getDefault(), clock24)
    val (_, fmt) = clockFormat?.takeIf { it.first == key } ?: (key to newClockFormat(key.first, key.third)).also { clockFormat = it }
    return synchronized(fmt) { fmt.format(Date(t * 1000)) }
}

/** The format of [clock] for its settings: making one takes long, and lists show many times. */
@Volatile
private var clockFormat: Pair<Triple<java.util.Locale, java.util.TimeZone, Boolean?>, DateFormat>? = null

private fun newClockFormat(locale: java.util.Locale, hours24: Boolean?): DateFormat = when (hours24) {
    null -> DateFormat.getTimeInstance(DateFormat.SHORT, locale)
    else -> java.text.SimpleDateFormat(
        android.text.format.DateFormat.getBestDateTimePattern(locale, if (hours24) "Hm" else "hm"),
        locale,
    )
}

internal fun dayStart(t: Long): Long = Calendar.getInstance().run {
    timeInMillis = t * 1000
    set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
    timeInMillis / 1000
}

/** Days from [today] to [day], both midnights; a change to or from summer time in between does not matter. */
internal fun daysBetween(today: Long, day: Long): Long = Math.floorDiv(day - today + 7200, 86400L)

@Composable
internal fun dayLabel(day: Long, today: Long): String = when (daysBetween(today, day)) {
    0L -> stringResource(R.string.tv_guide_today)
    1L -> stringResource(R.string.tv_guide_tomorrow)
    else -> androidx.compose.ui.platform.LocalLocale.current.platformLocale.let { locale ->
        // "Mon 12 Jan", "Mo., 12. Jan.": as the language writes it.
        java.text.SimpleDateFormat(android.text.format.DateFormat.getBestDateTimePattern(locale, "EEEdMMM"), locale).format(Date(day * 1000))
    }
}

/** How far the programme has run at [now] (Unix seconds): 0…1. */
fun Programme.progress(now: Long): Float =
    if (stop > start) ((now - start).toFloat() / (stop - start)).coerceIn(0f, 1f) else 0f

/** Under a channel in the list: what runs now (with progress) and next. */
@Composable
fun NowNext(list: List<Programme>, now: Long) {
    val current = list.firstOrNull { it.runsAt(now) }
    val next = list.firstOrNull { it.start >= (current?.stop ?: now) }
    Column {
        if (current != null) {
            Text(current.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
            LinearProgressIndicator(
                progress = { current.progress(now) },
                modifier = Modifier.fillMaxWidth().padding(vertical = 3.dp),
                drawStopIndicator = {},
            )
        }
        if (next != null) {
            Text(
                stringResource(R.string.tv_guide_next, clock(next.start), next.title),
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

internal fun Programme.details(): String? =
    listOfNotNull(episode, category, year?.toString()).joinToString(" · ").ifEmpty { null }

/** "With subtitles · with audio description", if so. */
@Composable
internal fun Programme.access(): String? = listOfNotNull(
    stringResource(R.string.tv_guide_subtitles).takeIf { subtitles },
    stringResource(R.string.tv_guide_audio_description).takeIf { audioDescription },
).joinToString(" · ").ifEmpty { null }

/** One programme; tap to show or hide its description. With [recordOn], a record button next to it. */
@Composable
private fun ProgrammeRow(
    p: Programme,
    now: Long,
    expanded: Boolean,
    recordOn: Channel?,
    rec: Recording?,
    mediathek: Boolean,
    onToggle: () -> Unit,
) {
    val on = p.runsAt(now)
    Column(
        Modifier.fillMaxWidth().clickable(onClick = onToggle).animateContentSize().padding(horizontal = 16.dp, vertical = 8.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Text(
                clock(p.start),
                style = MaterialTheme.typography.labelLarge,
                color = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.width(64.dp),
            )
            Column(Modifier.weight(1f)) {
                Text(
                    p.title,
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = if (on) FontWeight.SemiBold else null,
                    maxLines = if (expanded) Int.MAX_VALUE else 2,
                    overflow = TextOverflow.Ellipsis,
                )
                listOfNotNull(p.subtitle, p.details()).forEach {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                if (rec != null) RecordingNote(rec)
                if (on) {
                    LinearProgressIndicator(
                        progress = { p.progress(now) },
                        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                        drawStopIndicator = {},
                    )
                }
                if (expanded && p.image != null) {
                    GuidePicture(
                        p,
                        MaterialTheme.shapes.small,
                        MaterialTheme.colorScheme.surfaceContainerHighest,
                        Modifier.padding(vertical = 6.dp).size(240.dp, 135.dp),
                    )
                }
                val desc = p.desc
                if (desc != null) {
                    Text(
                        desc,
                        style = MaterialTheme.typography.bodyMedium,
                        maxLines = if (expanded) Int.MAX_VALUE else 1,
                        overflow = TextOverflow.Ellipsis,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                if (expanded) {
                    p.access()?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    if (mediathek && p.inMediathek(now)) MediathekButton(p)
                }
            }
            if (recordOn != null) RecordIconButton(recordOn, p, rec, now)
        }
    }
}

/** Watch a programme that has been on in the ARD Mediathek (the player plays it as an online video). */
@Composable
internal fun MediathekButton(p: Programme) {
    val repo = LocalContext.current.app.repository
    val id = p.mediathek?.id ?: return
    OutlinedButton(
        onClick = { repo.startCommand { force -> onlinePlay(guideMediathek(id), resume = true, force = force) } },
        modifier = Modifier.padding(top = 6.dp),
    ) {
        Icon(Icons.Filled.OndemandVideo, null)
        Spacer(Modifier.width(8.dp))
        Text(stringResource(R.string.tv_guide_watch_mediathek))
    }
}

/**
 * A channel's programmes: one continuous list over all days (a heading per
 * day, kept at the top while its day scrolls by); the day chips follow the
 * list, and a chip scrolls to its day (0.6.16; before, one day at a time).
 */
@OptIn(ExperimentalMaterial3Api::class, androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun ChannelGuideSheet(channel: Channel, onDismiss: () -> Unit, onWatch: () -> Unit, canRecord: Boolean = false) {
    val repo = LocalContext.current.app.repository
    val now = rememberNow()
    val recordings = rememberActiveRecordings(canRecord)
    val snap by repo.status.collectAsStateWithLifecycle()
    val caps = snap?.status?.server?.capabilities.orEmpty()
    val mediathek = "guide_mediathek" in caps
    val guide by produceState<List<Programme>?>(null, channel.id) {
        value = try {
            repo.api?.guide(channel.id)?.programmes.orEmpty()
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            emptyList()
        }
    }
    val today = dayStart(now)
    val scope = rememberCoroutineScope()
    var open by rememberSaveable(channel.id) { mutableStateOf<Long?>(null) }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().widthIn(max = 760.dp)) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                ChannelLogo(channel)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(channel.name, style = MaterialTheme.typography.titleLarge)
                    Text(stringResource(R.string.tv_guide), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                Button(onClick = { onWatch(); onDismiss() }) { Text(stringResource(R.string.tv_guide_watch)) }
            }
            Spacer(Modifier.height(8.dp))
            val list = guide
            when {
                list == null -> Box(Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                list.none { it.stop > now } -> Text(
                    stringResource(R.string.tv_guide_none),
                    textAlign = TextAlign.Center,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.fillMaxWidth().padding(32.dp),
                )
                else -> {
                    val byDay = list.filter { it.stop > now }.groupBy { dayStart(it.start) }.toSortedMap()
                    val days = byDay.keys.toList()
                    // Where each day's heading is in the list: heading, then its programmes.
                    val headingAt = remember(byDay) {
                        var i = 0
                        days.associateWith { d -> i.also { i += 1 + byDay.getValue(d).size } }
                    }
                    val state = rememberLazyListState()
                    val chips = rememberLazyListState()
                    // The day at the top of the list.
                    val shownDay by remember(byDay) {
                        derivedStateOf {
                            val first = state.firstVisibleItemIndex
                            days.lastOrNull { headingAt.getValue(it) <= first } ?: days.first()
                        }
                    }
                    LaunchedEffect(shownDay) { chips.animateScrollToItem(days.indexOf(shownDay).coerceAtLeast(0)) }
                    LazyRow(state = chips, contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        items(days) { d ->
                            FilterChip(
                                selected = d == shownDay,
                                onClick = { scope.launch { state.animateScrollToItem(headingAt.getValue(d)) } },
                                label = { Text(dayLabel(d, today)) },
                            )
                        }
                    }
                    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 2000.dp), state = state, contentPadding = PaddingValues(bottom = 24.dp)) {
                        for ((d, programmes) in byDay) {
                            stickyHeader(key = "day-$d", contentType = "day") {
                                Surface(color = MaterialTheme.colorScheme.surfaceContainerLow, modifier = Modifier.fillMaxWidth()) {
                                    Text(
                                        dayLabel(d, today),
                                        style = MaterialTheme.typography.titleSmall,
                                        color = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                                    )
                                }
                            }
                            items(programmes, key = { it.start }, contentType = { "programme" }) { p ->
                                ProgrammeRow(p, now, open == p.start, channel.takeIf { canRecord }, recordings.of(channel.id, p, list), mediathek) {
                                    open = if (open == p.start) null else p.start
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * The programmes of [channel] for the next hours; empty until loaded, or
 * without a guide. Fetched again on a guide update and once they have all ended.
 */
@Composable
private fun rememberProgrammes(channel: Channel, now: Long): List<Programme> = key(channel.id) {
    val repo = LocalContext.current.app.repository
    var refresh by remember { mutableStateOf(0) }
    LaunchedEffect(Unit) { repo.tvChanged.collect { refresh++ } }
    val list by produceState<List<Programme>>(emptyList(), refresh) {
        value = try {
            repo.api?.guide(channel.id, now - 3600, now + 12 * 3600)?.programmes.orEmpty()
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            emptyList()
        }
    }
    val over = list.isNotEmpty() && list.none { it.stop > now }
    LaunchedEffect(over) { if (over) refresh++ }
    list
}

/** What is on air on [channel], by the guide; null if not known. */
@Composable
fun onAirTitle(channel: Channel): String? {
    val now = rememberNow()
    return rememberProgrammes(channel, now).firstOrNull { it.runsAt(now) }?.title?.takeIf { it.isNotBlank() }
}

/** On "Now playing" for live TV: the programme on air, its description, and what follows. */
@Composable
fun OnAir(channel: Channel) {
    val app = LocalContext.current.app
    val now = rememberNow()
    val snap by app.repository.status.collectAsStateWithLifecycle()
    val canRecord = snap?.status?.server?.capabilities?.contains("recordings") == true
    val recordings = rememberActiveRecordings(canRecord)
    val list = rememberProgrammes(channel, now)
    val current = list.firstOrNull { it.runsAt(now) }
    val next = list.firstOrNull { it.start >= (current?.stop ?: now) }
    // Record what runs: the programme on air, or (no guide) the next hour.
    val record = @Composable {
        if (canRecord) {
            Box(Modifier.padding(top = 8.dp)) {
                if (current != null) {
                    RecordButton(channel, current, recordings.of(channel.id, current, list), guessed = false, now = now)
                } else {
                    val hour = Programme(start = now, stop = now + RECORD_NOW_S, title = channel.name)
                    RecordButton(channel, hour, recordings.onAir(channel.id, now), guessed = true, now = now)
                }
            }
        }
    }
    if (current == null && next == null) {
        record()
        return
    }
    var expanded by rememberSaveable(current?.start) { mutableStateOf(false) }
    Column(
        Modifier.widthIn(max = 640.dp).fillMaxWidth().clickable { expanded = !expanded }.animateContentSize().padding(vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (current != null) {
            Text(current.title, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
            listOfNotNull(current.subtitle, current.details()).forEach {
                Text(it, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            LinearProgressIndicator(
                progress = { current.progress(now) },
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 2.dp),
                drawStopIndicator = {},
            )
            Row(Modifier.fillMaxWidth()) {
                Text(clock(current.start), style = MaterialTheme.typography.labelMedium)
                Spacer(Modifier.weight(1f))
                Text(
                    stringResource(R.string.tv_guide_left, ((current.stop - now + 59) / 60).toInt()) + " · " +
                        stringResource(R.string.tv_guide_until, clock(current.stop)),
                    style = MaterialTheme.typography.labelMedium,
                )
            }
            record()
            current.desc?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = if (expanded) Int.MAX_VALUE else 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 8.dp),
                )
            }
        }
        if (current == null) record()
        if (next != null) {
            Text(
                stringResource(R.string.tv_guide_then) + ": " + clock(next.start) + "  " + next.title,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = 8.dp),
            )
        }
    }
}
