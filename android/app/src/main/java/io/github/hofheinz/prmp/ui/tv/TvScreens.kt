package io.github.hofheinz.prmp.ui.tv

import android.app.Application
import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Article
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.LiveTv
import androidx.compose.material.icons.filled.VideoLibrary
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.ChannelEdit
import io.github.hofheinz.prmp.api.ChannelImport
import io.github.hofheinz.prmp.api.GuideChannels
import io.github.hofheinz.prmp.api.GuideInfo
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.TvView
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.LocalTopPlayer
import io.github.hofheinz.prmp.ui.components.TOP_PLAYER_LEAST
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matchesWords
import io.github.hofheinz.prmp.ui.components.rememberListSearch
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

/** The TV tab: channels, guide state, and a channel import's progress and result. */
data class TvUi(
    val channels: List<Channel> = emptyList(),
    val guide: GuideInfo = GuideInfo(),
    val loading: Boolean = true,
    val error: String? = null,
    /** Import running, and its result (added to the list or replacing it). */
    val importing: Boolean = false,
    val imported: ChannelImport? = null,
    val importedAdd: Boolean = false,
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

/** Loads the channels (with what runs now); plays, hides, imports, adds, edits, moves and removes them. */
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

    /**
     * The player downloads the playlist at [url] (as it does the TV guide).
     * With downloads switched off there, this device downloads it and sends
     * it on: from https addresses only, as the app sends nothing in plain
     * text.
     */
    fun importFromUrl(url: String, add: Boolean) = import(add) {
        val address = url.trim()
        try {
            importChannelsFrom(address, add)
        } catch (e: ApiException) {
            if (e.code != "downloads_off") throw e
            if (!address.startsWith("https://", ignoreCase = true)) {
                throw IOException(getApplication<Application>().getString(R.string.tv_import_http_off))
            }
            importChannels(download(address), add)
        }
    }

    private suspend fun download(url: String): String = withContext(Dispatchers.IO) {
        val http = OkHttpClient.Builder().connectTimeout(15, TimeUnit.SECONDS).callTimeout(60, TimeUnit.SECONDS).build()
        http.newCall(Request.Builder().url(url).build()).execute().use { r ->
            if (!r.isSuccessful) throw IOException("HTTP ${r.code}")
            val body = r.body
            if (body.contentLength() > MAX_PLAYLIST) throw IOException("playlist too large")
            val bytes = body.byteStream().use(::readLimited)
            if (bytes.size > MAX_PLAYLIST) throw IOException("playlist too large")
            String(bytes, Charsets.UTF_8)
        }
    }

    fun importFromFile(uri: Uri, add: Boolean) = import(add) {
        val text = withContext(Dispatchers.IO) {
            val bytes = getApplication<Application>().contentResolver.openInputStream(uri)?.use(::readLimited)
                ?: throw IOException("cannot read the file")
            if (bytes.size > MAX_PLAYLIST) throw IOException("playlist too large")
            String(bytes, Charsets.UTF_8)
        }
        importChannels(text, add)
    }

    private fun import(add: Boolean, send: suspend ApiClient.() -> ChannelImport) {
        _state.update { it.copy(importing = true, imported = null, importError = null) }
        viewModelScope.launch {
            try {
                val r = repo.api!!.send()
                _state.update { it.copy(importing = false, imported = r, importedAdd = add) }
                load(quiet = true)
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(importing = false, importError = e.message ?: e.toString()) }
            }
        }
    }

    /** Add a channel ([id] null) or change one; [onDone] once the player took it. */
    fun saveChannel(id: Long?, e: ChannelEdit, onDone: () -> Unit) {
        viewModelScope.launch {
            if (repo.exec { if (id == null) addChannel(e) else editChannel(id, e) }) {
                onDone()
                load(quiet = true)
            }
        }
    }

    fun removeChannel(c: Channel) = edit { removeChannel(c.id) }

    /** Move [c] to list place [to] (counted without it). */
    fun moveChannel(c: Channel, to: Int) = edit { moveChannel(c.id, to) }

    private fun edit(block: suspend io.github.hofheinz.prmp.api.ApiClient.() -> Any?) {
        viewModelScope.launch {
            repo.exec(block)
            load(quiet = true)
        }
    }

    /** The guide's channels (null: not to be had). */
    suspend fun guideChannels(): GuideChannels? = try {
        repo.api?.guideChannels()
    } catch (e: Exception) {
        if (e is kotlinx.coroutines.CancellationException) throw e
        null
    }
}

