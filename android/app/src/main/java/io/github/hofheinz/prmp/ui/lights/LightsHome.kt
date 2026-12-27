package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material.icons.filled.MeetingRoom
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Workspaces
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightGroup
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.AddMenu
import io.github.hofheinz.prmp.ui.components.ChoiceChip
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow

/** The Lights tab: rooms with switch, brightness, scenes and atmospheres; lights and remotes in no room. */
@Composable
fun LightsHome(
    onRoom: (Long) -> Unit,
    onDevice: (String) -> Unit,
    onAdd: () -> Unit,
    onGroups: () -> Unit,
    onMusic: () -> Unit,
    onAtmospheres: () -> Unit,
    onRoutines: () -> Unit,
) {
    val vm: LightsModel = viewModel()
    var newRoom by rememberSaveable { mutableStateOf(false) }
    val actions: @Composable RowScope.() -> Unit = {
        if (vm.admin) {
            AddMenu {
                MenuItem(R.string.light_device, Icons.Filled.Lightbulb, onClick = onAdd)
                MenuItem(R.string.light_room, Icons.Filled.MeetingRoom) { newRoom = true }
            }
        }
        MoreMenu {
            MenuItem(R.string.lights_title, Icons.Filled.MusicNote, onClick = onMusic)
            MenuItem(R.string.light_atmospheres, Icons.Filled.Palette, onClick = onAtmospheres)
            MenuItem(R.string.routines, Icons.Filled.Schedule, onClick = onRoutines)
            MenuItem(R.string.light_groups, Icons.Filled.Workspaces, onClick = onGroups)
        }
    }
    LightsPage(vm, stringResource(R.string.lights_tab), "lights", actions = actions) { i ->
        unreachable(i)
        val rooms = i.rooms
        if (i.devices.isEmpty() && i.status.connected) {
            item {
                EmptyText(stringResource(R.string.light_no_devices)) {
                    if (vm.admin) OutlinedButton(onClick = onAdd) { Text(stringResource(R.string.light_add_device)) }
                }
            }
        } else if (rooms.isEmpty() && i.devices.isNotEmpty()) {
            item {
                EmptyText(stringResource(R.string.light_no_rooms)) {
                    if (vm.admin) OutlinedButton(onClick = { newRoom = true }) { Text(stringResource(R.string.light_new_room)) }
                }
            }
        }
        items(rooms, key = { "r${it.id}" }) { r -> RoomCard(vm, i, r) { onRoom(r.id) } }
        val loose = i.devices.filter { it.switchable && it.room == null }
        if (loose.isNotEmpty()) {
            item { SectionTitle(stringResource(R.string.light_no_room)) }
            items(loose, key = { it.ieee }) { d -> LightRow(vm, d) { onDevice(d.ieee) } }
        }
        val remotes = i.devices.filter { it.isRemote && it.room == null }
        if (remotes.isNotEmpty()) {
            item { SectionTitle(stringResource(R.string.light_remotes_unassigned)) }
            items(remotes, key = { it.ieee }) { d -> SettingRow(d.name, d.about) { onDevice(d.ieee) } }
        }
    }
    if (newRoom) {
        LightNameDialog(stringResource(R.string.light_new_room), onDismiss = { newRoom = false }) { name ->
            vm.run(after = { it?.group?.let(onRoom) }) { createLightGroup(name, room = true) }
        }
    }
}

@Composable
private fun RoomCard(vm: LightsModel, i: LightsInfo, r: LightGroup, onOpen: () -> Unit) {
    val lights = r.members.mapNotNull(i::byName)
    Card(onClick = onOpen, modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
        Column(Modifier.padding(16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(r.name, style = MaterialTheme.typography.titleMedium)
                    Text(
                        stringResource(R.string.light_room_summary, lights.count { it.state?.on == true }, lights.size),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    val runs = listOfNotNull(
                        i.runningIn(r.id)?.let { stringResource(R.string.light_room_routine, it.name) },
                        r.atmosphere?.let { stringResource(R.string.light_room_atmosphere, i.paletteName(it.palette, it.name)) },
                    )
                    for (t in runs) Text(t, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.primary)
                }
                Row(horizontalArrangement = Arrangement.spacedBy((-8).dp)) {
                    lights.take(5).forEach { d -> ColorDot(d.state?.rgb, d.state?.on == true) }
                }
                Spacer(Modifier.width(12.dp))
                LightSwitch(r.name, r.state.on, enabled = lights.isNotEmpty()) { vm.control(r.name, on = it) }
            }
            if (r.state.on && lights.any { it.brightness }) {
                BrightnessSlider(r.name, r.state.brightness) { vm.control(r.name, brightness = it) }
            }
            // Scenes, then the atmospheres the room offers here (chosen on its page).
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (s in r.scenes) ChoiceChip(s.name, r.scene == s.id) { vm.run { recallScene(r.id, s.id) } }
                if (lights.any { it.isLight }) AtmosphereChips(vm, i, r)
            }
        }
    }
}
