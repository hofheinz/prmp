package io.github.hofheinz.prmp.ui.lights

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightGroup
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.api.LightsSettings
import io.github.hofheinz.prmp.ui.components.CheckRow
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import kotlin.math.roundToInt

/** What the lights do with the music, as the player calls it. */
private enum class Effect(val key: String, @StringRes val label: Int, @StringRes val text: Int) {
    SCENE("scene", R.string.lights_effect_scene, R.string.lights_effect_scene_text),
    MOOD("mood", R.string.lights_effect_mood, R.string.lights_effect_mood_text),
    AMBIENT("ambient", R.string.lights_effect_ambient, R.string.lights_effect_ambient_text),
    PULSE("pulse", R.string.lights_effect_pulse, R.string.lights_effect_pulse_text),
}

/** Changes how the lights follow the music: shown at once, and as it was if the player does not take it. */
private fun LightsModel.follow(i: LightsInfo, enabled: Boolean = i.enabled, room: Long? = i.room, settings: LightsSettings = i.settings) {
    info.change { it.copy(enabled = enabled, room = room, settings = settings) }
    run(failed = { info.load() }) { putLights(enabled, room, settings) }
}

/** Lights that follow the music: which lights, effect, intensity, timing. */
@Composable
fun MusicLightsScreen(onBack: () -> Unit, onDiagnostics: () -> Unit) {
    val vm: LightsModel = viewModel()
    // The tempo changes without events.
    LightsPage(vm, stringResource(R.string.lights_title), "lights-music", onBack, askMs = 3000) { i ->
        val s = i.settings
        unreachable(i)
        item { Hint(stringResource(R.string.lights_intro)) }
        item {
            val st = i.status
            val bpm = st.bpm
            val now = when {
                !st.connected -> null
                st.suspended -> stringResource(R.string.lights_suspended)
                st.active && bpm != null -> stringResource(R.string.lights_active_bpm, bpm.roundToInt())
                st.active -> stringResource(R.string.lights_active)
                i.enabled -> stringResource(R.string.lights_idle)
                else -> null
            }
            SwitchSetting(
                stringResource(R.string.lights_enabled),
                i.enabled,
                stringResource(R.string.lights_enabled_text),
                more = now?.let { { Text(it, color = MaterialTheme.colorScheme.primary) } },
            ) { vm.follow(i, enabled = it) }
        }
        item {
            val effect = Effect.entries.firstOrNull { it.key == s.effect } ?: Effect.SCENE
            ChoiceSetting(R.string.lights_effect, Effect.entries, effect, Effect::label, effect.text) { vm.follow(i, settings = s.copy(effect = it.key)) }
        }
        item {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                WholeSlider((s.intensity * 100).roundToInt(), 0..100, label = { stringResource(R.string.lights_intensity, it) }) {
                    vm.follow(i, settings = s.copy(intensity = it / 100f))
                }
            }
        }

        item { SectionTitle(stringResource(R.string.lights_bulbs)) }
        val bulbs = i.devices.filter { it.isLight }
        if (bulbs.isEmpty()) item { Hint(stringResource(R.string.lights_none)) }
        if (i.rooms.isNotEmpty()) {
            item {
                ChoiceSetting(
                    stringResource(R.string.light_room),
                    options = listOf<Long?>(null) + i.rooms.map { it.id },
                    selected = i.room,
                    label = { id -> id?.let(i::group)?.name ?: stringResource(R.string.lights_music_single) },
                    text = i.room?.let(i::group)?.let { stringResource(R.string.lights_music_room_lights, it.members.joinToString(", ")) },
                ) { vm.follow(i, room = it) }
            }
        }
        if (i.room == null) {
            items(bulbs, key = { it.ieee }) { d ->
                Row(Modifier.padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                    CheckRow(d.name, d.name in s.lights, Modifier.weight(1f), detail = d.about) { on ->
                        vm.follow(i, settings = s.copy(lights = if (on) s.lights + d.name else s.lights - d.name))
                    }
                    IconButton(onClick = { vm.run { identifyLights(listOf(d.name)) } }) {
                        Icon(Icons.Filled.Lightbulb, stringResource(R.string.lights_identify_name, d.name))
                    }
                }
            }
            val groups = i.groups.filter { it.members.isNotEmpty() }
            if (groups.isNotEmpty()) {
                item {
                    ChoiceSetting(
                        stringResource(R.string.lights_group),
                        options = listOf<LightGroup?>(null) + groups,
                        selected = groups.firstOrNull { it.name == s.group },
                        label = { it?.name ?: stringResource(R.string.lights_group_none) },
                        text = stringResource(R.string.lights_group_text),
                    ) { g -> vm.follow(i, settings = s.copy(group = g?.name, lights = g?.members ?: s.lights)) }
                }
            }
        }

        item { SectionTitle(stringResource(R.string.lights_timing)) }
        item {
            Column(Modifier.padding(horizontal = 16.dp)) {
                LeadSlider(vm, i)
                Hint(stringResource(R.string.lights_lead_text), inset = false)
            }
        }
        item { SettingRow(stringResource(R.string.lights_diag_title), stringResource(R.string.lights_diag_open_text), onClick = onDiagnostics) }
    }
}

/** How much earlier than the sound the lights get their commands. */
@Composable
fun LeadSlider(vm: LightsModel, i: LightsInfo) {
    WholeSlider(i.settings.leadMs, -300..500, step = 10, label = { stringResource(R.string.lights_lead, it) }) {
        vm.follow(i, settings = i.settings.copy(leadMs = it))
    }
}