/** A channel's logo from the web (HTTPS only), [size] dp square; a TV icon without one or while loading. */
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

/**
 * The live TV tab. Two views: the channel list (tap to watch on the TV) and,
 * with a player that has it, the illustrated TV guide; the one used last
 * comes again.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TvScreen(
    header: @Composable () -> Unit = {},
    onManage: () -> Unit,
    onRecordings: () -> Unit = {},
    onTeletext: (Long) -> Unit = {},
) {
    val vm: TvViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val playing = snap?.status?.video?.channel?.id
    val recording = snap?.status?.server?.capabilities?.contains("recordings") == true
    val teletext = snap?.status?.server?.capabilities?.contains("teletext") == true
    val illustrated = snap?.status?.server?.capabilities?.contains("tv_guide_day") == true
    val mediathek = snap?.status?.server?.capabilities?.contains("guide_mediathek") == true
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    val view = if (illustrated) prefs.tvView else TvView.CHANNELS
    var group by rememberSaveable { mutableStateOf<String?>(null) }
    val search = rememberListSearch()
    // A programme of the illustrated guide whose details are open.
    var details by remember { mutableStateOf<Pair<Channel, Programme>?>(null) }
    val recordings = rememberActiveRecordings(recording && illustrated)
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
            canRecord = recording,
        )
    }
    details?.let { (c, p) ->
        ProgrammeSheet(
            c,
            p,
            rec = recordings.of(c.id, p, listOf(p)),
            now = now,
            canRecord = recording,
            mediathek = mediathek,
            onWatch = { vm.play(c) },
            onChannel = {
                details = null
                guideFor = c.id
            },
            onDismiss = { details = null },
        )
    }
    // The guide gets the top bar's place as one scrolls down in it.
    val bar = TopAppBarDefaults.enterAlwaysScrollBehavior(rememberTopAppBarState())
    LaunchedEffect(view, search.open) { bar.state.heightOffset = 0f }
    val guideShown = view == TvView.GUIDE && !search.open
    Column(Modifier.fillMaxSize().then(if (guideShown) Modifier.nestedScroll(bar.nestedScrollConnection) else Modifier)) {
        BoxWithConstraints {
            val nav = LocalNavigator.current
            val hasTeletext = teletext && playing != null
            // Where the buttons would leave no room for the title, the menu takes some of them.
            val buttons = 3 + listOf(hasTeletext, illustrated, recording).count { it }
            val player = if (LocalTopPlayer.current != null) TOP_PLAYER_LEAST + 24.dp else 0.dp
            val title = 140.dp * LocalDensity.current.fontScale
            val few = maxWidth < 48.dp * buttons + player + title
            AppBar(
                title = { Text(stringResource(if (view == TvView.GUIDE) R.string.tv_guide else R.string.tv_title), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                scrollBehavior = bar,
                colors = TopAppBarDefaults.topAppBarColors(scrolledContainerColor = MaterialTheme.colorScheme.surface),
                actions = {
                    if (!few) HelpAction("tv")
                    SearchAction(search)
                    // Teletext of the channel playing.
                    if (hasTeletext && !few) {
                        IconButton(onClick = { onTeletext(playing) }) { Icon(Icons.AutoMirrored.Filled.Article, stringResource(R.string.ttx_title)) }
                    }
                    if (illustrated) GuideToggle(view == TvView.GUIDE) { on -> settings.update { it.copy(tvView = if (on) TvView.GUIDE else TvView.CHANNELS) } }
                    if (recording) IconButton(onClick = onRecordings) { Icon(Icons.Filled.VideoLibrary, stringResource(R.string.rec_title)) }
                    TvMenu(
                        onManage = onManage.takeIf { vm.admin },
                        narrow = prefs.guideNarrow.takeIf { view == TvView.GUIDE },
                        onNarrow = { on -> settings.update { it.copy(guideNarrow = on) } },
                        onTeletext = if (hasTeletext && few) ({ onTeletext(playing) }) else null,
                        onHelp = if (few) ({ nav.help("tv") }) else null,
                    )
                },
            )
        }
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
            view == TvView.GUIDE -> {
                SearchField(search, stringResource(R.string.guide_search_hint))
                if (search.active) {
                    GuideHitList(search.query.trim(), visible, recordings, now) { c, p -> details = c to p }
                } else {
                    GuidePage(
                        channels = visible,
                        groups = remember(visible) { visible.mapNotNull { it.group }.distinct() },
                        group = group,
                        onGroup = { group = it },
                        narrow = prefs.guideNarrow,
                        recordings = recordings,
                        now = now,
                        onProgramme = { c, p -> details = c to p },
                        onChannel = { guideFor = it.id },
                        onSearch = { if (!search.open) search.toggle() },
                    )
                }
            }
            else -> {
                SearchField(search, stringResource(if (illustrated) R.string.tv_search_hint_guide else R.string.tv_search_hint))
                val groups = visible.mapNotNull { it.group }.distinct()
                if (groups.size > 1) {
                    LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        item { FilterChip(selected = group == null, onClick = { group = null }, label = { Text(stringResource(R.string.tv_all)) }) }
                        items(groups) { g -> FilterChip(selected = group == g, onClick = { group = if (group == g) null else g }, label = { Text(g) }) }
                    }
                }
                // A number alone is the channel's number.
                val words = search.words
                val shown = visible.filter { c ->
                    (group == null || c.group == group) &&
                        (matchesWords(words, c.name) || words.singleOrNull() == c.number.toString())
                }
                // The numbers' column fits the longest number of the list
                // (three or four digits too) in the font as shown, so a
                // number never wraps and the names stay aligned.
                val numberStyle = MaterialTheme.typography.labelLarge
                val measurer = rememberTextMeasurer()
                val density = LocalDensity.current
                val digits = remember(visible) { visible.maxOfOrNull { it.number.toString().length } ?: 1 }
                val numberWidth = remember(digits, numberStyle, density) {
                    with(density) { measurer.measure("8".repeat(digits), numberStyle).size.width.toDp() }
                }
                // A search finds programmes as well, below the channels.
                val inGuide = illustrated && search.active
                val hits by rememberGuideSearch(
                    if (inGuide) search.query.trim() else "",
                    remember(visible, group) { visible.filter { group == null || it.group == group } },
                )
                val today = remember(now) { dayStart(now) }
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                    LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
                        items(shown, key = { it.id }) { c ->
                            val on = c.id == playing
                            ListItem(
                                leadingContent = {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Text(
                                            if (c.number > 0) c.number.toString() else "",
                                            style = numberStyle,
                                            textAlign = TextAlign.End,
                                            maxLines = 1,
                                            softWrap = false,
                                            modifier = Modifier.width(numberWidth + 8.dp).padding(end = 8.dp),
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
                        if (inGuide) {
                            item(key = "programmes") { HitsHeading(stringResource(R.string.tv_search_programmes)) }
                            if ((hits as? GuideFound.Hits)?.list?.isEmpty() == true) {
                                item(key = "no programmes") { NoMatches() }
                            } else {
                                guideHits(hits, recordings, today) { c, p -> details = c to p }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** Shows the illustrated TV guide instead of the channel list; filled while it does. */
