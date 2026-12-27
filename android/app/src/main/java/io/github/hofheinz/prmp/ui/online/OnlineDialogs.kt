package io.github.hofheinz.prmp.ui.online

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.OnlineItem
import io.github.hofheinz.prmp.api.OnlineResolved
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Lookup
import io.github.hofheinz.prmp.ui.components.AddToListDialog
import io.github.hofheinz.prmp.ui.components.HeartButton
import io.github.hofheinz.prmp.ui.components.ListChoice
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.isWebAddress

/** The first http(s) address in a shared text ("Title https://youtu.be/…"), or null. */
fun linkIn(text: String?): String? {
    if (text == null) return null
    val m = Regex("""https?://[^\s<>"']+""", RegexOption.IGNORE_CASE).find(text) ?: return null
    return m.value.trimEnd('.', ',', ')', ';', '!', '?').takeIf { it.length <= 2048 }
}

/**
 * Play an address (pasted, or shared from another app): the player looks
 * it up first and says whether it is a video or a playlist.
 */
@Composable
internal fun PlayAddressDialog(
    lookup: Lookup<String, OnlineResolved>,
    initial: String,
    favorites: Set<String>,
    onAddToPlaylist: (OnlineItem) -> Unit,
    onDismiss: () -> Unit,
) {
    val repo = LocalContext.current.app.repository
    var url by rememberSaveable { mutableStateOf(initial) }
    val found by lookup.state.collectAsStateWithLifecycle()
    val address = url.trim()
    fun lookUp() {
        if (isWebAddress(address)) lookup.find(address)
    }
    fun close() {
        lookup.find(null)
        onDismiss()
    }
    LaunchedEffect(Unit) { if (found.query != address) lookUp() }
    val result = found.result
    AlertDialog(
        onDismissRequest = ::close,
        title = { Text(stringResource(R.string.online_play_address)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = url,
                    onValueChange = {
                        url = it.trim().take(2048)
                        lookup.find(null)
                    },
                    label = { Text(stringResource(R.string.address_label)) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                    keyboardActions = KeyboardActions(onGo = { lookUp() }),
                    modifier = Modifier.fillMaxWidth(),
                )
                if (found.busy) Loading()
                found.error?.let {
                    Text(it, color = MaterialTheme.colorScheme.error)
                    Text(stringResource(R.string.online_error_hint), style = MaterialTheme.typography.bodySmall)
                }
                if (result != null) {
                    val item = result.item
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Thumbnail(item.thumbnail)
                        Column(Modifier.weight(1f)) {
                            Text(item.title, style = MaterialTheme.typography.titleSmall, maxLines = 3, overflow = TextOverflow.Ellipsis)
                            Text(
                                if (item.isPlaylist) {
                                    val n = result.entries.size
                                    listOfNotNull(item.channel, pluralStringResource(R.plurals.video_count, n, n)).joinToString(" · ")
                                } else {
                                    onlineDetails(item)
                                },
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                    }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(
                            onClick = {
                                if (item.isPlaylist) repo.keepOnlinePlaylist(item.url, item.title) else onAddToPlaylist(item)
                                close()
                            },
                            enabled = !item.isPlaylist || result.entries.any { !it.isPlaylist },
                        ) { Text(stringResource(if (item.isPlaylist) R.string.online_save_playlist else R.string.action_add_to_playlist)) }
                        val favorite = item.url in favorites
                        HeartButton(favorite) { repo.setFavorite(item, !favorite) }
                    }
                }
            }
        },
        confirmButton = {
            when {
                result == null -> TextButton(onClick = ::lookUp, enabled = !found.busy && isWebAddress(address)) {
                    Text(stringResource(R.string.online_look_up))
                }
                result.item.isPlaylist -> TextButton(
                    onClick = {
                        repo.startCommand { force -> onlinePlayList(result.entries, result.start, result.item.title, force = force, isPlaylist = true) }
                        close()
                    },
                    enabled = result.entries.isNotEmpty(),
                ) { Text(stringResource(R.string.online_play_all)) }
                else -> TextButton(onClick = { repo.playOnline(result.item); close() }) { Text(stringResource(R.string.action_play)) }
            }
        },
        dismissButton = { TextButton(onClick = ::close) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** Adds [item] to one of the player's online playlists, or to a new one. */
@Composable
internal fun AddToOnlinePlaylistDialog(item: OnlineItem, onDismiss: () -> Unit) {
    val res = LocalResources.current
    AddToListDialog(
        stringResource(R.string.action_add_to_playlist),
        load = { onlinePlaylists().map { ListChoice(it.id, it.name, res.getQuantityString(R.plurals.video_count, it.length, it.length)) } },
        onNew = { createOnlinePlaylist(it, listOf(item)) },
        onPick = { onlinePlaylistAdd(it, listOf(item)) },
        onDismiss = onDismiss,
    )
}
