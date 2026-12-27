package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightDevice
import io.github.hofheinz.prmp.api.LightGroup
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction

/** The Lights tab: rooms with switch, brightness, scenes and atmosphere shortcuts; lights in no room. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LightsHome(onRoom: (Long) -> Unit, onDevice: (String) -> Unit, onAdd: () -> Unit, onGroups: () -> Unit, onMusic: () -> Unit, onAtmospheres: () -> Unit = {}, onRoutines: () -> Unit = {}) {
    val vm: LightsModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    PollLights(vm)
    var menu by rememberSaveable { mutableStateOf(false) }
    var newRoom by rememberSaveable { mutableStateOf(false) }

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.lights_tab)) },
            actions = {
                if (vm.admin) IconButton(onClick = onAdd) { Icon(Icons.Filled.Add, stringResource(R.string.light_add_device)) }
                HelpAction("lights")
                IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.lights_title)) }, onClick = { menu = false; onMusic() })
                    DropdownMenuItem(text = { Text(stringResource(R.string.light_groups)) }, onClick = { menu = false; onGroups() })
                    DropdownMenuItem(text = { Text(stringResource(R.string.light_atmospheres)) }, onClick = { menu = false; onAtmospheres() })
                    DropdownMenuItem(text = { Text(stringResource(R.string.routines)) }, onClick = { menu = false; onRoutines() })
                    if (vm.admin) DropdownMenuItem(text = { Text(stringResource(R.string.light_new_room)) }, onClick = { menu = false; newRoom = true })
                }
            },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val i = info
            if (i == null) {
                CircularProgressIndicator(Modifier.padding(32.dp))
                return@Box
            }
            LazyColumn(Modifier.widthIn(max = 840.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (!i.status.connected) item { Hint(stringResource(R.string.lights_zigbee_unreachable)) }
                val rooms = i.rooms
                if (rooms.isEmpty() && i.devices.isNotEmpty()) item { Hint(stringResource(R.string.light_no_rooms)) }
                if (i.devices.isEmpty() && i.status.connected) item { Hint(stringResource(R.string.light_no_devices)) }
                items(rooms, key = { "r${it.id}" }) { r -> RoomCard(vm, i, r) { onRoom(r.id) } }
                val loose = i.devices.filter { it.switchable && it.room == null }
                if (loose.isNotEmpty()) {
                    item { SectionTitle(stringResource(R.string.light_no_room)) }
                    items(loose, key = { it.ieee }) { d -> LightRow(vm, d) { onDevice(d.ieee) } }
                }
                val remotes = i.devices.filter { it.isRemote && it.room == null }
                if (remotes.isNotEmpty()) {
                    item { SectionTitle(stringResource(R.string.light_remotes_unassigned)) }
                    items(remotes, key = { it.ieee }) { d ->
                        ListItem(
                            headlineContent = { Text(d.name) },
                            supportingContent = { Text(listOfNotNull(d.vendor, d.description ?: d.model).joinToString(" · ")) },
                            modifier = Modifier.clickable { onDevice(d.ieee) },
                        )
                    }
                }
                if (vm.admin && i.status.connected) {
                    item {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedButton(onClick = onAdd) { Text(stringResource(R.string.light_add_device)) }
                            OutlinedButton(onClick = { newRoom = true }) { Text(stringResource(R.string.light_new_room)) }
                        }
                    }
                }
            }
        }
    }
    if (newRoom) {
        NameDialog(stringResource(R.string.light_new_room), onDismiss = { newRoom = false }) { name ->
            vm.run(after = { r -> r?.group?.let(onRoom) }) { createLightGroup(name, room = true) }
        }
    }
}

@Composable
private fun RoomCard(vm: LightsModel, i: LightsInfo, r: LightGroup, onOpen: () -> Unit) {
    val lights = r.members.mapNotNull { m -> i.byName(m) }
    Card(Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        Column(Modifier.padding(16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(r.name, style = MaterialTheme.typography.titleMedium)
                    Text(
                        stringResource(R.string.light_room_summary, lights.count { it.state?.on == true }, lights.size),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    i.runningIn(r.id)?.let { run ->
                        Text(
                            stringResource(R.string.light_room_routine, run.name),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                    r.atmosphere?.let { a ->
                        Text(
                            stringResource(R.string.light_room_atmosphere, i.paletteName(a.palette, a.name)),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy((-8).dp)) {
                    lights.take(5).forEach { d -> ColorDot(d.state?.rgb, d.state?.on == true) }
                }
                Spacer(Modifier.width(12.dp))
                Switch(checked = r.state.on, onCheckedChange = { vm.control(r.name, on = it) }, enabled = lights.isNotEmpty())
            }
            if (r.state.on && lights.any { it.brightness }) {
                BrightnessSlider(r.state.brightness) { vm.control(r.name, brightness = it) }
            }
            // Scenes, then the atmospheres the room offers here (chosen on its page).
            val atmospheres = lights.any { it.isLight } && (r.shortcuts.isNotEmpty() || r.atmosphere != null)
            if (r.scenes.isNotEmpty() || atmospheres) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    r.scenes.forEach { s ->
                        AssistChip(
                            onClick = { vm.run { recallScene(r.id, s.id) } },
                            label = { Text(s.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            border = if (r.scene == s.id) androidx.compose.foundation.BorderStroke(2.dp, MaterialTheme.colorScheme.primary) else androidx.compose.material3.AssistChipDefaults.assistChipBorder(enabled = true),
                        )
                    }
                    if (atmospheres) AtmosphereChips(vm, i, r)
                }
            }
        }
    }
}

/** A light with its colour, switch and (when on) brightness; tap for details. */
@Composable
fun LightRow(vm: LightsModel, d: LightDevice, onOpen: () -> Unit) {
    var colour by rememberSaveable { mutableStateOf(false) }
    val on = d.state?.on == true
    Column {
        ListItem(
            leadingContent = {
                Box(Modifier.clickable(enabled = d.color || d.colorTemp != null) { colour = true }) { ColorDot(d.state?.rgb, on) }
            },
            headlineContent = { Text(d.name) },
            supportingContent = {
                if (on && d.brightness) {
                    BrightnessSlider(d.state?.brightness) { vm.control(d.name, brightness = it) }
                } else {
                    Text(listOfNotNull(d.vendor, d.description ?: d.model).joinToString(" · "), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            },
            trailingContent = { Switch(checked = on, onCheckedChange = { vm.control(d.name, on = it) }) },
            modifier = Modifier.clickable(onClick = onOpen),
        )
    }
    if (colour) {
        ColorDialog(
            title = d.name,
            color = d.color,
            ctRange = d.colorTemp?.takeIf { it.size == 2 }?.let { it[0]..it[1] },
            current = d.state?.rgb,
            currentCt = d.state?.colorTemp,
            onDismiss = { colour = false },
            onColor = { vm.control(d.name, on = true, hex = it) },
            onTemp = { vm.control(d.name, on = true, colorTemp = it) },
        )
    }
}
