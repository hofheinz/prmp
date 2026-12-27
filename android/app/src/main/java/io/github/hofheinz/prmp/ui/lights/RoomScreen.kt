package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Checklist
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material.icons.filled.MeetingRoom
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material.icons.filled.Workspaces
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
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
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightDevice
import io.github.hofheinz.prmp.api.LightGroup
import io.github.hofheinz.prmp.api.LightScene
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MultiChoiceDialog
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.rememberMenu

/** What a room's page asks about. */
private enum class RoomDialog { RENAME, MEMBERS, DELETE, NEW_SCENE }

/** A room or group: the whole group, its scenes, atmosphere, lights and remotes. */
@Composable
fun RoomScreen(id: Long, onBack: () -> Unit, onDevice: (String) -> Unit, onPalettes: () -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.state.collectAsStateWithLifecycle()
    val now = info.value
    val group = now?.group(id)
    var dialog by rememberSaveable { mutableStateOf<RoomDialog?>(null) }
    val actions: @Composable RowScope.() -> Unit = {
        if (vm.admin && group != null) {
            MoreMenu {
                MenuItem(R.string.action_rename, Icons.Filled.Edit) { dialog = RoomDialog.RENAME }
                MenuItem(R.string.light_members, Icons.Filled.Checklist) { dialog = RoomDialog.MEMBERS }
                if (group.room) {
                    MenuItem(R.string.light_make_group, Icons.Filled.Workspaces) { vm.run { updateLightGroup(id, room = false) } }
                } else {
                    MenuItem(R.string.light_make_room, Icons.Filled.MeetingRoom) { vm.run { updateLightGroup(id, room = true) } }
                }
                MenuItem(R.string.action_delete, Icons.Filled.Delete) { dialog = RoomDialog.DELETE }
            }
        }
    }
    LightsPage(vm, group?.name.orEmpty(), if (group?.room != false) "lights-rooms" else "lights-groups", onBack, actions = actions) { i ->
        val g = i.group(id)
        if (g == null) {
            item { EmptyText(stringResource(R.string.light_group_gone)) }
            return@LightsPage
        }
        val lights = g.members.mapNotNull(i::byName)
        unreachable(i)
        i.runningIn(id)?.let { run -> item(key = "routine") { RoutineRunningCard(vm, i, run) } }
        if (lights.isNotEmpty()) item(key = "all") { AllLights(vm, g, lights) }

        item { SectionTitle(stringResource(R.string.light_scenes)) }
        if (g.scenes.isEmpty()) item { Hint(stringResource(R.string.light_scenes_none)) }
        items(g.scenes, key = { "s${it.id}" }) { s -> SceneRow(vm, g, s) }
        item {
            OutlinedButton(onClick = { dialog = RoomDialog.NEW_SCENE }, enabled = lights.isNotEmpty(), modifier = Modifier.padding(horizontal = 16.dp)) {
                Text(stringResource(R.string.light_scene_save))
            }
        }

        if (g.room && lights.any { it.isLight }) item(key = "atmosphere") { AtmosphereSection(vm, i, g, onPalettes) }

        item { SectionTitle(stringResource(R.string.light_lights)) }
        if (lights.isEmpty()) {
            item {
                EmptyText(stringResource(R.string.light_group_empty)) {
                    if (vm.admin) OutlinedButton(onClick = { dialog = RoomDialog.MEMBERS }) { Text(stringResource(R.string.light_members)) }
                }
            }
        }
        items(lights, key = { it.ieee }) { d -> LightRow(vm, d) { onDevice(d.ieee) } }

        if (g.room) {
            item { SectionTitle(stringResource(R.string.light_remotes)) }
            if (g.remotes.isEmpty()) item { Hint(stringResource(R.string.light_remotes_none)) }
            items(g.remotes.mapNotNull(i::byName), key = { "rm${it.ieee}" }) { d ->
                val battery = d.state?.battery?.let { stringResource(R.string.light_battery, it) }
                SettingRow(d.name, listOfNotNull(d.about.ifEmpty { null }, battery).joinToString(" · ")) { onDevice(d.ieee) }
            }
        }
    }

    if (now == null || group == null) return
    val close = { dialog = null }
    when (dialog) {
        RoomDialog.RENAME -> LightNameDialog(stringResource(R.string.action_rename), group.name, close) { n -> vm.run { updateLightGroup(id, name = n) } }
        RoomDialog.MEMBERS -> MembersDialog(now, group, close) { members -> vm.run { updateLightGroup(id, members = members) } }
        RoomDialog.DELETE -> ConfirmDialog(
            stringResource(R.string.light_delete_group, group.name),
            stringResource(R.string.light_delete_group_text),
            stringResource(R.string.action_delete),
            close,
        ) { vm.run(after = { onBack() }) { deleteLightGroup(id) } }
        RoomDialog.NEW_SCENE -> LightNameDialog(stringResource(R.string.light_scene_save), onDismiss = close) { n -> vm.run { saveScene(id, n) } }
        null -> {}
    }
}

