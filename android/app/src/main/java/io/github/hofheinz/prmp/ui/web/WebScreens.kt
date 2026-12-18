package io.github.hofheinz.prmp.ui.web

import android.app.Application
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Backspace
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.KeyboardReturn
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Fullscreen
import androidx.compose.material.icons.filled.FullscreenExit
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.OpenInBrowser
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.TouchApp
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material.icons.filled.VerticalAlignTop
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.WebBookmark
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.MenuItem
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.dragHandle
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.online.isWebAddress
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

data class WebUi(val bookmarks: List<WebBookmark>? = null, val error: String? = null)

class WebViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _state = MutableStateFlow(WebUi())
    val state: StateFlow<WebUi> = _state.asStateFlow()

    init {
        load()
        viewModelScope.launch { repo.webChanged.collect { load() } }
    }

    fun load() {
        viewModelScope.launch {
            val api = repo.api ?: return@launch
            try {
                _state.update { it.copy(bookmarks = api.webBookmarks(), error = null) }
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                _state.update { it.copy(error = e.message ?: e.toString()) }
            }
        }
    }

    fun open(b: WebBookmark) = repo.startCommand { force -> webOpen(bookmark = b.id, force = force) }
    fun openAddress(url: String) = repo.startCommand { force -> webOpen(address = url, force = force) }

    fun save(b: WebBookmark) = edit { if (b.id == 0L) addWebBookmark(b) else changeWebBookmark(b) }
    fun remove(id: Long) = edit { removeWebBookmark(id) }
    fun move(id: Long, to: Int) = edit { moveWebBookmark(id, to) }

    private fun edit(block: suspend ApiClient.() -> Any?) {
        viewModelScope.launch {
            repo.exec(block)
            load()
        }
    }
}

/** "Football · hands the stream to mpv" */
@Composable
private fun bookmarkDetails(b: WebBookmark): String = listOfNotNull(
    b.url.removePrefix("https://").removePrefix("http://").removePrefix("www."),
    stringResource(R.string.web_play_mpv_short).takeIf { b.play == "mpv" },
).joinToString(" · ")

