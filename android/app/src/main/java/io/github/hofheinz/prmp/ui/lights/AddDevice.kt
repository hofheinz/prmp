package io.github.hofheinz.prmp.ui.lights

import android.app.Application
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.DeviceUnknown
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material.icons.filled.SettingsRemote
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.ChoiceRow
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.formatDuration
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.json.jsonPrimitive

private const val SEARCH_SECONDS = 180

/** What can be added: how it is called, and what to do with it. */
private enum class NewKind(@StringRes val label: Int, @StringRes val steps: Int, val icon: ImageVector) {
    BULB(R.string.light_add_bulb, R.string.light_add_bulb_steps, Icons.Filled.Lightbulb),
    REMOTE(R.string.light_add_remote, R.string.light_add_remote_steps, Icons.Filled.SettingsRemote),
    OTHER(R.string.light_add_other, R.string.light_add_other_steps, Icons.Filled.DeviceUnknown),
}

/**
 * Adding devices: the search and what it found. It ends when the screen is
 * left (not while the help is open on top); the names typed are saved then.
 */
class AddDeviceModel(application: Application) : LightsModel(application) {
    /** Searching, as far as this screen asked for it; the player ends it by itself after [SEARCH_SECONDS]. */
    var searching by mutableStateOf(false)
        private set

    /** Devices that joined: IEEE address → how far getting to know it is (joined, started, successful, failed). */
    val found = mutableStateMapOf<String, String>()

    /** Names typed: IEEE address → name. */
    val names = mutableStateMapOf<String, String>()

    init {
        viewModelScope.launch {
            repo.zigbee.collect { e ->
                val ieee = e["ieee"]?.jsonPrimitive?.content ?: return@collect
                when (e["event"]?.jsonPrimitive?.content) {
                    "joined" -> if (ieee !in found) found[ieee] = "joined"
                    "interview" -> found[ieee] = e["status"]?.jsonPrimitive?.content ?: "started"
                }
            }
        }
    }

    fun search() = run(after = { searching = true }) {
        permitJoin(SEARCH_SECONDS)
        // Left before the player answered.
        if (!viewModelScope.isActive) permitJoin(0)
    }

    fun endSearch() {
        if (searching) repo.command { permitJoin(0) }
        searching = false
    }

    override fun onCleared() {
        endSearch()
        for ((ieee, typed) in names) {
            val name = typed.trim()
            if (isLightName(name) && info.state.value.value?.device(ieee)?.name != name) repo.command { renameLightDevice(ieee, name) }
        }
    }
}

/**
 * Adding bulbs and remotes, step by step: what to do with the device, then
 * searching (joining allowed), then naming each new device and choosing
 * its room.
 */
@Composable
fun AddDeviceScreen(onBack: () -> Unit) {
    val vm: AddDeviceModel = viewModel()
    var kind by rememberSaveable { mutableStateOf<NewKind?>(null) }
    // The time left counts down without events.
    LightsPage(vm, stringResource(R.string.light_add_device), "lights-add", onBack, askMs = if (vm.searching) 1000 else 5000) { i ->
        unreachable(i)
        item { SectionTitle(stringResource(R.string.light_add_step1)) }
        items(NewKind.entries) { k ->
            ChoiceRow(stringResource(k.label), k == kind, Modifier.padding(horizontal = 16.dp), leading = { Icon(k.icon, null) }) { kind = k }
        }
        kind?.let { k ->
            item { SectionTitle(stringResource(R.string.light_add_step2)) }
            item { Text(stringResource(k.steps), Modifier.padding(horizontal = 16.dp)) }
            item { Search(vm, i) }
        }
        if (vm.found.isNotEmpty()) {
            item { SectionTitle(stringResource(R.string.light_add_step3)) }
            items(vm.found.keys.toList(), key = { it }) { ieee -> NewDevice(vm, i, ieee, vm.found[ieee]) }
            item { Button(onClick = onBack, modifier = Modifier.padding(16.dp)) { Text(stringResource(R.string.action_done)) } }
        } else if (vm.searching) {
            item { Hint(stringResource(R.string.light_add_waiting)) }
        }
    }
}

/** Starts the search, or shows how long it goes on. */
@Composable
private fun Search(vm: AddDeviceModel, i: LightsInfo) {
    Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        if (vm.searching && i.permitJoin > 0) {
            CircularProgressIndicator(Modifier.size(24.dp))
            Text(stringResource(R.string.light_add_searching, formatDuration(i.permitJoin * 1000L)), modifier = Modifier.weight(1f))
            OutlinedButton(onClick = vm::endSearch) { Text(stringResource(R.string.action_end)) }
        } else {
            Button(onClick = vm::search, enabled = i.status.connected) {
                Text(stringResource(if (vm.searching) R.string.light_add_search_again else R.string.light_add_search))
            }
        }
    }
}

/** A device that joined, and its [status]; once it is known, its name and room. */
@Composable
private fun NewDevice(vm: AddDeviceModel, i: LightsInfo, ieee: String, status: String?) {
    val d = i.device(ieee)
    var bindError by rememberSaveable(ieee) { mutableStateOf<String?>(null) }
    Column(Modifier.padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(d?.about?.ifBlank { null } ?: ieee, Modifier.padding(horizontal = 16.dp), style = MaterialTheme.typography.titleSmall)
        when {
            status == "failed" -> Hint(stringResource(R.string.light_add_failed))
            d == null || !d.interviewed || status != "successful" ->
                Row(Modifier.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    CircularProgressIndicator(Modifier.size(18.dp))
                    Text(stringResource(R.string.light_add_interviewing))
                }
            else -> {
                if (!d.supported) Hint(stringResource(R.string.light_unsupported))
                OutlinedTextField(
                    value = vm.names[ieee] ?: if (d.name == ieee) "" else d.name,
                    onValueChange = { v -> vm.names[ieee] = v.filterNot { it in "/+#" }.take(64) },
                    singleLine = true,
                    label = { Text(stringResource(R.string.name_label)) },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                )
                if (d.switchable) {
                    OutlinedButton(onClick = { vm.run { identifyLights(listOf(d.name)) } }, modifier = Modifier.padding(horizontal = 16.dp)) {
                        Text(stringResource(R.string.lights_identify))
                    }
                }
                if (d.switchable || d.isRemote) {
                    if (i.rooms.isEmpty()) Hint(stringResource(R.string.light_add_no_rooms)) else RoomChooser(vm, i, d) { bindError = it }
                }
                if (d.isRemote) {
                    bindError?.let { Hint(stringResource(R.string.light_bind_failed, it)) }
                    LastButton(vm, ieee)
                }
            }
        }
    }
}
