package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.api.UpmixField
import io.github.hofheinz.prmp.api.UpmixInfo
import io.github.hofheinz.prmp.app
import java.util.Locale
import kotlin.math.abs

internal fun presetLabel(p: String) = when (p) {
    "direct" -> R.string.upmix_direct
    "small_room" -> R.string.upmix_small_room
    "wide" -> R.string.upmix_wide
    "hall" -> R.string.upmix_hall
    "cathedral" -> R.string.upmix_cathedral
    "vocal" -> R.string.upmix_vocal
    "all_channel" -> R.string.upmix_all_channel
    "night" -> R.string.upmix_night
    "custom" -> R.string.upmix_custom
    else -> R.string.upmix_natural
}

internal fun presetText(p: String) = when (p) {
    "direct" -> R.string.upmix_direct_text
    "small_room" -> R.string.upmix_small_room_text
    "wide" -> R.string.upmix_wide_text
    "hall" -> R.string.upmix_hall_text
    "cathedral" -> R.string.upmix_cathedral_text
    "vocal" -> R.string.upmix_vocal_text
    "all_channel" -> R.string.upmix_all_channel_text
    "night" -> R.string.upmix_night_text
    "custom" -> R.string.upmix_custom_text
    else -> R.string.upmix_natural_text
}

private val SECTIONS = listOf(
    R.string.section_centre to listOf("centre", "width", "centre_db"),
    R.string.section_front to listOf("front_width", "steer"),
    R.string.section_surround to listOf("surround_db", "ambience", "direct", "surround_delay_ms"),
    R.string.section_room to listOf("room_db", "room_s", "room_predelay_ms", "room_damping", "room_front"),
    R.string.section_bass to listOf("lfe_db", "crossover_hz"),
)

private fun fieldLabel(name: String): Int? = when (name) {
    "centre" -> R.string.field_centre
    "width" -> R.string.field_width
    "centre_db" -> R.string.field_centre_db
    "front_width" -> R.string.field_front_width
    "steer" -> R.string.field_steer
    "surround_db" -> R.string.field_surround_db
    "ambience" -> R.string.field_ambience
    "direct" -> R.string.field_direct
    "surround_delay_ms" -> R.string.field_surround_delay_ms
    "room_db" -> R.string.field_room_db
    "room_s" -> R.string.field_room_s
    "room_predelay_ms" -> R.string.field_room_predelay_ms
    "room_damping" -> R.string.field_room_damping
    "room_front" -> R.string.field_room_front
    "lfe_db" -> R.string.field_lfe_db
    "crossover_hz" -> R.string.field_crossover_hz
    else -> null
}

@Composable
private fun formatValue(f: UpmixField, v: Float): String {
    val l: Locale = LocalConfiguration.current.locales[0]
    return when (f.unit) {
        "dB" -> if (v <= f.min && f.min <= -60f) stringResource(R.string.value_off) else String.format(l, "%+.1f dB", v)
        "%" -> String.format(l, "%.0f %%", v * 100)
        "×" -> String.format(l, "%.2f×", v)
        "ms" -> String.format(l, "%.0f ms", v)
        "s" -> String.format(l, "%.1f s", v)
        "Hz" -> String.format(l, "%.0f Hz", v)
        else -> String.format(l, "%.2f", v)
    }
}

