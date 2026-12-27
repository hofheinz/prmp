package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint

/** All groups, rooms among them. */
@Composable
fun GroupsScreen(onBack: () -> Unit, onGroup: (Long) -> Unit) {
    val vm: LightsModel = viewModel()
    var adding by rememberSaveable { mutableStateOf(false) }
    val actions: @Composable RowScope.() -> Unit = {
        if (vm.admin) IconButton(onClick = { adding = true }) { Icon(Icons.Filled.Add, stringResource(R.string.light_new_group)) }
    }
    LightsPage(vm, stringResource(R.string.light_groups), "lights-groups", onBack, actions = actions) { i ->
        if (i.groups.isEmpty()) {
            item {
                EmptyText(stringResource(R.string.light_groups_text)) {
                    if (vm.admin) OutlinedButton(onClick = { adding = true }) { Text(stringResource(R.string.light_new_group)) }
                }
            }
        } else {
            item { Hint(stringResource(R.string.light_groups_text)) }
        }
        items(i.groups, key = { it.id }) { g ->
            ListItem(
                headlineContent = { Text(g.name) },
                supportingContent = {
                    val count = pluralStringResource(R.plurals.light_group_count, g.members.size, g.members.size)
                    Text(if (g.room) stringResource(R.string.light_room) + " · " + count else count)
                },
                trailingContent = { LightSwitch(g.name, g.state.on, enabled = g.members.isNotEmpty()) { vm.control(g.name, on = it) } },
                modifier = Modifier.clickable { onGroup(g.id) },
            )
        }
    }
    if (adding) {
        LightNameDialog(stringResource(R.string.light_new_group), onDismiss = { adding = false }) { name ->
            vm.run(after = { it?.group?.let(onGroup) }) { createLightGroup(name, room = false) }
        }
    }
}
