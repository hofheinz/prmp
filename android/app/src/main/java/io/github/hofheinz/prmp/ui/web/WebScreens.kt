package io.github.hofheinz.prmp.ui.web

import android.app.Application
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.Mouse
import androidx.compose.material.icons.filled.OpenInBrowser
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.WebBookmark
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.ui.components.AddressDialog
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.CheckRow
import io.github.hofheinz.prmp.ui.components.ChoiceChips
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.PlayingMark
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SearchAction
import io.github.hofheinz.prmp.ui.components.SearchField
import io.github.hofheinz.prmp.ui.components.SendError
import io.github.hofheinz.prmp.ui.components.isWebAddress
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberListSearch
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.rememberSending
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.components.rowColors
import kotlinx.coroutines.launch

/** The web pages kept on the player, loaded again whenever they change there. */
class WebViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    val pages = Loader(repo, viewModelScope) { webBookmarks() }

    init {
        pages.load()
        viewModelScope.launch { repo.webChanged.collect { pages.load() } }
    }
}

/** The Web tab: pages kept on the player, opened on the TV. */
@Composable
fun WebScreen() {
    val vm: WebViewModel = viewModel()
    val repo = vm.repo
    val pages by vm.pages.state.collectAsStateWithLifecycle()
    val snap by repo.status.collectAsStateWithLifecycle()
    val open = snap?.status?.web
    val search = rememberListSearch()
    // The page being edited, by its id (0: a new one).
    var editing by rememberSaveable { mutableStateOf<Long?>(null) }
    var address by rememberSaveable { mutableStateOf(false) }
    var remote by rememberSaveable { mutableStateOf(false) }
    // A page on which the video is still to be chosen: the touchpad opens
    // here as soon as the page is on the TV.
    var showWhenOpen by remember { mutableStateOf(false) }
    LaunchedEffect(open, showWhenOpen) {
        if (showWhenOpen && open != null && !open.watching) {
            showWhenOpen = false
            remote = true
        }
    }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.web_title), help = "web") {
            SearchAction(search)
            if (open != null) {
                IconButton(onClick = { remote = true }) { Icon(Icons.Filled.Mouse, stringResource(R.string.web_remote)) }
            }
            IconButton(onClick = { address = true }) { Icon(Icons.Filled.Link, stringResource(R.string.web_open_address)) }
            IconButton(onClick = { editing = 0 }) { Icon(Icons.Filled.Add, stringResource(R.string.web_add)) }
        }
        ContentColumn {
            SearchField(search, stringResource(R.string.web_filter_hint))
            LoadBox(pages, vm.pages::retry) { all ->
                PageList(
                    repo,
                    all,
                    search.words,
                    openId = open?.bookmark,
                    onOpen = { b ->
                        showWhenOpen = b.start != "auto"
                        repo.startCommand { force -> webOpen(bookmark = b.id, force = force) }
                    },
                    onEdit = { editing = it.id },
                )
            }
        }
    }
    editing?.let { id ->
        val page = if (id == 0L) WebBookmark() else pages.value?.firstOrNull { it.id == id }
        if (page != null) PageDialog(page) { editing = null }
    }
    if (address) {
        AddressDialog(
            stringResource(R.string.web_open_address),
            initial = "https://",
            confirm = stringResource(R.string.web_open),
            onDismiss = { address = false },
        ) { url ->
            showWhenOpen = true
            repo.startCommand { force -> webOpen(address = url, force = force) }
        }
    }
    if (remote) WebRemote { remote = false }
}

/**
 * The pages: a tap opens one on the TV, the handle reorders, the menu has
 * the rest. While filtered by [words] there is nothing to drag.
 */
