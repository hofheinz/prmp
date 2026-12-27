package io.github.hofheinz.prmp.ui.tv

import android.text.format.Formatter
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.EventBusy
import androidx.compose.material.icons.filled.FiberManualRecord
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.RadioButtonUnchecked
import androidx.compose.material.icons.filled.Replay
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.api.RecordingSpace
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Animations
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.ui.WhileShown
import io.github.hofheinz.prmp.ui.clock
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.PlayingMark
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rowColors
import io.github.hofheinz.prmp.ui.date
import io.github.hofheinz.prmp.ui.theme.LocalAnimations
import io.github.hofheinz.prmp.ui.videos.Here
import io.github.hofheinz.prmp.ui.videos.hereNote
import io.github.hofheinz.prmp.ui.videos.rememberHere

/** Length of "record now" when the guide does not say when the programme ends. */
internal const val RECORD_NOW_S = 3600L

/** Record [p] on [c]: planned, or started at once when it runs already. */
fun PlayerRepository.record(c: Channel, p: Programme) =
    scheduleRecording(c.id, p.start, p.stop, p.title, listOfNotNull(p.subtitle, p.desc).joinToString("\n").ifEmpty { null })

/** Planned or running: what the record buttons show. */
val Recording.active: Boolean get() = state == "scheduled" || state == "recording"

/**
 * The planned or running recording of [p] on channel [channelId], with the
 * channel's programmes [guide] (those shown). The player keeps the
 * programme's end; a programme on air is recorded from the moment it was
 * asked for, so its start may be later than the programme's. A guide may
 * hold an entry that starts earlier and ends with the next programme
 * ("News; then Film"): a recording fits both, but belongs to one only (else
 * both show it, and either cancels it). Of the programmes it fits,
 * those with its title, and of them the one that starts last.
 */
fun List<Recording>.of(channelId: Long, p: Programme, guide: List<Programme>): Recording? =
    firstOrNull { r -> r.active && r.channelId == channelId && r.fits(p) && r.programme(guide + p)?.start == p.start }

/** The programme of [guide] this recording belongs to (see [of]). */
internal fun Recording.programme(guide: List<Programme>): Programme? {
    val fitting = guide.filter { fits(it) }
    return (fitting.filter { it.title == title }.ifEmpty { fitting }).maxByOrNull { it.start }
}

/** [p] ends when this recording ends, and the recording starts within it (or up to a minute before). */
private fun Recording.fits(p: Programme): Boolean = stop == p.stop && start >= p.start - 60 && start < p.stop

/** A planned or running recording on channel [channelId] that covers [now] (for channels without a guide). */
fun List<Recording>.onAir(channelId: Long, now: Long): Recording? =
    firstOrNull { it.active && it.channelId == channelId && it.start <= now && it.stop > now }

/** The player's planned and running recordings, up to date; none while [enabled] is false (the player cannot record). */
@Composable
fun rememberActiveRecordings(enabled: Boolean): List<Recording> {
    if (!enabled) return emptyList()
    val all = LocalContext.current.app.repository.recordings
    // Once loaded, the repository keeps them up to date.
    LaunchedEffect(all) { if (!all.used) all.load() }
    val list by all.state.collectAsStateWithLifecycle()
    return remember(list) { list.value?.recordings.orEmpty().filter { it.active } }
}

/**
 * What tapping a record button does: record [p] when it has no recording
 * [rec] yet, cancel a planned one at once, end a running one after asking.
 */
@Composable
private fun rememberRecordToggle(channel: Channel, p: Programme, rec: Recording?): () -> Unit {
    val repo = LocalContext.current.app.repository
    var ending by remember { mutableStateOf<Recording?>(null) }
    ending?.let { r -> EndRecording(r) { ending = null } }
    return {
        when (rec?.state) {
            null -> repo.record(channel, p)
            "recording" -> ending = rec
            else -> repo.cancelRecording(rec)
        }
    }
}

/** Asks before the running recording [r] is ended. */
@Composable
private fun EndRecording(r: Recording, onDismiss: () -> Unit) {
    val repo = LocalContext.current.app.repository
    ConfirmDialog(
        stringResource(R.string.rec_stop_title),
        stringResource(R.string.rec_stop_text, r.title),
        stringResource(R.string.rec_stop),
        onDismiss,
    ) { repo.cancelRecording(r) }
}

/** What a record button says to screen readers (and on the labelled one). */
@Composable
private fun recordLabel(rec: Recording?, onAir: Boolean, guessed: Boolean): String = stringResource(
    when {
        rec?.state == "recording" -> R.string.rec_is_recording
        rec != null -> R.string.rec_is_planned
        guessed -> R.string.rec_record_now
        onAir -> R.string.rec_record_rest
        else -> R.string.rec_record
    },
)

