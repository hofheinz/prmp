package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.api.LightsSettings
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

private val EFFECTS = listOf("scene", "mood", "ambient", "pulse")

private fun effectLabel(e: String) = when (e) {
    "mood" -> R.string.lights_effect_mood
    "ambient" -> R.string.lights_effect_ambient
    "pulse" -> R.string.lights_effect_pulse
    else -> R.string.lights_effect_scene
}

private fun effectText(e: String) = when (e) {
    "mood" -> R.string.lights_effect_mood_text
    "ambient" -> R.string.lights_effect_ambient_text
    "pulse" -> R.string.lights_effect_pulse_text
    else -> R.string.lights_effect_scene_text
}

/** Lights that follow the music: which lights, effect, intensity, timing. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MusicLightsScreen(onBack: () -> Unit, onDiagnostics: () -> Unit = {}) {
    val repo = LocalContext.current.app.repository
    var info by remember { mutableStateOf<LightsInfo?>(null) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) {
        info = runCatching { repo.api?.lights() }.getOrNull()
        repo.lightsChanged.collect { info = runCatching { repo.api?.lights() }.getOrNull() ?: info }
    }
    // Status (connection, tempo) changes without events: poll while open.
    LaunchedEffect(Unit) {
        while (true) {
            delay(3000)
            runCatching { repo.api?.lights() }.getOrNull()?.let { info = it }
        }
    }
    fun save(enabled: Boolean, s: LightsSettings, room: Long? = info?.room) {
        info = info?.copy(enabled = enabled, settings = s, room = room)
        scope.launch { runCatching { repo.api?.putLights(enabled, room, s) }.getOrNull()?.let { info = it } }
    }

    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.lights_title)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { io.github.hofheinz.prmp.ui.help.HelpAction("lights-music") },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val i = info
            if (i == null) {
                CircularProgressIndicator()
                return@Box
            }
            val s = i.settings
            LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                item {
                    val st = i.status
                    val line = when {
                        !st.connected -> stringResource(R.string.lights_zigbee_unreachable)
                        st.suspended -> stringResource(R.string.lights_suspended)
                        st.active && st.bpm != null -> stringResource(R.string.lights_active_bpm, st.bpm.roundToInt())
                        st.active -> stringResource(R.string.lights_active)
                        else -> stringResource(R.string.lights_idle)
                    }
                    LightsHint(stringResource(R.string.lights_intro) + "\n\n" + line)
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.lights_enabled)) },
                        supportingContent = { Text(stringResource(R.string.lights_enabled_text)) },
                        trailingContent = { Switch(checked = i.enabled, onCheckedChange = { save(it, s) }) },
                    )
                }

                item { LightsHeader(R.string.lights_effect) }
                item {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        EFFECTS.forEach { e ->
                            FilterChip(selected = s.effect == e, onClick = { save(i.enabled, s.copy(effect = e)) }, label = { Text(stringResource(effectLabel(e))) })
                        }
                    }
                }
                item { Text(stringResource(effectText(s.effect)), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                item {
                    var v by remember(s.intensity) { mutableFloatStateOf(s.intensity) }
                    Text(stringResource(R.string.lights_intensity, (v * 100).roundToInt()), style = MaterialTheme.typography.bodyMedium)
                    Slider(value = v, onValueChange = { v = it }, onValueChangeFinished = { save(i.enabled, s.copy(intensity = v)) })
                }

                item { LightsHeader(R.string.lights_bulbs) }
                if (i.rooms.isNotEmpty()) {
                    item { Text(stringResource(R.string.lights_music_room_text), style = MaterialTheme.typography.bodySmall) }
                    item {
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            FilterChip(selected = i.room == null, onClick = { save(i.enabled, s, null) }, label = { Text(stringResource(R.string.lights_music_choose)) })
                            i.rooms.forEach { r ->
                                FilterChip(selected = i.room == r.id, onClick = { save(i.enabled, s, r.id) }, label = { Text(r.name) })
                            }
                        }
                    }
                }
                val bulbs = i.devices.filter { it.isLight }
                if (bulbs.isEmpty()) item { LightsHint(stringResource(R.string.lights_none)) }
                if (i.room == null) {
                    items(bulbs, key = { it.ieee }) { d ->
                        val on = d.name in s.lights
                        ListItem(
                            leadingContent = {
                                Checkbox(checked = on, onCheckedChange = { c ->
                                    save(i.enabled, s.copy(lights = if (c) s.lights + d.name else s.lights - d.name))
                                })
                            },
                            headlineContent = { Text(d.name) },
                            supportingContent = { Text(listOfNotNull(d.vendor, d.description ?: d.model).joinToString(" · ")) },
                            trailingContent = {
                                IconButton(onClick = { repo.command { identifyLights(listOf(d.name)) } }) {
                                    Icon(Icons.Filled.Lightbulb, stringResource(R.string.lights_identify))
                                }
                            },
                        )
                    }
                    val groups = i.groups.filter { it.members.isNotEmpty() }
                    if (groups.isNotEmpty()) {
                        item { Text(stringResource(R.string.lights_group_text), style = MaterialTheme.typography.bodySmall) }
                        item {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                FilterChip(selected = s.group == null, onClick = { save(i.enabled, s.copy(group = null)) }, label = { Text(stringResource(R.string.lights_group_none)) })
                                groups.forEach { g ->
                                    FilterChip(
                                        selected = s.group == g.name,
                                        onClick = { save(i.enabled, s.copy(group = g.name, lights = g.members)) },
                                        label = { Text(g.name) },
                                    )
                                }
                            }
                        }
                    }
                } else {
                    val room = i.group(i.room)
                    item { LightsHint(stringResource(R.string.lights_music_room_lights, room?.members?.joinToString(", ").orEmpty())) }
                }

                item { LightsHeader(R.string.lights_timing) }
                item {
                    var v by remember(s.leadMs) { mutableFloatStateOf(s.leadMs.toFloat()) }
                    Text(stringResource(R.string.lights_lead, v.roundToInt()), style = MaterialTheme.typography.bodyMedium)
                    Slider(
                        value = v,
                        onValueChange = { v = (it / 10f).roundToInt() * 10f },
                        valueRange = -300f..500f,
                        onValueChangeFinished = { save(i.enabled, s.copy(leadMs = v.roundToInt())) },
                    )
                    Text(stringResource(R.string.lights_lead_text), style = MaterialTheme.typography.bodySmall)
                }
                val caps = repo.status.value?.status?.server?.capabilities.orEmpty()
                if ("lights_test" in caps) {
                    item {
                        ListItem(
                            headlineContent = { Text(stringResource(R.string.lights_diag_title)) },
                            supportingContent = { Text(stringResource(R.string.lights_diag_open_text)) },
                            trailingContent = { OutlinedButton(onClick = onDiagnostics) { Text(stringResource(R.string.lights_diag_open)) } },
                        )
                    }
                }

                item { LightsHint(stringResource(R.string.lights_music_add_hint)) }
            }
        }
    }
}

@Composable
private fun LightsHeader(title: Int) {
    Text(stringResource(title), style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary)
}

@Composable
private fun LightsHint(text: String) {
    Column { Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
}
