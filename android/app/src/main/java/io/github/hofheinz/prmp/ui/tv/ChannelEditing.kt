package io.github.hofheinz.prmp.ui.tv

import androidx.annotation.StringRes
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.ChannelEdit
import io.github.hofheinz.prmp.api.GuideChannel
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.ui.components.AddMenu
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.QueryField
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.components.searchWords

/**
 * The channel list (admin devices): playlists imported into it, channels
 * added by hand, edited, moved, hidden or removed. One list for every kind
 * of channel: a provider's, a FRITZ!Box Cable's, the broadcasters' own
 * streams.
 */
@Composable
fun TvChannelsScreen(onBack: () -> Unit) {
    val vm: TvViewModel = viewModel()
    val state by vm.list.state.collectAsStateWithLifecycle()
    val search = rememberListSearch()
    // The channel being edited (0: a new one).
    var editing by rememberSaveable { mutableStateOf<Long?>(null) }
    var removing by remember { mutableStateOf<Channel?>(null) }
    var importing by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) { vm.list.load() }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.tv_manage), onBack, help = "tv") {
            SearchAction(search)
            AddMenu {
                MenuItem(R.string.tv_add_channel, Icons.Filled.Add) { editing = 0 }
                MenuItem(R.string.tv_import, Icons.AutoMirrored.Filled.PlaylistAdd) { importing = true }
            }
        }
        LoadBox(state, vm.list::retry) { all ->
            if (all.channels.isEmpty()) {
                EmptyText(stringResource(R.string.tv_empty_admin)) {
                    Button(onClick = { importing = true }) { Text(stringResource(R.string.tv_import)) }
                }
            } else {
                ContentColumn {
                    SearchField(search, stringResource(R.string.tv_channel_search_hint))
                    Channels(vm, all.channels, search.words, onEdit = { editing = it.id }, onRemove = { removing = it })
                }
            }
        }
    }
    val channels = state.value?.channels.orEmpty()
    if (importing) ChannelImportDialog(channels.isNotEmpty()) { importing = false }
    editing?.let { id ->
        val c = channels.firstOrNull { it.id == id }
        if (id == 0L || c != null) {
            ChannelDialog(vm, c, onDismiss = { editing = null }) { e -> vm.saveChannel(c?.id, e) { editing = null } }
        }
    }
    removing?.let { c ->
        ConfirmDialog(
            stringResource(R.string.tv_remove_channel_q, c.name),
            stringResource(R.string.tv_remove_channel_text),
            stringResource(R.string.action_remove),
            onDismiss = { removing = null },
        ) { vm.repo.command { removeChannel(c.id) } }
    }
}

/** All [channels] in their order, or those that have all [words]; then there is nothing to drag. */
@Composable
private fun Channels(vm: TvViewModel, channels: List<Channel>, words: List<String>, onEdit: (Channel) -> Unit, onRemove: (Channel) -> Unit) {
    val list = rememberLazyListState()
    val order = rememberReordering(channels, { it.id }, list) { c, to -> vm.repo.exec { moveChannel(c.id, to) } }
    val filtered = words.isNotEmpty()
    val shown = order.items.matching(words) { listOf(it.name, it.group, hostOf(it.url), it.number.toString()) }
    ScrollList(list, handles = !filtered) {
        if (!filtered) item(key = "about") { Hint(stringResource(R.string.tv_list_text)) }
        if (shown.isEmpty()) item(key = "no matches") { NoMatches() }
        items(shown, key = order.key, contentType = { "channel" }) { c ->
            ChannelRow(
                c,
                onHidden = { vm.setHidden(c, it) },
                onEdit = { onEdit(c) },
                modifier = if (filtered) Modifier else reorderableItem(order.state, order.key(c), longPress = false),
                handle = { if (!filtered) DragHandle(order, c) },
            ) {
                MenuItem(R.string.action_edit, Icons.Filled.Edit) { onEdit(c) }
                if (!filtered) MoveItems(order, c)
                MenuItem(R.string.action_remove, Icons.Filled.Delete) { onRemove(c) }
            }
        }
    }
}

/** One channel: a tap edits it, the switch shows or hides it, ⋮ or a long press opens its [menu]. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChannelRow(
    c: Channel,
    onHidden: (Boolean) -> Unit,
    onEdit: () -> Unit,
    modifier: Modifier,
    handle: @Composable () -> Unit,
    menu: @Composable () -> Unit,
) {
    val more = rememberMenu()
    val show = stringResource(R.string.tv_channel_show, c.name)
    ListItem(
        leadingContent = { ChannelLogo(c, 32) },
        headlineContent = { Text(c.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            Text(
                listOfNotNull(if (c.number > 0) "${c.number}" else null, c.group, hostOf(c.url)).joinToString(" · "),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Switch(checked = !c.hidden, onCheckedChange = { onHidden(!it) }, modifier = Modifier.semantics { contentDescription = show })
                MoreMenu(more, menu)
                handle()
            }
        },
        modifier = modifier.combinedClickable(onLongClick = more::show, onClick = onEdit),
    )
}

/** "192.168.178.1" for a FRITZ!Box's channel, "zdf-hls-15.akamaized.net" for a stream: where it comes from. */
private fun hostOf(url: String): String? {
    val authority = url.substringAfter("://", "").substringBefore('/').substringBefore('?').substringAfterLast('@')
    val host = if (authority.startsWith('[')) authority.substringBefore(']') + "]" else authority.substringBefore(':')
    return host.takeIf { it.isNotBlank() }
}

