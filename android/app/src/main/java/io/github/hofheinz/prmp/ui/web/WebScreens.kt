package io.github.hofheinz.prmp.ui.web

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import android.app.Application
import androidx.compose.foundation.clickable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.automirrored.filled.Backspace
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.KeyboardReturn
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentCopy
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
import androidx.compose.material.icons.filled.Mouse
import androidx.compose.material.icons.filled.OpenInBrowser
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material.icons.filled.VerticalAlignTop
import androidx.compose.material.icons.filled.ZoomIn
import androidx.compose.material.icons.filled.ZoomOut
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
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
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.WebBookmark
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.MenuItem
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.FastScrollbar
import io.github.hofheinz.prmp.ui.components.dragHandle
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.online.isWebAddress
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.WebSocket
import okhttp3.WebSocketListener

/** The Web tab's state: the bookmarks (null: not loaded yet) and the last loading error. */
data class WebUi(val bookmarks: List<WebBookmark>? = null, val error: String? = null)

/**
 * The bookmarks of the Web tab, loaded again on every `web` event; opening
 * and editing go through the repository (failures become messages).
 */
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

    /** Open [b] on the TV (asks before taking the TV over). */
    fun open(b: WebBookmark) = repo.startCommand { force -> webOpen(bookmark = b.id, force = force) }
    fun openAddress(url: String) = repo.startCommand { force -> webOpen(address = url, force = force) }

    /** Add (id 0) or change a bookmark. */
    fun save(b: WebBookmark) = edit { if (b.id == 0L) addWebBookmark(b) else changeWebBookmark(b) }
    fun remove(id: Long) = edit { removeWebBookmark(id) }
    fun move(id: Long, to: Int) = edit { moveWebBookmark(id, to) }

    /** Run [block], then load the bookmarks again (also after a failure). */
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
        AppBar(
            title = { Text(stringResource(R.string.web_title)) },
            actions = {
                HelpAction("web")
                if (open != null) {
                    IconButton(onClick = { remote = true }) { Icon(Icons.Filled.Mouse, stringResource(R.string.web_remote)) }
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
 * The page on the TV, controlled from this device as with a touchpad: one
 * finger moves a pointer on the TV, a tap clicks, two fingers scroll, a long
 * press holds the button (to drag). The page is shown only on the TV. The
 * keyboard types into the page (it opens by itself when a click lands in a
 * text field), the buttons send keys. For signing in and choosing a match;
 * "Watch on the TV" then hands the chosen video to the TV (full screen, or
 * to mpv).
 *
 * While shown it keeps a touchpad stream open ([ApiClient.webPad]) and
 * sends what [PadSender] collects in order, without waiting for answers;
 * the stream is opened on the first input and again after a loss (inputs
 * sent into a dead socket are lost). Answers: `{"field": …}` opens the
 * keyboard for a text or password field; `{"error": …}` becomes a
 * message. Keys, text, addresses, back, reload and zoom go as single
 * requests ([ApiClient.webInput]). Closes by itself when the page is gone.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WebRemote(onClose: () -> Unit) {
    val repo = androidx.compose.ui.platform.LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val web = snap?.status?.web
    val scope = rememberCoroutineScope()
    var text by rememberSaveable { mutableStateOf("") }
    // The address dialog, with what it starts with (null: closed).
    var address by rememberSaveable { mutableStateOf<String?>(null) }
    val clipboard = LocalClipboard.current
    val context = androidx.compose.ui.platform.LocalContext.current
    // The kind of text field the page's focus is in ("text", "password").
    var field by remember { mutableStateOf<String?>(null) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val pad = remember { PadSender() }
    // The page's zoom in percent (null: not known yet).
    var zoom by remember { mutableStateOf<Int?>(null) }
    fun zoomBy(step: String) {
        scope.launch { repo.exec { webZoom(step)?.let { zoom = it }; null } }
    }
    LaunchedEffect(web?.url) { if (web != null) zoomBy("get") }
    // Nothing open any more: nothing to show.
    LaunchedEffect(web == null) { if (web == null && snap != null) onClose() }
    // The touchpad's stream to the page: what it collects goes at once (no
    // waiting for answers; the player merges moves that pile up), the text
    // field a click lands in comes back. Connects again after a loss.
    LaunchedEffect(pad) {
        val answers = Channel<String>(Channel.UNLIMITED)
        val socket = java.util.concurrent.atomic.AtomicReference<WebSocket?>(null)
        val listener = object : WebSocketListener() {
            override fun onMessage(webSocket: WebSocket, text: String) {
                answers.trySend(text)
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                socket.compareAndSet(webSocket, null)
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: okhttp3.Response?) {
                socket.compareAndSet(webSocket, null)
            }
        }
        launch {
            for (text in answers) {
                val obj = runCatching { ApiJson.parseToJsonElement(text) as? JsonObject }.getOrNull() ?: continue
                obj["error"]?.let { (it as? JsonPrimitive)?.content?.let(repo::report) }
                if ("field" in obj) {
                    val f = (obj["field"] as? JsonPrimitive)?.takeIf { it.isString }?.content
                    field = f
                    if (f != null) {
                        focus.requestFocus()
                        keyboard?.show()
                    }
                }
            }
        }
        try {
            for (u in pad.wake) {
                while (true) {
                    val step = pad.take() ?: break
                    val ws = socket.get() ?: repo.api?.webPad(listener)?.also { socket.set(it) } ?: break
                    if (!ws.send(step.json)) socket.compareAndSet(ws, null)
                }
            }
        } finally {
            socket.get()?.close(1000, null)
        }
    }
    fun send(block: suspend ApiClient.() -> Unit) {
        scope.launch { repo.exec { block(); null } }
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
                        IconButton(onClick = { address = "https://" }) { Icon(Icons.Filled.Link, stringResource(R.string.web_open_address)) }
                        if (web != null && !web.watching) {
                            FilledTonalButton(onClick = { scope.launch { if (repo.exec { webWatch() }) onClose() } }) {
                                Icon(Icons.Filled.Tv, null)
                                Text(stringResource(R.string.web_watch_short), Modifier.padding(start = 8.dp))
                            }
                        }
                    },
                )
                // The page's address: tap to change it, or copy it.
                val shown = web?.address?.ifBlank { null } ?: web?.page.orEmpty()
                if (shown.isNotBlank()) {
                    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            shown,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f).clickable { address = shown },
                        )
                        IconButton(onClick = {
                            scope.launch {
                                clipboard.setClipEntry(ClipEntry(android.content.ClipData.newPlainText(shown, shown)))
                                // Android 13 and later say so themselves.
                                if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.TIRAMISU) {
                                    android.widget.Toast.makeText(context, R.string.web_address_copied, android.widget.Toast.LENGTH_SHORT).show()
                                }
                            }
                        }) { Icon(Icons.Filled.ContentCopy, stringResource(R.string.web_copy_address)) }
                    }
                }
                Touchpad(pad, Modifier.weight(1f).fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp))
                // Typing: sent to wherever the page's focus is (click a field first).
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
                    KeyButton(Icons.AutoMirrored.Filled.ArrowBack, R.string.web_back, enabled = web?.back != false) { send { webBack() } }
                    KeyButton(Icons.AutoMirrored.Filled.ArrowForward, R.string.web_forward, enabled = web?.forward == true) { send { webForward() } }
                    KeyButton(Icons.Filled.Refresh, R.string.web_reload) { send { webReload() } }
                    KeyButton(Icons.Filled.ZoomOut, R.string.web_zoom_out) { zoomBy("out") }
                    TextButton(onClick = { zoomBy("reset") }) {
                        Text(zoom?.let { stringResource(R.string.web_zoom_percent, it) } ?: stringResource(R.string.web_zoom_reset))
                    }
                    KeyButton(Icons.Filled.ZoomIn, R.string.web_zoom_in) { zoomBy("in") }
                    KeyButton(Icons.AutoMirrored.Filled.KeyboardReturn, R.string.web_key_enter) { send { webKey("Enter") } }
                    KeyButton(Icons.AutoMirrored.Filled.Backspace, R.string.web_key_backspace) { send { webKey("Backspace") } }
                    // The page's arrow keys point as on a keyboard, also in a
                    // right-to-left layout (where these icons would be mirrored).
                    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
                        KeyButton(Icons.AutoMirrored.Filled.KeyboardArrowLeft, R.string.web_key_left) { send { webKey("ArrowLeft") } }
                        KeyButton(Icons.Filled.KeyboardArrowUp, R.string.web_key_up) { send { webKey("ArrowUp") } }
                        KeyButton(Icons.Filled.KeyboardArrowDown, R.string.web_key_down) { send { webKey("ArrowDown") } }
                        KeyButton(Icons.AutoMirrored.Filled.KeyboardArrowRight, R.string.web_key_right) { send { webKey("ArrowRight") } }
                    }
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
    address?.let { initial ->
        AddressDialog(R.string.web_open_address, initial, onDismiss = { address = null }) { u ->
            address = null
            send { webNavigate(u) }
        }
    }
}

