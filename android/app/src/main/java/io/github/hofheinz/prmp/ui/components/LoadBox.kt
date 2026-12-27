package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Connection
import io.github.hofheinz.prmp.data.Loaded

/**
 * What a screen loads from the player: [content] once it is there, else a
 * sign that it is on its way, or why it is not with a button for [onRetry].
 */
@Composable
fun <T : Any> LoadBox(state: Loaded<T>, onRetry: () -> Unit, content: @Composable (T) -> Unit) {
    val value = state.value
    when {
        value != null -> content(value)
        state.error != null -> LoadError(state.error, onRetry)
        else -> Loading()
    }
}

/**
 * [LoadBox] for a [value] the app keeps of the player by itself (its keys,
 * its information pages): [refresh] asks for it when this is shown and when
 * the player answers again, and says why if it failed.
 */
@Composable
fun <T : Any> KeptBox(value: T?, refresh: suspend () -> String?, content: @Composable (T) -> Unit) {
    val repo = LocalContext.current.app.repository
    val connection by repo.connection.collectAsStateWithLifecycle()
    var tries by remember { mutableIntStateOf(0) }
    var error by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(connection == Connection.CONNECTED, tries) {
        error = null
        error = refresh()
    }
    LoadBox(Loaded(value, error), { tries++ }, content)
}

/** Something is on its way. */
@Composable
fun Loading(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
}

/** Something could not be loaded: [why], and a button to try again; [more] goes between them. */
@Composable
fun LoadError(why: String, onRetry: () -> Unit, modifier: Modifier = Modifier, more: @Composable () -> Unit = {}) {
    Note(modifier) {
        Text(why, color = MaterialTheme.colorScheme.error)
        more()
        OutlinedButton(onClick = onRetry) { Text(stringResource(R.string.action_retry)) }
    }
}

/** A list with nothing in it: [text] says what it is for, or how something gets there; [button] does it. */
@Composable
fun EmptyText(text: String, modifier: Modifier = Modifier, button: @Composable () -> Unit = {}) {
    Note(modifier) {
        Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        button()
    }
}

/** In place of a screen's content, where that would begin. */
@Composable
private fun Note(modifier: Modifier, content: @Composable ColumnScope.() -> Unit) {
    Box(modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.widthIn(max = CONTENT_WIDTH).fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp), content = content)
    }
}
