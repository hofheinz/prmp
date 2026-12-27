package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightDevice
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import kotlinx.serialization.json.jsonPrimitive

fun kindLabel(kind: String) = when (kind) {
    "light" -> R.string.light_kind_light
    "remote" -> R.string.light_kind_remote
    "switch" -> R.string.light_kind_switch
    "sensor" -> R.string.light_kind_sensor
    else -> R.string.light_kind_other
}

/** The last button pressed on the remote with [ieee] (from the player's events). */
@Composable
fun lastAction(vm: LightsModel, ieee: String): String? {
    var last by rememberSaveable(ieee) { mutableStateOf<String?>(null) }
    LaunchedEffect(ieee) {
        vm.repo.zigbee.collect { e ->
            if (e["event"]?.jsonPrimitive?.content == "action" && e["ieee"]?.jsonPrimitive?.content == ieee) {
                last = e["action"]?.jsonPrimitive?.content
            }
        }
    }
    return last
}

/** Room choice for a device (admin devices); remotes are bound to the room's group. */
@Composable
fun RoomChooser(vm: LightsModel, i: LightsInfo, d: LightDevice, onBindError: (String?) -> Unit = {}) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(
            selected = d.room == null,
            onClick = { vm.run(after = { onBindError(null) }) { setLightDeviceRoom(d.ieee, null) } },
            label = { Text(stringResource(R.string.light_no_room_short)) },
        )
        i.rooms.forEach { r ->
            FilterChip(
                selected = d.room == r.id,
                onClick = { vm.run(after = { onBindError(it?.bindError) }) { setLightDeviceRoom(d.ieee, r.id) } },
                label = { Text(r.name) },
            )
        }
    }
}

/** One Zigbee device, by its [ieee] address: state, controls, room and settings. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DeviceScreen(ieee: String, onBack: () -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    PollLights(vm)
    val d = info?.device(ieee)
    var dialog by rememberSaveable { mutableStateOf<String?>(null) }
    var bindError by rememberSaveable { mutableStateOf<String?>(null) }
    val last = lastAction(vm, ieee)

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(d?.name ?: "") },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction(if (d?.isRemote == true) "lights-remotes" else "lights-devices") },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val i = info
            if (i == null || d == null) {
                if (i == null) CircularProgressIndicator(Modifier.padding(32.dp)) else Hint(stringResource(R.string.light_device_gone), Modifier.padding(16.dp))
                return@Box
            }
            LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                item {
                    Text(stringResource(kindLabel(d.kind)) + " · " + listOfNotNull(d.vendor, d.model).joinToString(" "), style = MaterialTheme.typography.titleSmall)
                    d.description?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                    val facts = listOfNotNull(
                        d.state?.battery?.let { stringResource(R.string.light_battery, it) },
                        d.state?.linkquality?.let { stringResource(R.string.light_link, it) },
                    )
                    if (facts.isNotEmpty()) Text(facts.joinToString(" · "), style = MaterialTheme.typography.bodySmall)
                    if (!d.supported) Hint(stringResource(R.string.light_unsupported))
                    if (!d.interviewed) Hint(stringResource(R.string.light_interviewing))
                }
                if (d.switchable) item { LightRow(vm, d) {} }
                if (d.isRemote) {
                    item { SectionTitle(stringResource(R.string.light_remote_test)) }
                    item { Hint(last?.let { stringResource(R.string.light_remote_last, it) } ?: stringResource(R.string.light_remote_press)) }
                }
                if (vm.admin && (d.switchable || d.isRemote)) {
                    item { SectionTitle(stringResource(R.string.light_room)) }
                    item { RoomChooser(vm, i, d) { bindError = it } }
                    if (d.isRemote) {
                        item { Hint(stringResource(R.string.light_remote_room_hint)) }
                        bindError?.let { e -> item { Hint(stringResource(R.string.light_bind_failed, e)) } }
                        if (d.room != null) item { OutlinedButton(onClick = { vm.run(after = { bindError = null }) { bindRemote(d.ieee) } }) { Text(stringResource(R.string.light_bind_again)) } }
                    }
                } else if (d.room != null) {
                    item { Text(stringResource(R.string.light_in_room, i.group(d.room)?.name.orEmpty())) }
                }
                item { SectionTitle(stringResource(R.string.light_device)) }
                item {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (d.switchable) OutlinedButton(onClick = { vm.run { identifyLights(listOf(d.name)) } }) { Text(stringResource(R.string.lights_identify)) }
                        if (vm.admin) {
                            OutlinedButton(onClick = { dialog = "rename" }) { Text(stringResource(R.string.action_rename)) }
                            OutlinedButton(onClick = { dialog = "remove" }) { Text(stringResource(R.string.light_remove)) }
                        }
                    }
                }
            }
        }
    }
    val dev = d
    val close = { dialog = null }
    if (dev != null) when (dialog) {
        "rename" -> NameDialog(stringResource(R.string.action_rename), dev.name, close) { n -> vm.run { renameLightDevice(dev.ieee, n) } }
        "remove", "force" -> AlertDialog(
            onDismissRequest = close,
            title = { Text(stringResource(R.string.light_remove_title, dev.name)) },
            text = { Text(stringResource(if (dialog == "force") R.string.light_remove_force_text else R.string.light_remove_text)) },
            confirmButton = {
                val force = dialog == "force"
                TextButton(onClick = {
                    close()
                    vm.run(after = { onBack() }, onError = { if (!force) dialog = "force" }) { removeLightDevice(dev.ieee, force) }
                }) { Text(stringResource(if (force) R.string.light_remove_force else R.string.light_remove)) }
            },
            dismissButton = { TextButton(onClick = close) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}
