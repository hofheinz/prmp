package io.github.hofheinz.prmp.ui.pairing

import android.util.Log
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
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
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PinnedTrustManager
import io.github.hofheinz.prmp.data.PairingInfo

@Composable
fun PairingScreen(link: PairingInfo?, onLinkConsumed: () -> Unit, onCancel: (() -> Unit)? = null) {
    val vm: PairingViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    var manual by rememberSaveable { mutableStateOf(false) }
    var scanError by rememberSaveable { mutableStateOf<String?>(null) }

    LaunchedEffect(link) {
        if (link != null) {
            vm.pairWith(link)
            onLinkConsumed()
        }
    }

    val scanFailed = stringResource(R.string.pair_scan_failed)
    val notPrmp = stringResource(R.string.pair_scan_not_prmp)
    fun scan() {
        scanError = null
        // Everything around the Play services scanner is guarded: it runs in
        // another process and its results arrive after our activity resumed.
        try {
            val options = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
            GmsBarcodeScanning.getClient(ctx, options).startScan()
                .addOnSuccessListener { code ->
                    try {
                        val info = code?.rawValue?.let(PairingInfo::parse)
                        if (info == null) scanError = notPrmp else vm.pairWith(info)
                    } catch (e: Exception) {
                        Log.e("prmp", "handling the scanned code failed", e)
                        vm.scanFailed(scanFailed)
                    }
                }
                .addOnCanceledListener { }
                .addOnFailureListener { e ->
                    Log.w("prmp", "scanner failed", e)
                    scanError = scanFailed
                }
        } catch (e: Exception) {
            Log.e("prmp", "cannot start the scanner", e)
            scanError = scanFailed
        }
    }

    Column(
        Modifier.fillMaxSize().safeDrawingPadding().imePadding().verticalScroll(rememberScrollState()).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(Modifier.widthIn(max = 560.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(stringResource(R.string.pair_title), style = MaterialTheme.typography.headlineMedium)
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
                OutlinedButton(onClick = vm::startManual, enabled = !state.busy, modifier = Modifier.fillMaxWidth()) {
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
            if (onCancel != null) {
                Spacer(Modifier.height(8.dp))
                TextButton(onClick = onCancel, modifier = Modifier.align(Alignment.CenterHorizontally)) {
                    Text(stringResource(R.string.action_cancel))
                }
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
