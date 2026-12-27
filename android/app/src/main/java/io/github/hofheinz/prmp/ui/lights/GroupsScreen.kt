package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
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
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction

/** All Zigbee groups, rooms among them; new groups. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GroupsScreen(onBack: () -> Unit, onGroup: (Long) -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    PollLights(vm)
    var create by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.light_groups)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("lights-groups") },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val i = info
            if (i == null) {
                CircularProgressIndicator(Modifier.padding(32.dp))
                return@Box
            }
            LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                item { Hint(stringResource(R.string.light_groups_text)) }
                items(i.groups, key = { it.id }) { g ->
                    ListItem(
                        headlineContent = { Text(g.name) },
                        supportingContent = {
                            Text(
                                (if (g.room) stringResource(R.string.light_room) + " · " else "") +
                                    pluralStringResource(R.plurals.light_group_count, g.members.size, g.members.size),
                            )
                        },
                        trailingContent = { Switch(checked = g.state.on, onCheckedChange = { vm.control(g.name, on = it) }, enabled = g.members.isNotEmpty()) },
                        modifier = Modifier.clickable { onGroup(g.id) },
                    )
                }
                if (vm.admin) item { OutlinedButton(onClick = { create = true }) { Text(stringResource(R.string.light_new_group)) } }
            }
        }
    }
    if (create) {
        var room by rememberSaveable { mutableStateOf(false) }
        NameDialog(
            stringResource(R.string.light_new_group),
            onDismiss = { create = false },
            extra = {
                Row(Modifier.clickable { room = !room }, verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = room, onCheckedChange = null, modifier = Modifier.padding(8.dp))
                    Text(stringResource(R.string.light_group_is_room))
                }
            },
        ) { name -> vm.run(after = { r -> r?.group?.let(onGroup) }) { createLightGroup(name, room) } }
    }
}
