package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material.icons.filled.SettingsRemote
import androidx.compose.material.icons.filled.DeviceUnknown
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightDevice
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.help.HelpAction
import kotlinx.serialization.json.jsonPrimitive

private const val SEARCH_SECONDS = 180

private fun steps(kind: String) = when (kind) {
    "remote" -> R.string.light_add_remote_steps
    "other" -> R.string.light_add_other_steps
    else -> R.string.light_add_bulb_steps
}

/**
 * Adding bulbs and remotes, step by step: what to do with the device, then
 * searching (joining allowed), then naming each new device and choosing
 * its room (remotes are bound to the room's lights).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AddDeviceScreen(onBack: () -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    PollLights(vm, everyMs = 1000)
    var kind by rememberSaveable { mutableStateOf<String?>(null) }
    var searching by rememberSaveable { mutableStateOf(false) }
    // IEEE address → interview status (started, successful, failed), as reported.
    val found = remember { mutableStateMapOf<String, String>() }
    LaunchedEffect(Unit) {
        vm.repo.zigbee.collect { e ->
            val ieee = e["ieee"]?.jsonPrimitive?.content ?: return@collect
            when (e["event"]?.jsonPrimitive?.content) {
                "joined" -> if (ieee !in found) found[ieee] = "joined"
                "interview" -> found[ieee] = e["status"]?.jsonPrimitive?.content ?: "started"
            }
        }
    }
    // Leaving the screen ends the search.
    DisposableEffect(Unit) { onDispose { if (searching) vm.run { permitJoin(0) } } }
    val stop = { vm.run { permitJoin(0) }; searching = false }

    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.light_add_device)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("lights-add") },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val i = info
            LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (i != null && !i.status.connected) item { Hint(stringResource(R.string.lights_no_broker)) }
                item { SectionTitle(stringResource(R.string.light_add_step1)) }
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        KindCard(Icons.Filled.Lightbulb, R.string.light_add_bulb, kind == "bulb") { kind = "bulb" }
                        KindCard(Icons.Filled.SettingsRemote, R.string.light_add_remote, kind == "remote") { kind = "remote" }
                        KindCard(Icons.Filled.DeviceUnknown, R.string.light_add_other, kind == "other") { kind = "other" }
                    }
                }
                val k = kind
                if (k != null) {
                    item { SectionTitle(stringResource(R.string.light_add_step2)) }
                    item { Text(stringResource(steps(k)), style = MaterialTheme.typography.bodyLarge) }
                    item {
                        val left = i?.permitJoin ?: 0
                        if (searching && left > 0) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                CircularProgressIndicator(Modifier.size(24.dp))
                                Text(stringResource(R.string.light_add_searching, left / 60, left % 60), modifier = Modifier.weight(1f))
                                OutlinedButton(onClick = stop) { Text(stringResource(R.string.light_add_stop)) }
                            }
                        } else {
                            Button(onClick = { vm.run(after = { searching = true }) { permitJoin(SEARCH_SECONDS) } }, enabled = i?.status?.connected == true) {
                                Text(stringResource(if (searching) R.string.light_add_search_again else R.string.light_add_search))
                            }
                        }
                    }
                }
                if (found.isNotEmpty() && i != null) {
                    item { SectionTitle(stringResource(R.string.light_add_step3)) }
                    items(found.keys.toList(), key = { it }) { ieee -> NewDevice(vm, i, ieee, found[ieee] ?: "joined") }
                    item {
                        Button(onClick = { if (searching) stop(); onBack() }) { Text(stringResource(R.string.action_done)) }
                    }
                } else if (searching) {
                    item { Hint(stringResource(R.string.light_add_waiting)) }
                }
            }
        }
    }
}

@Composable
private fun KindCard(icon: ImageVector, label: Int, selected: Boolean, onClick: () -> Unit) {
    Card(
        Modifier.fillMaxWidth().clickable(onClick = onClick),
        colors = if (selected) androidx.compose.material3.CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.primaryContainer)
        else androidx.compose.material3.CardDefaults.cardColors(),
    ) {
        Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Icon(icon, null)
            Text(stringResource(label), style = MaterialTheme.typography.titleMedium)
        }
    }
}

/** A device that joined: its status; once known, name and room. */
@Composable
private fun NewDevice(vm: LightsModel, i: LightsInfo, ieee: String, status: String) {
    val d: LightDevice? = i.device(ieee)
    var bindError by rememberSaveable(ieee) { mutableStateOf<String?>(null) }
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(d?.let { listOfNotNull(it.vendor, it.description ?: it.model).joinToString(" · ") }?.ifBlank { null } ?: ieee, style = MaterialTheme.typography.titleSmall)
            when {
                status == "failed" -> Hint(stringResource(R.string.light_add_failed))
                d == null || !d.interviewed || status == "joined" || status == "started" -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    CircularProgressIndicator(Modifier.size(18.dp))
                    Text(stringResource(R.string.light_add_interviewing))
                }
                else -> {
                    if (!d.supported) Hint(stringResource(R.string.light_unsupported))
                    var name by rememberSaveable(ieee) { mutableStateOf(if (d.name == d.ieee) "" else d.name) }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = name,
                            onValueChange = { name = it.take(64) },
                            singleLine = true,
                            label = { Text(stringResource(R.string.light_name)) },
                            modifier = Modifier.weight(1f),
                        )
                        OutlinedButton(
                            enabled = name.isNotBlank() && name.trim() != d.name && name.none { it in "/+#" },
                            onClick = { vm.run { renameLightDevice(d.ieee, name.trim()) } },
                        ) { Text(stringResource(R.string.action_save)) }
                    }
                    if (d.switchable) OutlinedButton(onClick = { vm.run { identifyLights(listOf(d.name)) } }) { Text(stringResource(R.string.lights_identify)) }
                    if (d.switchable || d.isRemote) {
                        Text(stringResource(R.string.light_room), style = MaterialTheme.typography.labelLarge)
                        if (i.rooms.isEmpty()) Hint(stringResource(R.string.light_add_no_rooms)) else RoomChooser(vm, i, d) { bindError = it }
                    }
                    if (d.isRemote) {
                        bindError?.let { Hint(stringResource(R.string.light_bind_failed, it)) }
                        val last = lastAction(vm, d.ieee)
                        Hint(last?.let { stringResource(R.string.light_remote_last, it) } ?: stringResource(R.string.light_remote_press))
                    }
                }
            }
        }
    }
}
