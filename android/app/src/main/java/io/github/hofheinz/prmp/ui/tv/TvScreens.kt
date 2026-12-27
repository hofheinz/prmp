package io.github.hofheinz.prmp.ui.tv

import android.app.Application
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Article
import androidx.compose.material.icons.automirrored.filled.HelpOutline
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.LiveTv
import androidx.compose.material.icons.filled.VideoLibrary
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.ListItem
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.ChannelEdit
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.TvView
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.WhileShown
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceChips
import io.github.hofheinz.prmp.ui.components.ChoiceItem
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.ListSearch
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.LocalTopPlayer
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.PlayingMark
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.TOP_PLAYER_LEAST
import io.github.hofheinz.prmp.ui.components.matchesWords
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.components.rowColors
import io.github.hofheinz.prmp.ui.dayStart
import io.github.hofheinz.prmp.ui.rememberNow
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The channels (with what runs now): plays, hides, adds, edits, moves and removes them. */
class TvViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    val list = Loader(repo, viewModelScope) { channels() }

    init {
        viewModelScope.launch { repo.tvChanged.collect { list.load() } }
    }

    fun play(c: Channel) = repo.startCommand { force -> tvPlay(id = c.id, force = force) }

    /** Hide or show [c], at once; taken back if the player refuses. */
    fun setHidden(c: Channel, hidden: Boolean) {
        fun show(hidden: Boolean) = list.change { l -> l.copy(channels = l.channels.map { if (it.id == c.id) it.copy(hidden = hidden) else it }) }
        show(hidden)
        viewModelScope.launch {
            // Also when the screen is left meanwhile.
            withContext(NonCancellable) { if (!repo.exec { setChannelHidden(c.id, hidden) }) show(!hidden) }
        }
    }

    /** Add a channel ([id] null) or change one; [onDone] once the player took it. */
    fun saveChannel(id: Long?, e: ChannelEdit, onDone: () -> Unit) {
        viewModelScope.launch { if (repo.exec { if (id == null) addChannel(e) else editChannel(id, e) }) onDone() }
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
 * The live TV tab. Two views: the channel list (tap to watch on the TV) and
 * the illustrated TV guide; the one used last comes again.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TvScreen(onManage: () -> Unit, onRecordings: () -> Unit, onTeletext: (Long) -> Unit) {
    val vm: TvViewModel = viewModel()
    val state by vm.list.state.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val server by vm.repo.server.collectAsStateWithLifecycle()
    val admin = server?.role == "admin"
    val playing = snap?.status?.video?.channel?.id
    val recording = snap.has(Part.RECORDINGS)
    val settings = LocalContext.current.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    val guide = prefs.tvView == TvView.GUIDE
    var group by rememberSaveable { mutableStateOf<String?>(null) }
    val search = rememberListSearch()
    // A programme whose details are open, and a channel whose programmes are.
    var details by remember { mutableStateOf<Pair<Channel, Programme>?>(null) }
    var guideFor by rememberSaveable { mutableStateOf<Long?>(null) }
    var importing by rememberSaveable { mutableStateOf(false) }
    val recordings = rememberActiveRecordings(recording)
    val now = rememberNow()
    // What runs now comes with the list: fetch it again now and then.
    WhileShown(5 * 60_000L) { vm.list.refresh() }
    // The guide gets the top bar's place as one scrolls down in it.
    val bar = TopAppBarDefaults.enterAlwaysScrollBehavior(rememberTopAppBarState())
    LaunchedEffect(guide, search.open) { bar.state.heightOffset = 0f }
    Column(Modifier.fillMaxSize().then(if (guide && !search.open) Modifier.nestedScroll(bar.nestedScrollConnection) else Modifier)) {
        BoxWithConstraints {
            val nav = LocalNavigator.current
            // Teletext is that of the channel playing.
            val teletext = playing.takeIf { snap.has(Part.TELETEXT) }
            // Where the buttons would leave no room for the title, the menu takes some of them.
            val buttons = 4 + listOf(teletext != null, recording).count { it }
            val player = if (LocalTopPlayer.current != null) TOP_PLAYER_LEAST + 24.dp else 0.dp
            val title = 140.dp * LocalDensity.current.fontScale
            val few = maxWidth < 48.dp * buttons + player + title
            AppBar(stringResource(if (guide) R.string.tv_guide else R.string.tv_title), help = "tv".takeIf { !few }, scrollBehavior = bar) {
                SearchAction(search)
                if (teletext != null && !few) {
                    IconButton(onClick = { onTeletext(teletext) }) { Icon(Icons.AutoMirrored.Filled.Article, stringResource(R.string.ttx_title)) }
                }
                GuideToggle(guide) { on -> settings.update { it.copy(tvView = if (on) TvView.GUIDE else TvView.CHANNELS) } }
                if (recording) IconButton(onClick = onRecordings) { Icon(Icons.Filled.VideoLibrary, stringResource(R.string.rec_title)) }
                if (guide || admin || few) {
                    MoreMenu {
                        if (teletext != null && few) MenuItem(R.string.ttx_title, Icons.AutoMirrored.Filled.Article) { onTeletext(teletext) }
                        if (guide) {
                            ChoiceItem(stringResource(R.string.guide_narrow), prefs.guideNarrow) {
                                settings.update { it.copy(guideNarrow = !it.guideNarrow) }
                            }
                        }
                        if (admin) MenuItem(R.string.tv_manage, Icons.Filled.Edit, onClick = onManage)
                        if (few) MenuItem(R.string.help, Icons.AutoMirrored.Filled.HelpOutline) { nav.help("tv") }
                    }
                }
            }
        }
        LoadBox(state, vm.list::retry) { all ->
            val visible = remember(all) { all.channels.filter { !it.hidden } }
            val groups = remember(visible) { visible.mapNotNull { it.group }.distinct() }
            // A group that is gone hides nothing.
            val chosen = group.takeIf { it in groups }
            when {
                visible.isEmpty() -> EmptyText(stringResource(if (admin) R.string.tv_empty_admin else R.string.tv_empty)) {
                    if (admin) Button(onClick = { importing = true }) { Text(stringResource(R.string.tv_import)) }
                }
                guide -> {
                    SearchField(search, stringResource(R.string.guide_search_hint))
                    if (search.active) {
                        GuideHitList(search.query.trim(), visible, recordings, now) { c, p -> details = c to p }
                    } else {
                        GuidePage(
                            channels = visible,
                            groups = groups,
                            group = chosen,
                            onGroup = { group = it },
                            narrow = prefs.guideNarrow,
                            admin = admin,
                            recordings = recordings,
                            now = now,
                            onProgramme = { c, p -> details = c to p },
                            onChannel = { guideFor = it.id },
                            onSearch = { if (!search.open) search.toggle() },
                        )
                    }
                }
                else -> ContentColumn {
                    SearchField(search, stringResource(R.string.tv_search_hint_guide))
                    if (groups.size > 1) GroupChips(groups, chosen) { group = it }
                    ChannelList(
                        channels = visible.filter { chosen == null || it.group == chosen },
                        search = search,
                        playing = playing,
                        recordings = recordings,
                        now = now,
                        onWatch = vm::play,
                        onGuide = if (all.guide.fetched > 0) ({ guideFor = it.id }) else null,
                        onProgramme = { c, p -> details = c to p },
                    )
                }
            }
        }
    }
    if (importing) ChannelImportDialog(channels = state.value?.channels?.isNotEmpty() == true) { importing = false }
    state.value?.channels?.firstOrNull { it.id == guideFor }?.let { c ->
        ChannelGuideSheet(c, canRecord = recording, onWatch = { vm.play(c) }) { guideFor = null }
    }
    details?.let { (c, p) ->
        ProgrammeSheet(
            c,
            p,
            rec = recordings.of(c.id, p, listOf(p)),
            now = now,
            canRecord = recording,
            mediathek = snap.has(Part.MEDIATHEK),
            onWatch = { vm.play(c) },
            onChannel = {
                details = null
                guideFor = c.id
            },
            onDismiss = { details = null },
        )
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

/** Shows the channels of one of the [groups] only ([group]; null: all). */
@Composable
private fun GroupChips(groups: List<String>, group: String?, onGroup: (String?) -> Unit) {
    ChoiceChips(listOf(null) + groups, group, { it ?: stringResource(R.string.tv_all) }, onPick = onGroup)
}

/**
 * The [channels] with what runs on them: a tap watches one ([onWatch]), its
 * button or a long press shows its programmes ([onGuide]; null: there is no
 * TV guide). A [search] finds channels, and below them programmes.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChannelList(
    channels: List<Channel>,
    search: ListSearch,
    playing: Long?,
    recordings: List<Recording>,
    now: Long,
    onWatch: (Channel) -> Unit,
    onGuide: ((Channel) -> Unit)?,
    onProgramme: (Channel, Programme) -> Unit,
) {
    // A number alone is the channel's number.
    val words = search.words
    val shown = channels.filter { matchesWords(words, it.name) || words.singleOrNull() == it.number.toString() }
    // The numbers' column fits the longest number of the list (three or four
    // digits too) in the font as shown, so a number never wraps and the
    // names stay aligned.
    val numberStyle = MaterialTheme.typography.labelLarge
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val digits = channels.maxOfOrNull { it.number.toString().length } ?: 1
    val numberWidth = remember(digits, numberStyle, density) {
        with(density) { measurer.measure("8".repeat(digits), numberStyle).size.width.toDp() }
    }
    val programmes = search.active && onGuide != null
    val found = rememberGuideSearch(if (programmes) search.query.trim() else "", channels)
    val today = dayStart(now)
    ScrollList {
        items(shown, key = { it.id }, contentType = { "channel" }) { c ->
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
                        if (on) PlayingMark()
                        if (onGuide != null) {
                            IconButton(onClick = { onGuide(c) }) { Icon(Icons.Filled.DateRange, stringResource(R.string.tv_guide)) }
                        }
                    }
                },
                colors = rowColors(on),
                modifier = Modifier.combinedClickable(
                    onLongClickLabel = stringResource(R.string.tv_guide),
                    onLongClick = onGuide?.let { { it(c) } },
                ) { onWatch(c) },
            )
        }
        if (programmes) {
            item(key = "programmes") { SectionTitle(stringResource(R.string.tv_search_programmes)) }
            guideHits(found, recordings, today, onProgramme)
        } else if (shown.isEmpty()) {
            item(key = "no matches") { NoMatches() }
        }
    }
}
