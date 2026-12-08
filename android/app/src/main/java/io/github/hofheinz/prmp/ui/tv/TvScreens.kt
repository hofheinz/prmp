package io.github.hofheinz.prmp.ui.tv

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.LiveTv
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.VideoLibrary
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.ChannelImport
import io.github.hofheinz.prmp.api.GuideInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.help.HelpAction
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.util.concurrent.TimeUnit

data class TvUi(
    val channels: List<Channel> = emptyList(),
    val guide: GuideInfo = GuideInfo(),
    val loading: Boolean = true,
    val error: String? = null,
    /** Import running, and its result. */
    val importing: Boolean = false,
    val imported: ChannelImport? = null,
    val importError: String? = null,
)

/** Largest playlist the app downloads or reads (as the player accepts). */
private const val MAX_PLAYLIST = 4 shl 20

/** At most [MAX_PLAYLIST] + 1 bytes (so a larger file can be told apart). */
private fun readLimited(input: java.io.InputStream): ByteArray {
    val out = java.io.ByteArrayOutputStream()
    val buf = ByteArray(64 * 1024)
    while (out.size() <= MAX_PLAYLIST) {
        val n = input.read(buf, 0, minOf(buf.size, MAX_PLAYLIST + 1 - out.size()))
        if (n < 0) break
        out.write(buf, 0, n)
    }
    return out.toByteArray()
}

class TvViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _state = MutableStateFlow(TvUi())
    val state: StateFlow<TvUi> = _state.asStateFlow()
    val admin: Boolean get() = repo.server.value?.role == "admin"

    init {
        load()
        viewModelScope.launch { repo.tvChanged.collect { load(quiet = true) } }
    }

    fun load(quiet: Boolean = false) {
        if (!quiet) _state.update { it.copy(loading = true, error = null) }
        viewModelScope.launch {
            try {
                val l = repo.api!!.channels()
                _state.update { it.copy(channels = l.channels, guide = l.guide, loading = false, error = null) }
                getApplication<Application>().app.tvGuide.updateIfStale(l.guide.fetched)
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
            }
        }
    }

    fun play(c: Channel) = repo.startCommand { force -> tvPlay(id = c.id, force = force) }

    fun setHidden(c: Channel, hidden: Boolean) {
        _state.update { s -> s.copy(channels = s.channels.map { if (it.id == c.id) it.copy(hidden = hidden) else it }) }
        repo.command { setChannelHidden(c.id, hidden) }
    }

    /** Download the playlist on this device (the player is offline) and send it to the player. */
    fun importFromUrl(url: String) = import {
        withContext(Dispatchers.IO) {
            val http = OkHttpClient.Builder().connectTimeout(15, TimeUnit.SECONDS).callTimeout(60, TimeUnit.SECONDS).build()
            http.newCall(Request.Builder().url(url.trim()).build()).execute().use { r ->
                if (!r.isSuccessful) throw IOException("HTTP ${r.code}")
                val body = r.body
                if (body.contentLength() > MAX_PLAYLIST) throw IOException("playlist too large")
                val bytes = body.byteStream().use(::readLimited)
                if (bytes.size > MAX_PLAYLIST) throw IOException("playlist too large")
                String(bytes, Charsets.UTF_8)
            }
        }
    }

    fun importFromFile(uri: Uri) = import {
        withContext(Dispatchers.IO) {
            val bytes = getApplication<Application>().contentResolver.openInputStream(uri)?.use(::readLimited)
                ?: throw IOException("cannot read the file")
            if (bytes.size > MAX_PLAYLIST) throw IOException("playlist too large")
            String(bytes, Charsets.UTF_8)
        }
    }

    private fun import(read: suspend () -> String) {
        _state.update { it.copy(importing = true, imported = null, importError = null) }
        viewModelScope.launch {
            try {
                val r = repo.api!!.importChannels(read())
                _state.update { it.copy(importing = false, imported = r) }
                load(quiet = true)
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(importing = false, importError = e.message ?: e.toString()) }
            }
        }
    }
}