/** The Web tab: pages kept on the player (bookmarks), opened on the TV. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WebScreen() {
    val vm: WebViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val open = snap?.status?.web
    var editing by remember { mutableStateOf<WebBookmark?>(null) }
    var address by rememberSaveable { mutableStateOf(false) }
    var remote by rememberSaveable { mutableStateOf(false) }
    // A page that waits for the user to choose: its picture opens here as
    // soon as it is on the TV.
    var showWhenOpen by remember { mutableStateOf(false) }
    LaunchedEffect(open, showWhenOpen) {
        if (showWhenOpen && open != null && !open.watching) {
            showWhenOpen = false
            remote = true
        }
    }
    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.web_title)) },
            actions = {
                HelpAction("web")
                if (open != null) {
                    IconButton(onClick = { remote = true }) { Icon(Icons.Filled.TouchApp, stringResource(R.string.web_remote)) }
                }
                IconButton(onClick = { address = true }) { Icon(Icons.Filled.Link, stringResource(R.string.web_open_address)) }
                IconButton(onClick = { editing = WebBookmark() }) { Icon(Icons.Filled.Add, stringResource(R.string.web_add)) }
            },
        )
        state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
                Bookmarks(
                    vm,
                    state.bookmarks,
                    open?.bookmark,
                    onOpen = { b ->
                        showWhenOpen = b.start != "auto"
                        vm.open(b)
                    },
                    onEdit = { editing = it },
                )
            }
        }
    }
    editing?.let { b -> BookmarkDialog(b, onDismiss = { editing = null }) { editing = null; vm.save(it) } }
    if (address) {
        AddressDialog(R.string.web_open_address, onDismiss = { address = false }) {
            address = false
            showWhenOpen = true
            vm.openAddress(it)
        }
    }
    if (remote) WebRemote { remote = false }
}

@Composable
private fun Bookmarks(
    vm: WebViewModel,
    bookmarks: List<WebBookmark>?,
    openId: Long?,
    onOpen: (WebBookmark) -> Unit,
    onEdit: (WebBookmark) -> Unit,
) {
    // Local copy, reordered while dragging.
    var entries by remember { mutableStateOf(emptyList<WebBookmark>()) }
    var dragging by remember { mutableStateOf(false) }
    LaunchedEffect(bookmarks) { if (!dragging) entries = bookmarks.orEmpty() }
    var deleting by remember { mutableStateOf<WebBookmark?>(null) }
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
            val id = key as Long
            val to = entries.indexOfFirst { it.id == id }
            val from = bookmarks.orEmpty().indexOfFirst { it.id == id }
            if (to >= 0 && to != from) vm.move(id, to) else entries = bookmarks.orEmpty()
        },
    )
    when {
        bookmarks == null -> Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        entries.isEmpty() -> Text(
            stringResource(R.string.web_empty),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(16.dp),
        )
        else -> Box(Modifier.fillMaxSize()) {
            LazyColumn(Modifier.fillMaxSize(), state = list) {
                items(entries, key = { it.id }, contentType = { "bookmark" }) { b ->
                    Box(reorderableItem(reorder, b.id, longPress = false)) {
                        BookmarkRow(
                            b,
                            open = b.id == openId,
                            onOpen = { onOpen(b) },
                            handle = {
                                Icon(
                                    Icons.Filled.DragHandle,
                                    stringResource(R.string.action_drag),
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.dragHandle(reorder, b.id).padding(horizontal = 4.dp, vertical = 12.dp),
                                )
                            },
                        ) { dismiss ->
                            MenuItem(R.string.web_open, Icons.Filled.OpenInBrowser) { dismiss(); onOpen(b) }
                            MenuItem(R.string.action_edit, Icons.Filled.Edit) { dismiss(); onEdit(b) }
                            if (entries.firstOrNull() != b) {
                                MenuItem(R.string.action_move_to_top, Icons.Filled.VerticalAlignTop) { dismiss(); vm.move(b.id, 0) }
                            }
                            MenuItem(R.string.action_delete, Icons.Filled.Delete) { dismiss(); deleting = b }
                        }
                    }
                }
            }
            FastScrollbar(list, Modifier.align(Alignment.TopEnd))
        }
    }
    deleting?.let { b ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.web_delete_title, b.name)) },
            confirmButton = { TextButton(onClick = { deleting = null; vm.remove(b.id) }) { Text(stringResource(R.string.action_delete)) } },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun BookmarkRow(
    b: WebBookmark,
    open: Boolean,
    onOpen: () -> Unit,
    handle: @Composable () -> Unit,
    menu: @Composable (dismiss: () -> Unit) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    ListItem(
        leadingContent = { Icon(Icons.Filled.Language, null, Modifier.size(32.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant) },
        headlineContent = {
            Text(
                b.name.ifBlank { b.url },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                fontWeight = if (open) FontWeight.Bold else null,
                color = if (open) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
            )
        },
        supportingContent = { Text(bookmarkDetails(b), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box {
                    IconButton(onClick = { expanded = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) { menu { expanded = false } }
                }
                handle()
            }
        },
        modifier = Modifier.combinedClickable(onLongClick = { expanded = true }, onClick = onOpen),
    )
}

/** The ways a page goes full screen, as stored ("key:f", "click:.fs-button"). */
private enum class FsMode(val prefix: String, val label: Int) {
    AUTO("auto", R.string.web_fs_auto),
    VIDEO("video", R.string.web_fs_video),
    KEY("key:", R.string.web_fs_key),
    CLICK("click:", R.string.web_fs_click),
    OFF("off", R.string.web_fs_off),
    ;

