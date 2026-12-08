package io.github.hofheinz.prmp.ui.tv

import android.app.Application
import android.text.format.Formatter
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
import androidx.compose.material3.TopAppBar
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
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.text.DateFormat
import java.util.Date

/** Length of "record now" when the guide does not say when the programme ends. */
private const val RECORD_NOW_S = 3600L

/** Record [p] on [c]: planned, or started at once when it runs already. */
fun PlayerRepository.record(c: Channel, p: Programme) =
    scheduleRecording(c.id, p.start, p.stop, p.title, listOfNotNull(p.subtitle, p.desc).joinToString("\n").ifEmpty { null })

/** Record what runs on [c] now (until it ends; without a guide, an hour). */
fun PlayerRepository.recordNow(c: Channel, now: Long) {
    val p = c.upcoming.firstOrNull { it.runsAt(now) } ?: Programme(start = now, stop = now + RECORD_NOW_S, title = c.name)
    record(c, p)
}

data class RecordingsUi(
    val list: RecordingList = RecordingList(),
    val loading: Boolean = true,
    val error: String? = null,
)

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
fun RecordingsScreen(onBack: () -> Unit, onPlaying: () -> Unit) {
    val vm: RecordingsViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    var deleting by remember { mutableStateOf<Recording?>(null) }
    var open by rememberSaveable { mutableStateOf<Long?>(null) }
    val size = { b: Long -> Formatter.formatShortFileSize(context, b) }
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
        TopAppBar(
            title = { Text(stringResource(R.string.rec_title)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("recordings") },
        )
        val list = state.list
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
                    }
                    items(list.recordings, key = { it.id }) { r ->
                        val playing = r.id == list.playing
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
                                    r.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                                    if (open == r.id) r.desc?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                                }
                            },
                            trailingContent = {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    if (canPlay && r.resumeMs != null) {
                                        IconButton(onClick = { vm.play(r, resume = false); onPlaying() }) {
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
                                if (canPlay) {
                                    vm.play(r, resume = true)
                                    onPlaying()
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