@Composable
fun ChannelLogo(c: Channel, size: Int = 40) {
    val fallback = @Composable {
        Box(Modifier.size(size.dp), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.LiveTv, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    if (c.logo == null) {
        fallback()
    } else {
        SubcomposeAsyncImage(
            model = c.logo,
            contentDescription = null,
            contentScale = ContentScale.Fit,
            modifier = Modifier.size(size.dp).clip(MaterialTheme.shapes.small),
            error = { fallback() },
            loading = { fallback() },
        )
    }
}

/** The channel list: tap to watch on the TV. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TvScreen(header: @Composable () -> Unit = {}, onManage: () -> Unit, onRecordings: () -> Unit = {}) {
    val vm: TvViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val playing = snap?.status?.video?.channel?.id
    val recording = snap?.status?.server?.capabilities?.contains("recordings") == true
    var group by rememberSaveable { mutableStateOf<String?>(null) }
    var query by rememberSaveable { mutableStateOf("") }
    var searching by rememberSaveable { mutableStateOf(false) }
    var guideFor by rememberSaveable { mutableStateOf<Long?>(null) }
    val now = rememberNow()
    // Now/next come with the list: fetch it again now and then.
    LaunchedEffect(Unit) {
        while (true) {
            delay(5 * 60_000L)
            vm.load(quiet = true)
        }
    }
    state.channels.firstOrNull { it.id == guideFor }?.let { c ->
        ChannelGuideSheet(
            c,
            onDismiss = { guideFor = null },
            onWatch = { vm.play(c) },
            onRecord = if (recording) ({ p -> vm.repo.record(c, p) }) else null,
        )
    }
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.tv_title)) },
            actions = {
                HelpAction("tv")
                IconButton(onClick = { searching = !searching; if (!searching) query = "" }) {
                    Icon(Icons.Filled.Search, stringResource(R.string.action_search))
                }
                if (recording) IconButton(onClick = onRecordings) { Icon(Icons.Filled.VideoLibrary, stringResource(R.string.rec_title)) }
                if (vm.admin) IconButton(onClick = onManage) { Icon(Icons.Filled.Edit, stringResource(R.string.tv_manage)) }
            },
        )
        header()
        val visible = state.channels.filter { !it.hidden }
        when {
            state.error != null && state.channels.isEmpty() -> Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Text(state.error.orEmpty(), color = MaterialTheme.colorScheme.error)
                Button(onClick = { vm.load() }) { Text(stringResource(R.string.action_retry)) }
            }
            state.loading && state.channels.isEmpty() -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            visible.isEmpty() -> Column(Modifier.fillMaxSize().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(if (vm.admin) R.string.tv_empty_admin else R.string.tv_empty), color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (vm.admin) Button(onClick = onManage) { Text(stringResource(R.string.tv_import)) }
            }
            else -> {
                if (searching) {
                    OutlinedTextField(
                        value = query,
                        onValueChange = { query = it },
                        placeholder = { Text(stringResource(R.string.tv_search_hint)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
                    )
                }
                val groups = visible.mapNotNull { it.group }.distinct()
                if (groups.size > 1) {
                    LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        item { FilterChip(selected = group == null, onClick = { group = null }, label = { Text(stringResource(R.string.tv_all)) }) }
                        items(groups) { g -> FilterChip(selected = group == g, onClick = { group = if (group == g) null else g }, label = { Text(g) }) }
                    }
                }
                val q = query.trim()
                val shown = visible.filter { c ->
                    (group == null || c.group == group) &&
                        (q.isEmpty() || c.name.contains(q, ignoreCase = true) || c.number.toString() == q)
                }
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                    LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
                        items(shown, key = { it.id }) { c ->
                            val on = c.id == playing
                            ListItem(
                                leadingContent = {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Text(
                                            c.number.toString(),
                                            style = MaterialTheme.typography.labelLarge,
                                            textAlign = TextAlign.End,
                                            modifier = Modifier.width(32.dp).padding(end = 8.dp),
                                        )
                                        ChannelLogo(c)
                                    }
                                },
                                headlineContent = { Text(c.name) },
                                supportingContent = when {
                                    c.upcoming.any { it.stop > now } -> ({ NowNext(c.upcoming, now) })
                                    else -> c.group?.let { g -> { Text(g) } }
                                },
                                trailingContent = {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        if (on) Icon(Icons.Filled.GraphicEq, stringResource(R.string.tv_on_now), tint = MaterialTheme.colorScheme.primary)
                                        if (state.guide.fetched > 0) {
                                            IconButton(onClick = { guideFor = c.id }) { Icon(Icons.Filled.DateRange, stringResource(R.string.tv_guide)) }
                                        }
                                    }
                                },
                                colors = if (on) ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.secondaryContainer) else ListItemDefaults.colors(),
                                modifier = Modifier.clickable { vm.play(c) },
                            )
                        }
                    }
                }
            }
        }
    }
}

/** Import the channel list and choose the channels shown (admin devices). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TvChannelsScreen(onBack: () -> Unit) {
    val vm: TvViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    var url by rememberSaveable { mutableStateOf("") }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(vm::importFromFile) }
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.tv_manage)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("tv") },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                item { Text(stringResource(R.string.tv_import), style = MaterialTheme.typography.titleMedium) }
                item { Text(stringResource(R.string.tv_import_text), style = MaterialTheme.typography.bodySmall) }
                item {
                    OutlinedTextField(
                        value = url,
                        onValueChange = { url = it },
                        label = { Text(stringResource(R.string.tv_import_url)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                item {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Button(
                            onClick = { vm.importFromUrl(url) },
                            enabled = !state.importing && (url.startsWith("https://") || url.startsWith("http://")),
                        ) { Text(stringResource(R.string.tv_import_download)) }
                        OutlinedButton(onClick = { pick.launch(arrayOf("*/*")) }, enabled = !state.importing) {
                            Text(stringResource(R.string.tv_import_file))
                        }
                        if (state.importing) CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                    }
                }
                state.imported?.let { r ->
                    item {
                        Card(Modifier.fillMaxWidth()) {
                            Text(
                                stringResource(R.string.tv_imported, r.channels, r.kept, r.removed, r.skipped),
                                modifier = Modifier.padding(12.dp),
                            )
                        }
                    }
                }
                state.importError?.let { e -> item { Text(e, color = MaterialTheme.colorScheme.error) } }
                if (state.channels.isNotEmpty()) {
                    item { Text(stringResource(R.string.tv_shown), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp)) }
                    item { Text(stringResource(R.string.tv_shown_text), style = MaterialTheme.typography.bodySmall) }
                    items(state.channels, key = { it.id }) { c ->
                        ListItem(
                            leadingContent = { ChannelLogo(c, 32) },
                            headlineContent = { Text(c.name) },
                            supportingContent = { Text(listOfNotNull(if (c.number > 0) "${c.number}" else null, c.group).joinToString(" · ")) },
                            trailingContent = { Switch(checked = !c.hidden, onCheckedChange = { vm.setHidden(c, !it) }) },
                        )
                    }
                }
            }
        }
    }
}
