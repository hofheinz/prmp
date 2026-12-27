package io.github.hofheinz.prmp.ui.tv

import io.github.hofheinz.prmp.data.Animations
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.theme.LocalAnimations
import io.github.hofheinz.prmp.ui.videos.rememberHere
import io.github.hofheinz.prmp.ui.videos.hereNote
import io.github.hofheinz.prmp.ui.videos.Here
import android.app.Application
import android.text.format.Formatter
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.filled.RadioButtonUnchecked
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.FiberManualRecord
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Replay
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.api.RecordingList
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.text.DateFormat
import java.util.Date

/** Length of "record now" when the guide does not say when the programme ends. */
internal const val RECORD_NOW_S = 3600L

/** Record [p] on [c]: planned, or started at once when it runs already. */
fun PlayerRepository.record(c: Channel, p: Programme) =
    scheduleRecording(c.id, p.start, p.stop, p.title, listOfNotNull(p.subtitle, p.desc).joinToString("\n").ifEmpty { null })

/** Record what runs on [c] now (until it ends; without a guide, an hour). */
fun PlayerRepository.recordNow(c: Channel, now: Long) {
    val p = c.upcoming.firstOrNull { it.runsAt(now) } ?: Programme(start = now, stop = now + RECORD_NOW_S, title = c.name)
    record(c, p)
}

/** Planned or running: what the record buttons show. */
val Recording.active: Boolean get() = state == "scheduled" || state == "recording"

/**
 * The planned or running recording of [p] on channel [channelId], with the
 * channel's programmes [guide] (those shown). The player keeps the
 * programme's end; a programme on air is recorded from the moment it was
 * asked for, so its start may be later than the programme's. A guide may
 * hold an entry that starts earlier and ends with the next programme
 * ("News; then Film"): a recording fits both, but belongs to one only (else
 * both show it, and either cancels it; 0.7.15). Of the programmes it fits,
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

/**
 * The planned and running recordings on the player, fetched again when they
 * change; empty while [enabled] is false (the player cannot record).
 */
@Composable
fun rememberActiveRecordings(enabled: Boolean): List<Recording> {
    val repo = LocalContext.current.app.repository
    var refresh by remember { mutableIntStateOf(0) }
    LaunchedEffect(enabled) { if (enabled) repo.recordingsChanged.collect { refresh++ } }
    val list by produceState(emptyList<Recording>(), enabled, refresh) {
        if (!enabled) {
            value = emptyList()
            return@produceState
        }
        try {
            value = repo.api?.recordings()?.recordings.orEmpty().filter { it.active }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
        }
    }
    return list
}

/**
 * What tapping a record button does: record [p] when it has no recording
 * [rec] yet, cancel a planned one at once, end a running one after asking.
 */
