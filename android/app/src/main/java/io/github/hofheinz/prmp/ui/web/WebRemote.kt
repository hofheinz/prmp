package io.github.hofheinz.prmp.ui.web

import android.content.ClipData
import android.os.Build
import android.widget.Toast
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.automirrored.filled.Backspace
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.KeyboardReturn
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Fullscreen
import androidx.compose.material.icons.filled.FullscreenExit
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material.icons.filled.ZoomIn
import androidx.compose.material.icons.filled.ZoomOut
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.AddressDialog
import io.github.hofheinz.prmp.ui.help.HelpAction
import java.util.concurrent.atomic.AtomicReference
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import androidx.compose.material.icons.filled.Link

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
 * keyboard for a text or password field; `{"error": …}` is
 * shown. Keys, text, addresses, back, reload and zoom go as single
 * requests ([ApiClient.webInput]). Closes by itself when the page is gone.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WebRemote(onClose: () -> Unit) {
    val context = LocalContext.current
    val repo = context.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val web = snap?.status?.web
    val scope = rememberCoroutineScope()
    var text by rememberSaveable { mutableStateOf("") }
    // The address dialog, with what it starts with (null: closed).
    var address by rememberSaveable { mutableStateOf<String?>(null) }
    val clipboard = LocalClipboard.current
    // The kind of text field the page's focus is in ("text", "password").
    var field by remember { mutableStateOf<String?>(null) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val pad = remember { PadSender() }
    // Why the last request failed: a message would be hidden behind this dialog.
    var error by remember { mutableStateOf<String?>(null) }
    fun send(onDone: () -> Unit = {}, block: suspend ApiClient.() -> Any?) {
        scope.launch {
            error = repo.failure(block)
            if (error == null) onDone()
        }
    }
    // The page's zoom in percent (null: not known yet).
    var zoom by remember { mutableStateOf<Int?>(null) }
    fun zoomBy(step: String) = send { webZoom(step)?.let { zoom = it } }
    LaunchedEffect(web?.url) { if (web != null) zoomBy("get") }
    // Nothing open any more: nothing to show.
    LaunchedEffect(web == null) { if (web == null && snap != null) onClose() }
    // The touchpad's stream to the page: what it collects goes at once (no
    // waiting for answers; the player merges moves that pile up), the text
    // field a click lands in comes back. Connects again after a loss.
    LaunchedEffect(pad) {
        val answers = Channel<String>(Channel.UNLIMITED)
        val socket = AtomicReference<WebSocket?>(null)
        val listener = object : WebSocketListener() {
            override fun onMessage(webSocket: WebSocket, text: String) {
                answers.trySend(text)
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                socket.compareAndSet(webSocket, null)
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                socket.compareAndSet(webSocket, null)
            }
        }
        launch {
            for (text in answers) {
                val obj = runCatching { ApiJson.parseToJsonElement(text) as? JsonObject }.getOrNull() ?: continue
                obj["error"]?.let { error = (it as? JsonPrimitive)?.content }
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
                            FilledTonalButton(onClick = { send(onClose) { webWatch() } }) {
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
                                clipboard.setClipEntry(ClipEntry(ClipData.newPlainText(shown, shown)))
                                // Android 13 and later say so themselves.
                                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
                                    Toast.makeText(context, R.string.web_address_copied, Toast.LENGTH_SHORT).show()
                                }
                            }
                        }) { Icon(Icons.Filled.ContentCopy, stringResource(R.string.web_copy_address)) }
                    }
                }
                error?.let {
                    Text(
                        it,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp).semantics { liveRegion = LiveRegionMode.Polite },
                    )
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
        AddressDialog(
            stringResource(R.string.web_open_address),
            initial,
            confirm = stringResource(R.string.web_open),
            onDismiss = { address = null },
        ) { u -> send { webNavigate(u) } }
    }
}

@Composable
private fun KeyButton(icon: ImageVector, label: Int, enabled: Boolean = true, onClick: () -> Unit) {
    IconButton(onClick = onClick, enabled = enabled) { Icon(icon, stringResource(label)) }
}