/**
 * What the touchpad has to send, in order: moves (and scrolling) made one
 * after the other add up until sent, so the pointer keeps up even when
 * requests are slow; a click waits for the moves before it, and moves made
 * after it wait for the click.
 *
 * Producer: the touchpad's gestures ([move], [scroll], [button], [show]);
 * consumer: the sender loop of [WebRemote], woken by [wake] and draining
 * with [take]. Not thread-safe: both run on the main thread. Moves are in
 * page widths, scrolling in page pixels (see [ApiClient.webPad]).
 */
internal class PadSender {
    private sealed interface Item
    private class Move(var x: Float, var y: Float) : Item
    private class Scroll(var x: Float, var y: Float) : Item
    private class Press(val button: PadButton) : Item

    private val items = ArrayDeque<Item>()
    /** Signalled whenever something was added; conflated, so the consumer drains with [take]. */
    val wake = Channel<Unit>(Channel.CONFLATED)

    /** Show the pointer where it is (a finger touched the pad). */
    fun show() = move(0f, 0f)

    /** Move the pointer by [dx], [dy] page widths (added to a move not sent yet). */
    fun move(dx: Float, dy: Float) {
        val last = items.lastOrNull()
        if (last is Move) {
            last.x += dx
            last.y += dy
        } else {
            items.addLast(Move(dx, dy))
        }
        wake.trySend(Unit)
    }

