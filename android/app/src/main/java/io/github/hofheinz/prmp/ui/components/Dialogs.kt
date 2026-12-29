package io.github.hofheinz.prmp.ui.components

import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import kotlinx.coroutines.launch

/**
 * Asks before something that cannot be undone: [title] the question,
 * [text] what is lost, [confirm] the word for doing it (the same as in the
 * question), [cancel] the one for leaving it. Closes itself.
 */
@Composable
fun ConfirmDialog(
    title: String,
    text: String?,
    confirm: String,
    onDismiss: () -> Unit,
    cancel: String = stringResource(R.string.action_cancel),
    onConfirm: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = text?.let { { Text(it) } },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onConfirm()
            }) { Text(confirm) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(cancel) } },
    )
}

/** Above a history: a button that clears it, after asking; [text] says what is lost. */
@Composable
fun ClearHistory(@StringRes text: Int, onClear: () -> Unit) {
    var asking by rememberSaveable { mutableStateOf(false) }
    TextButton(onClick = { asking = true }, modifier = Modifier.padding(horizontal = 4.dp)) { Text(stringResource(R.string.history_clear)) }
    if (asking) {
        ConfirmDialog(
            stringResource(R.string.history_clear_title),
            stringResource(text),
            stringResource(R.string.history_clear),
            onDismiss = { asking = false },
            onConfirm = onClear,
        )
    }
}

/**
 * Asks for a name (at most [max] characters); OK gives it without spaces
 * around it, if it is [valid], and closes the dialog. [extra] goes below
 * the field.
 */
@Composable
fun NameDialog(
    title: String,
    initial: String = "",
    label: String = stringResource(R.string.name_label),
    max: Int = 200,
    valid: (String) -> Boolean = { it.isNotEmpty() },
    onDismiss: () -> Unit,
    extra: @Composable () -> Unit = {},
    onOk: (String) -> Unit,
) = FieldDialog(title, initial, label, max, valid, KeyboardOptions(imeAction = ImeAction.Done), onDismiss, extra, onOk)

/** Asks for a web address, as [NameDialog]. */
@Composable
fun AddressDialog(
    title: String,
    initial: String = "",
    label: String = stringResource(R.string.address_label),
    confirm: String = stringResource(R.string.action_ok),
    valid: (String) -> Boolean = ::isWebAddress,
    onDismiss: () -> Unit,
    extra: @Composable () -> Unit = {},
    onOk: (String) -> Unit,
) = FieldDialog(title, initial, label, 2048, valid, KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done), onDismiss, extra, onOk, confirm)

@Composable
private fun FieldDialog(
    title: String,
    initial: String,
    label: String,
    max: Int,
    valid: (String) -> Boolean,
    keyboard: KeyboardOptions,
    onDismiss: () -> Unit,
    extra: @Composable () -> Unit,
    onOk: (String) -> Unit,
    confirm: String = stringResource(R.string.action_ok),
) {
    var value by rememberSaveable { mutableStateOf(initial) }
    val ok = valid(value.trim())
    fun done() {
        if (!ok) return
        onDismiss()
        onOk(value.trim())
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = value,
                    onValueChange = { value = it.take(max) },
                    label = { Text(label) },
                    singleLine = true,
                    keyboardOptions = keyboard,
                    keyboardActions = KeyboardActions(onDone = { done() }),
                    modifier = Modifier.fillMaxWidth(),
                )
                extra()
            }
        },
        confirmButton = { TextButton(onClick = ::done, enabled = ok) { Text(confirm) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** Whether [url] is an address the player accepts. */
fun isWebAddress(url: String): Boolean {
    val u = url.trim()
    return (u.startsWith("https://", ignoreCase = true) || u.startsWith("http://", ignoreCase = true)) &&
        u.length in 10..2048 && u.none { it.isWhitespace() }
}

/** Several of [options] (at most [max]), by their [key]; OK gives the keys ticked, in the order of [options]. */
@Composable
fun <T> MultiChoiceDialog(
    title: String,
    options: List<T>,
    selected: Set<String>,
    key: (T) -> String,
    label: (T) -> String,
    max: Int = Int.MAX_VALUE,
    detail: (T) -> String? = { null },
    onDismiss: () -> Unit,
    onOk: (List<String>) -> Unit,
) {
    var ticked by remember { mutableStateOf(selected) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            LazyColumn {
                items(options, key = { key(it) }) { o ->
                    val on = key(o) in ticked
                    CheckRow(label(o), on, detail = detail(o), enabled = on || ticked.size < max) {
                        ticked = if (it) ticked + key(o) else ticked - key(o)
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onOk(options.map(key).filter { it in ticked })
            }) { Text(stringResource(R.string.action_ok)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** A playlist or album to add to: its [name], and a [line] about it. */
data class ListChoice<out K : Any>(val id: K, val name: String, val line: String)

/**
 * Adds something to one of the player's playlists or albums ([load]ed when
 * shown), or to a new one ([new] is what that is called) with the name typed;
 * closes when the player has done it, then [onDone]. While a name is typed,
 * [extra] is below it.
 */
@Composable
fun <K : Any> AddToListDialog(
    title: String,
    load: suspend ApiClient.() -> List<ListChoice<K>>,
    onNew: suspend ApiClient.(name: String) -> Unit,
    onPick: suspend ApiClient.(id: K) -> Unit,
    onDismiss: () -> Unit,
    new: String = stringResource(R.string.playlist_new),
    extra: @Composable () -> Unit = {},
    onDone: () -> Unit = {},
) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val lists = remember { Loader(repo, scope, load) }
    val state by lists.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { lists.load() }
    var newName by rememberSaveable { mutableStateOf("") }
    val added = stringResource(R.string.msg_added_to_playlist)
    fun send(name: String, block: suspend ApiClient.() -> Unit) = scope.launch {
        if (repo.exec(block)) {
            repo.message(added.format(name))
            onDismiss()
            onDone()
        }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = newName,
                        onValueChange = { newName = it.take(200) },
                        label = { Text(new) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    val name = newName.trim()
                    IconButton(onClick = { send(name) { onNew(name) } }, enabled = name.isNotEmpty()) {
                        Icon(Icons.Filled.Add, new)
                    }
                }
                if (newName.isNotBlank()) extra()
                LoadBox(state, lists::retry) { all ->
                    LazyColumn(Modifier.heightIn(max = 320.dp)) {
                        items(all, key = { it.id }) { p ->
                            ListItem(
                                headlineContent = { Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                supportingContent = { Text(p.line) },
                                modifier = Modifier.clickable { send(p.name) { onPick(p.id) } },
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
