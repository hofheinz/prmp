package io.github.hofheinz.prmp.ui.lights

import android.app.Application
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.LightsDiagnostics
import io.github.hofheinz.prmp.api.LightsTest
import io.github.hofheinz.prmp.api.MusicStats
import io.github.hofheinz.prmp.api.TestStep
import io.github.hofheinz.prmp.api.ZigbeeDiag
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.ui.WhileShown
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.plural
import kotlin.math.roundToInt

/** A failure kind from the player, in words. */
@Composable
private fun kindText(kind: String): String = when (kind) {
    "no_aps_ack" -> stringResource(R.string.lights_diag_kind_no_ack)
    "no_mac_ack" -> stringResource(R.string.lights_diag_kind_no_radio)
    "channel_busy" -> stringResource(R.string.lights_diag_kind_busy)
    "no_route" -> stringResource(R.string.lights_diag_kind_no_route)
    "no_confirm" -> stringResource(R.string.lights_diag_kind_no_confirm)
    "disconnected" -> stringResource(R.string.lights_diag_kind_disconnected)
    else -> kind.replace('_', ' ')
}

/** The lights with what happens to their commands. */
class DiagnosticsModel(application: Application) : LightsModel(application) {
    val diagnostics = Loader(repo, viewModelScope) { lightsDiagnostics() }

    /** Does [block], which answers with the diagnostics. */
    fun update(block: suspend ApiClient.() -> LightsDiagnostics) = repo.command { diagnostics.show(block()) }

    /** Starts the test [kind]; it plays, so it may have to ask for the TV first. */
    fun start(kind: String) = repo.startCommand { force -> diagnostics.show(lightsTest(kind, force)) }

    fun endTest() = update { lightsTest("stop") }
}

/**
 * Tests of the lights against clicks (timing, following changes) and what
 * happens to the commands: the music analysis and Zigbee deliveries, with a
 * debug mode that reports problems as they happen.
 */
