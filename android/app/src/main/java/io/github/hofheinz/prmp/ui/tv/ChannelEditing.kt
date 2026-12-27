package io.github.hofheinz.prmp.ui.tv

import androidx.compose.ui.platform.LocalContext
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.launchPicker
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.VerticalAlignTop
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.ChannelEdit
import io.github.hofheinz.prmp.api.GuideChannel
import io.github.hofheinz.prmp.ui.MenuItem
import io.github.hofheinz.prmp.ui.components.dragHandle
import io.github.hofheinz.prmp.ui.components.matchesWords
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.components.searchWords
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.plural

/**
 * The channel list (admin devices): playlists imported into it (added to
 * it or replacing it), channels added by hand, edited, moved, hidden or
 * removed. One list for every kind of channel: a provider's, a FRITZ!Box
 * Cable's, the broadcasters' own streams.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TvChannelsScreen(onBack: () -> Unit) {
    val vm: TvViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    // Players before 0.7.17 only replace the list and hide channels.
    val canEdit = "tv_edit" in snap?.status?.server?.capabilities.orEmpty()
    var url by rememberSaveable { mutableStateOf("") }
    var add by rememberSaveable { mutableStateOf(true) }
    val addMode = canEdit && add
    val ctx = LocalContext.current
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let { vm.importFromFile(it, addMode) } }
    // The channel being edited (id 0: a new one).
    var editing by remember { mutableStateOf<Channel?>(null) }
    var removing by remember { mutableStateOf<Channel?>(null) }

    // Local copy, reordered while dragging (keys: channel ids).
    var entries by remember { mutableStateOf(emptyList<Channel>()) }
    var dragging by remember { mutableStateOf(false) }
    LaunchedEffect(state.channels) { if (!dragging) entries = state.channels }
    val list = rememberLazyListState()
    val reorder = rememberReorderState(
        list,
        onSwap = { a, b ->
            dragging = true
            val from = entries.indexOfFirst { it.id == a }
            val to = entries.indexOfFirst { it.id == b }
            if (from >= 0 && to >= 0) entries = entries.toMutableList().apply { add(to, removeAt(from)) }
        },
        onDrop = { key ->
            dragging = false
            val to = entries.indexOfFirst { it.id == key }
            val c = state.channels.firstOrNull { it.id == key }
            if (c != null && to >= 0 && to != state.channels.indexOf(c)) vm.moveChannel(c, to) else entries = state.channels
        },
    )

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.tv_manage)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("tv") },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(
                Modifier.widthIn(max = 760.dp).fillMaxSize(),
                state = list,
                contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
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
                if (canEdit) {
                    item {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            FilterChip(selected = add, onClick = { add = true }, label = { Text(stringResource(R.string.tv_import_add)) })
                            FilterChip(selected = !add, onClick = { add = false }, label = { Text(stringResource(R.string.tv_import_replace)) })
                        }
                    }
                    item { Text(stringResource(R.string.tv_import_add_text), style = MaterialTheme.typography.bodySmall) }
                }
                item {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Button(
                            onClick = { vm.importFromUrl(url, addMode) },
                            enabled = !state.importing && (url.startsWith("https://") || url.startsWith("http://")),
                        ) { Text(stringResource(R.string.tv_import_download)) }
                        OutlinedButton(onClick = { pick.launchPicker(ctx, arrayOf("*/*")) }, enabled = !state.importing) {
                            Text(stringResource(R.string.tv_import_file))
                        }
                        if (state.importing) CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                    }
                }
                state.imported?.let { r ->
                    item {
                        Card(Modifier.fillMaxWidth()) {
                            Text(
                                if (state.importedAdd) {
                                    stringResource(
                                        R.string.tv_added,
                                        plural(R.plurals.count_channels, r.channels),
                                        plural(R.plurals.tv_added_n, r.added),
                                        plural(R.plurals.tv_in_list, r.kept),
                                        plural(R.plurals.tv_entries_skipped, r.skipped),
                                    )
                                } else {
                                    stringResource(
                                        R.string.tv_imported,
                                        plural(R.plurals.count_channels, r.channels),
                                        plural(R.plurals.tv_known_before, r.kept),
                                        plural(R.plurals.tv_removed_n, r.removed),
                                        plural(R.plurals.tv_entries_skipped, r.skipped),
                                    )
                                },
                                modifier = Modifier.padding(12.dp),
                            )
                        }
                    }
                }
                state.importError?.let { e -> item { Text(e, color = MaterialTheme.colorScheme.error) } }
                item {
                    Text(stringResource(R.string.tv_shown), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                }
                item {
                    Text(stringResource(if (canEdit) R.string.tv_list_text else R.string.tv_shown_text), style = MaterialTheme.typography.bodySmall)
                }
                if (canEdit) {
                    item {
                        OutlinedButton(onClick = { editing = Channel(id = 0, name = "") }) {
                            Icon(Icons.Filled.Add, null, Modifier.size(18.dp))
                            Text(stringResource(R.string.tv_add_channel), Modifier.padding(start = 8.dp))
                        }
                    }
                }
                items(entries, key = { it.id }, contentType = { "channel" }) { c ->
                    ChannelRow(
                        c,
                        canEdit = canEdit,
                        first = entries.firstOrNull()?.id == c.id,
                        onHidden = { vm.setHidden(c, it) },
                        onEdit = { editing = c },
                        onTop = { vm.moveChannel(c, 0) },
                        onRemove = { removing = c },
                        modifier = if (canEdit) reorderableItem(reorder, c.id, longPress = false) else Modifier,
                        handle = Modifier.dragHandle(reorder, c.id),
                    )
                }
            }
        }
    }
    editing?.let { c ->
        ChannelDialog(
            vm,
            c.takeIf { it.id != 0L },
            onDismiss = { editing = null },
            onSave = { e -> vm.saveChannel(c.id.takeIf { it != 0L }, e) { editing = null } },
        )
    }
    removing?.let { c ->
        AlertDialog(
            onDismissRequest = { removing = null },
            text = { Text(stringResource(R.string.tv_remove_channel_q, c.name)) },
            confirmButton = { TextButton(onClick = { removing = null; vm.removeChannel(c) }) { Text(stringResource(R.string.action_remove)) } },
            dismissButton = { TextButton(onClick = { removing = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

/** One channel: shown or hidden; with a player of 0.7.17 or later the handle and the menu. */
@Composable
private fun ChannelRow(
    c: Channel,
    canEdit: Boolean,
    first: Boolean,
    onHidden: (Boolean) -> Unit,
    onEdit: () -> Unit,
    onTop: () -> Unit,
    onRemove: () -> Unit,
    modifier: Modifier = Modifier,
    handle: Modifier = Modifier,
) {
    var open by remember { mutableStateOf(false) }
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
                Switch(checked = !c.hidden, onCheckedChange = { onHidden(!it) })
                if (canEdit) {
                    Box {
                        IconButton(onClick = { open = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                            MenuItem(R.string.action_edit, Icons.Filled.Edit) { open = false; onEdit() }
                            if (!first) MenuItem(R.string.action_move_to_top, Icons.Filled.VerticalAlignTop) { open = false; onTop() }
                            MenuItem(R.string.action_remove, Icons.Filled.Delete) { open = false; onRemove() }
                        }
                    }
                    Icon(
                        Icons.Filled.DragHandle,
                        stringResource(R.string.action_drag),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = handle.padding(horizontal = 4.dp, vertical = 12.dp),
                    )
                }
            }
        },
        modifier = if (canEdit) modifier.clickable(onClick = onEdit) else modifier,
    )
}

/** "192.168.178.1" for a FRITZ!Box's channel, "zdf-hls-15.akamaized.net" for a stream: where it comes from. */
private fun hostOf(url: String): String? {
    val authority = url.substringAfter("://", "").substringBefore('/').substringBefore('?').substringAfterLast('@')
    val host = if (authority.startsWith('[')) authority.substringBefore(']') + "]" else authority.substringBefore(':')
    return host.takeIf { it.isNotBlank() }
}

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
    val validUrl = Regex("^(udp|rtp|rtsp|https?)://\\S+$", RegexOption.IGNORE_CASE).matches(url.trim())
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(if (channel == null) R.string.tv_add_channel else R.string.tv_edit_channel)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(200) },
                    label = { Text(stringResource(R.string.tv_channel_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it.take(2048) },
                    label = { Text(stringResource(R.string.tv_channel_url)) },
                    singleLine = true,
                    isError = url.isNotBlank() && !validUrl,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = group,
                    onValueChange = { group = it.take(200) },
                    label = { Text(stringResource(R.string.tv_channel_group)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = epgId,
                    onValueChange = { epgId = it.take(200) },
                    label = { Text(stringResource(R.string.tv_channel_guide)) },
                    singleLine = true,
                    trailingIcon = { IconButton(onClick = { picking = true }) { Icon(Icons.Filled.Search, stringResource(R.string.tv_guide_choose)) } },
                    supportingText = { Text(stringResource(R.string.tv_channel_guide_text)) },
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = logo,
                    onValueChange = { logo = it.take(2048) },
                    label = { Text(stringResource(R.string.tv_channel_logo)) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    modifier = Modifier.fillMaxWidth(),
                )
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

/**
 * The guide's channels (as read at its last update), searchable: choosing
 * one pairs the channel with it by its id. Each shows the channels it is
 * paired with now.
 */
@Composable
private fun GuideChannelPicker(vm: TvViewModel, self: Long?, onDismiss: () -> Unit, onPick: (GuideChannel) -> Unit) {
    var all by remember { mutableStateOf<List<GuideChannel>?>(null) }
    var query by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(Unit) { all = vm.guideChannels()?.channels.orEmpty() }
    val names = vm.state.collectAsStateWithLifecycle().value.channels.associate { it.id to it.name }
    val words = searchWords(query)
    val shown = all.orEmpty().filter { g -> matchesWords(words, g.id, *g.names.toTypedArray()) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.tv_guide_pick)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it.take(100) },
                    placeholder = { Text(stringResource(R.string.tv_guide_search_hint)) },
                    leadingIcon = { Icon(Icons.Filled.Search, null) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                when {
                    all == null -> Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                    all!!.isEmpty() -> Text(stringResource(R.string.tv_guide_pick_empty))
                    else -> LazyColumn(Modifier.heightIn(max = 420.dp)) {
                        items(shown.take(300), key = { it.id }) { g ->
                            val paired = g.paired.filter { it != self }.mapNotNull { names[it] }
                            ListItem(
                                headlineContent = { Text(g.names.firstOrNull() ?: g.id, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                supportingContent = {
                                    Text(
                                        listOfNotNull(
                                            g.id,
                                            paired.takeIf { it.isNotEmpty() }?.let { stringResource(R.string.tv_guide_paired, it.joinToString(", ")) },
                                        ).joinToString(" · "),
                                        maxLines = 2,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                },
                                modifier = Modifier.clickable { onPick(g) },
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