@Composable
private fun PageList(
    repo: PlayerRepository,
    pages: List<WebBookmark>,
    words: List<String>,
    openId: Long?,
    onOpen: (WebBookmark) -> Unit,
    onEdit: (WebBookmark) -> Unit,
) {
    var deleting by remember { mutableStateOf<WebBookmark?>(null) }
    val list = rememberLazyListState()
    val order = rememberReordering(pages, { it.id }, list) { b, to -> repo.exec { moveWebBookmark(b.id, to) } }
    val filtered = words.isNotEmpty()
    val shown = remember(order.items, words) { order.items.matching(words) { listOf(it.name, it.url) } }
    when {
        pages.isEmpty() -> EmptyText(stringResource(R.string.web_empty))
        shown.isEmpty() -> NoMatches()
        else -> ScrollList(list, handles = !filtered) {
            items(shown, key = { it.id }, contentType = { "page" }) { b ->
                Box(if (filtered) Modifier else reorderableItem(order.state, b.id, longPress = false)) {
                    PageRow(b, open = b.id == openId, onOpen = { onOpen(b) }, handle = { if (!filtered) DragHandle(order, b) }) {
                        MenuItem(R.string.web_open, Icons.Filled.OpenInBrowser) { onOpen(b) }
                        MenuItem(R.string.action_edit, Icons.Filled.Edit) { onEdit(b) }
                        if (!filtered) MoveItems(order, b)
                        MenuItem(R.string.action_delete, Icons.Filled.Delete) { deleting = b }
                    }
                }
            }
        }
    }
    deleting?.let { b ->
        ConfirmDialog(
            stringResource(R.string.web_delete_title),
            stringResource(R.string.web_delete_text, b.name),
            stringResource(R.string.action_delete),
            onDismiss = { deleting = null },
        ) { repo.command { removeWebBookmark(b.id) } }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun PageRow(b: WebBookmark, open: Boolean, onOpen: () -> Unit, handle: @Composable () -> Unit, menu: @Composable () -> Unit) {
    val more = rememberMenu()
    val details = listOfNotNull(
        b.url.removePrefix("https://").removePrefix("http://").removePrefix("www."),
        stringResource(R.string.web_play_mpv_short).takeIf { b.play == "mpv" },
    ).joinToString(" · ")
    ListItem(
        leadingContent = { Icon(Icons.Filled.Language, null, Modifier.size(32.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant) },
        headlineContent = { Text(b.name.ifBlank { b.url }, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = { Text(details, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (open) PlayingMark()
                MoreMenu(more, menu)
                handle()
            }
        },
        colors = rowColors(open),
        modifier = Modifier.combinedClickable(onLongClick = more::show, onClick = onOpen),
    )
}

/** The ways a page goes full screen, as stored ("key:f", "click:.fs-button"). */
private enum class FsMode(val prefix: String, val label: Int, val hint: Int) {
    AUTO("auto", R.string.web_fs_auto, R.string.web_fs_auto_hint),
    VIDEO("video", R.string.web_fs_video, R.string.web_fs_video_hint),
    KEY("key:", R.string.web_fs_key, R.string.web_fs_key_hint),
    CLICK("click:", R.string.web_fs_click, R.string.web_fs_click_hint),
    OFF("off", R.string.web_fs_off, R.string.web_fs_off_hint),
    ;

    companion object {
        fun of(s: String): Pair<FsMode, String> = when {
            s.startsWith("key:") -> KEY to s.removePrefix("key:")
            s.startsWith("click:") -> CLICK to s.removePrefix("click:")
            else -> (entries.firstOrNull { it.prefix == s } ?: AUTO) to ""
        }
    }
}

/** Adds a page ([initial] with id 0) or changes one; closes once the player has it. */
@Composable
private fun PageDialog(initial: WebBookmark, onDismiss: () -> Unit) {
    var name by rememberSaveable { mutableStateOf(initial.name) }
    var url by rememberSaveable { mutableStateOf(initial.url) }
    val (mode0, arg0) = remember { FsMode.of(initial.fullscreen) }
    var mode by rememberSaveable { mutableStateOf(mode0) }
    var arg by rememberSaveable { mutableStateOf(arg0) }
    var mpv by rememberSaveable { mutableStateOf(initial.play == "mpv") }
    var auto by rememberSaveable { mutableStateOf(initial.start == "auto") }
    val sending = rememberSending()
    val needsArg = mode == FsMode.KEY || mode == FsMode.CLICK
    val ok = isWebAddress(url) && name.isNotBlank() && (!needsArg || arg.isNotBlank())
    AlertDialog(
        onDismissRequest = onDismiss,
        // What was typed is not lost by a tap beside the form.
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { Text(stringResource(if (initial.id == 0L) R.string.web_add else R.string.action_edit)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(200) },
                    label = { Text(stringResource(R.string.name_label)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it.trim().take(2048) },
                    label = { Text(stringResource(R.string.address_label)) },
                    singleLine = true,
                    isError = url.isNotEmpty() && !isWebAddress(url),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
                    modifier = Modifier.fillMaxWidth(),
                )
                CheckRow(
                    stringResource(R.string.web_start_auto),
                    auto,
                    detail = stringResource(if (auto) R.string.web_start_auto_hint else R.string.web_start_confirm_hint),
                ) { auto = it }
                Text(stringResource(R.string.web_fullscreen_mode), style = MaterialTheme.typography.titleSmall)
                ChoiceChips(FsMode.entries, mode, { stringResource(it.label) }, inset = false) { mode = it }
                if (needsArg) {
                    OutlinedTextField(
                        value = arg,
                        onValueChange = { arg = it.take(300) },
                        label = { Text(stringResource(if (mode == FsMode.KEY) R.string.web_fs_key_label else R.string.web_fs_click_label)) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Text(stringResource(mode.hint), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                CheckRow(stringResource(R.string.web_play_mpv), mpv, detail = stringResource(R.string.web_play_mpv_hint)) { mpv = it }
                SendError(sending)
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    val page = initial.copy(
                        name = name.trim(),
                        url = url,
                        fullscreen = if (needsArg) mode.prefix + arg.trim() else mode.prefix,
                        play = if (mpv) "mpv" else "browser",
                        start = if (auto) "auto" else "confirm",
                    )
                    sending.send(onDismiss) { if (page.id == 0L) addWebBookmark(page) else changeWebBookmark(page) }
                },
                enabled = ok && !sending.busy,
            ) { Text(stringResource(R.string.action_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
