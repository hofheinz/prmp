package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.UpmixField
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceChip
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LiveSlider
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import java.util.Locale

/** Whether stereo is upmixed to 5.1. */
internal val PlayerStatus.surround: Boolean get() = layout == "5.1"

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

/** Surround on or off, the upmix's preset, live fine-tuning, and the speaker test. */
@Composable
fun SurroundScreen(onBack: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val st = snap?.status
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.surround_title), onBack, help = "surround")
        ContentColumn(Modifier.verticalScroll(rememberScrollState())) {
            if (st == null) {
                Loading()
                return@ContentColumn
            }
            SwitchSetting(R.string.settings_surround, st.surround, if (st.surround) R.string.settings_surround_on else R.string.settings_surround_off) { on ->
                repo.command { setOptions(layout = if (on) "5.1" else "stereo") }
            }
            if (st.surround) Upmix(st)
            if ("speaker_test" in st.server?.capabilities.orEmpty()) {
                SectionTitle(stringResource(R.string.speaker_test), line = true)
                Hint(stringResource(R.string.speaker_test_text))
                SpeakerGrid(st.surround) { ch -> repo.startCommand { force -> speakerTest(ch, force) } }
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}

/** The presets, and the values they set. */
@Composable
private fun Upmix(st: PlayerStatus) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val info = remember { Loader(repo, scope) { upmixInfo() } }
    val state by info.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { info.load() }

    Hint(stringResource(R.string.surround_soundbar_hint))
    SectionTitle(stringResource(R.string.surround_presets), line = true)
    LoadBox(state, info::retry) { i ->
        val names = i.presets.map { it.name } + if (i.custom != null || st.upmix == "custom") listOf("custom") else emptyList()
        // All in view: they are compared by ear, one after the other.
        FlowRow(
            Modifier.padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            for (n in names) {
                ChoiceChip(stringResource(presetLabel(n)), st.upmix == n) { repo.command { setOptions(upmix = n) } }
            }
        }
        Hint(stringResource(presetText(st.upmix)))

        if ("upmix_custom" !in st.server?.capabilities.orEmpty()) return@LoadBox
        SectionTitle(stringResource(R.string.surround_tuning), line = true)
        Hint(stringResource(R.string.surround_tuning_text))
        val params = st.upmixParams.orEmpty().ifEmpty { i.params }
        val byName = i.fields.associateBy { it.name }
        val known = SECTIONS.flatMap { it.second }.toSet()
        for ((title, names) in SECTIONS + (R.string.section_other to i.fields.map { it.name }.filter { it !in known })) {
            val fields = names.mapNotNull { byName[it] }
            if (fields.isEmpty()) continue
            SectionTitle(stringResource(title))
            for (f in fields) {
                FieldSlider(f, params[f.name] ?: f.min) { v -> repo.command { setOptions(upmixParams = mapOf(f.name to v)) } }
            }
        }
        val base = i.presets.firstOrNull { it.name != "direct" }?.name ?: "natural"
        TextButton(onClick = { repo.command { setOptions(upmix = base) } }, modifier = Modifier.padding(horizontal = 4.dp)) {
            Text(stringResource(R.string.surround_reset, stringResource(presetLabel(base))))
        }
    }
}

/** One of the upmix's values; it is heard while the finger moves. */
@Composable
private fun FieldSlider(f: UpmixField, value: Float, onChange: (Float) -> Unit) {
    val steps = if (f.step > 0f) ((f.max - f.min) / f.step).toInt() - 1 else 0
    val name = fieldLabel(f.name)?.let { stringResource(it) } ?: f.name
    LiveSlider(
        value,
        onChange,
        Modifier.padding(horizontal = 16.dp),
        range = f.min..f.max,
        steps = if (steps in 1..100) steps else 0,
        live = true,
        name = name,
    ) { v ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(name, Modifier.weight(1f))
            Text(formatValue(f, v), style = MaterialTheme.typography.labelLarge)
        }
    }
}

/** Buttons laid out like the speakers in the room. */
@Composable
private fun SpeakerGrid(surround: Boolean, onTest: (String) -> Unit) {
    @Composable
    fun Btn(ch: String, label: Int, modifier: Modifier = Modifier) =
        OutlinedButton(onClick = { onTest(ch) }, modifier = modifier) { Text(stringResource(label), maxLines = 1) }
    Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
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