@Composable
private fun GuideToggle(shown: Boolean, onChange: (Boolean) -> Unit) {
    IconToggleButton(
        checked = shown,
        onCheckedChange = onChange,
        colors = IconButtonDefaults.iconToggleButtonColors(
            checkedContainerColor = MaterialTheme.colorScheme.secondaryContainer,
            checkedContentColor = MaterialTheme.colorScheme.onSecondaryContainer,
        ),
    ) { Icon(Icons.Filled.DateRange, stringResource(R.string.tv_guide)) }
}

/**
 * The ⋮ menu of the live TV tab: what is not needed every day, and
 * [onTeletext] and [onHelp] where the bar has no room for their buttons;
 * nothing if there is nothing in it.
 */
@Composable
private fun TvMenu(
    onManage: (() -> Unit)?,
    narrow: Boolean?,
    onNarrow: (Boolean) -> Unit,
    onTeletext: (() -> Unit)?,
    onHelp: (() -> Unit)?,
) {
    val entries = listOfNotNull(
        onTeletext?.let { R.string.ttx_title to it },
        onManage?.let { R.string.tv_manage to it },
        onHelp?.let { R.string.help to it },
    )
    if (entries.isEmpty() && narrow == null) return
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            if (narrow != null) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.guide_narrow)) },
                    trailingIcon = { Checkbox(narrow, onCheckedChange = null) },
                    onClick = {
                        open = false
                        onNarrow(!narrow)
                    },
                )
            }
            for ((label, act) in entries) {
                DropdownMenuItem(
                    text = { Text(stringResource(label)) },
                    onClick = {
                        open = false
                        act()
                    },
                )
            }
        }
    }
}