    /** Scroll by [dx], [dy] page pixels (added to scrolling not sent yet). */
    fun scroll(dx: Float, dy: Float) {
        val last = items.lastOrNull()
        if (last is Scroll) {
            last.x += dx
            last.y += dy
        } else {
            items.addLast(Scroll(dx, dy))
        }
        wake.trySend(Unit)
    }

    /** A click, or the button pressed or released (a drag in between). */
    fun button(b: PadButton) {
        items.addLast(Press(b))
        wake.trySend(Unit)
    }

    /** The next input (JSON for web/pad), or null when all is sent. */
    fun take(): PadStep? = when (val i = items.removeFirstOrNull()) {
        null -> null
        is Move -> PadStep(false, """{"move":[${i.x},${i.y}]}""")
        is Scroll -> PadStep(false, """{"scroll":[${i.x},${i.y}]}""")
        is Press -> when (i.button) {
            PadButton.CLICK -> PadStep(true, """{"click":true}""")
            PadButton.DOWN -> PadStep(false, """{"button":true}""")
            PadButton.UP -> PadStep(true, """{"button":false}""")
        }
    }
}

/**
 * One input of the touchpad, as the JSON text sent on the stream; [click]:
 * one that may land in a text field (the player answers with its kind).
 * Only tests read [click]; the player decides itself what it answers.
 */
internal data class PadStep(val click: Boolean, val json: String)

/** A click (`{"click":true}`), or the button pressed (`{"button":true}`) or released (`false`). */
internal enum class PadButton { CLICK, DOWN, UP }

/**
 * Pointer speed: a slow stroke across the pad moves the pointer [PAD_SLOW]
 * widths of the page; faster strokes up to [PAD_FAST] times as far (as a
 * mouse speeds up).
 */
private const val PAD_SLOW = 0.6f
private const val PAD_FAST = 3.5f

/** Pixels of the page scrolled per dp of two fingers moving. */
private const val PAD_SCROLL = 3f

/**
 * The pointer's gain for a move of [dp] dp in [ms] milliseconds on a pad
 * [padDp] dp across (taken as at least 100): page widths per dp moved.
 * Slow moves (up to 0.15 dp/ms) give [PAD_SLOW] page widths per pad width,
 * fast ones (from 1.35 dp/ms) [PAD_FAST] times that, linear in between.
 */
internal fun padGain(dp: Float, ms: Long, padDp: Float): Float {
    val speed = kotlin.math.abs(dp) / ms.coerceAtLeast(1)  // dp per ms
    val fast = ((speed - 0.15f) / 1.2f).coerceIn(0f, 1f)
    return PAD_SLOW / padDp.coerceAtLeast(100f) * (1f + (PAD_FAST - 1f) * fast)
}

/** The slowest flick (dp per second) that scrolls on. */
private const val FLICK_MIN = 300f

/** How fast scrolling after a flick slows down (per second). */
private const val FLICK_FRICTION = 3f

/**
 * Scroll on from ([vx], [vy]) page pixels per second, slowing down
 * frame by frame, until slow (or cancelled by a touch).
 */
