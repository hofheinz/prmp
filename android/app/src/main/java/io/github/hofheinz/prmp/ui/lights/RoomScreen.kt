package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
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
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightGroup
import io.github.hofheinz.prmp.api.LightScene
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction

/** A room or group: the whole group, its scenes, its lights and remotes. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RoomScreen(id: Long, onBack: () -> Unit, onDevice: (String) -> Unit, onPalettes: () -> Unit = {}) {
    val vm: LightsModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    PollLights(vm)
    val g = info?.group(id)
    var menu by rememberSaveable { mutableStateOf(false) }
    var dialog by rememberSaveable { mutableStateOf<String?>(null) }
    var sceneMenu by rememberSaveable { mutableStateOf<Long?>(null) }

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(g?.name ?: "") },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction(if (g?.room != false) "lights-rooms" else "lights-groups")
                if (vm.admin && g != null) {
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.action_rename)) }, onClick = { menu = false; dialog = "rename" })
                        DropdownMenuItem(text = { Text(stringResource(R.string.light_members)) }, onClick = { menu = false; dialog = "members" })
                        DropdownMenuItem(
                            text = { Text(stringResource(if (g.room) R.string.light_make_group else R.string.light_make_room)) },
                            onClick = { menu = false; vm.run { updateLightGroup(id, room = !g.room) } },
                        )
                        DropdownMenuItem(text = { Text(stringResource(R.string.action_delete)) }, onClick = { menu = false; dialog = "delete" })
                    }
                }
            },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val i = info
            if (i == null || g == null) {
                if (i == null) CircularProgressIndicator(Modifier.padding(32.dp)) else Hint(stringResource(R.string.light_group_gone), Modifier.padding(16.dp))
                return@Box
            }
            val lights = g.members.mapNotNull { i.byName(it) }
            LazyColumn(Modifier.widthIn(max = 840.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                i.runningIn(g.id)?.let { run -> item(key = "routine") { RoutineRunningCard(vm, i, run) } }
                item {
                    var colour by rememberSaveable { mutableStateOf(false) }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(stringResource(R.string.light_all_lights), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                        if (lights.any { it.color || it.colorTemp != null }) {
                            IconButton(onClick = { colour = true }) { Icon(Icons.Filled.Palette, stringResource(R.string.light_colour)) }
                        }
                        Switch(checked = g.state.on, onCheckedChange = { vm.control(g.name, on = it) }, enabled = lights.isNotEmpty())
                    }
                    if (lights.any { it.brightness }) BrightnessSlider(g.state.brightness, enabled = g.state.on) { vm.control(g.name, brightness = it) }
                    if (colour) {
                        val cts = lights.mapNotNull { it.colorTemp?.takeIf { r -> r.size == 2 } }
                        ColorDialog(
                            title = g.name,
                            color = lights.any { it.color },
                            ctRange = cts.takeIf { it.isNotEmpty() }?.let { r -> r.maxOf { it[0] }..r.minOf { it[1] } }?.takeIf { !it.isEmpty() },
                            current = lights.firstOrNull { it.state?.on == true }?.state?.rgb,
                            currentCt = lights.firstNotNullOfOrNull { it.state?.colorTemp },
                            onDismiss = { colour = false },
                            onColor = { vm.control(g.name, on = true, hex = it) },
                            onTemp = { vm.control(g.name, on = true, colorTemp = it) },
                        )
                    }
                }

                item { SectionTitle(stringResource(R.string.light_scenes)) }
                if (g.scenes.isEmpty()) item { Hint(stringResource(R.string.light_scenes_none)) }
                items(g.scenes, key = { "s${it.id}" }) { s ->
                    ListItem(
                        leadingContent = { Box(Modifier.size(24.dp)) { if (g.scene == s.id) Icon(Icons.Filled.Check, stringResource(R.string.light_scene_current)) } },
                        headlineContent = { Text(s.name) },
                        trailingContent = {
                            Box {
                                IconButton(onClick = { sceneMenu = s.id }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                                SceneMenu(vm, g, s, expanded = sceneMenu == s.id, onDismiss = { sceneMenu = null }, onRename = { dialog = "scene-rename:${s.id}" })
                            }
                        },
                        modifier = Modifier.clickable { vm.run { recallScene(g.id, s.id) } },
                    )
                }
                item {
                    OutlinedButton(onClick = { dialog = "scene-new" }, enabled = lights.isNotEmpty()) { Text(stringResource(R.string.light_scene_save)) }
                }

                if (g.room && lights.any { it.isLight }) item { AtmosphereSection(vm, i, g, onPalettes) }

                item { SectionTitle(stringResource(R.string.light_lights)) }
                if (lights.isEmpty()) item { Hint(stringResource(R.string.light_group_empty)) }
                items(lights, key = { it.ieee }) { d -> LightRow(vm, d) { onDevice(d.ieee) } }
                if (vm.admin) item { OutlinedButton(onClick = { dialog = "members" }) { Text(stringResource(R.string.light_members)) } }

                if (g.room) {
                    item { SectionTitle(stringResource(R.string.light_remotes)) }
                    if (g.remotes.isEmpty()) item { Hint(stringResource(R.string.light_remotes_none)) }
                    items(g.remotes, key = { "rm$it" }) { name ->
                        val d = i.byName(name)
                        ListItem(
                            headlineContent = { Text(name) },
                            supportingContent = { Text(listOfNotNull(d?.description ?: d?.model, d?.state?.battery?.let { "🔋 $it %" }).joinToString(" · ")) },
                            modifier = Modifier.clickable { d?.let { onDevice(it.ieee) } },
                        )
                    }
                }
            }
        }
    }

    val i = info
    val d = dialog
    if (g != null && i != null && d != null) {
        val close = { dialog = null }
        when {
            d == "rename" -> NameDialog(stringResource(R.string.action_rename), g.name, close) { n -> vm.run { updateLightGroup(id, name = n) } }
            d == "members" -> MembersDialog(i, g, close) { members -> vm.run { updateLightGroup(id, members = members) } }
            d == "delete" -> AlertDialog(
                onDismissRequest = close,
                title = { Text(stringResource(R.string.light_delete_group, g.name)) },
                text = { Text(stringResource(R.string.light_delete_group_text)) },
                confirmButton = { TextButton(onClick = { close(); vm.run(after = { onBack() }) { deleteLightGroup(id) } }) { Text(stringResource(R.string.action_delete)) } },
                dismissButton = { TextButton(onClick = close) { Text(stringResource(R.string.action_cancel)) } },
            )
            d == "scene-new" -> NameDialog(stringResource(R.string.light_scene_save), onDismiss = close) { n -> vm.run { saveScene(id, n) } }
            d.startsWith("scene-rename:") -> {
                val sid = d.substringAfter(':').toLong()
                NameDialog(stringResource(R.string.action_rename), g.scenes.firstOrNull { it.id == sid }?.name.orEmpty(), close) { n ->
                    vm.run { updateScene(id, sid, name = n) }
                }
            }
        }
    }
}

@Composable
private fun SceneMenu(vm: LightsModel, g: LightGroup, s: LightScene, expanded: Boolean, onDismiss: () -> Unit, onRename: () -> Unit) {
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss) {
        DropdownMenuItem(text = { Text(stringResource(R.string.light_scene_recall)) }, onClick = { onDismiss(); vm.run { recallScene(g.id, s.id) } })
        DropdownMenuItem(text = { Text(stringResource(R.string.light_scene_update)) }, onClick = { onDismiss(); vm.run { updateScene(g.id, s.id, capture = true) } })
        DropdownMenuItem(text = { Text(stringResource(R.string.action_rename)) }, onClick = { onDismiss(); onRename() })
        DropdownMenuItem(text = { Text(stringResource(R.string.action_delete)) }, onClick = { onDismiss(); vm.run { deleteScene(g.id, s.id) } })
    }
}

/** Choose the lights of a group; for a room, lights in other rooms move. */
@Composable
fun MembersDialog(i: LightsInfo, g: LightGroup, onDismiss: () -> Unit, onOk: (List<String>) -> Unit) {
    val candidates = i.devices.filter { it.switchable }
    val chosen = remember { mutableStateListOf<String>().apply { addAll(candidates.filter { it.name in g.members }.map { it.ieee }) } }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.light_members)) },
        text = {
            Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState())) {
                if (g.room) Hint(stringResource(R.string.light_members_room_hint))
                candidates.forEach { d ->
                    val other = d.room?.takeIf { it != g.id }?.let { i.group(it)?.name }
                    Row(Modifier.fillMaxWidth().clickable { if (d.ieee in chosen) chosen.remove(d.ieee) else chosen.add(d.ieee) }, verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = d.ieee in chosen, onCheckedChange = null, modifier = Modifier.padding(8.dp))
                        Column {
                            Text(d.name)
                            if (other != null) Text(stringResource(R.string.light_in_room, other), style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { onOk(chosen.toList()); onDismiss() }) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