/** A red dot that pulses while a recording runs. */
@Composable
private fun RecDot(running: Boolean, tint: Color, description: String?) {
    val alpha = if (running && LocalAnimations.current != Animations.OFF) {
        val t = rememberInfiniteTransition(label = "rec")
        t.animateFloat(1f, 0.35f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "rec").value
    } else {
        1f
    }
    Icon(Icons.Filled.FiberManualRecord, description, Modifier.alpha(alpha), tint = tint)
}

/**
 * The record button next to a programme in the guide: a red ring to record;
 * a filled red dot on red when planned (tap: cancel); pulsing while it
 * records (tap: end it, after asking).
 */
@Composable
fun RecordIconButton(channel: Channel, p: Programme, rec: Recording?, now: Long) {
    val toggle = rememberRecordToggle(channel, p, rec)
    val label = recordLabel(rec, p.runsAt(now), guessed = false)
    val red = MaterialTheme.colorScheme.error
    if (rec == null) {
        IconButton(onClick = toggle) { Icon(Icons.Filled.RadioButtonUnchecked, label, tint = red) }
    } else {
        FilledIconButton(
            onClick = toggle,
            colors = IconButtonDefaults.filledIconButtonColors(containerColor = MaterialTheme.colorScheme.errorContainer, contentColor = red),
        ) { RecDot(rec.state == "recording", red, label) }
    }
}

/**
 * The labelled record button for the programme on air (Now playing): "Record
 * the rest", or the recording's state with what a tap does. [guessed]: no
 * guide, [p] stands for the next hour.
 */
@Composable
fun RecordButton(channel: Channel, p: Programme, rec: Recording?, guessed: Boolean, now: Long) {
    val toggle = rememberRecordToggle(channel, p, rec)
    val label = recordLabel(rec, p.runsAt(now), guessed)
    val red = MaterialTheme.colorScheme.error
    if (rec == null) {
        OutlinedButton(onClick = toggle) {
            Icon(Icons.Filled.RadioButtonUnchecked, null, tint = red)
            Spacer(Modifier.width(8.dp))
            Text(label)
        }
    } else {
        Button(
            onClick = toggle,
            colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.errorContainer, contentColor = MaterialTheme.colorScheme.onErrorContainer),
        ) {
            RecDot(rec.state == "recording", red, null)
            Spacer(Modifier.width(8.dp))
            Text(label)
        }
    }
}

/** Under a programme in the guide: "Recording planned" or "Recording now", in red. */
@Composable
fun RecordingNote(rec: Recording) {
    Text(
        stringResource(if (rec.state == "recording") R.string.rec_label_recording else R.string.rec_label_planned),
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.error,
    )
}

/** Play [r] on the TV, from where it was left ([resume]) or from the start. */
private fun PlayerRepository.play(r: Recording, resume: Boolean = true) = startCommand { force -> playRecording(r.id, resume, force) }

/** Whether recording [id] starts or plays now. */
@Composable
private fun rememberRecordingHere(id: Long): Here? = rememberHere({ it.isRecording(id) }, { it.recording == id })

/** Something of it is there to be watched, also while it goes on. */
private val Recording.playable: Boolean get() = file != null && bytes > 0 && state != "scheduled"

/** It can be begun again: it plays ([here]), or was left somewhere. */
private fun Recording.restartable(here: Here?): Boolean = playable && (here != null || resumeMs != null)

/** Its size, once there is something of it. */
@Composable
private fun Recording.size(): String? = if (bytes > 0) Formatter.formatShortFileSize(LocalContext.current, bytes) else null

/** When: the day and the times. */
private fun Recording.period(): String = "${date(began ?: start)} ${clock(start)}–${clock(stop)}"

/** The recordings on the player, and the space they take: a tap plays one, its menu has the rest. */
@Composable
fun RecordingsScreen(onBack: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val state by repo.recordings.state.collectAsStateWithLifecycle()
    val search = rememberListSearch()
    // The one whose details are open.
    var details by rememberSaveable { mutableStateOf<Long?>(null) }
    var ending by remember { mutableStateOf<Recording?>(null) }
    var deleting by remember { mutableStateOf<Recording?>(null) }
    // The size of one that runs grows.
    val growing = state.value?.recordings.orEmpty().any { it.state == "recording" }
    if (growing) WhileShown(10_000) { repo.recordings.refresh() } else LaunchedEffect(Unit) { repo.recordings.load() }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.rec_title), onBack, help = "recordings") { SearchAction(search) }
        LoadBox(state, repo.recordings::retry) { all ->
            val shown = remember(all, search.words) { all.recordings.matching(search.words) { listOf(it.title, it.channel) } }
            ContentColumn {
                SearchField(search, stringResource(R.string.rec_search_hint))
                ScrollList(contentPadding = PaddingValues(bottom = 24.dp)) {
                    item(key = "space") { Space(all.space) }
                    if (all.recordings.isEmpty()) {
                        item(key = "empty") { EmptyText(stringResource(R.string.rec_empty)) }
                    } else if (shown.isEmpty()) {
                        item(key = "no matches") { NoMatches() }
                    }
                    items(shown, key = { it.id }, contentType = { "recording" }) { r ->
                        RecordingRow(r, onDetails = { details = r.id }, onEnd = { ending = r }, onDelete = { deleting = r })
                    }
                }
            }
        }
    }
    state.value?.recordings?.firstOrNull { it.id == details }?.let { r ->
        RecordingSheet(r, onEnd = { ending = r }) { details = null }
    }
    ending?.let { r -> EndRecording(r) { ending = null } }
    deleting?.let { r ->
        ConfirmDialog(
            stringResource(R.string.rec_delete_title),
            stringResource(R.string.rec_delete_text, r.title),
            stringResource(R.string.action_delete),
            onDismiss = { deleting = null },
        ) { repo.command { deleteRecording(r.id) } }
    }
}