@Composable
fun LightsDiagnosticsScreen(onBack: () -> Unit) {
    val vm: DiagnosticsModel = viewModel()
    val diagnostics by vm.diagnostics.state.collectAsStateWithLifecycle()
    WhileShown(1000) { vm.diagnostics.refresh() }

    LightsPage(vm, stringResource(R.string.lights_diag_title), "lights-diagnostics", onBack) { i ->
        val d = diagnostics.value
        if (d == null) {
            item { LoadBox(diagnostics, vm.diagnostics::retry) {} }
            return@LightsPage
        }
        val running = d.test?.state == "running"
        item { Hint(stringResource(R.string.lights_diag_intro)) }
        item {
            val left = d.debugLeftS?.takeIf { d.debug }
            SwitchSetting(
                stringResource(R.string.lights_diag_debug),
                d.debug,
                if (left != null) plural(R.plurals.lights_diag_debug_left, ((left + 59) / 60).toInt()) else stringResource(R.string.lights_diag_debug_text),
            ) { on -> vm.update { lightsDebug(on) } }
        }

        item {
            TestCard(
                title = R.string.lights_diag_sync,
                text = R.string.lights_diag_sync_text,
                test = d.test?.takeIf { it.kind == "sync" },
                running = running,
                onStart = { vm.start("sync") },
                onEnd = vm::endTest,
            ) { t ->
                if (t.state == "running") LeadSlider(vm, i)
                t.steps.firstOrNull()?.let { StepLines(it, showRate = false) }
            }
        }
        item {
            TestCard(
                title = R.string.lights_diag_rate,
                text = R.string.lights_diag_rate_text,
                test = d.test?.takeIf { it.kind == "rate" },
                running = running,
                onStart = { vm.start("rate") },
                onEnd = vm::endTest,
            ) { t -> t.steps.filter { it.due > 0 }.forEach { StepLines(it, showRate = true) } }
        }
        d.music?.let { m -> item { MusicCard(m) { vm.update { resetLightsDiagnostics() } } } }

        item { SectionTitle(stringResource(R.string.lights_diag_zigbee)) }
        val z = d.zigbee
        if (z == null) {
            item { Hint(stringResource(R.string.lights_diag_zigbee_none)) }
            return@LightsPage
        }
        item { ZigbeeSummary(z) }
        items(z.devices, key = { "dev:" + it.name }) { dev ->
            val counts = stringResource(
                R.string.lights_diag_device,
                plural(R.plurals.diag_sent, dev.sent),
                plural(R.plurals.diag_acknowledged, dev.delivered),
                plural(R.plurals.diag_failed, dev.failed),
            )
            val median = dev.latency.medianMs?.let { stringResource(R.string.lights_diag_median, it) }
            SettingRow(
                dev.name,
                listOfNotNull(counts, median).joinToString(" · "),
                more = dev.lqi?.let { { Text(stringResource(R.string.lights_diag_device_link, it, dev.rssi ?: 0, dev.heardSAgo ?: 0)) } },
            )
        }
        item { SectionTitle(stringResource(R.string.lights_diag_problems)) }
        if (z.problems.isEmpty()) item { Hint(stringResource(R.string.lights_diag_problems_none)) }
        val now = System.currentTimeMillis()
        items(z.problems.take(20)) { p ->
            Text(
                stringResource(R.string.lights_diag_ago, ((now - p.at) / 1000).coerceAtLeast(0)) + " · " + p.target + ": " + p.what,
                Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

/** A part of the page set off from the others. */
@Composable
private fun PartCard(title: Int, text: Int, content: @Composable ColumnScope.() -> Unit) {
    Card(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(title), style = MaterialTheme.typography.titleMedium)
            Text(stringResource(text), style = MaterialTheme.typography.bodySmall)
            content()
        }
    }
}

@Composable
private fun TestCard(
    title: Int,
    text: Int,
    test: LightsTest?,
    running: Boolean,
    onStart: () -> Unit,
    onEnd: () -> Unit,
    content: @Composable (LightsTest) -> Unit,
) {
    PartCard(title, text) {
        val mine = test?.state == "running"
        if (mine) {
            OutlinedButton(onClick = onEnd) { Text(stringResource(R.string.action_end)) }
        } else {
            Button(onClick = onStart, enabled = !running) { Text(stringResource(R.string.lights_diag_start)) }
        }
        if (test != null) {
            if (mine && test.changes > 0) {
                LinearProgressIndicator(progress = { test.done.toFloat() / test.changes }, modifier = Modifier.fillMaxWidth())
                Text(pluralStringResource(R.plurals.lights_diag_progress, test.changes, test.done, test.changes), style = MaterialTheme.typography.bodySmall)
            } else {
                Text(stateText(test.state), style = MaterialTheme.typography.bodyMedium)
            }
            content(test)
        }
    }
}

@Composable
private fun stateText(state: String): String = when (state) {
    "done" -> stringResource(R.string.lights_diag_state_done)
    "stopped" -> stringResource(R.string.lights_diag_state_stopped)
    "interrupted" -> stringResource(R.string.lights_diag_state_interrupted)
    "no_sound" -> stringResource(R.string.lights_diag_state_no_sound)
    "no_lights" -> stringResource(R.string.lights_diag_state_no_lights)
    else -> stringResource(R.string.lights_diag_state_running)
}

/** Errors: the theme's error colour, readable in light and dark themes. */
private val Bad: Color
    @Composable @ReadOnlyComposable get() = MaterialTheme.colorScheme.error

@Composable
private fun StepLines(s: TestStep, showRate: Boolean) {
    val small = MaterialTheme.typography.bodySmall
    val rate = if (s.rate % 1.0 == 0.0) s.rate.toInt().toString() else s.rate.toString()
    if (s.unconfirmed > 0) {
        Text((if (showRate) "$rate/s: " else "") + stringResource(R.string.lights_diag_unconfirmed), style = small)
    } else {
        Text(
            if (showRate) pluralStringResource(R.plurals.lights_diag_step, s.due, rate, s.delivered, s.due)
            else pluralStringResource(R.plurals.lights_diag_step_sync, s.due, s.delivered, s.due),
            style = MaterialTheme.typography.bodyMedium,
            color = if (s.failed > 0 || s.missed > 0) Bad else Color.Unspecified,
        )
    }
    val median = s.latency.medianMs
    val max = s.latency.maxMs
    if (median != null && max != null) Text(stringResource(R.string.lights_diag_latency, median, max), style = small)
    if (s.failed > 0) {
        Text(stringResource(R.string.lights_diag_step_failed, plural(R.plurals.diag_failed, s.failed), s.errors.keys.map { kindText(it) }.joinToString(", ")), style = small, color = Bad)
    }
    if (s.late > 0 || s.missed > 0) Text(
        stringResource(R.string.lights_diag_step_late, plural(R.plurals.diag_sent_late, s.late), plural(R.plurals.diag_skipped_too_late, s.missed)),
        style = small,
    )
    s.readback.forEach { r ->
        when {
            r.level == null -> Text(stringResource(R.string.lights_diag_readback_none, r.light, kindText(r.error ?: "")), style = small, color = Bad)
            r.ok == false -> Text(stringResource(R.string.lights_diag_readback_bad, r.light, r.level, r.expected ?: 0), style = small, color = Bad)
            else -> Text(stringResource(R.string.lights_diag_readback_ok, r.light, r.level), style = small)
        }
    }
}

@Composable
private fun MusicCard(m: MusicStats, onReset: () -> Unit) {
    PartCard(R.string.lights_diag_music, R.string.lights_diag_music_text) {
        val e = m.effect
        Text(
            stringResource(
                R.string.lights_diag_music_onsets,
                m.seconds,
                plural(R.plurals.diag_onsets, e.onsets),
                plural(R.plurals.diag_strong_onsets, e.strongOnsets),
            ),
        )
        val g = m.grid
        Text(
            if (g == null) stringResource(R.string.lights_diag_music_no_tempo)
            else stringResource(R.string.lights_diag_music_tempo, g.bpm.roundToInt(), (g.confidence * 100).roundToInt()),
        )
        Text(
            stringResource(
                R.string.lights_diag_music_pulses,
                plural(R.plurals.diag_pulses_beats, e.gridPulses),
                plural(R.plurals.diag_pulses_onsets, e.onsetPulses),
                plural(R.plurals.diag_pulses_behind, e.onsetPulsesBehind),
                plural(R.plurals.diag_pulses_close, e.tooClose),
            ),
        )
        Text(
            stringResource(
                R.string.lights_diag_music_sent,
                plural(R.plurals.diag_sent, m.sent),
                plural(R.plurals.diag_dropped_late, m.droppedLate),
                plural(R.plurals.diag_dropped_many, m.droppedBudget),
                plural(R.plurals.diag_delayed, m.deferred),
            ),
            color = if (m.droppedLate + m.droppedBudget > 0) Bad else Color.Unspecified,
        )
        if (m.droppedPace + m.slowed > 0) {
            Text(
                stringResource(
                    R.string.lights_diag_music_pace,
                    plural(R.plurals.diag_dropped_not_ready, m.droppedPace),
                    plural(R.plurals.diag_slowed, m.slowed),
                    m.paceMs,
                ),
            )
        }
        OutlinedButton(onClick = onReset) { Text(stringResource(R.string.lights_diag_reset)) }
    }
}

@Composable
private fun ZigbeeSummary(z: ZigbeeDiag) {
    Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (!z.connected) Text(stringResource(R.string.lights_diag_zigbee_disconnected), color = Bad)
        val failed = z.failed.values.sum()
        Text(
            stringResource(
                R.string.lights_diag_zigbee_summary,
                z.seconds,
                plural(R.plurals.diag_frames_sent, z.sent),
                plural(R.plurals.diag_acknowledged, z.delivered),
                plural(R.plurals.diag_failed, failed),
            ),
            color = if (failed > 0) Bad else Color.Unspecified,
        )
        if (failed > 0) {
            Text(z.failed.entries.map { (k, n) -> "$n× " + kindText(k) }.joinToString(", "), style = MaterialTheme.typography.bodySmall, color = Bad)
        }
        val l = z.latency
        if (l.medianMs != null && l.p90Ms != null && l.maxMs != null) {
            Text(stringResource(R.string.lights_diag_zigbee_latency, l.medianMs, l.p90Ms, l.maxMs), style = MaterialTheme.typography.bodySmall)
        }
        Text(
            stringResource(R.string.lights_diag_zigbee_busy, plural(R.plurals.diag_stick_busy, z.slotWaits), plural(R.plurals.diag_disconnected, z.disconnects)),
            style = MaterialTheme.typography.bodySmall,
        )
        if (z.merged > 0) {
            Text(plural(R.plurals.lights_diag_zigbee_merged, z.merged), style = MaterialTheme.typography.bodySmall)
        }
    }
}