/** Where channels come from: what the player accepts. */
private val STREAM = Regex("^(udp|rtp|rtsp|https?)://\\S+$", RegexOption.IGNORE_CASE)

/** Add a channel ([channel] null) or change one. */
@Composable
private fun ChannelDialog(vm: TvViewModel, channel: Channel?, onDismiss: () -> Unit, onSave: (ChannelEdit) -> Unit) {
    val start = channel?.let(ChannelEdit::of) ?: ChannelEdit()
    var name by rememberSaveable { mutableStateOf(start.name) }
    var url by rememberSaveable { mutableStateOf(start.url) }
    var group by rememberSaveable { mutableStateOf(start.group) }
    var epgId by rememberSaveable { mutableStateOf(start.epgId) }
    var logo by rememberSaveable { mutableStateOf(start.logo) }
    var picking by rememberSaveable { mutableStateOf(false) }
    val validUrl = STREAM.matches(url.trim())
    AlertDialog(
        onDismissRequest = onDismiss,
        // A tap beside it does not lose what was typed.
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { Text(stringResource(if (channel == null) R.string.tv_add_channel else R.string.tv_edit_channel)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Field(R.string.tv_channel_name, name) { name = it }
                Field(R.string.tv_channel_url, url, address = true, wrong = url.isNotBlank() && !validUrl) { url = it }
                Field(R.string.tv_channel_group, group) { group = it }
                Field(
                    R.string.tv_channel_guide,
                    epgId,
                    note = stringResource(R.string.tv_channel_guide_text),
                    button = { IconButton(onClick = { picking = true }) { Icon(Icons.Filled.Search, stringResource(R.string.tv_guide_choose)) } },
                ) { epgId = it }
                Field(R.string.tv_channel_logo, logo, address = true) { logo = it }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onSave(ChannelEdit(name.trim(), url.trim(), group.trim(), epgId.trim(), logo.trim())) },
                enabled = name.isNotBlank() && validUrl,
            ) { Text(stringResource(R.string.action_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
    if (picking) {
        GuideChannelPicker(vm, channel?.id, onDismiss = { picking = false }) { g ->
            picking = false
            epgId = g.id
        }
    }
}

/** A line of the [ChannelDialog]: a short text, or an [address]. */
@Composable
private fun Field(
    @StringRes label: Int,
    value: String,
    address: Boolean = false,
    wrong: Boolean = false,
    note: String? = null,
    button: (@Composable () -> Unit)? = null,
    onChange: (String) -> Unit,
) {
    OutlinedTextField(
        value = value,
        onValueChange = { onChange(it.take(if (address) 2048 else 200)) },
        label = { Text(stringResource(label)) },
        singleLine = true,
        isError = wrong,
        trailingIcon = button,
        supportingText = note?.let { { Text(it) } },
        keyboardOptions = if (address) KeyboardOptions(keyboardType = KeyboardType.Uri) else KeyboardOptions.Default,
        modifier = Modifier.fillMaxWidth(),
    )
}

/**
 * The guide's channels (as read at its last update), searchable: choosing
 * one pairs the channel with it by its id. Each shows the channels it is
 * paired with now, other than [self].
 */
@Composable
private fun GuideChannelPicker(vm: TvViewModel, self: Long?, onDismiss: () -> Unit, onPick: (GuideChannel) -> Unit) {
    val scope = rememberCoroutineScope()
    val loader = remember { Loader(vm.repo, scope) { guideChannels() } }
    LaunchedEffect(loader) { loader.load() }
    val state by loader.state.collectAsStateWithLifecycle()
    val own by vm.list.state.collectAsStateWithLifecycle()
    val names = own.value?.channels.orEmpty().associate { it.id to it.name }
    var query by rememberSaveable { mutableStateOf("") }
    val keyboard = LocalSoftwareKeyboardController.current
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.tv_guide_pick)) },
        text = {
            LoadBox(state, loader::retry) { all ->
                val shown = remember(all, query) { all.channels.matching(searchWords(query)) { listOf(it.id) + it.names } }
                if (all.channels.isEmpty()) {
                    Text(stringResource(R.string.tv_guide_pick_empty))
                } else {
                    Column {
                        QueryField(query, { query = it }, stringResource(R.string.tv_guide_search_hint), inset = false) { keyboard?.hide() }
                        if (shown.isEmpty()) NoMatches()
                        LazyColumn(Modifier.heightIn(max = 420.dp)) {
                            items(shown, key = { it.id }) { g ->
                                val paired = g.paired.filter { it != self }.mapNotNull { names[it] }
                                ListItem(
                                    headlineContent = { Text(g.names.firstOrNull() ?: g.id, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    supportingContent = {
                                        val by = if (paired.isEmpty()) null else stringResource(R.string.tv_guide_paired, paired.joinToString(", "))
                                        Text(listOfNotNull(g.id, by).joinToString(" · "), maxLines = 2, overflow = TextOverflow.Ellipsis)
                                    },
                                    modifier = Modifier.clickable { onPick(g) },
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
