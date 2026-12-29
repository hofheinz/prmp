package io.github.hofheinz.prmp.ui.pairing

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PinnedTrustManager
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.ComputerLink
import io.github.hofheinz.prmp.data.LocalNetwork
import io.github.hofheinz.prmp.data.PairingInfo
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.BESIDE_BAR
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.help.WithHelp

/**
 * Pairing by QR code or by hand. A [link] (from a prmp://pair address,
 * which any app or web page may open) is reported consumed and offered:
 * pairing starts only once confirmed. [onCancel], if given, goes back to
 * the player operated before. A new pairing is added to the paired players
 * (one with the same player replaces its earlier pairing) and operated.
 *
 * Photos go to a computer without a player, too: [onComputer] with the code
 * of one, if that was read here, or null to read it there.
 */
@Composable
fun PairingScreen(link: PairingInfo?, onLinkConsumed: () -> Unit, onComputer: (ComputerLink?) -> Unit, onCancel: (() -> Unit)? = null) {
    val vm: PairingViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    var manual by rememberSaveable { mutableStateOf(false) }
    var scanError by rememberSaveable { mutableStateOf<String?>(null) }

    // A link may come from any app or web page: pair only once confirmed
    // (a code scanned in the app is the user's own choice).
    var offered by rememberSaveable(stateSaver = PairingInfoSaver) { mutableStateOf<PairingInfo?>(null) }
    // Back (gesture or key) returns to the current pairing, rather than closing the app.
    BackHandler(enabled = onCancel != null) { onCancel?.invoke() }
    LaunchedEffect(link) {
        if (link != null) {
            offered = link
            onLinkConsumed()
        }
    }

    val notPrmp = stringResource(R.string.pair_scan_not_prmp)
    var scanning by rememberSaveable { mutableStateOf(false) }
    // Android 17+: ask for local network access before talking to the player.
    var afterPermission by remember { mutableStateOf<(() -> Unit)?>(null) }
    val askNetwork = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        afterPermission?.invoke()
        afterPermission = null
    }
    fun withNetwork(action: () -> Unit) {
        if (LocalNetwork.missing(ctx)) {
            afterPermission = action
            askNetwork.launch(LocalNetwork.PERMISSION)
        } else {
            action()
        }
    }
    fun scan() {
        scanError = null
        withNetwork { scanning = true }
    }
    offered?.let { info ->
        fun address(host: String, port: Int) = if (':' in host) "[$host]:$port" else "$host:$port"
        val paired = ctx.app.repository.servers.collectAsStateWithLifecycle().value
        // The same player paired again (same certificate) replaces its pairing; another one is added.
        val same = paired.firstOrNull { it.fingerprint == info.fingerprint }
        AlertDialog(
            onDismissRequest = { offered = null },
            title = { Text(stringResource(R.string.pair_link_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.pair_link_text, address(info.host, info.port)))
                    info.fingerprint?.let {
                        Text(stringResource(R.string.pair_link_fingerprint, PinnedTrustManager.short(it)), fontFamily = FontFamily.Monospace)
                    }
                    when {
                        same != null -> Text(stringResource(R.string.pair_link_replaces, same.title))
                        paired.isNotEmpty() -> Text(stringResource(R.string.pair_link_adds))
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    offered = null
                    withNetwork { vm.pairWith(info) }
                }) { Text(stringResource(R.string.pair_connect)) }
            },
            dismissButton = { TextButton(onClick = { offered = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    if (scanning) {
        QrScannerDialog(
            onResult = { text ->
                scanning = false
                val info = PairingInfo.parse(text)
                val computer = ComputerLink.parse(text)
                when {
                    info != null -> vm.pairWith(info)
                    computer != null -> onComputer(computer)
                    else -> scanError = notPrmp
                }
            },
            onDismiss = { scanning = false },
        )
    }

    WithHelp { help ->
        Column(Modifier.fillMaxSize()) {
            AppBar(stringResource(R.string.pair_title), onBack = onCancel) { HelpAction("pairing", help) }
            Column(
                Modifier.align(Alignment.CenterHorizontally).widthIn(max = 608.dp).fillMaxSize()
                    .windowInsetsPadding(BESIDE_BAR).verticalScroll(rememberScrollState()).padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(stringResource(R.string.pair_intro), style = MaterialTheme.typography.bodyLarge)
                Text(
                    "doas prmpctl pair",
                    fontFamily = FontFamily.Monospace,
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.primary,
                )
                OutlinedTextField(
                    value = state.deviceName,
                    onValueChange = { v -> vm.edit { it.copy(deviceName = v.take(64)) } },
                    label = { Text(stringResource(R.string.pair_device_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Button(onClick = ::scan, enabled = !state.busy, modifier = Modifier.fillMaxWidth()) {
                    Icon(Icons.Filled.QrCodeScanner, null)
                    Spacer(Modifier.size(8.dp))
                    Text(stringResource(R.string.pair_scan))
                }
                if (!manual) {
                    TextButton(onClick = { manual = true }, modifier = Modifier.align(Alignment.CenterHorizontally)) {
                        Text(stringResource(R.string.pair_manual))
                    }
                } else {
                    Text(stringResource(R.string.pair_manual_intro), style = MaterialTheme.typography.bodyMedium)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = state.host,
                            onValueChange = { v -> vm.edit { it.copy(host = v.trim()) } },
                            label = { Text(stringResource(R.string.pair_host)) },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                            modifier = Modifier.weight(3f),
                        )
                        OutlinedTextField(
                            value = state.port,
                            onValueChange = { v -> vm.edit { it.copy(port = v.filter(Char::isDigit).take(5)) } },
                            label = { Text(stringResource(R.string.pair_port)) },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                            modifier = Modifier.weight(1f),
                        )
                    }
                    OutlinedTextField(
                        value = state.code,
                        onValueChange = { v -> vm.edit { it.copy(code = v.take(16)) } },
                        label = { Text(stringResource(R.string.pair_code)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters, autoCorrectEnabled = false),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    OutlinedButton(onClick = { withNetwork(vm::startManual) }, enabled = !state.busy, modifier = Modifier.fillMaxWidth()) {
                        Text(stringResource(R.string.pair_connect))
                    }
                }
                if (state.busy) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator(Modifier.size(24.dp))
                        Spacer(Modifier.size(12.dp))
                        Text(stringResource(R.string.pair_busy))
                    }
                }
                (state.error ?: scanError)?.let {
                    Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
                }
                HorizontalDivider()
                Text(stringResource(R.string.pair_send_photos), style = MaterialTheme.typography.bodyMedium)
                OutlinedButton(onClick = { onComputer(null) }, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.send_title)) }
            }
        }
    }

    state.confirmFingerprint?.let { fp ->
        AlertDialog(
            onDismissRequest = { vm.confirmFingerprint(false) },
            title = { Text(stringResource(R.string.pair_fp_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(stringResource(R.string.pair_fp_text))
                    Text(PinnedTrustManager.short(fp), fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.titleMedium)
                }
            },
            confirmButton = { TextButton(onClick = { vm.confirmFingerprint(true) }) { Text(stringResource(R.string.pair_fp_match)) } },
            dismissButton = { TextButton(onClick = { vm.confirmFingerprint(false) }) { Text(stringResource(R.string.pair_fp_no_match)) } },
        )
    }
}

/** Keeps an offered pairing link across rotation (nothing saved if none). */
private val PairingInfoSaver = Saver<PairingInfo?, List<Any>>(
    save = { i -> i?.let { listOf(it.host, it.port, it.fingerprint ?: "", it.code) } },
    restore = { l -> PairingInfo(l[0] as String, l[1] as Int, (l[2] as String).ifEmpty { null }, l[3] as String) },
)