    companion object {
        fun of(s: String): Pair<FsMode, String> = when {
            s.startsWith("key:") -> KEY to s.removePrefix("key:")
            s.startsWith("click:") -> CLICK to s.removePrefix("click:")
            else -> (entries.firstOrNull { it.prefix == s } ?: AUTO) to ""
        }
    }
}

/** Add (id 0) or change a bookmark. */
@Composable
private fun BookmarkDialog(initial: WebBookmark, onDismiss: () -> Unit, onSave: (WebBookmark) -> Unit) {
    var name by rememberSaveable { mutableStateOf(initial.name) }
    var url by rememberSaveable { mutableStateOf(initial.url) }
    val (m0, arg0) = remember(initial) { FsMode.of(initial.fullscreen) }
    var mode by rememberSaveable { mutableStateOf(m0) }
    var arg by rememberSaveable { mutableStateOf(arg0) }
    var mpv by rememberSaveable { mutableStateOf(initial.play == "mpv") }
    var auto by rememberSaveable { mutableStateOf(initial.start == "auto") }
    val needsArg = mode == FsMode.KEY || mode == FsMode.CLICK
    val ok = isWebAddress(url) && name.isNotBlank() && (!needsArg || arg.isNotBlank())
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(if (initial.id == 0L) R.string.web_add else R.string.web_edit)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(200) },
                    label = { Text(stringResource(R.string.web_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it.trim().take(2048) },
                    label = { Text(stringResource(R.string.web_address)) },
                    singleLine = true,
                    isError = url.isNotEmpty() && !isWebAddress(url),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.web_start_auto), Modifier.weight(1f))
                    Switch(checked = auto, onCheckedChange = { auto = it })
                }
                Text(
                    stringResource(if (auto) R.string.web_start_auto_hint else R.string.web_start_confirm_hint),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(stringResource(R.string.web_fullscreen_mode), style = MaterialTheme.typography.titleSmall)
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FsMode.entries.forEach { m ->
                        FilterChip(selected = mode == m, onClick = { mode = m }, label = { Text(stringResource(m.label)) })
                    }
                }
                if (needsArg) {
                    OutlinedTextField(
                        value = arg,
                        onValueChange = { arg = it.take(300) },
                        label = { Text(stringResource(if (mode == FsMode.KEY) R.string.web_fs_key_label else R.string.web_fs_click_label)) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Text(
                    stringResource(
                        when (mode) {
                            FsMode.AUTO -> R.string.web_fs_auto_hint
                            FsMode.VIDEO -> R.string.web_fs_video_hint
                            FsMode.KEY -> R.string.web_fs_key_hint
                            FsMode.CLICK -> R.string.web_fs_click_hint
                            FsMode.OFF -> R.string.web_fs_off_hint
                        },
                    ),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.web_play_mpv), Modifier.weight(1f))
                    Switch(checked = mpv, onCheckedChange = { mpv = it })
                }
                Text(
                    stringResource(R.string.web_play_mpv_hint),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    val fs = if (needsArg) mode.prefix + arg.trim() else mode.prefix
                    onSave(
                        initial.copy(
                            name = name.trim(),
                            url = url,
                            fullscreen = fs,
                            play = if (mpv) "mpv" else "browser",
                            start = if (auto) "auto" else "confirm",
                        ),
                    )
                },
                enabled = ok,
            ) { Text(stringResource(R.string.action_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** An address to open (on the TV). */
@Composable
private fun AddressDialog(title: Int, initial: String = "https://", onDismiss: () -> Unit, onOpen: (String) -> Unit) {
    var url by rememberSaveable { mutableStateOf(initial) }
    val ok = isWebAddress(url)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(title)) },
        text = {
            OutlinedTextField(
                value = url,
                onValueChange = { url = it.trim().take(2048) },
                label = { Text(stringResource(R.string.web_address)) },
                singleLine = true,
                isError = url.length > 8 && !ok,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { if (ok) onOpen(url) }),
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = { TextButton(onClick = { onOpen(url) }, enabled = ok) { Text(stringResource(R.string.web_open)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/**
 * The page on the TV, on this device: its picture (refreshed about every
 * 0.7 s), taps and swipes on it go to the page, the keyboard types into it
 * (it opens by itself when a tap lands in a text field), the buttons send
 * keys. For signing in and choosing a match; "Watch on the TV" then hands
 * the chosen video to the TV (full screen, or to mpv).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WebRemote(onClose: () -> Unit) {
    val repo = androidx.compose.ui.platform.LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val web = snap?.status?.web
    val scope = rememberCoroutineScope()
    var picture by remember { mutableStateOf<Bitmap?>(null) }
    var failed by remember { mutableStateOf(false) }
    val refresh = remember { Channel<Unit>(Channel.CONFLATED) }
    var text by rememberSaveable { mutableStateOf("") }
    var address by rememberSaveable { mutableStateOf(false) }
    // The kind of text field the page's focus is in ("text", "password").
    var field by remember { mutableStateOf<String?>(null) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    // Nothing open any more: nothing to show.
    LaunchedEffect(web == null) { if (web == null && snap != null) onClose() }
    fun send(block: suspend ApiClient.() -> Unit) {
        scope.launch {
            repo.exec { block(); null }
            delay(250)
            refresh.trySend(Unit)
        }
    }
    // A tap: where it lands in a text field, the keyboard opens for it.
    fun tap(x: Float, y: Float) {
        scope.launch {
            var f: String? = null
            if (repo.exec { f = webTap(x, y); null }) {
                field = f
                if (f != null) {
                    focus.requestFocus()
                    keyboard?.show()
                }
            }
            delay(250)
            refresh.trySend(Unit)
        }
    }
    fun type() {
        val t = text
        text = ""
        send { webText(t) }
    }
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize()) {
            Column(Modifier.fillMaxSize().imePadding()) {
                TopAppBar(
                    title = {
                        Text(web?.title?.ifBlank { null } ?: web?.name.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    },
                    navigationIcon = { IconButton(onClick = onClose) { Icon(Icons.Filled.Close, stringResource(R.string.action_close)) } },
                    actions = {
                        HelpAction("web")
                        IconButton(onClick = { address = true }) { Icon(Icons.Filled.Link, stringResource(R.string.web_open_address)) }
                        if (web != null && !web.watching) {
                            FilledTonalButton(onClick = { scope.launch { if (repo.exec { webWatch() }) onClose() } }) {
                                Icon(Icons.Filled.Tv, null)
                                Text(stringResource(R.string.web_watch_short), Modifier.padding(start = 8.dp))
                            }
                        }
                    },
                )
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                    val widthPx = with(LocalDensity.current) { maxWidth.roundToPx() }.coerceIn(320, 1280)
                    LaunchedEffect(widthPx) {
                        while (true) {
                            val api = repo.api
                            if (api != null) {
                                try {
                                    val bytes = api.webScreen(widthPx)
                                    picture = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(bytes, 0, bytes.size) }
                                    failed = false
                                } catch (e: Exception) {
                                    if (e is CancellationException) throw e
                                    failed = true
                                }
                            }
                            withTimeoutOrNull(700) { refresh.receive() }
                        }
                    }
                    val p = picture
                    when {
                        p != null -> {
                            var drag = 0f
                            Image(
                                p.asImageBitmap(),
                                contentDescription = stringResource(R.string.web_picture),
                                contentScale = ContentScale.Fit,
                                modifier = Modifier
                                    .aspectRatio(p.width.toFloat() / p.height.coerceAtLeast(1))
                                    .pointerInput(Unit) {
                                        detectTapGestures { o ->
                                            val x = o.x / size.width.coerceAtLeast(1)
                                            val y = o.y / size.height.coerceAtLeast(1)
                                            tap(x, y)
                                        }
                                    }
                                    .pointerInput(Unit) {
                                        // A swipe scrolls the page (pages are about
                                        // 1920 pixels across on the TV).
                                        detectVerticalDragGestures(
                                            onDragStart = { drag = 0f },
                                            onDragEnd = {
                                                val dy = -drag * 1920f / size.width.coerceAtLeast(1)
                                                if (kotlin.math.abs(dy) > 4) send { webScroll(dy) }
                                            },
                                        ) { _, dy -> drag += dy }
                                    },
                            )
                        }
                        failed -> Text(stringResource(R.string.web_picture_failed), color = MaterialTheme.colorScheme.error)
                        else -> CircularProgressIndicator()
                    }
                }
                // Typing: sent to wherever the page's focus is (tap a field first).
                val password = field == "password"
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it.take(2000) },
                    placeholder = { Text(stringResource(if (password) R.string.web_type_password_hint else R.string.web_type_hint)) },
                    singleLine = true,
                    visualTransformation = if (password) PasswordVisualTransformation() else VisualTransformation.None,
                    trailingIcon = {
                        IconButton(onClick = ::type, enabled = text.isNotEmpty()) {
                            Icon(Icons.AutoMirrored.Filled.Send, stringResource(R.string.web_type_send))
                        }
                    },
                    keyboardOptions = KeyboardOptions(
                        keyboardType = if (password) KeyboardType.Password else KeyboardType.Text,
                        imeAction = ImeAction.Send,
                        autoCorrectEnabled = !password,
                    ),
                    keyboardActions = KeyboardActions(onSend = { if (text.isNotEmpty()) type() }),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp).focusRequester(focus),
                )
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 4.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    KeyButton(Icons.AutoMirrored.Filled.ArrowBack, R.string.web_back) { send { webBack() } }
                    KeyButton(Icons.Filled.Refresh, R.string.web_reload) { send { webReload() } }
                    KeyButton(Icons.AutoMirrored.Filled.KeyboardReturn, R.string.web_key_enter) { send { webKey("Enter") } }
                    KeyButton(Icons.AutoMirrored.Filled.Backspace, R.string.web_key_backspace) { send { webKey("Backspace") } }
                    KeyButton(Icons.AutoMirrored.Filled.KeyboardArrowLeft, R.string.web_key_left) { send { webKey("ArrowLeft") } }
                    KeyButton(Icons.Filled.KeyboardArrowUp, R.string.web_key_up) { send { webKey("ArrowUp") } }
                    KeyButton(Icons.Filled.KeyboardArrowDown, R.string.web_key_down) { send { webKey("ArrowDown") } }
                    KeyButton(Icons.AutoMirrored.Filled.KeyboardArrowRight, R.string.web_key_right) { send { webKey("ArrowRight") } }
                    OutlinedButton(onClick = { send { webKey("Tab") } }, Modifier.padding(horizontal = 4.dp)) { Text(stringResource(R.string.web_key_tab)) }
                    OutlinedButton(onClick = { send { webKey("Escape") } }, Modifier.padding(horizontal = 4.dp)) { Text(stringResource(R.string.web_key_esc)) }
                    val fs = web?.fullscreen == true
                    KeyButton(
                        if (fs) Icons.Filled.FullscreenExit else Icons.Filled.Fullscreen,
                        if (fs) R.string.web_fullscreen_off else R.string.web_fullscreen_on,
                    ) { send { webFullscreen(!fs) } }
                }
            }
        }
    }
    if (address) {
        AddressDialog(R.string.web_open_address, onDismiss = { address = false }) { u ->
            address = false
            send { webNavigate(u) }
        }
    }
}

@Composable
private fun KeyButton(icon: androidx.compose.ui.graphics.vector.ImageVector, label: Int, onClick: () -> Unit) {
    IconButton(onClick = onClick) { Icon(icon, stringResource(label)) }
}