private suspend fun flingScroll(pad: PadSender, vx: Float, vy: Float) {
    var x = vx
    var y = vy
    var last = withFrameNanos { it }
    while (kotlin.math.hypot(x, y) > 40f) {
        val now = withFrameNanos { it }
        val dt = (now - last) / 1e9f
        last = now
        pad.scroll(x * dt, y * dt)
        val slow = kotlin.math.exp(-FLICK_FRICTION * dt)
        x *= slow
        y *= slow
    }
}

/**
 * The touchpad surface: one finger moves (after the touch slop), a tap
 * clicks, a long press holds the button until the finger lifts, two
 * fingers scroll (a flick scrolls on). Feeds [pad]; every touch first
 * shows the pointer and stops a flick still scrolling.
 */
@Composable
private fun Touchpad(pad: PadSender, modifier: Modifier) {
    val haptics = LocalHapticFeedback.current
    val density = LocalDensity.current.density
    val scope = rememberCoroutineScope()
    // Scrolling that goes on after a flick, until the pad is touched again.
    val fling = remember { arrayOfNulls<Job>(1) }
    Surface(
        modifier = modifier.pointerInput(pad) {
            val slop = viewConfiguration.touchSlop
            val longPress = viewConfiguration.longPressTimeoutMillis
            awaitEachGesture {
                val first = awaitFirstDown(requireUnconsumed = false)
                fling[0]?.cancel()
                pad.show()
                val holdAt = first.uptimeMillis + longPress
                var now = first.uptimeMillis
                val padDp = size.width / density
                var moved = false
                var held = false
                var fingers = 1
                var travel = 0f
                // Where two fingers have taken the page so far, for the speed
                // of a flick.
                val flick = VelocityTracker()
                var swept = Offset.Zero
                while (true) {
                    // One finger resting long enough: hold the button.
                    val waiting = !moved && !held && fingers == 1
                    val ev = if (waiting) {
                        withTimeoutOrNull((holdAt - now).coerceAtLeast(1)) { awaitPointerEvent() }
                    } else {
                        awaitPointerEvent()
                    }
                    if (ev == null) {
                        held = true
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        pad.button(PadButton.DOWN)
                        continue
                    }
                    now = ev.changes.maxOf { it.uptimeMillis }
                    val down = ev.changes.filter { it.pressed }
                    if (down.isEmpty()) break
                    fingers = maxOf(fingers, down.size)
                    if (down.size >= 2 && !held) {
                        // Two fingers: scroll (the page follows the fingers).
                        val dx = down.map { it.positionChange().x }.average().toFloat() / density
                        val dy = down.map { it.positionChange().y }.average().toFloat() / density
                        travel += kotlin.math.hypot(dx, dy) * density
                        if (travel > slop) moved = true
                        if (moved) pad.scroll(-dx * PAD_SCROLL, -dy * PAD_SCROLL)
                        swept += Offset(dx, dy)
                        flick.addPosition(now, swept)
                    } else if (fingers == 1 || held) {
                        val c = down.first()
                        val d = c.positionChange()
                        travel += d.getDistance()
                        if (travel > slop) moved = true
                        if (moved) {
                            val ms = c.uptimeMillis - c.previousUptimeMillis
                            val dpX = d.x / density
                            val dpY = d.y / density
                            val g = padGain(kotlin.math.hypot(dpX, dpY), ms, padDp)
                            pad.move(dpX * g, dpY * g)
                        }
                    }
                    ev.changes.forEach { it.consume() }
                }
                when {
                    held -> pad.button(PadButton.UP)
                    !moved && fingers == 1 -> pad.button(PadButton.CLICK)
                    moved && fingers >= 2 -> {
                        // A flick: the page scrolls on, slowing down.
                        val v = flick.calculateVelocity()  // dp per second
                        if (kotlin.math.hypot(v.x, v.y) > FLICK_MIN) {
                            fling[0] = scope.launch { flingScroll(pad, -v.x * PAD_SCROLL, -v.y * PAD_SCROLL) }
                        }
                    }
                }
            }
        },
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceVariant,
    ) {
        Box(contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.padding(24.dp)) {
                Icon(Icons.Filled.Mouse, null, Modifier.size(40.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(12.dp))
                Text(
                    stringResource(R.string.web_pad_hint),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}

@Composable
private fun KeyButton(icon: androidx.compose.ui.graphics.vector.ImageVector, label: Int, enabled: Boolean = true, onClick: () -> Unit) {
    IconButton(onClick = onClick, enabled = enabled) { Icon(icon, stringResource(label)) }
}