@Composable
private fun rememberRecordToggle(channel: Channel, p: Programme, rec: Recording?): () -> Unit {
    val repo = LocalContext.current.app.repository
    var confirm by remember { mutableStateOf<Recording?>(null) }
    confirm?.let { r ->
        AlertDialog(
            onDismissRequest = { confirm = null },
            title = { Text(stringResource(R.string.rec_stop)) },
            text = { Text(stringResource(R.string.rec_stop_text, r.title)) },
            confirmButton = {
                TextButton(onClick = { repo.cancelRecording(r.id, r.title, running = true); confirm = null }) { Text(stringResource(R.string.rec_stop)) }
            },
            dismissButton = { TextButton(onClick = { confirm = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    return {
        when (rec?.state) {
            null -> repo.record(channel, p)
            "recording" -> confirm = rec
            else -> repo.cancelRecording(rec.id, rec.title, running = false)
        }
    }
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

/** The recordings screen: recordings and disk space. */
data class RecordingsUi(
    val list: RecordingList = RecordingList(),
    val loading: Boolean = true,
    val error: String? = null,
)

/** Loads the recordings, again when they change and every 10 s while one records (sizes grow). */
class RecordingsViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _state = MutableStateFlow(RecordingsUi())
    val state: StateFlow<RecordingsUi> = _state.asStateFlow()

    init {
        load()
        viewModelScope.launch { repo.recordingsChanged.collect { load(quiet = true) } }
        viewModelScope.launch {
            // Sizes grow while recording: look again now and then.
            while (true) {
                kotlinx.coroutines.delay(10_000)
                if (_state.value.list.recordings.any { it.state == "recording" }) load(quiet = true)
            }
        }
    }

    fun load(quiet: Boolean = false) {
        if (!quiet) _state.update { it.copy(loading = true, error = null) }
        viewModelScope.launch {
            try {
                val l = repo.api!!.recordings()
                _state.update { it.copy(list = l, loading = false, error = null) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
            }
        }
    }

    fun play(r: Recording, resume: Boolean) = repo.startCommand { force -> playRecording(r.id, resume, force) }
    fun stop(r: Recording) = repo.command { stopRecording(r.id) }
    fun delete(r: Recording) {
        _state.update { s -> s.copy(list = s.list.copy(recordings = s.list.recordings.filter { it.id != r.id })) }
        repo.command { deleteRecording(r.id) }
    }
}

/** The recordings on the player: play, stop, cancel, delete; and the space they take. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RecordingsScreen(onBack: () -> Unit) {
    val vm: RecordingsViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    // What plays comes from the player's status, which follows a switch at
    // once; the list's own note (as it was when loaded) only without one.
    val statusKnown = context.app.repository.status.collectAsStateWithLifecycle().value?.status != null
    var deleting by remember { mutableStateOf<Recording?>(null) }
    var open by rememberSaveable { mutableStateOf<Long?>(null) }
    val size = { b: Long -> Formatter.formatShortFileSize(context, b) }
    val search = rememberListSearch()
    deleting?.let { r ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.rec_delete)) },
            text = { Text(stringResource(R.string.rec_delete_text, r.title)) },
            confirmButton = { TextButton(onClick = { vm.delete(r); deleting = null }) { Text(stringResource(R.string.rec_delete)) } },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.rec_title)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("recordings")
                SearchAction(search)
            },
        )
        val list = state.list
        SearchField(search, stringResource(R.string.rec_search_hint))
        val words = search.words
        val shown = remember(list.recordings, words) { list.recordings.matching(words) { listOf(it.title, it.channel) } }
        when {
            state.error != null && list.recordings.isEmpty() -> Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                Button(onClick = { vm.load() }) { Text(stringResource(R.string.action_retry)) }
            }
            state.loading && list.recordings.isEmpty() -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                    item {
                        val sp = list.space
                        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
                            Text(
                                stringResource(R.string.rec_space, size(sp.used), size(sp.max), size(sp.free)),
                                style = MaterialTheme.typography.bodyMedium,
                            )
                            if (sp.max > 0) {
                                LinearProgressIndicator(
                                    progress = { (sp.used.toFloat() / sp.max).coerceIn(0f, 1f) },
                                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                                    drawStopIndicator = {},
                                )
                            }
                        }
                    }
                    if (list.recordings.isEmpty()) {
                        item {
                            Text(
                                stringResource(R.string.rec_empty),
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(24.dp),
                            )
                        }
                    } else if (shown.isEmpty()) {
                        item { NoMatches() }
                    }
                    items(shown, key = { it.id }) { r ->
                        val here = rememberHere({ it.isRecording(r.id) }, { it.recording == r.id })
                        val playing = here != null || (!statusKnown && r.id == list.playing)
                        val canPlay = r.file != null && r.bytes > 0 && r.state != "scheduled"
                        ListItem(
                            leadingContent = {
                                Icon(
                                    when (r.state) {
                                        "scheduled" -> Icons.Filled.Schedule
                                        "recording" -> Icons.Filled.FiberManualRecord
                                        "failed" -> Icons.Filled.Warning
                                        else -> if (playing) Icons.Filled.GraphicEq else Icons.Filled.PlayArrow
                                    },
                                    null,
                                    tint = when (r.state) {
                                        "recording", "failed" -> MaterialTheme.colorScheme.error
                                        else -> MaterialTheme.colorScheme.onSurfaceVariant
                                    },
                                )
                            },
                            headlineContent = { Text(r.title) },
                            supportingContent = {
                                Column {
                                    Text(listOfNotNull(r.channel, period(r), if (r.bytes > 0) size(r.bytes) else null).joinToString(" · "))
                                    hereNote(here)?.let { Text(it, color = MaterialTheme.colorScheme.primary) }
                                    r.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                                    if (open == r.id) r.desc?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                                }
                            },
                            trailingContent = {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    if (canPlay && r.resumeMs != null) {
                                        IconButton(onClick = { vm.play(r, resume = false) }) {
                                            Icon(Icons.Filled.Replay, stringResource(R.string.rec_from_start))
                                        }
                                    }
                                    when (r.state) {
                                        "scheduled", "recording" -> IconButton(onClick = { vm.stop(r) }) {
                                            Icon(Icons.Filled.Stop, stringResource(if (r.state == "scheduled") R.string.rec_cancel else R.string.rec_stop))
                                        }
                                        else -> IconButton(onClick = { deleting = r }) { Icon(Icons.Filled.Delete, stringResource(R.string.rec_delete)) }
                                    }
                                }
                            },
                            colors = if (playing) ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.secondaryContainer) else ListItemDefaults.colors(),
                            modifier = Modifier.clickable {
                                // Playing starts here; Now playing stays a tap away (0.7.4).
                                if (here is Here.Playing) {
                                    vm.repo.togglePlay()
                                } else if (here != null) {
                                    // Starting: nothing to do yet.
                                } else if (canPlay) {
                                    vm.play(r, resume = true)
                                } else {
                                    open = if (open == r.id) null else r.id
                                }
                            },
                        )
                    }
                }
            }
        }
    }
}

/** When: the planned day and times. */
private fun period(r: Recording): String {
    val day = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date((r.began ?: r.start) * 1000))
    return "$day ${clock(r.start)}–${clock(r.stop)}"
}
