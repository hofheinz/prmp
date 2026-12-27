package io.github.hofheinz.prmp.ui.components

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PlayerRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * What a dialog with a form sends to the player: the dialog closes once the
 * player has taken it; until then what was typed stays, and [error] says
 * why it was refused (a message would be hidden behind the dialog).
 */
@Stable
class Sending internal constructor(private val repo: PlayerRepository, private val scope: CoroutineScope) {
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
        private set

    /** Send [block]; [onDone] once it worked. Does nothing while something is on its way. */
    fun send(onDone: () -> Unit, block: suspend ApiClient.() -> Any?) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            error = repo.failure(block)
            busy = false
            if (error == null) onDone()
        }
    }
}

@Composable
fun rememberSending(): Sending {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    return remember { Sending(repo, scope) }
}

/** Why [sending] failed, in its dialog. */
@Composable
fun SendError(sending: Sending) {
    sending.error?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
}
