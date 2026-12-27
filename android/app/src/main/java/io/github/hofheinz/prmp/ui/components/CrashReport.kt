package io.github.hofheinz.prmp.ui.components

import android.content.Intent
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import io.github.hofheinz.prmp.CrashLog
import io.github.hofheinz.prmp.HangLog
import io.github.hofheinz.prmp.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Shows the report of the last crash, or of the app not responding, once,
 * with a way to share it: when the app comes to the front.
 */
@Composable
fun CrashReport() {
    val ctx = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var crash by remember { mutableStateOf<String?>(null) }
    var hang by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            withContext(Dispatchers.IO) { CrashLog.read(ctx) to HangLog.read(ctx) }.let { (c, h) ->
                crash = c
                hang = h
            }
        }
    }
    crash?.let {
        Report(stringResource(R.string.crash_title), stringResource(R.string.crash_text), it) {
            CrashLog.clear(ctx)
            crash = null
        }
        return
    }
    hang?.let {
        Report(stringResource(R.string.hang_title), stringResource(R.string.hang_text), it) {
            HangLog.clear(ctx)
            hang = null
        }
    }
}

/** A dialog with [text], what it is about ([title], [about]), and a button to share it; [close] when done. */
@Composable
private fun Report(title: String, about: String, text: String, close: () -> Unit) {
    val ctx = LocalContext.current
    AlertDialog(
        onDismissRequest = close,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(about)
                Text(
                    text,
                    fontFamily = FontFamily.Monospace,
                    style = MaterialTheme.typography.bodySmall,
                    softWrap = false,
                    modifier = Modifier.heightIn(max = 280.dp)
                        .verticalScroll(rememberScrollState())
                        .horizontalScroll(rememberScrollState()),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain")
                    .putExtra(Intent.EXTRA_SUBJECT, "prmp report")
                    .putExtra(Intent.EXTRA_TEXT, text)
                ctx.startActivity(Intent.createChooser(send, null))
                close()
            }) { Text(stringResource(R.string.crash_share)) }
        },
        dismissButton = { TextButton(onClick = close) { Text(stringResource(R.string.action_close)) } },
    )
}
