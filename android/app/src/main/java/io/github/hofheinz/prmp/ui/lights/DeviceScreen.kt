package io.github.hofheinz.prmp.ui.lights

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightDevice
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import kotlinx.serialization.json.jsonPrimitive

@StringRes
private fun kindLabel(kind: String): Int = when (kind) {
    "light" -> R.string.light_kind_light
    "remote" -> R.string.light_kind_remote
    "switch" -> R.string.light_kind_switch
    "sensor" -> R.string.light_kind_sensor
    else -> R.string.light_kind_other
}

/** To try the remote with [ieee]: the button pressed on it last (from the player's events). */
@Composable
fun LastButton(vm: LightsModel, ieee: String) {
    var last by rememberSaveable(ieee) { mutableStateOf<String?>(null) }
    LaunchedEffect(ieee) {
        vm.repo.zigbee.collect { e ->
            if (e["event"]?.jsonPrimitive?.content == "action" && e["ieee"]?.jsonPrimitive?.content == ieee) {
                last = e["action"]?.jsonPrimitive?.content
            }
        }
    }
    Hint(last?.let { stringResource(R.string.light_remote_last, it) } ?: stringResource(R.string.light_remote_press))
}

/** The room of a device; a remote is bound to the player for it, and [onBindError] gets why that failed (null: it did not). */
@Composable
fun RoomChooser(vm: LightsModel, i: LightsInfo, d: LightDevice, onBindError: (String?) -> Unit) {
    val names = i.rooms.associate { it.id to it.name }
    ChoiceSetting(
        stringResource(R.string.light_room),
        options = listOf<Long?>(null) + names.keys,
        selected = d.room,
        label = { names[it] ?: stringResource(R.string.light_no_room) },
    ) { room -> vm.run(after = { onBindError(it?.bindError) }) { setLightDeviceRoom(d.ieee, room) } }
}

/** What a device's page asks about; [FORCE]: it did not answer when it was to be removed. */
private enum class DeviceDialog { RENAME, REMOVE, FORCE }

/** One Zigbee device, by its [ieee] address: state, controls, room and settings. */
@Composable
fun DeviceScreen(ieee: String, onBack: () -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.state.collectAsStateWithLifecycle()
    val device = info.value?.device(ieee)
    var dialog by rememberSaveable { mutableStateOf<DeviceDialog?>(null) }
    var bindError by rememberSaveable { mutableStateOf<String?>(null) }
    val actions: @Composable RowScope.() -> Unit = {
        if (device != null && (vm.admin || device.switchable)) {
            MoreMenu {
                if (device.switchable) MenuItem(R.string.lights_identify, Icons.Filled.Lightbulb) { vm.run { identifyLights(listOf(device.name)) } }
                if (vm.admin) {
                    MenuItem(R.string.action_rename, Icons.Filled.Edit) { dialog = DeviceDialog.RENAME }
                    MenuItem(R.string.action_remove, Icons.Filled.Delete) { dialog = DeviceDialog.REMOVE }
                }
            }
        }
    }
    LightsPage(vm, device?.name.orEmpty(), if (device?.isRemote == true) "lights-remotes" else "lights-devices", onBack, actions = actions) { i ->
        val d = i.device(ieee)
        if (d == null) {
            item { EmptyText(stringResource(R.string.light_device_gone)) }
            return@LightsPage
        }
        unreachable(i)
        item {
            val facts = listOfNotNull(
                d.state?.battery?.let { stringResource(R.string.light_battery, it) },
                d.state?.linkquality?.let { stringResource(R.string.light_link, it) },
            )
            Column(Modifier.padding(16.dp)) {
                Text(stringResource(kindLabel(d.kind)) + " · " + listOfNotNull(d.vendor, d.model).joinToString(" "), style = MaterialTheme.typography.titleSmall)
                d.description?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                if (facts.isNotEmpty()) Text(facts.joinToString(" · "), style = MaterialTheme.typography.bodySmall)
                if (!d.supported) Hint(stringResource(R.string.light_unsupported), inset = false)
                if (!d.interviewed) Hint(stringResource(R.string.light_interviewing), inset = false)
            }
        }
        if (d.switchable) item(key = "light") { LightRow(vm, d) }
        if (vm.admin && (d.switchable || d.isRemote)) {
            item { RoomChooser(vm, i, d) { bindError = it } }
        } else if (d.room != null) {
            item { SettingRow(stringResource(R.string.light_room), i.group(d.room)?.name) }
        }
        if (d.isRemote) {
            item { Hint(stringResource(R.string.light_remote_room_hint)) }
            bindError?.let { e -> item { Hint(stringResource(R.string.light_bind_failed, e)) } }
            if (vm.admin && d.room != null) {
                item {
                    OutlinedButton(onClick = { vm.run(after = { bindError = null }) { bindRemote(ieee) } }, modifier = Modifier.padding(horizontal = 16.dp)) {
                        Text(stringResource(R.string.light_bind_again))
                    }
                }
            }
            item { SectionTitle(stringResource(R.string.light_remote_test)) }
            item { LastButton(vm, ieee) }
        }
    }

    if (device == null) return
    val close = { dialog = null }
    when (dialog) {
        DeviceDialog.RENAME -> LightNameDialog(stringResource(R.string.action_rename), device.name, close) { n -> vm.run { renameLightDevice(ieee, n) } }
        DeviceDialog.REMOVE -> ConfirmDialog(
            stringResource(R.string.light_remove_title, device.name),
            stringResource(R.string.light_remove_text),
            stringResource(R.string.action_remove),
            close,
        ) { vm.run(after = { onBack() }, failed = { dialog = DeviceDialog.FORCE }) { removeLightDevice(ieee, force = false) } }
        DeviceDialog.FORCE -> ConfirmDialog(
            stringResource(R.string.light_remove_title, device.name),
            stringResource(R.string.light_remove_force_text),
            stringResource(R.string.light_remove_force),
            close,
        ) { vm.run(after = { onBack() }) { removeLightDevice(ieee, force = true) } }
        null -> {}
    }
}
