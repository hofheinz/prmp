package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.WhileShown
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.LoadBox

/**
 * How often a screen asks for the lights by itself: the player tells what
 * it changes, but not what a light does on its own (a switch at the wall).
 */
private const val ASK_MS = 10_000L

/**
 * The frame of a lights screen: its top bar and below it, once the lights
 * are there, the [content] about them, kept up to date while it is shown.
 */
@Composable
fun LightsPage(
    vm: LightsModel,
    title: String,
    help: String,
    onBack: (() -> Unit)? = null,
    askMs: Long = ASK_MS,
    actions: @Composable RowScope.() -> Unit = {},
    content: LazyListScope.(LightsInfo) -> Unit,
) {
    val info by vm.info.state.collectAsStateWithLifecycle()
    WhileShown(askMs) { vm.info.refresh() }
    Column(Modifier.fillMaxSize()) {
        AppBar(title, onBack, help, actions = actions)
        ContentColumn {
            LoadBox(info, vm.info::retry) { i ->
                LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) { content(i) }
            }
        }
    }
}

/** First on a screen that needs the Zigbee network: that the player cannot reach it, and the way to what helps. */
fun LazyListScope.unreachable(i: LightsInfo) {
    if (i.status.connected) return
    item(key = "unreachable") {
        val nav = LocalNavigator.current
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.lights_zigbee_unreachable), color = MaterialTheme.colorScheme.error)
            OutlinedButton(onClick = { nav.help("lights-stick") }) { Text(stringResource(R.string.lights_zigbee_help)) }
        }
    }
}