/** How much of the space for recordings is taken. */
@Composable
private fun Space(s: RecordingSpace) {
    val context = LocalContext.current
    fun size(bytes: Long) = Formatter.formatShortFileSize(context, bytes)
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
        Text(stringResource(R.string.rec_space, size(s.used), size(s.max), size(s.free)), style = MaterialTheme.typography.bodyMedium)
        if (s.max > 0) {
            LinearProgressIndicator(
                progress = { (s.used.toFloat() / s.max).coerceIn(0f, 1f) },
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                drawStopIndicator = {},
            )
        }
    }
}

/** One recording: a tap plays it, or shows its details while there is nothing to watch; ⋮ or a long press offers the rest. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun RecordingRow(r: Recording, onDetails: () -> Unit, onEnd: () -> Unit, onDelete: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val here = rememberRecordingHere(r.id)
    val menu = rememberMenu()
    ListItem(
        leadingContent = {
            Icon(
                when (r.state) {
                    "scheduled" -> Icons.Filled.Schedule
                    "recording" -> Icons.Filled.FiberManualRecord
                    "failed" -> Icons.Filled.Warning
                    else -> Icons.Filled.PlayArrow
                },
                null,
                tint = if (r.state == "recording" || r.state == "failed") MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        },
        headlineContent = { Text(r.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            Column {
                Text(listOfNotNull(r.channel, r.period(), r.size()).joinToString(" · "))
                hereNote(here)?.let { Text(it, color = MaterialTheme.colorScheme.primary) }
                if (r.active) RecordingNote(r)
                r.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (here != null) PlayingMark()
                MoreMenu(menu) {
                    if (r.playable && here == null) MenuItem(R.string.action_play, Icons.Filled.PlayArrow) { repo.play(r) }
                    if (r.restartable(here)) MenuItem(R.string.video_from_start, Icons.Filled.Replay) { repo.play(r, resume = false) }
                    MenuItem(R.string.action_info, Icons.Filled.Info, onClick = onDetails)
                    when (r.state) {
                        "scheduled" -> MenuItem(R.string.rec_cancel, Icons.Filled.EventBusy) { repo.cancelRecording(r) }
                        "recording" -> MenuItem(R.string.rec_stop, Icons.Filled.Stop, onClick = onEnd)
                        else -> MenuItem(R.string.action_delete, Icons.Filled.Delete, onClick = onDelete)
                    }
                }
            }
        },
        colors = rowColors(here != null),
        modifier = Modifier.combinedClickable(onLongClick = menu::show) {
            when {
                here is Here.Playing -> repo.togglePlay()
                // Starting: nothing to do yet.
                here != null -> {}
                r.playable -> repo.play(r)
                else -> onDetails()
            }
        },
    )
}

/** The details of recording [r]: when it was, what the TV guide says about it, and what can be done with it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RecordingSheet(r: Recording, onEnd: () -> Unit, onDismiss: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val here = rememberRecordingHere(r.id)
    DetailsSheet(r.title, onDismiss) {
        Text(listOf(r.period(), r.channel).joinToString(" · "), style = MaterialTheme.typography.bodyMedium)
        Text(
            listOfNotNull(stringResource(R.string.guide_minutes, ((r.stop - r.start) / 60).toInt()), r.size()).joinToString(" · "),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (r.active) RecordingNote(r)
        r.error?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error) }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (r.playable && here == null) {
                Button(onClick = {
                    onDismiss()
                    repo.play(r)
                }) { Text(stringResource(R.string.action_play)) }
            }
            if (r.restartable(here)) {
                OutlinedButton(onClick = {
                    onDismiss()
                    repo.play(r, resume = false)
                }) { Text(stringResource(R.string.video_from_start)) }
            }
            if (r.active) {
                OutlinedButton(onClick = {
                    onDismiss()
                    if (r.state == "recording") onEnd() else repo.cancelRecording(r)
                }) { Text(stringResource(if (r.state == "recording") R.string.rec_stop else R.string.rec_cancel)) }
            }
        }
        r.desc?.let { Text(it, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(top = 4.dp)) }
    }
}
