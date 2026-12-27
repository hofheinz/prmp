package io.github.hofheinz.prmp.ui.tv

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.ChannelImport
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.FileException
import io.github.hofheinz.prmp.data.readAtMost
import io.github.hofheinz.prmp.data.readText
import io.github.hofheinz.prmp.ui.components.ChoiceRow
import io.github.hofheinz.prmp.ui.launchPicker
import io.github.hofheinz.prmp.ui.plural
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextButton
import io.github.hofheinz.prmp.ui.components.isWebAddress

/** Largest playlist the app downloads or reads, in bytes (as the player accepts). */
private const val MAX_PLAYLIST = 4 shl 20

/** Why this device could not download the playlist: a text for the user. */
private class DownloadFailure(message: String) : Exception(message)

/** An import of channels: [busy] while it runs, then [done], added to the list ([add]) or replacing it, or its [error]. */
data class ImportUi(val busy: Boolean = false, val add: Boolean = true, val done: ChannelImport? = null, val error: String? = null)

/** Imports playlists into the channel list, one at a time. */
class ChannelImportViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val _state = MutableStateFlow(ImportUi())
    val state: StateFlow<ImportUi> = _state.asStateFlow()
    private var job: Job? = null

    /** Stop what runs and forget the result. */
    fun reset() {
        job?.cancel()
        _state.value = ImportUi()
    }

    /**
     * The player downloads the playlist at [address] (as it does the TV
     * guide). With downloads switched off there, this device downloads it
     * and sends it on: from https addresses only, as the app sends nothing
     * in plain text.
     */
    fun fromAddress(address: String, add: Boolean) = import(add) {
        try {
            importChannelsFrom(address, add)
        } catch (e: ApiException) {
            if (e.code != "downloads_off") throw e
            if (!address.startsWith("https://", ignoreCase = true)) fail(R.string.tv_import_http_off)
            importChannels(download(address), add)
        }
    }

    fun fromFile(uri: Uri, add: Boolean) = import(add) {
        importChannels(getApplication<Application>().readText(uri, MAX_PLAYLIST), add)
    }

    private suspend fun download(address: String): String = withContext(Dispatchers.IO) {
        val http = OkHttpClient.Builder().connectTimeout(15, TimeUnit.SECONDS).callTimeout(60, TimeUnit.SECONDS).build()
        val bytes = try {
            http.newCall(Request.Builder().url(address).build()).execute().use { r ->
                if (!r.isSuccessful) fail(R.string.tv_import_failed, "HTTP ${r.code}")
                r.body.byteStream().use { it.readAtMost(MAX_PLAYLIST) }
            }
        } catch (e: IOException) {
            fail(R.string.tv_import_failed, e.message ?: e.toString())
        }
        if (bytes.size > MAX_PLAYLIST) throw FileException(R.string.file_too_large)
        bytes.toString(Charsets.UTF_8)
    }

    private fun fail(text: Int, vararg args: Any): Nothing = throw DownloadFailure(repo.text(text, *args))

    private fun import(add: Boolean, send: suspend ApiClient.() -> ChannelImport) {
        val api = repo.api ?: return
        job?.cancel()
        _state.value = ImportUi(busy = true, add = add)
        job = viewModelScope.launch {
            _state.value = try {
                ImportUi(add = add, done = api.send())
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                ImportUi(add = add, error = why(e))
            }
        }
    }

    private fun why(e: Exception): String = when {
        e is DownloadFailure -> e.message.orEmpty()
        e is FileException -> repo.text(e.text)
        e is ApiException && e.code == "download_failed" -> repo.text(R.string.tv_import_failed, e.message.orEmpty())
        // There was nothing in it that is a channel.
        e is ApiException && e.code == "bad_request" -> repo.text(R.string.tv_import_no_channels)
        else -> repo.why(e)
    }
}

/**
 * Imports a playlist from an address or a file and says what came of it.
 * With [channels] in the list already, it is added to them or replaces them.
 */
@Composable
fun ChannelImportDialog(channels: Boolean, onDismiss: () -> Unit) {
    val vm: ChannelImportViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    var address by rememberSaveable { mutableStateOf("") }
    var adding by rememberSaveable { mutableStateOf(true) }
    val add = adding || !channels
    val ctx = LocalContext.current
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let { vm.fromFile(it, add) } }
    fun close() {
        vm.reset()
        onDismiss()
    }
    val done = state.done
    AlertDialog(
        onDismissRequest = ::close,
        // A tap beside it does not lose what was typed, or stop the import.
        properties = DialogProperties(dismissOnClickOutside = done != null),
        title = { Text(stringResource(R.string.tv_import)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (done != null) {
                    Text(resultText(done, state.add))
                } else {
                    Text(stringResource(R.string.tv_import_text))
                    if (channels) {
                        ChoiceRow(stringResource(R.string.tv_import_add), add, detail = stringResource(R.string.tv_import_add_text)) { adding = true }
                        ChoiceRow(stringResource(R.string.tv_import_replace), !add, detail = stringResource(R.string.tv_import_replace_text)) { adding = false }
                    }
                    OutlinedTextField(
                        value = address,
                        onValueChange = { address = it.trim().take(2048) },
                        label = { Text(stringResource(R.string.tv_import_url)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    OutlinedButton(onClick = { pick.launchPicker(ctx, arrayOf("*/*")) }, enabled = !state.busy) {
                        Text(stringResource(R.string.tv_import_file))
                    }
                    state.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                    if (state.busy) CircularProgressIndicator()
                }
            }
        },
        confirmButton = {
            if (done != null) {
                TextButton(onClick = ::close) { Text(stringResource(R.string.action_close)) }
            } else {
                TextButton(onClick = { vm.fromAddress(address, add) }, enabled = !state.busy && isWebAddress(address)) {
                    Text(stringResource(R.string.tv_import_download))
                }
            }
        },
        dismissButton = if (done != null) null else ({ TextButton(onClick = ::close) { Text(stringResource(R.string.action_cancel)) } }),
    )
}

/** What an import did: "120 channels in the playlist: 100 added, 20 in the list already, 1 entry skipped." */
@Composable
private fun resultText(r: ChannelImport, add: Boolean): String {
    val channels = plural(R.plurals.count_channels, r.channels)
    val skipped = plural(R.plurals.tv_entries_skipped, r.skipped)
    return if (add) {
        stringResource(R.string.tv_added, channels, plural(R.plurals.tv_added_n, r.added), plural(R.plurals.tv_in_list, r.kept), skipped)
    } else {
        stringResource(R.string.tv_imported, channels, plural(R.plurals.tv_known_before, r.kept), plural(R.plurals.tv_removed_n, r.removed), skipped)
    }
}