/** The whole group [g]: switch, colour and brightness. */
@Composable
private fun AllLights(vm: LightsModel, g: LightGroup, lights: List<LightDevice>) {
    ListItem(
        headlineContent = { Text(stringResource(R.string.light_all_lights)) },
        supportingContent = if (lights.none { it.brightness }) {
            null
        } else {
            { BrightnessSlider(g.name, g.state.brightness, enabled = g.state.on) { vm.control(g.name, brightness = it) } }
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                ColorAction(vm, g.name, lights)
                LightSwitch(g.name, g.state.on) { vm.control(g.name, on = it) }
            }
        },
    )
}

/** A scene: a tap recalls it; the one recalled last has a tick. */
@Composable
private fun SceneRow(vm: LightsModel, g: LightGroup, s: LightScene) {
    val menu = rememberMenu()
    var renaming by rememberSaveable { mutableStateOf(false) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    val recall = { vm.run { recallScene(g.id, s.id) } }
    ListItem(
        leadingContent = { Box(Modifier.size(24.dp)) { if (g.scene == s.id) Icon(Icons.Filled.Check, stringResource(R.string.light_scene_current)) } },
        headlineContent = { Text(s.name) },
        trailingContent = {
            MoreMenu(menu) {
                MenuItem(R.string.light_scene_recall, Icons.Filled.Lightbulb, onClick = recall)
                MenuItem(R.string.light_scene_update, Icons.Filled.Sync) { vm.run { updateScene(g.id, s.id, capture = true) } }
                MenuItem(R.string.action_rename, Icons.Filled.Edit) { renaming = true }
                MenuItem(R.string.action_delete, Icons.Filled.Delete) { deleting = true }
            }
        },
        modifier = Modifier.combinedClickable(onLongClick = menu::show, onClick = recall),
    )
    if (renaming) {
        LightNameDialog(stringResource(R.string.action_rename), s.name, { renaming = false }) { n -> vm.run { updateScene(g.id, s.id, name = n) } }
    }
    if (deleting) {
        ConfirmDialog(
            stringResource(R.string.light_scene_delete, s.name),
            stringResource(R.string.light_scene_delete_text),
            stringResource(R.string.action_delete),
            { deleting = false },
        ) { vm.run { deleteScene(g.id, s.id) } }
    }
}

/** The lights of a group; for a room, those in other rooms move. */
@Composable
private fun MembersDialog(i: LightsInfo, g: LightGroup, onDismiss: () -> Unit, onOk: (List<String>) -> Unit) {
    val lights = i.devices.filter { it.switchable }
    val inRoom = stringResource(if (g.room) R.string.light_moves_here else R.string.light_in_room)
    MultiChoiceDialog(
        stringResource(R.string.light_members),
        lights,
        selected = lights.filter { it.name in g.members }.map { it.ieee }.toSet(),
        key = { it.ieee },
        label = { it.name },
        detail = { d -> d.room?.takeIf { it != g.id }?.let(i::group)?.let { inRoom.format(it.name) } },
        onDismiss = onDismiss,
        onOk = onOk,
    )
}