/** Surround: upmix preset, live fine-tuning, speaker test. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SurroundScreen(onBack: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status
    val caps = st?.server?.capabilities.orEmpty()
    var info by remember { mutableStateOf<UpmixInfo?>(null) }
    LaunchedEffect(Unit) { info = runCatching { repo.api?.upmixInfo() }.getOrNull() }
    val surround = st?.layout == "5.1"

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.surround_title)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("surround") },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (!surround) item { Hint(stringResource(R.string.surround_stereo_hint)) }
                item { Hint(stringResource(R.string.surround_soundbar_hint)) }

                item { Header(R.string.surround_presets) }
                val i = info
                if (i == null) {
                    item { CircularProgressIndicator() }
                } else {
                    val names = i.presets.map { it.name } + if (i.custom != null || st?.upmix == "custom") listOf("custom") else emptyList()
                    item {
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            names.forEach { n ->
                                FilterChip(
                                    selected = st?.upmix == n,
                                    enabled = surround,
                                    onClick = { repo.command { setOptions(upmix = n) } },
                                    label = { Text(stringResource(presetLabel(n))) },
                                )
                            }
                        }
                    }
                    item {
                        Text(
                            stringResource(presetText(st?.upmix ?: "natural")),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }

                    if ("upmix_custom" in caps && surround) {
                        item { Header(R.string.surround_tuning) }
                        item { Text(stringResource(R.string.surround_tuning_text), style = MaterialTheme.typography.bodySmall) }
                        val params = st?.upmixParams.orEmpty().ifEmpty { i.params }
                        val byName = i.fields.associateBy { it.name }
                        val known = SECTIONS.flatMap { it.second }.toSet()
                        val sections = SECTIONS + listOf(R.string.section_other to i.fields.map { it.name }.filter { it !in known })
                        for ((title, fields) in sections) {
                            val present = fields.mapNotNull { byName[it] }
                            if (present.isEmpty()) continue
                            item(key = "s$title") {
                                Text(stringResource(title), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)
                            }
                            items(present, key = { it.name }) { f ->
                                FieldSlider(f, params[f.name] ?: f.min) { v -> repo.command { setOptions(upmixParams = mapOf(f.name to v)) } }
                            }
                        }
                        val base = i.presets.firstOrNull { it.name != "direct" }?.name ?: "natural"
                        item {
                            TextButton(onClick = { repo.command { setOptions(upmix = base) } }) {
                                Text(stringResource(R.string.surround_reset, stringResource(presetLabel(base))))
                            }
                        }
                    }
                }

                if ("speaker_test" in caps) {
                    item { Header(R.string.speaker_test) }
                    item { Text(stringResource(R.string.speaker_test_text), style = MaterialTheme.typography.bodySmall) }
                    item { SpeakerGrid(surround) { ch -> repo.startCommand { force -> speakerTest(ch, force) } } }
                }
            }
        }
    }
}

@Composable
private fun Header(text: Int) {
    Text(stringResource(text), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
}

@Composable
private fun Hint(text: String) {
    Card(Modifier.fillMaxWidth()) { Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(12.dp)) }
}

/** A slider that applies its value live (at most every 150 ms) and on release. */
@Composable
private fun FieldSlider(f: UpmixField, value: Float, onChange: (Float) -> Unit) {
    var v by remember(value) { mutableFloatStateOf(value) }
    var lastSent by remember { mutableLongStateOf(0L) }
    val steps = if (f.step > 0f) (((f.max - f.min) / f.step).toInt() - 1).coerceIn(0, 200) else 0
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(fieldLabel(f.name)?.let { stringResource(it) } ?: f.name, modifier = Modifier.weight(1f))
            Text(formatValue(f, v), style = MaterialTheme.typography.labelLarge)
        }
        Slider(
            value = v,
            valueRange = f.min..f.max,
            steps = if (steps in 1..100) steps else 0,
            onValueChange = {
                v = it
                val now = System.currentTimeMillis()
                if (now - lastSent > 150) {
                    lastSent = now
                    onChange(it)
                }
            },
            onValueChangeFinished = { if (abs(v - value) > 1e-4f) onChange(v) },
        )
    }
}

/** Buttons laid out like the speakers in the room. */
@Composable
private fun SpeakerGrid(surround: Boolean, onTest: (String) -> Unit) {
    @Composable
    fun Btn(ch: String, label: Int, modifier: Modifier = Modifier) =
        OutlinedButton(onClick = { onTest(ch) }, modifier = modifier) { Text(stringResource(label), maxLines = 1) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Btn("fl", R.string.speaker_fl, Modifier.weight(1f))
            if (surround) Btn("c", R.string.speaker_c, Modifier.weight(1f))
            Btn("fr", R.string.speaker_fr, Modifier.weight(1f))
        }
        if (surround) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("sl", R.string.speaker_sl, Modifier.weight(1f))
                Btn("lfe", R.string.speaker_lfe, Modifier.weight(1f))
                Btn("sr", R.string.speaker_sr, Modifier.weight(1f))
            }
        }
        Btn("all", R.string.speaker_all, Modifier.fillMaxWidth())
    }
}
